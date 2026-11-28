//! A simulated Nikon mirrorless camera that speaks PTP/IP.
//!
//! It is good enough to develop and test mCapture without a camera: it does
//! the Init handshake (and the ZR's PIN pairing), answers property reads and
//! writes, streams live view frames of a small product scene whose focus
//! and exposure follow the camera settings, and captures NEF/JPEG files with
//! EXIF and an embedded preview, delivered through Nikon's event queue.

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use image::{codecs::jpeg::JpegEncoder, ImageBuffer, Rgb, RgbImage};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, Notify};

use crate::codec::{Reader, Writer};
use crate::nikon::encode_pairing_code;
use crate::ptpip::{pt, read_packet, write_packet, Packet, PROTOCOL_VERSION};
use crate::tiff::{self, Ifd, Value};
use crate::types::*;
use crate::Error;

#[derive(Clone, Debug)]
pub struct SimConfig {
    /// As the camera reports it in DeviceInfo ("Z 7_2", "ZR").
    pub model: String,
    pub serial: String,
    /// Behave like a Nikon ZR: PIN pairing, restricted DeviceInfo over Wi-Fi.
    pub pairing: bool,
    pub live_size: (u32, u32),
    pub capture_size: (u32, u32),
    /// How long the simulated person takes to press OK on the camera.
    pub confirm_delay: Duration,
    /// Bytes of fake raw data in each NEF (only affects transfer time).
    pub raw_bytes: usize,
}

impl SimConfig {
    pub fn z7ii() -> Self {
        Self {
            model: "Z 7_2".into(),
            serial: "3012345".into(),
            pairing: false,
            live_size: (1024, 682),
            capture_size: (3600, 2400),
            confirm_delay: Duration::from_millis(1500),
            raw_bytes: 6 * 1024 * 1024,
        }
    }
    /// The demo camera inside the app: for trying mCapture without a camera
    /// (and for App Review). Smaller files, so it is quick on any Mac or iPad.
    pub fn demo() -> Self {
        Self { model: "Demo camera".into(), serial: "0000001".into(), capture_size: (3000, 2000), raw_bytes: 2 * 1024 * 1024, ..Self::z7ii() }
    }

    pub fn zr() -> Self {
        Self { model: "ZR".into(), serial: "6054321".into(), pairing: true, ..Self::z7ii() }
    }
}

struct Obj {
    info: ObjectInfo,
    data: Vec<u8>,
    thumb: Vec<u8>,
    large: Vec<u8>,
}

struct Sim {
    cfg: SimConfig,
    guid: [u8; 16],
    props: BTreeMap<u16, PropDesc>,
    live_view: bool,
    /// Lens focus position: 0 is closest, 1 is infinity.
    focus: f32,
    /// AF point, as a fraction of the frame.
    af_point: (f32, f32),
    paired: Option<[u8; 16]>,
    pending_pair: Option<u32>,
    objects: HashMap<u32, Obj>,
    queue: Vec<Event>,
    event_tx: HashMap<u32, mpsc::UnboundedSender<Event>>,
    kill: HashMap<u32, Arc<Notify>>,
    next_conn: u32,
    shot_no: u32,
    busy: bool,
    t0: Instant,
}

type Shared = Arc<Mutex<Sim>>;

/// Start a simulated camera on `addr` ("127.0.0.1:0" for any free port).
pub async fn spawn(cfg: SimConfig, addr: &str) -> Result<SocketAddr, Error> {
    let listener = TcpListener::bind(addr).await?;
    let local = listener.local_addr()?;
    tokio::spawn(serve(listener, cfg));
    Ok(local)
}

pub async fn serve(listener: TcpListener, cfg: SimConfig) {
    let mut guid = [0u8; 16];
    guid[..4].copy_from_slice(&[0x04, 0xB0, 0x04, 0x58]);
    for (i, b) in cfg.serial.bytes().enumerate().take(12) {
        guid[4 + i] = b;
    }
    let sim: Shared = Arc::new(Mutex::new(Sim {
        props: default_props(&cfg),
        cfg,
        guid,
        live_view: false,
        focus: 0.35,
        af_point: (0.5, 0.5),
        paired: None,
        pending_pair: None,
        objects: HashMap::new(),
        queue: vec![],
        event_tx: HashMap::new(),
        kill: HashMap::new(),
        next_conn: 1,
        shot_no: 0,
        busy: false,
        t0: Instant::now(),
    }));
    loop {
        let Ok((sock, _)) = listener.accept().await else { continue };
        let sim = sim.clone();
        tokio::spawn(async move {
            let _ = connection(sock, sim).await;
        });
    }
}

async fn connection(mut sock: TcpStream, sim: Shared) -> Result<(), Error> {
    sock.set_nodelay(true)?;
    let first = read_packet(&mut sock).await?;
    match first.kind {
        pt::INIT_COMMAND_REQUEST => command_channel(sock, first, sim).await,
        pt::INIT_EVENT_REQUEST => event_channel(sock, first, sim).await,
        _ => Ok(()),
    }
}

fn fail(reason: u32) -> Packet {
    let mut w = Writer::new();
    w.u32(reason);
    Packet::new(pt::INIT_FAIL, w.finish())
}

async fn command_channel(mut sock: TcpStream, hello: Packet, sim: Shared) -> Result<(), Error> {
    let mut r = Reader::new(&hello.body);
    let mut host_guid = [0u8; 16];
    host_guid.copy_from_slice(r.take(16)?);

    let accepted = {
        let mut s = sim.lock().unwrap();
        if s.cfg.pairing && s.paired.is_some_and(|g| g != host_guid) {
            None
        } else {
        let conn = s.next_conn;
        s.next_conn += 1;
        let kill = Arc::new(Notify::new());
        s.kill.insert(conn, kill.clone());
        let mut w = Writer::new();
        let name = format!("{}_{}", s.cfg.model.replace(' ', ""), s.cfg.serial);
        w.u32(conn).bytes(&s.guid).utf16z(&name).u32(PROTOCOL_VERSION);
        Some((conn, kill, Packet::new(pt::INIT_COMMAND_ACK, w.finish())))
        }
    };
    let Some((conn, kill, ack)) = accepted else {
        // Paired with another computer: refuse during the handshake, as a ZR does.
        write_packet(&mut sock, &fail(1)).await?;
        return Ok(());
    };
    write_packet(&mut sock, &ack).await?;

    let result = async {
        loop {
            let p = tokio::select! {
                p = read_packet(&mut sock) => p?,
                _ = kill.notified() => return Ok(()),
            };
            if p.kind != pt::OPERATION_REQUEST {
                continue;
            }
            let mut r = Reader::new(&p.body);
            let phase = r.u32()?;
            let code = r.u16()?;
            let tid = r.u32()?;
            let mut params = vec![];
            while r.remaining() >= 4 {
                params.push(r.u32()?);
            }
            let mut data_in = vec![];
            if phase == 2 {
                loop {
                    let d = read_packet(&mut sock).await?;
                    match d.kind {
                        pt::START_DATA => {}
                        pt::DATA => data_in.extend_from_slice(&d.body[4..]),
                        pt::END_DATA => {
                            data_in.extend_from_slice(&d.body[4..]);
                            break;
                        }
                        _ => break,
                    }
                }
            }
            let (rc, data) = operation(&sim, conn, host_guid, code, &params, &data_in).await;
            if let Some(data) = data {
                let mut w = Writer::new();
                w.u32(tid).u64(data.len() as u64);
                write_packet(&mut sock, &Packet::new(pt::START_DATA, w.finish())).await?;
                let chunks: Vec<&[u8]> = if data.is_empty() { vec![&[][..]] } else { data.chunks(512 * 1024).collect() };
                for (i, c) in chunks.iter().enumerate() {
                    let mut w = Writer::new();
                    w.u32(tid).bytes(c);
                    let kind = if i + 1 == chunks.len() { pt::END_DATA } else { pt::DATA };
                    write_packet(&mut sock, &Packet::new(kind, w.finish())).await?;
                }
            }
            let mut w = Writer::new();
            w.u16(rc).u32(tid);
            write_packet(&mut sock, &Packet::new(pt::OPERATION_RESPONSE, w.finish())).await?;
        }
    }
    .await;
    let mut s = sim.lock().unwrap();
    s.kill.remove(&conn);
    s.event_tx.remove(&conn);
    if s.pending_pair == Some(conn) {
        s.pending_pair = None;
    }
    result
}

async fn event_channel(mut sock: TcpStream, hello: Packet, sim: Shared) -> Result<(), Error> {
    let conn = Reader::new(&hello.body).u32()?;
    let (tx, mut rx) = mpsc::unbounded_channel();
    let kill = {
        let mut s = sim.lock().unwrap();
        let kill = s.kill.get(&conn).cloned();
        if kill.is_some() {
            s.event_tx.insert(conn, tx);
        }
        kill
    };
    let Some(kill) = kill else {
        write_packet(&mut sock, &fail(2)).await?;
        return Ok(());
    };
    write_packet(&mut sock, &Packet::new(pt::INIT_EVENT_ACK, vec![])).await?;
    let (mut rd, mut wr) = sock.into_split();
    loop {
        tokio::select! {
            e = rx.recv() => {
                let Some(e) = e else { return Ok(()) };
                let mut w = Writer::new();
                w.u16(e.code).u32(0xFFFF_FFFF).u32(e.param);
                write_packet(&mut wr, &Packet::new(pt::EVENT, w.finish())).await?;
            }
            p = read_packet(&mut rd) => { p?; }
            _ = kill.notified() => return Ok(()),
        }
    }
}

fn push_event(s: &mut Sim, e: Event) {
    s.queue.push(e);
}

async fn operation(sim: &Shared, conn: u32, host_guid: [u8; 16], code: u16, params: &[u32], data_in: &[u8]) -> (u16, Option<Vec<u8>>) {
    let p0 = params.first().copied().unwrap_or(0);
    let p1 = params.get(1).copied().unwrap_or(0);
    match code {
        op::OPEN_SESSION | op::CLOSE_SESSION => (rc::OK, None),
        op::GET_DEVICE_INFO => {
            let s = sim.lock().unwrap();
            (rc::OK, Some(device_info(&s).encode()))
        }
        op::NIKON_PAIRING_CODE => {
            let mut s = sim.lock().unwrap();
            if !s.cfg.pairing {
                return (rc::OPERATION_NOT_SUPPORTED, None);
            }
            if s.paired == Some(host_guid) {
                return (rc::GENERAL_ERROR, None);
            }
            s.pending_pair = Some(conn);
            let code = format!("{:04}", (s.t0.elapsed().as_nanos() % 10_000) as u32);
            (rc::OK, Some(encode_pairing_code(&code)))
        }
        op::NIKON_PAIRING_CONFIRM => {
            let (delay, ok) = {
                let s = sim.lock().unwrap();
                (s.cfg.confirm_delay, s.pending_pair == Some(conn))
            };
            if !ok {
                return (rc::GENERAL_ERROR, None);
            }
            let sim2 = sim.clone();
            tokio::spawn(async move {
                // The person presses OK on the camera; it pairs, says
                // DeviceInfoChanged, then restarts its Wi-Fi.
                tokio::time::sleep(delay).await;
                let kills: Vec<Arc<Notify>> = {
                    let mut s = sim2.lock().unwrap();
                    s.paired = Some(host_guid);
                    s.pending_pair = None;
                    if let Some(tx) = s.event_tx.get(&conn) {
                        let _ = tx.send(Event { code: ev::DEVICE_INFO_CHANGED, param: 0 });
                    }
                    s.kill.values().cloned().collect()
                };
                tokio::time::sleep(Duration::from_millis(300)).await;
                for k in kills {
                    k.notify_waiters();
                    k.notify_one();
                }
            });
            (rc::OK, None)
        }
        op::GET_DEVICE_PROP_DESC => {
            let s = sim.lock().unwrap();
            match s.props.get(&(p0 as u16)) {
                Some(d) => (rc::OK, Some(d.encode())),
                None => (rc::DEVICE_PROP_NOT_SUPPORTED, None),
            }
        }
        op::GET_DEVICE_PROP_VALUE => {
            let s = sim.lock().unwrap();
            match s.props.get(&(p0 as u16)) {
                Some(d) => (rc::OK, Some(d.current.to_bytes())),
                None => (rc::DEVICE_PROP_NOT_SUPPORTED, None),
            }
        }
        op::SET_DEVICE_PROP_VALUE => {
            let mut s = sim.lock().unwrap();
            let Some(d) = s.props.get(&(p0 as u16)).cloned() else { return (rc::DEVICE_PROP_NOT_SUPPORTED, None) };
            if !d.writable {
                return (rc::ACCESS_DENIED, None);
            }
            let Ok(v) = PropValue::read(&mut Reader::new(data_in), d.datatype) else { return (rc::INVALID_DEVICE_PROP_VALUE, None) };
            if let PropForm::Enum(values) = &d.form {
                if !values.contains(&v) {
                    return (rc::INVALID_DEVICE_PROP_VALUE, None);
                }
            }
            let code = d.code;
            s.props.get_mut(&code).unwrap().current = v.clone();
            // Keep the standard and Nikon shutter speed properties in step.
            if code == prop::NIKON_SHUTTER_SPEED {
                if let PropValue::U32(x) = v {
                    let secs = (x >> 16) as f64 / (x & 0xFFFF).max(1) as f64;
                    if let Some(e) = s.props.get_mut(&prop::EXPOSURE_TIME) {
                        e.current = PropValue::U32((secs * 10000.0).round().max(1.0) as u32);
                    }
                }
            }
            push_event(&mut s, Event { code: ev::DEVICE_PROP_CHANGED, param: code as u32 });
            (rc::OK, None)
        }
        op::NIKON_START_LIVE_VIEW => {
            let mut s = sim.lock().unwrap();
            s.live_view = true;
            set_u8(&mut s, prop::NIKON_LIVE_VIEW_STATUS, 1);
            (rc::OK, None)
        }
        op::NIKON_END_LIVE_VIEW => {
            let mut s = sim.lock().unwrap();
            s.live_view = false;
            set_u8(&mut s, prop::NIKON_LIVE_VIEW_STATUS, 0);
            (rc::OK, None)
        }
        op::NIKON_GET_LIVE_VIEW_IMAGE => {
            let (scene, size, on, af) = {
                let s = sim.lock().unwrap();
                (scene(&s), s.cfg.live_size, s.live_view, s.af_point)
            };
            if !on {
                return (rc::NIKON_NOT_LIVE_VIEW, None);
            }
            let jpeg = tokio::task::spawn_blocking(move || encode_jpeg(&render(size.0, size.1, &scene, true), 78)).await.unwrap();
            // Nikon's header: JPEG size, the whole imaging area, the display
            // area, and the AF frame, which is in whole-area coordinates.
            let (ww, wh) = WHOLE;
            let mut data = vec![0u8; 384];
            let fields = [size.0, size.1, ww, wh, size.0, size.1, ww / 2, wh / 2, 400, 400, (af.0 * ww as f32) as u32, (af.1 * wh as f32) as u32];
            for (i, v) in fields.iter().enumerate() {
                data[i * 2..i * 2 + 2].copy_from_slice(&(*v as u16).to_be_bytes());
            }
            data.extend_from_slice(&jpeg);
            (rc::OK, Some(data))
        }
        op::NIKON_DEVICE_READY => {
            let s = sim.lock().unwrap();
            (if s.busy { rc::DEVICE_BUSY } else { rc::OK }, None)
        }
        op::NIKON_AF_DRIVE => {
            let mut s = sim.lock().unwrap();
            if get_i64(&s, prop::FOCUS_MODE) == 1 {
                return (rc::NIKON_INVALID_STATUS, None);
            }
            autofocus(&mut s);
            (rc::OK, None)
        }
        op::NIKON_CHANGE_AF_AREA => {
            // In whole-area coordinates, as the camera takes them.
            let mut s = sim.lock().unwrap();
            let (w, h) = WHOLE;
            s.af_point = ((p0 as f32 / w as f32).clamp(0.0, 1.0), (p1 as f32 / h as f32).clamp(0.0, 1.0));
            (rc::OK, None)
        }
        op::NIKON_MF_DRIVE => {
            let mut s = sim.lock().unwrap();
            let delta = p1 as f32 / 3000.0 * if p0 == 2 { 1.0 } else { -1.0 };
            let before = s.focus;
            s.focus = (s.focus + delta).clamp(0.0, 1.0);
            (if s.focus == before { rc::NIKON_MF_DRIVE_STEP_END } else { rc::OK }, None)
        }
        op::NIKON_CAPTURE_REC_IN_MEDIA | op::NIKON_CAPTURE_SDRAM => {
            let (scene, cfg, no, quality, sdram) = {
                let mut s = sim.lock().unwrap();
                if s.busy {
                    return (rc::DEVICE_BUSY, None);
                }
                let wants_af = code == op::NIKON_CAPTURE_REC_IN_MEDIA && p0 == 0xFFFF_FFFE;
                if wants_af && get_i64(&s, prop::FOCUS_MODE) != 1 {
                    autofocus(&mut s);
                }
                s.busy = true;
                s.shot_no += 1;
                let sdram = if code == op::NIKON_CAPTURE_SDRAM { true } else { p1 == 1 };
                (scene(&s), s.cfg.clone(), s.shot_no, get_i64(&s, prop::COMPRESSION), sdram)
            };
            let sim2 = sim.clone();
            tokio::spawn(async move {
                let made = tokio::task::spawn_blocking(move || make_files(&cfg, &scene, no, quality)).await.unwrap();
                let mut s = sim2.lock().unwrap();
                for (i, (info, data, thumb, large)) in made.into_iter().enumerate() {
                    let handle = if sdram { NIKON_SDRAM_HANDLE + i as u32 } else { 0x0001_0000 + no * 2 + i as u32 };
                    s.objects.insert(handle, Obj { info, data, thumb, large });
                    push_event(&mut s, Event { code: ev::OBJECT_ADDED, param: handle });
                }
                push_event(&mut s, Event { code: ev::CAPTURE_COMPLETE, param: 0 });
                s.busy = false;
                if let Some(PropValue::U8(b)) = s.props.get(&prop::BATTERY_LEVEL).map(|d| d.current.clone()) {
                    if no % 8 == 0 && b > 5 {
                        set_u8(&mut s, prop::BATTERY_LEVEL, b - 1);
                    }
                }
            });
            (rc::OK, None)
        }
        op::NIKON_CHECK_EVENT => {
            let mut s = sim.lock().unwrap();
            let events = std::mem::take(&mut s.queue);
            (rc::OK, Some(encode_nikon_events(&events)))
        }
        op::GET_OBJECT_INFO => {
            let s = sim.lock().unwrap();
            match s.objects.get(&p0) {
                Some(o) => (rc::OK, Some(o.info.encode())),
                None => (rc::INVALID_OBJECT_HANDLE, None),
            }
        }
        op::GET_OBJECT => {
            let mut s = sim.lock().unwrap();
            match s.objects.get(&p0) {
                Some(o) => {
                    let d = o.data.clone();
                    if p0 & 0xFFFF_0000 == 0xFFFF_0000 {
                        s.objects.remove(&p0);
                    }
                    (rc::OK, Some(d))
                }
                None => (rc::INVALID_OBJECT_HANDLE, None),
            }
        }
        op::GET_PARTIAL_OBJECT => {
            let s = sim.lock().unwrap();
            let max = params.get(2).copied().unwrap_or(u32::MAX) as usize;
            match s.objects.get(&p0) {
                Some(o) => {
                    let start = (p1 as usize).min(o.data.len());
                    let end = (start + max).min(o.data.len());
                    (rc::OK, Some(o.data[start..end].to_vec()))
                }
                None => (rc::INVALID_OBJECT_HANDLE, None),
            }
        }
        op::GET_THUMB | op::NIKON_GET_LARGE_THUMB => {
            let s = sim.lock().unwrap();
            match s.objects.get(&p0) {
                Some(o) => (rc::OK, Some(if code == op::GET_THUMB { o.thumb.clone() } else { o.large.clone() })),
                None => (rc::INVALID_OBJECT_HANDLE, None),
            }
        }
        op::NIKON_DEL_IMAGE_SDRAM | op::DELETE_OBJECT => {
            let mut s = sim.lock().unwrap();
            s.objects.remove(&p0);
            (rc::OK, None)
        }
        _ => (rc::OPERATION_NOT_SUPPORTED, None),
    }
}

fn device_info(s: &Sim) -> DeviceInfo {
    let mut info = DeviceInfo {
        standard_version: 100,
        vendor_extension_id: 0xA,
        vendor_extension_version: 100,
        vendor_extension_desc: "microsoft.com: 1.0".into(),
        manufacturer: "Nikon Corporation".into(),
        model: s.cfg.model.clone(),
        device_version: "V1.11".into(),
        serial_number: s.cfg.serial.clone(),
        operations: vec![
            op::GET_DEVICE_INFO,
            op::OPEN_SESSION,
            op::CLOSE_SESSION,
            op::GET_OBJECT_INFO,
            op::GET_OBJECT,
            op::GET_THUMB,
            op::GET_DEVICE_PROP_DESC,
            op::GET_DEVICE_PROP_VALUE,
            op::SET_DEVICE_PROP_VALUE,
            op::GET_PARTIAL_OBJECT,
            op::NIKON_CAPTURE_SDRAM,
            op::NIKON_AF_DRIVE,
            op::NIKON_DEL_IMAGE_SDRAM,
            op::NIKON_GET_LARGE_THUMB,
            op::NIKON_CHECK_EVENT,
            op::NIKON_DEVICE_READY,
            op::NIKON_START_LIVE_VIEW,
            op::NIKON_END_LIVE_VIEW,
            op::NIKON_GET_LIVE_VIEW_IMAGE,
            op::NIKON_MF_DRIVE,
            op::NIKON_CHANGE_AF_AREA,
            op::NIKON_CAPTURE_REC_IN_MEDIA,
        ],
        properties: s.props.keys().copied().collect(),
        ..Default::default()
    };
    if s.cfg.pairing {
        // What a ZR reports over Wi-Fi, paired or not (libgphoto2 #1314).
        info.vendor_extension_id = 0xFFFF_FFFF;
        info.operations = vec![0x1001, 0x1002, 0x1003, 0x935A, 0x9439, 0x9440, 0x9441, 0x9442, 0x952B];
        info.properties = vec![];
    }
    info
}

fn enum_desc(code: u16, values: Vec<PropValue>, current: PropValue, writable: bool) -> PropDesc {
    PropDesc { code, datatype: current.datatype(), writable, factory: current.clone(), current, form: PropForm::Enum(values) }
}

fn default_props(cfg: &SimConfig) -> BTreeMap<u16, PropDesc> {
    let mut m = BTreeMap::new();
    let mut add = |d: PropDesc| {
        m.insert(d.code, d);
    };
    let fast = cfg.model == "ZR";
    let stops: &[u16] = if fast {
        &[180, 200, 220, 250, 280, 320, 350, 400, 450, 500, 560, 630, 710, 800, 900, 1000, 1100, 1300, 1400, 1600]
    } else {
        &[400, 450, 500, 560, 630, 710, 800, 900, 1000, 1100, 1300, 1400, 1600, 1800, 2000, 2200]
    };
    add(enum_desc(prop::F_NUMBER, stops.iter().map(|v| PropValue::U16(*v)).collect(), PropValue::U16(800), true));

    let speeds = shutter_speeds();
    add(enum_desc(
        prop::NIKON_SHUTTER_SPEED,
        speeds.iter().map(|(n, d)| PropValue::U32((n << 16) | d)).collect(),
        PropValue::U32((1 << 16) | 125),
        true,
    ));
    add(enum_desc(
        prop::EXPOSURE_TIME,
        speeds.iter().map(|(n, d)| PropValue::U32(((*n as f64 / *d as f64) * 10000.0).round().max(1.0) as u32)).collect(),
        PropValue::U32(80),
        false,
    ));
    let isos: [u16; 25] = [64, 80, 100, 125, 160, 200, 250, 320, 400, 500, 640, 800, 1000, 1250, 1600, 2000, 2500, 3200, 4000, 5000, 6400, 8000, 10000, 12800, 25600];
    add(enum_desc(prop::ISO, isos.iter().map(|v| PropValue::U16(*v)).collect(), PropValue::U16(100), true));
    add(enum_desc(
        prop::EXPOSURE_BIAS,
        (-15..=15).map(|i| PropValue::I16(((i as f32) * 1000.0 / 3.0).round() as i16)).collect(),
        PropValue::I16(0),
        true,
    ));
    add(enum_desc(prop::EXPOSURE_PROGRAM, vec![PropValue::U16(1), PropValue::U16(2), PropValue::U16(3), PropValue::U16(4)], PropValue::U16(1), false));
    add(enum_desc(
        prop::WHITE_BALANCE,
        [2u16, 0x8016, 4, 0x8010, 0x8011, 6, 5, 7].iter().map(|v| PropValue::U16(*v)).collect(),
        PropValue::U16(2),
        true,
    ));
    add(enum_desc(prop::FOCUS_MODE, vec![PropValue::U16(1), PropValue::U16(0x8010), PropValue::U16(0x8011)], PropValue::U16(0x8010), true));
    add(enum_desc(prop::EXPOSURE_METERING, [3u16, 2, 4, 0x8010].iter().map(|v| PropValue::U16(*v)).collect(), PropValue::U16(3), true));
    add(enum_desc(prop::COMPRESSION, [0u8, 1, 2, 4, 5, 6, 7].iter().map(|v| PropValue::U8(*v)).collect(), PropValue::U8(4), true));
    add(enum_desc(
        prop::IMAGE_SIZE,
        ["8256x5504", "6192x4128", "4128x2752"].iter().map(|v| PropValue::Str(v.to_string())).collect(),
        PropValue::Str("8256x5504".into()),
        true,
    ));
    add(enum_desc(prop::STILL_CAPTURE_MODE, [1u16, 2, 0x8010, 0x8011].iter().map(|v| PropValue::U16(*v)).collect(), PropValue::U16(1), true));
    add(PropDesc {
        code: prop::BATTERY_LEVEL,
        datatype: dt::U8,
        writable: false,
        factory: PropValue::U8(100),
        current: PropValue::U8(82),
        form: PropForm::Range { min: PropValue::U8(0), max: PropValue::U8(100), step: PropValue::U8(1) },
    });
    add(enum_desc(prop::NIKON_RECORDING_MEDIA, vec![PropValue::U8(0), PropValue::U8(1)], PropValue::U8(1), true));
    add(enum_desc(prop::NIKON_LIVE_VIEW_STATUS, vec![PropValue::U8(0), PropValue::U8(1)], PropValue::U8(0), false));
    m
}

/// Third-stop shutter speeds from 30 s to 1/8000 s, as (numerator, denominator).
pub fn shutter_speeds() -> Vec<(u32, u32)> {
    let long = [(30, 1), (25, 1), (20, 1), (15, 1), (13, 1), (10, 1), (8, 1), (6, 1), (5, 1), (4, 1), (3, 1), (25, 10), (2, 1), (16, 10), (13, 10), (1, 1), (8, 10), (6, 10), (5, 10), (4, 10), (3, 10)];
    let short = [4u32, 5, 6, 8, 10, 13, 15, 20, 25, 30, 40, 50, 60, 80, 100, 125, 160, 200, 250, 320, 400, 500, 640, 800, 1000, 1250, 1600, 2000, 2500, 3200, 4000, 5000, 6400, 8000];
    long.iter().copied().chain(short.iter().map(|d| (1, *d))).collect()
}

fn set_u8(s: &mut Sim, code: u16, v: u8) {
    if let Some(d) = s.props.get_mut(&code) {
        d.current = PropValue::U8(v);
    }
}

fn get_i64(s: &Sim, code: u16) -> i64 {
    s.props.get(&code).and_then(|d| d.current.as_i64()).unwrap_or(0)
}

fn autofocus(s: &mut Sim) {
    let (x, y) = s.af_point;
    s.focus = depth_at(x, y);
}

// ---------------------------------------------------------------- the scene

#[derive(Clone, Copy)]
struct Scene {
    ev: f32,
    wb: (f32, f32, f32),
    focus: f32,
    f_number: f32,
    iso: f32,
    t: f32,
    shutter: (u32, u32),
}

fn scene(s: &Sim) -> Scene {
    let f_number = get_i64(s, prop::F_NUMBER) as f32 / 100.0;
    let iso = get_i64(s, prop::ISO) as f32;
    let sv = get_i64(s, prop::NIKON_SHUTTER_SPEED) as u32;
    let shutter = (sv >> 16, (sv & 0xFFFF).max(1));
    let secs = shutter.0 as f32 / shutter.1 as f32;
    let manual = get_i64(s, prop::EXPOSURE_PROGRAM) == 1;
    let bias = get_i64(s, prop::EXPOSURE_BIAS) as f32 / 1000.0;
    let ev = if manual { (iso / 100.0).log2() + (secs * 125.0).log2() - 2.0 * (f_number / 8.0).log2() } else { bias };
    let wb = match get_i64(s, prop::WHITE_BALANCE) {
        6 => (0.78, 0.92, 1.28),
        5 => (0.95, 1.06, 1.02),
        0x8010 => (1.08, 1.0, 0.88),
        0x8011 => (1.16, 1.0, 0.8),
        _ => (1.0, 1.0, 1.0),
    };
    Scene { ev, wb, focus: s.focus, f_number, iso, t: s.t0.elapsed().as_secs_f32(), shutter }
}

/// Distance (0 near .. 1 far) of the thing at a point in the frame.
fn depth_at(x: f32, y: f32) -> f32 {
    if bottle_cover(x, y, 1.0 / 1500.0) > 0.5 {
        BOTTLE_DEPTH
    } else if box_cover(x, y, 1.0 / 1500.0) > 0.5 {
        BOX_DEPTH
    } else {
        FAR_DEPTH
    }
}

/// The simulated sensor's live view area, which AF coordinates refer to.
const WHOLE: (u32, u32) = (6048, 4032);
const BOTTLE_DEPTH: f32 = 0.42;
const BOX_DEPTH: f32 = 0.6;
const FAR_DEPTH: f32 = 0.9;
const ASPECT: f32 = 1.5;

fn smooth(edge: f32, d: f32) -> f32 {
    (0.5 - d / edge).clamp(0.0, 1.0)
}

/// Signed distance to a rounded rectangle (in frame units, x scaled by the aspect).
fn rrect(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = (x0 + x1) / 2.0 * ASPECT;
    let cy = (y0 + y1) / 2.0;
    let hx = (x1 - x0) / 2.0 * ASPECT - r;
    let hy = (y1 - y0) / 2.0 - r;
    let dx = ((x * ASPECT - cx).abs() - hx).max(0.0);
    let dy = ((y - cy).abs() - hy).max(0.0);
    let inside = ((x * ASPECT - cx).abs() - hx).max((y - cy).abs() - hy).min(0.0);
    (dx * dx + dy * dy).sqrt() + inside - r
}

fn bottle_cover(x: f32, y: f32, px: f32) -> f32 {
    let body = rrect(x, y, 0.43, 0.30, 0.57, 0.80, 0.035);
    let neck = rrect(x, y, 0.475, 0.20, 0.525, 0.32, 0.012);
    smooth(px * 1.5, body.min(neck))
}

fn box_cover(x: f32, y: f32, px: f32) -> f32 {
    smooth(px * 1.5, rrect(x, y, 0.64, 0.52, 0.80, 0.78, 0.008))
}

struct Layer {
    w: usize,
    h: usize,
    /// Premultiplied RGBA.
    px: Vec<[f32; 4]>,
}

fn render(w: u32, h: u32, sc: &Scene, live: bool) -> RgbImage {
    let (w, h) = (w as usize, h as usize);
    let px = 1.0 / w as f32;
    let mut far = Layer { w, h, px: vec![[0.0; 4]; w * h] };
    let mut mid = Layer { w, h, px: vec![[0.0; 4]; w * h] };
    let mut near = Layer { w, h, px: vec![[0.0; 4]; w * h] };
    let drift = if live { (sc.t * 0.4).sin() * 0.03 } else { 0.0 };

    for j in 0..h {
        let y = (j as f32 + 0.5) / h as f32;
        for i in 0..w {
            let x = (i as f32 + 0.5) / w as f32;
            let k = j * w + i;

            // Seamless paper: a soft gradient, a key light top left, a vignette.
            let mut c = 0.58 + 0.18 * y;
            let lx = x - (0.22 + drift);
            let ly = y - 0.18;
            c += 0.22 * (-(lx * lx * 2.2 + ly * ly * 2.5) * 6.0).exp();
            let vx = x - 0.5;
            let vy = y - 0.5;
            c *= 1.0 - 0.35 * (vx * vx + vy * vy);
            let mut rgb = [c * 0.98, c * 0.95, c * 0.9];
            // The bottle's shadow on the paper.
            let sx = (x - 0.52) / 0.12;
            let sy = (y - 0.805) / 0.022;
            let sh = (-(sx * sx + sy * sy)).exp() * 0.45;
            for v in &mut rgb {
                *v *= 1.0 - sh;
            }
            // A sphere in the background.
            let dx = (x - 0.25) * ASPECT;
            let dy = y - 0.6;
            let r = 0.11;
            let d = (dx * dx + dy * dy).sqrt();
            let a = smooth(px * 1.5, d - r);
            if a > 0.0 {
                let nz = (1.0 - (d / r).powi(2)).max(0.0).sqrt();
                let lit = 0.25 + 0.75 * (nz * 0.7 + (-dx / r) * 0.35 + (-dy / r) * 0.45).clamp(0.0, 1.0);
                let s = [0.2 * lit, 0.48 * lit, 0.5 * lit];
                for q in 0..3 {
                    rgb[q] = rgb[q] * (1.0 - a) + s[q] * a;
                }
            }
            far.px[k] = [rgb[0], rgb[1], rgb[2], 1.0];

            // A terracotta box, mid distance.
            let a = box_cover(x, y, px);
            if a > 0.0 {
                let side = if x > 0.77 { 0.72 } else { 1.0 };
                let top = if y < 0.545 { 1.18 } else { 1.0 };
                let grain = 0.96 + 0.04 * ((x * 900.0).sin() * (y * 700.0).cos());
                let v = side * top * grain;
                mid.px[k] = [0.72 * v * a, 0.38 * v * a, 0.27 * v * a, a];
            }

            // The product: an amber bottle with a cream label of fine print.
            let a = bottle_cover(x, y, px);
            if a > 0.0 {
                let u = ((x - 0.43) / 0.14).clamp(0.0, 1.0);
                let round = 0.55 + 0.45 * (std::f32::consts::PI * u).sin();
                let spec = (-(u - 0.28).powi(2) * 400.0).exp() * 0.6;
                let mut c = if y < 0.27 { [0.08, 0.08, 0.09] } else { [0.55 * round, 0.28 * round, 0.08 * round] };
                if (0.46..0.66).contains(&y) {
                    // Label with lines of "text": fine detail that shows focus.
                    let line = ((y - 0.46) * 260.0).fract();
                    let word = ((x * 210.0).sin() * (y * 97.0).cos()) > -0.2;
                    let ink = line > 0.55 && word && (0.48..0.62).contains(&y) && (0.445..0.555).contains(&x);
                    let base = 0.86 * (0.75 + 0.25 * round);
                    let title = (0.475..0.505).contains(&y) && (0.455..0.545).contains(&x);
                    c = if title { [0.12, 0.14, 0.2] } else if ink { [0.25, 0.22, 0.2] } else { [base, base * 0.96, base * 0.86] };
                }
                c = [c[0] + spec, c[1] + spec, c[2] + spec];
                near.px[k] = [c[0] * a, c[1] * a, c[2] * a, a];
            }
        }
    }

    // Depth of field: blur each layer by how far it is from the focus.
    let blur_px = |depth: f32| -> usize {
        let coc = (sc.focus - depth).abs() * (5.6 / sc.f_number).powf(0.9) * 0.022 * w as f32;
        coc.round() as usize
    };
    box_blur(&mut far, blur_px(FAR_DEPTH));
    box_blur(&mut mid, blur_px(BOX_DEPTH));
    box_blur(&mut near, blur_px(BOTTLE_DEPTH));

    let gain = 2f32.powf(sc.ev * 0.85);
    let noise_amp = (sc.iso / 100.0).sqrt() * 0.006;
    let mut seed: u32 = 0x9E37_79B9 ^ (sc.t * 1000.0) as u32;
    ImageBuffer::from_fn(w as u32, h as u32, |i, j| {
        let k = j as usize * w + i as usize;
        let f = far.px[k];
        let m = mid.px[k];
        let n = near.px[k];
        let mut out = [0f32; 3];
        for q in 0..3 {
            let v = f[q] * (1.0 - m[3]) + m[q];
            out[q] = v * (1.0 - n[3]) + n[q];
        }
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let noise = ((seed & 0xFFFF) as f32 / 65535.0 - 0.5) * noise_amp;
        let wb = [sc.wb.0, sc.wb.1, sc.wb.2];
        Rgb(std::array::from_fn(|q| {
            // A soft shoulder, like a sensor's highlight headroom.
            let x = out[q] * wb[q] * gain * 0.92 + noise;
            let y = if x < 0.82 { x } else { 0.82 + 0.18 * (1.0 - (-(x - 0.82) / 0.18).exp()) };
            (y.clamp(0.0, 1.0) * 255.0).round() as u8
        }))
    })
}

/// Three passes of a box blur approximate a Gaussian.
fn box_blur(l: &mut Layer, radius: usize) {
    if radius == 0 {
        return;
    }
    let r = (radius / 2).max(1);
    let mut tmp = vec![[0f32; 4]; l.px.len()];
    for _ in 0..3 {
        blur_axis(&l.px, &mut tmp, l.w, l.h, r, true);
        blur_axis(&tmp, &mut l.px, l.w, l.h, r, false);
    }
}

fn blur_axis(src: &[[f32; 4]], dst: &mut [[f32; 4]], w: usize, h: usize, r: usize, horizontal: bool) {
    let (n, lines) = if horizontal { (w, h) } else { (h, w) };
    let idx = |line: usize, i: usize| if horizontal { line * w + i } else { i * w + line };
    let norm = 1.0 / (2 * r + 1) as f32;
    for line in 0..lines {
        let mut acc = [0f32; 4];
        for i in 0..=(2 * r) {
            let s = src[idx(line, i.saturating_sub(r).min(n - 1))];
            for q in 0..4 {
                acc[q] += s[q];
            }
        }
        for i in 0..n {
            dst[idx(line, i)] = acc.map(|v| v * norm);
            let add = src[idx(line, (i + r + 1).min(n - 1))];
            let sub = src[idx(line, i.saturating_sub(r))];
            for q in 0..4 {
                acc[q] += add[q] - sub[q];
            }
        }
    }
}

fn encode_jpeg(img: &RgbImage, quality: u8) -> Vec<u8> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality).encode_image(img).expect("jpeg");
    out
}

fn exif_ifds(cfg: &SimConfig, sc: &Scene, w: u32, h: u32, when: &str) -> Ifd {
    let exif = Ifd::new()
        .add(0x829A, Value::Rational(vec![sc.shutter]))
        .add(0x829D, Value::Rational(vec![((sc.f_number * 10.0).round() as u32, 10)]))
        .add(0x8822, Value::Short(vec![1]))
        .add(0x8827, Value::Short(vec![sc.iso as u16]))
        .add(0x9003, Value::Ascii(when.into()))
        .add(0x9204, Value::SRational(vec![(0, 6)]))
        .add(0x920A, Value::Rational(vec![(850, 10)]))
        .add(0xA002, Value::Long(vec![w]))
        .add(0xA003, Value::Long(vec![h]))
        .add(0xA434, Value::Ascii(if cfg.model == "ZR" { "NIKKOR Z 50mm f/1.8 S".into() } else { "NIKKOR Z 85mm f/1.8 S".into() }));
    Ifd::new()
        .add(0x010F, Value::Ascii("NIKON CORPORATION".into()))
        .add(0x0110, Value::Ascii(format!("NIKON {}", cfg.model.replace('_', "").replace("Z 72", "Z 7II"))))
        .add(0x0112, Value::Short(vec![1]))
        .add(0x0131, Value::Ascii("mCapture simulator".into()))
        .add(0x0132, Value::Ascii(when.into()))
        .add(0x8769, Value::Ifds(vec![exif]))
}

/// The files one press of the shutter makes, by image quality setting.
fn make_files(cfg: &SimConfig, sc: &Scene, no: u32, quality: i64) -> Vec<(ObjectInfo, Vec<u8>, Vec<u8>, Vec<u8>)> {
    let (w, h) = cfg.capture_size;
    let img = render(w, h, sc, false);
    let when = chrono_like_now();
    let jpeg = encode_jpeg(&img, 90);
    let small = image::imageops::resize(&img, 1024, 1024 * h / w, image::imageops::FilterType::Triangle);
    let large = encode_jpeg(&small, 82);
    let tiny = encode_jpeg(&image::imageops::resize(&img, 160, 160 * h / w, image::imageops::FilterType::Triangle), 70);
    let exif = tiff::build(&exif_ifds(cfg, sc, w, h, &when), &[]);
    let jpg_file = tiff::jpeg_with_exif(&jpeg, &exif);

    let info = |name: String, size: usize, format: u16| ObjectInfo {
        storage_id: 0x0001_0001,
        format,
        compressed_size: size as u32,
        thumb_format: 0x3808,
        thumb_size: tiny.len() as u32,
        thumb_width: 160,
        thumb_height: 160 * h / w,
        width: w,
        height: h,
        bit_depth: 24,
        filename: name,
        capture_date: format!("{}T{}", when[0..10].replace(':', ""), when[11..].replace(':', "")),
        ..Default::default()
    };

    let mut out = vec![];
    if quality >= 4 {
        // NEF: IFD0 as the camera writes it, a SubIFD holding the full-size
        // JPEG preview and a stand-in for the raw data.
        let mut raw = vec![0u8; cfg.raw_bytes];
        for (i, b) in raw.iter_mut().enumerate() {
            *b = (i.wrapping_mul(2654435761) >> 13) as u8;
        }
        let ifd0 = exif_ifds(cfg, sc, w, h, &when)
            .add(0x00FE, Value::Long(vec![1]))
            .add(0x014A, Value::Ifds(vec![Ifd::new().add(0x00FE, Value::Long(vec![1])).jpeg(jpeg.clone()), Ifd::new().add(0x00FE, Value::Long(vec![0])).add(0x0111, Value::Blob(raw))]));
        let nef = tiff::build(&ifd0, &[]);
        out.push((info(format!("DSC_{:04}.NEF", no), nef.len(), 0x3000), nef, tiny.clone(), large.clone()));
    }
    if quality != 4 {
        out.push((info(format!("DSC_{:04}.JPG", no), jpg_file.len(), 0x3801), jpg_file, tiny.clone(), large.clone()));
    }
    out
}

fn chrono_like_now() -> String {
    // "YYYY:MM:DD HH:MM:SS" without pulling in a date crate.
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}:{m:02}:{d:02} {:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
