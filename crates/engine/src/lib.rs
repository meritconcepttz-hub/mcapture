//! mCapture's engine: drives the camera, keeps the shots, and serves the
//! interface (HTTP + WebSocket) to the app window and to client screens.
//!
//! The same engine runs inside the Mac and iPad apps (Tauri) and on its
//! own (`mcapture-engine`) for development in a browser.

pub mod analysis;
pub mod camera;
pub mod discovery;
pub mod media;
pub mod props;
pub mod server;
pub mod store;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::{broadcast, mpsc};

pub use camera::Cmd;

#[derive(Clone, Debug)]
pub struct Config {
    /// Where projects are saved (one folder each).
    pub root: PathBuf,
    /// Where settings live.
    pub data: PathBuf,
    /// The operator's address (normally 127.0.0.1).
    pub bind: SocketAddr,
    /// Serve the interface from this folder instead of the embedded copy.
    pub ui_dir: Option<PathBuf>,
    /// The name the camera shows for this computer.
    pub host_name: String,
}

#[derive(Default)]
pub struct AppInfo {
    pub version: String,
    /// A newer version, installed and waiting for a restart.
    pub ready: Option<String>,
    pub restart: Option<Box<dyn Fn() + Send + Sync>>,
    /// Installed from the App Store (or TestFlight), which does the updating.
    pub store: bool,
}

#[derive(Clone)]
pub enum Out {
    Text(Arc<str>),
    Frame(Bytes),
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// idle, connecting, pairing, confirming, connected, reconnecting, error
    pub phase: String,
    pub host: String,
    pub model: String,
    pub serial: String,
    pub error: String,
    pub pair_code: String,
    pub live_view: bool,
    pub busy: bool,
    pub af: (f32, f32),
    pub lv_size: (u32, u32),
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Share {
    pub on: bool,
    pub url: String,
    pub error: String,
}

pub struct Engine {
    pub config: Config,
    pub hub: broadcast::Sender<Out>,
    pub store: Mutex<store::Store>,
    pub status: Mutex<Status>,
    pub props: Mutex<Vec<props::PropView>>,
    pub cmd: mpsc::UnboundedSender<Cmd>,
    pub share: Mutex<Share>,
    pub share_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// The app around the engine: its version, and how to restart it after an update.
    pub app: Mutex<AppInfo>,
    /// The demo camera's port, once started.
    pub demo: tokio::sync::Mutex<Option<u16>>,
    /// Cameras on a USB cable now.
    pub usb: Mutex<Vec<discovery::Found>>,
    /// Facts for "Copy support details": what the camera said, the last error.
    pub diag: Mutex<serde_json::Map<String, Value>>,
}

impl Engine {
    pub fn send(&self, v: Value) {
        let _ = self.hub.send(Out::Text(v.to_string().into()));
    }

    /// The app tells the engine who it is, and how to restart it.
    pub fn set_app(&self, version: String, restart: Box<dyn Fn() + Send + Sync>) {
        let mut a = self.app.lock().unwrap();
        a.version = version;
        a.restart = Some(restart);
    }

    /// An update has been downloaded and installed: it runs after a restart.
    pub fn update_ready(&self, version: String) {
        self.app.lock().unwrap().ready = Some(version.clone());
        self.send(json!({"t": "update", "version": version}));
    }

    pub fn restart(&self) {
        if let Some(r) = &self.app.lock().unwrap().restart {
            r();
        }
    }

    pub fn note(&self, key: &str, v: Value) {
        self.diag.lock().unwrap().insert(key.into(), v);
    }

    pub fn diagnostics(&self) -> Value {
        let mut d = self.diag.lock().unwrap().clone();
        d.insert("version".into(), json!(self.app.lock().unwrap().version));
        d.insert("os".into(), json!(format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)));
        d.insert("status".into(), serde_json::to_value(&*self.status.lock().unwrap()).unwrap_or_default());
        Value::Object(d)
    }

    pub fn toast(&self, level: &str, text: impl Into<String>) {
        self.send(json!({"t": "toast", "level": level, "text": text.into()}));
    }

    pub fn update_status(&self, f: impl FnOnce(&mut Status)) {
        let s = {
            let mut st = self.status.lock().unwrap();
            f(&mut st);
            st.clone()
        };
        self.send(json!({"t": "status", "status": s}));
    }

    pub fn publish_props(&self, list: Vec<props::PropView>) {
        *self.props.lock().unwrap() = list.clone();
        self.send(json!({"t": "props", "props": list}));
    }

    pub fn publish_shot(&self, shot: &store::Shot) {
        self.send(json!({"t": "shot", "shot": shot}));
    }

    pub fn snapshot(&self, role: &str) -> Value {
        let store = self.store.lock().unwrap();
        let mut settings = serde_json::to_value(&store.settings).unwrap_or_default();
        if let Some(o) = settings.as_object_mut() {
            o.remove("guid");
            o.remove("paired");
        }
        json!({
            "t": "hello",
            "role": role,
            "status": *self.status.lock().unwrap(),
            "props": *self.props.lock().unwrap(),
            "shots": store.shots,
            "settings": settings,
            "projects": store.projects(),
            "folder": store.dir.to_string_lossy(),
            "share": *self.share.lock().unwrap(),
            "usb": *self.usb.lock().unwrap(),
            "appVersion": self.app.lock().unwrap().version,
            "update": self.app.lock().unwrap().ready,
            "store": self.app.lock().unwrap().store,
            "platform": std::env::consts::OS,
        })
    }
}

/// Start the engine and its operator server. Returns once it is listening.
pub async fn start(config: Config) -> anyhow::Result<(Arc<Engine>, SocketAddr)> {
    let store = store::Store::open(config.root.clone(), config.data.clone())?;
    let (hub, _) = broadcast::channel(64);
    let (cmd, rx) = mpsc::unbounded_channel();
    let engine = Arc::new(Engine {
        config: config.clone(),
        hub,
        store: Mutex::new(store),
        status: Mutex::new(Status {
            phase: "idle".into(),
            af: (0.5, 0.5),
            ..Default::default()
        }),
        props: Mutex::new(vec![]),
        cmd,
        share: Mutex::new(Share::default()),
        share_task: Mutex::new(None),
        diag: Mutex::new(Default::default()),
        usb: Mutex::new(vec![]),
        demo: tokio::sync::Mutex::new(None),
        app: Mutex::new(AppInfo { version: env!("CARGO_PKG_VERSION").into(), ..Default::default() }),
    });
    tokio::spawn(camera::run(engine.clone(), rx));
    tokio::spawn(watch_usb(engine.clone()));
    let addr = server::serve_operator(engine.clone(), config.bind).await?;
    Ok((engine, addr))
}

/// Cameras plugged in by cable: list them, and connect to one by itself when
/// nothing else is connected.
async fn watch_usb(e: Arc<Engine>) {
    let mut rx = ptp::usb::watch();
    while let Some(ev) = rx.recv().await {
        match ev {
            ptp::usb::UsbEvent::Added { id, name } => {
                let host = format!("usb:{id}");
                {
                    let mut list = e.usb.lock().unwrap();
                    list.retain(|f| f.host != host);
                    list.push(discovery::Found { name: name.clone(), host: host.clone(), port: 0, paired: None, via: "usb".into() });
                }
                e.send(json!({"t": "usb", "cameras": *e.usb.lock().unwrap()}));
                let phase = e.status.lock().unwrap().phase.clone();
                if phase == "idle" || phase == "error" {
                    let _ = e.cmd.send(Cmd::Connect { host, port: 0, quiet: false });
                }
            }
            ptp::usb::UsbEvent::Removed { id } => {
                let host = format!("usb:{id}");
                e.usb.lock().unwrap().retain(|f| f.host != host);
                e.send(json!({"t": "usb", "cameras": *e.usb.lock().unwrap()}));
            }
            ptp::usb::UsbEvent::Denied => e.toast(
                "warn",
                "mCapture is not allowed to control cameras on USB. On a Mac: System Settings › Privacy & Security, allow mCapture. On an iPad: Settings › Apps › mCapture.",
            ),
        }
    }
}
