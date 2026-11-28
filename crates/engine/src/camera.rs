//! The camera session: connect (and pair), keep live view flowing, run
//! commands, and fetch every new picture the moment the camera has it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ptp::Error;
use ptp::nikon::{Camera, Opened};
use ptp::types::{Event, NIKON_SDRAM_HANDLE, PropDesc, ev, prop, rc};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::props::{self, CONTROLS};
use crate::store::{self, Seen};
use crate::{Engine, Out};

#[derive(Debug, Clone)]
pub enum Cmd {
    /// `quiet`: the app reconnecting by itself at launch; if the camera is not there, say nothing.
    Connect { host: String, port: u16, quiet: bool },
    Cancel,
    PairConfirm,
    Disconnect,
    LiveView(bool),
    Set { key: String, value: Value },
    Capture,
    Autofocus,
    AfPoint(f32, f32),
    Focus(i32),
}

enum End {
    ByUser,
    Lost(String),
}

pub async fn run(e: Arc<Engine>, mut rx: mpsc::UnboundedReceiver<Cmd>) {
    while let Some(cmd) = rx.recv().await {
        match cmd {
            Cmd::Connect { host, port, quiet } => connect(&e, &mut rx, host, port, quiet).await,
            Cmd::Cancel | Cmd::Disconnect => e.update_status(|s| {
                s.phase = "idle".into();
                s.error.clear();
            }),
            _ => e.toast("info", "Connect a camera first."),
        }
    }
}

fn paired_check(e: &Engine) -> impl Fn(&[u8; 16]) -> bool + Send + Sync + use<> {
    let paired = e.store.lock().unwrap().settings.paired.clone();
    move |g| paired.contains(&store::hex(g))
}

fn guid_and_name(e: &Engine) -> ([u8; 16], String) {
    (
        e.store.lock().unwrap().settings.guid_bytes(),
        e.config.host_name.clone(),
    )
}

fn explain(err: &Error) -> String {
    match err {
        Error::InitFail(1) => "This camera is paired with another computer on its current network profile. On the camera, open Network menu › Connect to computer › Network settings, create a new profile for this device (or choose the one you paired before), then connect again.".into(),
        Error::InitFail(r) => format!("The camera refused the connection (reason {r}). Check that it is set to Connect to computer › Camera control."),
        Error::Io(io) if io.kind() == std::io::ErrorKind::ConnectionRefused => "Nothing answered at that address. Check that the camera's Connect to computer is on and the profile is connected (shown in green).".into(),
        // macOS answers "no route to host" (65) when the app is not allowed on the local network.
        Error::Io(io) if io.raw_os_error() == Some(65) || io.kind() == std::io::ErrorKind::HostUnreachable || io.kind() == std::io::ErrorKind::PermissionDenied => "This device is not letting mCapture reach the local network. On a Mac: System Settings › Privacy & Security › Local Network, turn on mCapture. On an iPad: Settings › Apps › mCapture › Local Network.".into(),
        Error::Io(io) if io.kind() == std::io::ErrorKind::NetworkUnreachable => "This device is not on a network. Join the same Wi-Fi as the camera, or the camera's own Wi-Fi.".into(),
        Error::Timeout => "The camera did not answer. Check that this device and the camera are on the same Wi-Fi network.".into(),
        other => other.to_string(),
    }
}

async fn open(
    e: &Engine,
    host: &str,
    port: u16,
) -> Result<(Opened, mpsc::UnboundedReceiver<Event>), Error> {
    // A camera on a USB cable: no pairing, the session opens through Apple's camera framework.
    if let Some(id) = host.strip_prefix("usb:") {
        let (link, events) = ptp::usb::open(id).await?;
        return Ok((Opened::Ready(Camera::over(link).await?), events));
    }
    let (guid, name) = guid_and_name(e);
    let paired = paired_check(e);
    Camera::open(host, port, guid, &name, &paired).await
}

async fn connect(e: &Arc<Engine>, rx: &mut mpsc::UnboundedReceiver<Cmd>, host: String, port: u16, quiet: bool) {
    e.update_status(|s| {
        s.phase = "connecting".into();
        s.host = host.clone();
        s.error.clear();
        s.pair_code.clear();
    });
    let opened = tokio::select! {
        r = open(e, &host, port) => r,
        _ = wait_cancel(rx) => {
            e.update_status(|s| s.phase = "idle".into());
            return;
        }
    };
    let (camera, events) = match opened {
        Err(_) if quiet => {
            e.update_status(|s| {
                s.phase = "idle".into();
                s.error.clear();
            });
            return;
        }
        Err(err) => return fail(e, explain(&err)),
        Ok((Opened::Ready(cam), events)) => (cam, events),
        Ok((Opened::NeedsPairing { camera, code }, events)) => {
            match pair(e, rx, camera, code, events, &host, port).await {
                Some(c) => c,
                None => return,
            }
        }
    };
    {
        let mut st = e.store.lock().unwrap();
        st.settings.last_host = host.clone();
        st.save_settings();
    }
    let mut session = (camera, events);
    loop {
        match run_session(e, rx, Arc::new(session.0), session.1).await {
            End::ByUser => {
                e.update_status(|s| {
                    s.phase = "idle".into();
                    s.live_view = false;
                    s.busy = false;
                });
                e.publish_props(vec![]);
                return;
            }
            End::Lost(why) => {
                e.update_status(|s| {
                    s.phase = "reconnecting".into();
                    s.error = why;
                    s.live_view = false;
                    s.busy = false;
                });
                match reconnect(e, rx, &host, port, Duration::from_secs(45)).await {
                    Some(c) => session = c,
                    None => {
                        e.publish_props(vec![]);
                        return;
                    }
                }
            }
        }
    }
}

fn fail(e: &Engine, msg: String) {
    e.note("lastError", json!(msg));
    e.update_status(|s| {
        s.phase = "error".into();
        s.error = msg;
    });
}

async fn wait_cancel(rx: &mut mpsc::UnboundedReceiver<Cmd>) {
    while let Some(c) = rx.recv().await {
        if matches!(c, Cmd::Cancel | Cmd::Disconnect) {
            return;
        }
    }
    std::future::pending::<()>().await
}

async fn reconnect(
    e: &Engine,
    rx: &mut mpsc::UnboundedReceiver<Cmd>,
    host: &str,
    port: u16,
    max: Duration,
) -> Option<(Camera, mpsc::UnboundedReceiver<Event>)> {
    let start = Instant::now();
    loop {
        let attempt = tokio::select! {
            r = open(e, host, port) => r,
            _ = wait_cancel(rx) => {
                e.update_status(|s| { s.phase = "idle".into(); s.error.clear(); });
                return None;
            }
        };
        match attempt {
            Ok((Opened::Ready(c), ev)) => return Some((c, ev)),
            Ok((Opened::NeedsPairing { .. }, _)) => {
                fail(
                    e,
                    "The camera asked to pair again. Connect again to pair.".into(),
                );
                return None;
            }
            Err(err @ Error::InitFail(_)) => {
                fail(e, explain(&err));
                return None;
            }
            Err(_) if start.elapsed() < max => {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                    _ = wait_cancel(rx) => {
                        e.update_status(|s| { s.phase = "idle".into(); s.error.clear(); });
                        return None;
                    }
                }
            }
            Err(err) => {
                fail(e, format!("Lost the camera: {}", explain(&err)));
                return None;
            }
        }
    }
}

/// Nikon PIN pairing (ZR, Z8, Z9, Zf and newer): both screens show the same
/// code; the person checks it, we confirm, they press OK on the camera.
async fn pair(
    e: &Engine,
    rx: &mut mpsc::UnboundedReceiver<Cmd>,
    camera: Camera,
    code: String,
    mut events: mpsc::UnboundedReceiver<Event>,
    host: &str,
    port: u16,
) -> Option<(Camera, mpsc::UnboundedReceiver<Event>)> {
    let model = camera.model();
    e.update_status(|s| {
        s.phase = "pairing".into();
        s.pair_code = code.clone();
        s.model = model.clone();
    });
    loop {
        match rx.recv().await? {
            Cmd::PairConfirm => break,
            Cmd::Cancel | Cmd::Disconnect => {
                camera.shutdown().await;
                e.update_status(|s| {
                    s.phase = "idle".into();
                    s.pair_code.clear();
                });
                return None;
            }
            _ => {}
        }
    }
    if let Err(err) = camera.confirm_pairing().await {
        fail(e, format!("Pairing failed: {}", explain(&err)));
        return None;
    }
    e.update_status(|s| s.phase = "confirming".into());
    let confirmed = tokio::select! {
        r = async {
            while let Some(ev) = events.recv().await {
                if ev.code == ev::DEVICE_INFO_CHANGED {
                    return true;
                }
            }
            false
        } => r,
        _ = tokio::time::sleep(Duration::from_secs(120)) => false,
        _ = wait_cancel(rx) => false,
    };
    if !confirmed {
        camera.shutdown().await;
        fail(e, "Pairing was not confirmed on the camera.".into());
        return None;
    }
    {
        let mut st = e.store.lock().unwrap();
        let g = store::hex(&camera.guid);
        if !st.settings.paired.contains(&g) {
            st.settings.paired.push(g);
        }
        st.save_settings();
    }
    // The camera resets the connection and restarts its Wi-Fi: close
    // without CloseSession and come back with the same GUID.
    camera.shutdown().await;
    drop(camera);
    e.update_status(|s| {
        s.phase = "reconnecting".into();
        s.pair_code.clear();
    });
    e.toast("ok", format!("Paired with the {model}."));
    tokio::time::sleep(Duration::from_millis(1500)).await;
    reconnect(e, rx, host, port, Duration::from_secs(40)).await
}

struct Live {
    on: AtomicBool,
    /// The coordinate space the camera takes AF positions in: the whole
    /// imaging area from the frame header, or the JPEG size if there is none.
    size: Mutex<(u32, u32)>,
}

async fn load_props(cam: &Camera) -> HashMap<u16, PropDesc> {
    let mut m = HashMap::new();
    for c in CONTROLS {
        if c.code == prop::EXPOSURE_TIME && m.contains_key(&prop::NIKON_SHUTTER_SPEED) {
            continue;
        }
        if let Ok(d) = cam.prop_desc(c.code).await {
            m.insert(c.code, d);
        }
    }
    m
}

fn views(descs: &HashMap<u16, PropDesc>) -> Vec<props::PropView> {
    CONTROLS
        .iter()
        .filter_map(|c| descs.get(&c.code).map(|d| props::view(c, d)))
        .collect()
}

async fn run_session(
    e: &Arc<Engine>,
    rx: &mut mpsc::UnboundedReceiver<Cmd>,
    cam: Arc<Camera>,
    mut events: mpsc::UnboundedReceiver<Event>,
) -> End {
    let mut descs = load_props(&cam).await;
    if descs.is_empty() {
        // A body that answers the handshake but refuses property reads has
        // usually lost its pairing (the profile was reset on the camera).
        let g = store::hex(&cam.guid);
        {
            let mut st = e.store.lock().unwrap();
            st.settings.paired.retain(|p| *p != g);
            st.save_settings();
        }
        cam.shutdown().await;
        fail(e, "The camera connected but would not share its settings. If it is a ZR, Z8, Z9 or Zf, connect again to pair.".into());
        return End::ByUser;
    }
    e.publish_props(views(&descs));
    e.update_status(|s| {
        s.phase = "connected".into();
        s.model = cam.model();
        s.serial = cam.info.serial_number.clone();
        s.error.clear();
        s.live_view = true;
        s.busy = false;
    });

    let live = Arc::new(Live {
        on: AtomicBool::new(true),
        size: Mutex::new((0, 0)),
    });
    let (fatal_tx, mut fatal_rx) = mpsc::unbounded_channel::<String>();
    let (poll_tx, mut poll_rx) = mpsc::unbounded_channel::<Event>();
    let (dl_tx, dl_rx) = mpsc::unbounded_channel::<u32>();

    let lv_task = tokio::spawn(live_view(
        e.clone(),
        cam.clone(),
        live.clone(),
        fatal_tx.clone(),
    ));
    let poll_task = tokio::spawn({
        let cam = cam.clone();
        let fatal = fatal_tx.clone();
        async move {
            loop {
                tokio::time::sleep(Duration::from_millis(250)).await;
                match cam.check_events().await {
                    Ok(list) => {
                        for ev in list {
                            let _ = poll_tx.send(ev);
                        }
                    }
                    Err(err) if err.is_fatal() => {
                        let _ = fatal.send(err.to_string());
                        return;
                    }
                    Err(_) => {}
                }
            }
        }
    });
    let dl_task = tokio::spawn(downloader(e.clone(), cam.clone(), dl_rx, fatal_tx.clone()));
    let mut capture_task: Option<tokio::task::JoinHandle<()>> = None;

    let end = loop {
        let event = tokio::select! {
            c = rx.recv() => {
                let Some(c) = c else { break End::ByUser };
                match c {
                    Cmd::Disconnect | Cmd::Cancel => break End::ByUser,
                    Cmd::Connect { .. } | Cmd::PairConfirm => {}
                    Cmd::LiveView(on) => {
                        live.on.store(on, Ordering::SeqCst);
                        e.update_status(|s| s.live_view = on);
                    }
                    Cmd::Set { key, value } => {
                        let Some(code) = CONTROLS.iter().filter(|c| c.key == key).map(|c| c.code).find(|c| descs.contains_key(c)) else { continue };
                        let desc = descs[&code].clone();
                        let Some(v) = props::parse(&desc, &value) else { continue };
                        match cam.set_prop(code, &v).await {
                            Ok(()) => {}
                            Err(err) if err.is_fatal() => break End::Lost(err.to_string()),
                            Err(err) => e.toast("warn", format!("The camera did not take that {}: {}", desc_label(code), err)),
                        }
                        // Settings depend on each other (mode, quality): read them all again.
                        descs = load_props(&cam).await;
                        e.publish_props(views(&descs));
                    }
                    Cmd::Capture => {
                        if capture_task.as_ref().is_some_and(|t| !t.is_finished()) {
                            continue;
                        }
                        let focus_mode = descs.get(&prop::FOCUS_MODE).and_then(|d| d.current.as_i64()).unwrap_or(0);
                        let sdram = descs.get(&prop::NIKON_RECORDING_MEDIA).and_then(|d| d.current.as_i64()).unwrap_or(1) == 1;
                        let af = e.store.lock().unwrap().settings.autofocus_on_capture && focus_mode != 1;
                        capture_task = Some(tokio::spawn(capture(e.clone(), cam.clone(), live.clone(), af, sdram, fatal_tx.clone())));
                    }
                    Cmd::Autofocus => match cam.autofocus().await {
                        Ok(()) => {}
                        Err(err) if err.code() == Some(rc::NIKON_OUT_OF_FOCUS) => e.toast("warn", "The camera couldn't lock focus there. Try a spot with more contrast or light."),
                        Err(err) if err.code() == Some(rc::NIKON_INVALID_STATUS) => e.toast("info", "The lens is set to manual focus."),
                        Err(err) if err.is_fatal() => break End::Lost(err.to_string()),
                        Err(err) => e.toast("warn", err.to_string()),
                    },
                    Cmd::AfPoint(x, y) => {
                        let (w, h) = *live.size.lock().unwrap();
                        let (w, h) = if w == 0 { (640, 424) } else { (w, h) };
                        match cam.set_af_area((x.clamp(0.0, 1.0) * w as f32) as u32, (y.clamp(0.0, 1.0) * h as f32) as u32).await {
                            Ok(()) => e.update_status(|s| s.af = (x, y)),
                            Err(err) if err.is_fatal() => break End::Lost(err.to_string()),
                            Err(err) => e.toast("warn", format!("Could not move the focus point: {err}")),
                        }
                    }
                    Cmd::Focus(steps) => match cam.manual_focus(steps).await {
                        Ok(()) => {}
                        Err(err) if err.is_fatal() => break End::Lost(err.to_string()),
                        Err(err) => e.toast("warn", format!("Focus: {err}")),
                    },
                }
                continue;
            }
            ev = events.recv() => match ev {
                Some(ev) => ev,
                None => break End::Lost("The camera closed the connection.".into()),
            },
            ev = poll_rx.recv() => match ev { Some(ev) => ev, None => continue },
            why = fatal_rx.recv() => break End::Lost(why.unwrap_or_default()),
        };
        match event.code {
            ev::OBJECT_ADDED => {
                let _ = dl_tx.send(event.param);
            }
            ev::NIKON_OBJECT_ADDED_IN_SDRAM => {
                let _ = dl_tx.send(if event.param == 0 {
                    NIKON_SDRAM_HANDLE
                } else {
                    event.param
                });
            }
            ev::DEVICE_PROP_CHANGED => {
                let code = event.param as u16;
                if descs.contains_key(&code) {
                    if let Ok(d) = cam.prop_desc(code).await {
                        if descs.get(&code) != Some(&d) {
                            descs.insert(code, d);
                            e.publish_props(views(&descs));
                        }
                    }
                }
            }
            _ => {}
        }
    };

    for t in [lv_task, poll_task, dl_task] {
        t.abort();
    }
    if let Some(t) = capture_task {
        t.abort();
    }
    if matches!(end, End::ByUser) {
        let _ = cam.end_live_view().await;
        cam.close().await;
    }
    end
}

fn desc_label(code: u16) -> &'static str {
    CONTROLS
        .iter()
        .find(|c| c.code == code)
        .map(|c| c.label)
        .unwrap_or("setting")
}

/// Width and height from a JPEG's SOF marker.
fn jpeg_size(j: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2;
    while i + 9 < j.len() {
        if j[i] != 0xFF {
            i += 1;
            continue;
        }
        let m = j[i + 1];
        let len = u16::from_be_bytes([j[i + 2], j[i + 3]]) as usize;
        if (0xC0..=0xCF).contains(&m) && m != 0xC4 && m != 0xC8 && m != 0xCC {
            return Some((
                u16::from_be_bytes([j[i + 7], j[i + 8]]) as u32,
                u16::from_be_bytes([j[i + 5], j[i + 6]]) as u32,
            ));
        }
        i += 2 + len;
    }
    None
}

async fn live_view(
    e: Arc<Engine>,
    cam: Arc<Camera>,
    live: Arc<Live>,
    fatal: mpsc::UnboundedSender<String>,
) {
    let mut started = false;
    let mut seen_header = false;
    let mut warned = false;
    loop {
        let on = live.on.load(Ordering::SeqCst);
        if !on || e.hub.receiver_count() == 0 {
            if started && !on {
                let _ = cam.end_live_view().await;
                started = false;
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
            continue;
        }
        if !started {
            match cam.start_live_view().await {
                Ok(()) => started = true,
                Err(err) if err.is_fatal() => {
                    let _ = fatal.send(err.to_string());
                    return;
                }
                Err(err) => {
                    if !warned {
                        e.toast("warn", format!("Live view would not start: {err}"));
                        warned = true;
                    }
                    tokio::time::sleep(Duration::from_millis(800)).await;
                    continue;
                }
            }
        }
        let t = Instant::now();
        match cam.live_view_frame().await {
            Ok(f) => {
                let jpeg = jpeg_size(&f.jpeg);
                let info = ptp::nikon::LiveInfo::parse(&f.header, jpeg);
                if !seen_header {
                    seen_header = true;
                    let head: String = f.header.iter().take(48).map(|b| format!("{b:02x}")).collect();
                    e.note("liveViewHeader", json!({ "bytes": f.header.len(), "start": head, "parsed": info.map(|i| format!("{i:?}")) }));
                }
                if let Some(sz) = info.map(|i| i.whole).or(jpeg) {
                    let changed = {
                        let mut s = live.size.lock().unwrap();
                        let c = *s != sz;
                        *s = sz;
                        c
                    };
                    if changed {
                        e.update_status(|s| s.lv_size = sz);
                    }
                }
                // Show the focus frame where the camera says it is.
                if let Some(i) = info {
                    let at = (i.af_center.0 as f32 / i.whole.0 as f32, i.af_center.1 as f32 / i.whole.1 as f32);
                    let cur = e.status.lock().unwrap().af;
                    if (at.0 - cur.0).abs() > 0.01 || (at.1 - cur.1).abs() > 0.01 {
                        e.update_status(|s| s.af = at);
                    }
                }
                let mut frame = Vec::with_capacity(f.jpeg.len() + 1);
                frame.push(1u8);
                frame.extend_from_slice(&f.jpeg);
                let _ = e.hub.send(Out::Frame(frame.into()));
            }
            Err(Error::Busy) => tokio::time::sleep(Duration::from_millis(30)).await,
            Err(err) if err.code() == Some(rc::NIKON_NOT_LIVE_VIEW) => {
                started = false;
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
            Err(err) if err.is_fatal() => {
                let _ = fatal.send(err.to_string());
                return;
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
        }
        // At most ~30 frames a second; Wi-Fi usually sets a lower pace itself.
        if let Some(rest) = Duration::from_millis(33).checked_sub(t.elapsed()) {
            tokio::time::sleep(rest).await;
        }
    }
}

async fn capture(
    e: Arc<Engine>,
    cam: Arc<Camera>,
    live: Arc<Live>,
    af: bool,
    sdram: bool,
    fatal: mpsc::UnboundedSender<String>,
) {
    e.update_status(|s| s.busy = true);
    let in_live_view = live.on.load(Ordering::SeqCst);
    // In live view the shutter command will not focus by itself: focus first.
    if af && in_live_view {
        match cam.autofocus().await {
            Err(err) if err.code() == Some(rc::NIKON_OUT_OF_FOCUS) => {
                e.toast("warn", "Could not focus; took the picture anyway.")
            }
            Err(err) if err.is_fatal() => {
                let _ = fatal.send(err.to_string());
                return;
            }
            _ => {}
        }
    }
    match cam.capture(af && !in_live_view, sdram).await {
        Ok(()) => {
            e.send(json!({"t": "captured"}));
            let _ = cam.wait_ready(Duration::from_secs(120)).await;
        }
        Err(err) if err.is_fatal() => {
            let _ = fatal.send(err.to_string());
            return;
        }
        Err(err) => e.toast(
            "warn",
            format!("The camera did not take the picture: {err}"),
        ),
    }
    e.update_status(|s| s.busy = false);
}

async fn downloader(
    e: Arc<Engine>,
    cam: Arc<Camera>,
    mut rx: mpsc::UnboundedReceiver<u32>,
    fatal: mpsc::UnboundedSender<String>,
) {
    let mut seen = Seen::default();
    while let Some(handle) = rx.recv().await {
        let info = match cam.object_info(handle).await {
            Ok(i) => i,
            Err(err) if err.is_fatal() => {
                let _ = fatal.send(err.to_string());
                return;
            }
            Err(_) => continue,
        };
        if info.format == 0x3001 || info.compressed_size == 0 {
            continue;
        }
        if !seen.first_time(format!(
            "{handle}/{}/{}/{}",
            info.filename, info.compressed_size, info.capture_date
        )) {
            continue;
        }
        let af = e.status.lock().unwrap().af;
        let mut shot = {
            let mut st = e.store.lock().unwrap();
            let mut s = st.begin(&info.filename);
            s.af = af;
            if s.status != "ready" {
                s.status = "incoming".into();
            }
            st.put(s.clone());
            s
        };
        e.publish_shot(&shot);

        // A quick look while a big file is still on its way.
        if !shot.has_preview && info.compressed_size > 4_000_000 {
            if let Ok(j) = cam.large_thumb(handle).await {
                if j.starts_with(&[0xFF, 0xD8]) {
                    let (path, thumb) = {
                        let st = e.store.lock().unwrap();
                        (st.preview_path(&shot.id), st.thumb_path(&shot.id))
                    };
                    let _ = tokio::fs::write(&path, &j).await;
                    let _ = tokio::fs::write(&thumb, &j).await;
                    shot.has_preview = true;
                    shot.tag = "quick".into();
                    shot.ver += 1;
                    if let Some((w, h)) = jpeg_size(&j) {
                        shot.preview_w = w;
                        shot.preview_h = h;
                    }
                    e.store.lock().unwrap().put(shot.clone());
                    e.publish_shot(&shot);
                }
            }
        }

        let id = shot.id.clone();
        let last = Mutex::new(Instant::now() - Duration::from_secs(1));
        let hub = e.clone();
        let progress = move |done: u64, total: u64| {
            let mut l = last.lock().unwrap();
            if l.elapsed() > Duration::from_millis(150) || done == total {
                *l = Instant::now();
                hub.send(json!({"t": "transfer", "id": id, "done": done, "total": total}));
            }
        };
        let data = match cam.download(handle, info.compressed_size, &progress).await {
            Ok(d) => d,
            Err(err) => {
                shot.status = "error".into();
                e.store.lock().unwrap().put(shot.clone());
                e.publish_shot(&shot);
                if err.is_fatal() {
                    let _ = fatal.send(err.to_string());
                    return;
                }
                e.toast(
                    "warn",
                    format!("Could not download {}: {err}", info.filename),
                );
                continue;
            }
        };

        let (dir, lr, name) = {
            let st = e.store.lock().unwrap();
            (
                st.dir.clone(),
                st.settings.lightroom_folder.clone(),
                shot.name.clone(),
            )
        };
        let camera_file = info.filename.clone();
        let saved = tokio::task::spawn_blocking(move || {
            store::save_file(&dir, &lr, &name, &camera_file, &data, af)
        })
        .await;
        let saved = match saved {
            Ok(Ok(s)) => s,
            other => {
                let msg = match other {
                    Ok(Err(io)) => io.to_string(),
                    Err(j) => j.to_string(),
                    _ => String::new(),
                };
                e.toast("error", format!("Could not save {}: {msg}", info.filename));
                shot.status = "error".into();
                e.store.lock().unwrap().put(shot.clone());
                e.publish_shot(&shot);
                continue;
            }
        };

        // Merge into the shot (a JPEG may join the NEF that came before it).
        let shot = {
            let mut st = e.store.lock().unwrap();
            let mut s = st.get(&shot.id).cloned().unwrap_or(shot);
            s.files.retain(|f| f.name != saved.file.name);
            s.files.push(saved.file);
            s.files.sort_by_key(|f| if f.kind == "raw" { 0 } else { 1 });
            if s.exif.camera.is_empty() || saved.exif.width > s.exif.width {
                s.exif = saved.exif;
            }
            if let Some((jpeg, w, h)) = saved.preview {
                let better = s.tag == "quick" || !s.has_preview || w > s.preview_w;
                if better {
                    let _ = std::fs::write(st.preview_path(&s.id), jpeg);
                    if let Some(t) = saved.thumb {
                        let _ = std::fs::write(st.thumb_path(&s.id), t);
                    }
                    s.has_preview = true;
                    s.preview_w = w;
                    s.preview_h = h;
                    s.analysis = saved.analysis;
                    s.tag.clear();
                    s.ver += 1;
                }
            }
            s.status = "ready".into();
            st.put(s.clone());
            s
        };
        e.publish_shot(&shot);
    }
}
