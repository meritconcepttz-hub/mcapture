//! PTP/IP (CIPA DC-005): PTP over two TCP connections, a command channel
//! and an event channel, on port 15740.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, Mutex};

use crate::codec::{Reader, Writer};
use crate::types::{rc, Event};
use crate::Error;

pub const PORT: u16 = 15740;
pub const PROTOCOL_VERSION: u32 = 0x0001_0000;
const MAX_PACKET: usize = 256 * 1024 * 1024;

pub mod pt {
    pub const INIT_COMMAND_REQUEST: u32 = 1;
    pub const INIT_COMMAND_ACK: u32 = 2;
    pub const INIT_EVENT_REQUEST: u32 = 3;
    pub const INIT_EVENT_ACK: u32 = 4;
    pub const INIT_FAIL: u32 = 5;
    pub const OPERATION_REQUEST: u32 = 6;
    pub const OPERATION_RESPONSE: u32 = 7;
    pub const EVENT: u32 = 8;
    pub const START_DATA: u32 = 9;
    pub const DATA: u32 = 10;
    pub const CANCEL: u32 = 11;
    pub const END_DATA: u32 = 12;
    pub const PROBE_REQUEST: u32 = 13;
    pub const PROBE_RESPONSE: u32 = 14;
}

/// A raw packet: its type and the bytes after the 8-byte header.
#[derive(Debug, Clone)]
pub struct Packet {
    pub kind: u32,
    pub body: Vec<u8>,
}

impl Packet {
    pub fn new(kind: u32, body: Vec<u8>) -> Self {
        Self { kind, body }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + self.body.len());
        out.extend_from_slice(&((8 + self.body.len()) as u32).to_le_bytes());
        out.extend_from_slice(&self.kind.to_le_bytes());
        out.extend_from_slice(&self.body);
        out
    }
}

pub async fn read_packet<R: AsyncRead + Unpin>(r: &mut R) -> Result<Packet, Error> {
    let mut head = [0u8; 8];
    r.read_exact(&mut head).await.map_err(eof_to_disconnect)?;
    let len = u32::from_le_bytes(head[0..4].try_into().unwrap()) as usize;
    let kind = u32::from_le_bytes(head[4..8].try_into().unwrap());
    if !(8..=MAX_PACKET).contains(&len) {
        return Err(Error::Malformed(format!("packet length {len}")));
    }
    let mut body = vec![0u8; len - 8];
    r.read_exact(&mut body).await.map_err(eof_to_disconnect)?;
    Ok(Packet { kind, body })
}

pub async fn write_packet<W: AsyncWrite + Unpin>(w: &mut W, p: &Packet) -> Result<(), Error> {
    w.write_all(&p.encode()).await?;
    Ok(())
}

fn eof_to_disconnect(e: std::io::Error) -> Error {
    if e.kind() == std::io::ErrorKind::UnexpectedEof {
        Error::Disconnected
    } else {
        Error::Io(e)
    }
}

pub fn init_command_request(guid: &[u8; 16], name: &str) -> Packet {
    let mut w = Writer::new();
    w.bytes(guid).utf16z(name).u32(PROTOCOL_VERSION);
    Packet::new(pt::INIT_COMMAND_REQUEST, w.finish())
}

pub fn operation_request(code: u16, tid: u32, params: &[u32], data_out: bool) -> Packet {
    let mut w = Writer::new();
    w.u32(if data_out { 2 } else { 1 }).u16(code).u32(tid);
    for p in params.iter().take(5) {
        w.u32(*p);
    }
    Packet::new(pt::OPERATION_REQUEST, w.finish())
}

/// The camera's answer to Init_Command_Request.
#[derive(Debug, Clone)]
pub struct Hello {
    pub connection: u32,
    pub guid: [u8; 16],
    pub name: String,
}

/// The result of one transaction.
#[derive(Debug, Clone, Default)]
pub struct Response {
    pub code: u16,
    pub params: Vec<u32>,
    pub data: Vec<u8>,
}

impl Response {
    pub fn ok(self) -> Result<Self, Error> {
        if self.code == rc::OK {
            Ok(self)
        } else {
            Err(Error::Response { code: self.code, name: rc::name(self.code) })
        }
    }
}

/// Called with (bytes received so far, total) while a data phase arrives.
pub type Progress<'a> = &'a (dyn Fn(u64, u64) + Send + Sync);

pub struct PtpIpClient {
    cmd: Mutex<TcpStream>,
    next_tid: AtomicU32,
    pub camera: Hello,
    timeout: Duration,
}

impl PtpIpClient {
    /// Open both channels. Events from the camera arrive on the returned
    /// receiver; it closes when the event channel drops.
    pub async fn connect(
        host: &str,
        port: u16,
        guid: [u8; 16],
        name: &str,
        timeout: Duration,
    ) -> Result<(Arc<Self>, mpsc::UnboundedReceiver<Event>), Error> {
        let addr = format!("{host}:{port}");
        let mut cmd = tokio::time::timeout(timeout, TcpStream::connect(&addr))
            .await
            .map_err(|_| Error::Timeout)??;
        cmd.set_nodelay(true)?;
        write_packet(&mut cmd, &init_command_request(&guid, name)).await?;
        let ack = tokio::time::timeout(timeout, read_packet(&mut cmd)).await.map_err(|_| Error::Timeout)??;
        let camera = match ack.kind {
            pt::INIT_COMMAND_ACK => {
                let mut r = Reader::new(&ack.body);
                let connection = r.u32()?;
                let mut g = [0u8; 16];
                g.copy_from_slice(r.take(16)?);
                let name = r.utf16z().unwrap_or_default();
                Hello { connection, guid: g, name }
            }
            pt::INIT_FAIL => {
                let reason = Reader::new(&ack.body).u32().unwrap_or(0);
                return Err(Error::InitFail(reason));
            }
            k => return Err(Error::Malformed(format!("expected Init_Command_Ack, got packet type {k}"))),
        };

        let mut evt = tokio::time::timeout(timeout, TcpStream::connect(&addr))
            .await
            .map_err(|_| Error::Timeout)??;
        evt.set_nodelay(true)?;
        let mut w = Writer::new();
        w.u32(camera.connection);
        write_packet(&mut evt, &Packet::new(pt::INIT_EVENT_REQUEST, w.finish())).await?;
        let ack = tokio::time::timeout(timeout, read_packet(&mut evt)).await.map_err(|_| Error::Timeout)??;
        match ack.kind {
            pt::INIT_EVENT_ACK => {}
            pt::INIT_FAIL => return Err(Error::InitFail(Reader::new(&ack.body).u32().unwrap_or(0))),
            k => return Err(Error::Malformed(format!("expected Init_Event_Ack, got packet type {k}"))),
        }

        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(event_loop(evt, tx));

        Ok((
            Arc::new(Self { cmd: Mutex::new(cmd), next_tid: AtomicU32::new(0), camera, timeout }),
            rx,
        ))
    }

    /// One PTP transaction. `data_out` is sent to the camera; data coming
    /// back is in the response.
    pub async fn transact(&self, code: u16, params: &[u32], data_out: Option<&[u8]>) -> Result<Response, Error> {
        self.transact_with(code, params, data_out, None).await
    }

    pub async fn transact_with(
        &self,
        code: u16,
        params: &[u32],
        data_out: Option<&[u8]>,
        progress: Option<Progress<'_>>,
    ) -> Result<Response, Error> {
        let mut s = self.cmd.lock().await;
        let tid = self.next_tid.fetch_add(1, Ordering::SeqCst);
        let fut = async {
            write_packet(&mut *s, &operation_request(code, tid, params, data_out.is_some())).await?;
            if let Some(data) = data_out {
                let mut w = Writer::new();
                w.u32(tid).u64(data.len() as u64);
                write_packet(&mut *s, &Packet::new(pt::START_DATA, w.finish())).await?;
                let mut w = Writer::new();
                w.u32(tid).bytes(data);
                write_packet(&mut *s, &Packet::new(pt::END_DATA, w.finish())).await?;
            }
            let mut data = Vec::new();
            let mut total = 0u64;
            loop {
                let p = read_packet(&mut *s).await?;
                match p.kind {
                    pt::START_DATA => {
                        let mut r = Reader::new(&p.body);
                        let _tid = r.u32()?;
                        total = r.u64()?;
                        data.reserve(total.min(MAX_PACKET as u64) as usize);
                    }
                    pt::DATA | pt::END_DATA => {
                        data.extend_from_slice(p.body.get(4..).unwrap_or_default());
                        if let Some(f) = progress {
                            f(data.len() as u64, total.max(data.len() as u64));
                        }
                    }
                    pt::OPERATION_RESPONSE => {
                        let mut r = Reader::new(&p.body);
                        let code = r.u16()?;
                        let _tid = r.u32()?;
                        let mut params = Vec::new();
                        while r.remaining() >= 4 {
                            params.push(r.u32()?);
                        }
                        return Ok(Response { code, params, data });
                    }
                    pt::PROBE_REQUEST => {
                        write_packet(&mut *s, &Packet::new(pt::PROBE_RESPONSE, vec![])).await?;
                    }
                    pt::CANCEL => return Err(Error::Response { code: rc::GENERAL_ERROR, name: "Cancelled by camera" }),
                    _ => {}
                }
            }
        };
        // Data phases can be large over Wi-Fi: allow a generous ceiling.
        let ceiling = self.timeout.max(Duration::from_secs(5)) * 12;
        match tokio::time::timeout(ceiling, fut).await {
            Ok(r) => r,
            Err(_) => Err(Error::Timeout),
        }
    }

    /// Close the command channel without CloseSession (what a camera that
    /// is about to restart its Wi-Fi expects).
    pub async fn shutdown(&self) {
        let mut s = self.cmd.lock().await;
        let _ = s.shutdown().await;
    }
}

async fn event_loop(stream: TcpStream, tx: mpsc::UnboundedSender<Event>) {
    let (mut r, mut w) = stream.into_split();
    loop {
        match read_packet(&mut r).await {
            Ok(p) if p.kind == pt::EVENT => {
                let mut rd = Reader::new(&p.body);
                let code = rd.u16().unwrap_or(0);
                let _tid = rd.u32().unwrap_or(0);
                let param = rd.u32().unwrap_or(0);
                if tx.send(Event { code, param }).is_err() {
                    return;
                }
            }
            Ok(p) if p.kind == pt::PROBE_REQUEST => {
                if write_packet(&mut w, &Packet::new(pt::PROBE_RESPONSE, vec![])).await.is_err() {
                    return;
                }
            }
            Ok(_) => {}
            Err(_) => return,
        }
    }
}
