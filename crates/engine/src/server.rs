//! HTTP and WebSocket: the interface, the media, and the live connection.
//!
//! Two listeners share one engine. The operator's (the app window, on
//! 127.0.0.1) can do everything. The client view's, opened with "Share",
//! listens on the local network, needs the share key, and can only look,
//! rate and comment.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::broadcast::error::RecvError;

use crate::{discovery, store, Cmd, Engine, Out};

#[derive(Clone)]
struct Ctx {
    engine: Arc<Engine>,
    role: &'static str,
    key: Option<String>,
}

#[derive(rust_embed::Embed)]
#[folder = "../../ui/dist"]
#[allow_missing = true]
struct Assets;

pub async fn serve_operator(engine: Arc<Engine>, bind: SocketAddr) -> anyhow::Result<SocketAddr> {
    let listener = tokio::net::TcpListener::bind(bind).await?;
    let addr = listener.local_addr()?;
    let app = router(Ctx { engine, role: "operator", key: None });
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(addr)
}

fn router(ctx: Ctx) -> Router {
    Router::new()
        .route("/ws", get(ws))
        .route("/media/{id}/{kind}", get(media))
        .route("/api/state", get(state))
        .route("/api/open", post(open_in))
        .fallback(get(asset))
        .with_state(ctx)
}

#[derive(Deserialize, Default)]
struct KeyQ {
    k: Option<String>,
}

fn allowed(ctx: &Ctx, q: &KeyQ) -> bool {
    match &ctx.key {
        None => true,
        Some(k) => q.k.as_deref() == Some(k.as_str()),
    }
}

async fn state(State(ctx): State<Ctx>, Query(q): Query<KeyQ>) -> Response {
    if !allowed(&ctx, &q) {
        return StatusCode::FORBIDDEN.into_response();
    }
    Json(ctx.engine.snapshot(ctx.role)).into_response()
}

async fn asset(State(ctx): State<Ctx>, uri: axum::http::Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    if let Some(dir) = &ctx.engine.config.ui_dir {
        let p = dir.join(path);
        let p = if p.is_file() { p } else { dir.join("index.html") };
        return match tokio::fs::read(&p).await {
            Ok(b) => typed(b, &p.to_string_lossy(), false),
            Err(_) => (StatusCode::NOT_FOUND, "The interface has not been built (cd ui && npm run build).").into_response(),
        };
    }
    match Assets::get(path).or_else(|| Assets::get("index.html")) {
        Some(f) => typed(f.data.into_owned(), path, path.starts_with("assets/")),
        None => (StatusCode::NOT_FOUND, "The interface has not been built (cd ui && npm run build).").into_response(),
    }
}

fn typed(body: Vec<u8>, name: &str, immutable: bool) -> Response {
    let mime = mime_guess::from_path(name).first_or_octet_stream();
    let mut r = Response::new(Body::from(body));
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_str(mime.as_ref()).unwrap());
    let cache = if immutable { "public, max-age=31536000, immutable" } else { "no-cache" };
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    r
}

async fn media(State(ctx): State<Ctx>, Path((id, kind)): Path<(String, String)>, Query(q): Query<KeyQ>) -> Response {
    if !allowed(&ctx, &q) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let (path, name) = {
        let st = ctx.engine.store.lock().unwrap();
        let Some(shot) = st.get(&id) else { return StatusCode::NOT_FOUND.into_response() };
        match kind.as_str() {
            "preview.jpg" => (st.preview_path(&id), "preview.jpg".to_string()),
            "thumb.jpg" => (st.thumb_path(&id), "thumb.jpg".to_string()),
            "original" if ctx.role == "operator" => match shot.files.first() {
                Some(f) => (st.file_path(&f.name), f.name.clone()),
                None => return StatusCode::NOT_FOUND.into_response(),
            },
            _ => return StatusCode::NOT_FOUND.into_response(),
        }
    };
    match tokio::fs::read(&path).await {
        Ok(b) => {
            let mut r = typed(b, &name, true);
            r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=31536000"));
            if kind == "original" {
                if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
                    r.headers_mut().insert(header::CONTENT_DISPOSITION, v);
                }
            }
            r
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
struct OpenReq {
    id: String,
    app: String,
}

/// Open a shot's original in another app (macOS).
async fn open_in(State(ctx): State<Ctx>, Json(req): Json<OpenReq>) -> Response {
    if ctx.role != "operator" {
        return StatusCode::FORBIDDEN.into_response();
    }
    let path = {
        let st = ctx.engine.store.lock().unwrap();
        let Some(shot) = st.get(&req.id) else { return StatusCode::NOT_FOUND.into_response() };
        // Photoshop and Affinity open the raw through their own converters.
        let Some(f) = shot.files.first() else { return StatusCode::NOT_FOUND.into_response() };
        st.file_path(&f.name)
    };
    match open_with(&req.app, &path) {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"ok": false, "error": e}))).into_response(),
    }
}

#[cfg(target_os = "macos")]
fn open_with(app: &str, path: &std::path::Path) -> Result<(), String> {
    use std::process::Command;
    let p = path.to_string_lossy().to_string();
    // Bundle identifiers first (they survive yearly renames), then names.
    let tries: Vec<Vec<String>> = match app {
        "finder" => vec![vec!["-R".into(), p.clone()]],
        "photoshop" => vec![vec!["-b".into(), "com.adobe.Photoshop".into(), p.clone()]],
        "lightroom" => vec![
            vec!["-b".into(), "com.adobe.LightroomClassicCC7".into(), p.clone()],
            vec!["-b".into(), "com.adobe.mas.lightroomCC".into(), p.clone()],
        ],
        "affinity" => vec![
            vec!["-a".into(), "Affinity".into(), p.clone()],
            vec!["-b".into(), "com.seriflabs.affinityphoto2".into(), p.clone()],
            vec!["-b".into(), "com.seriflabs.affinityphoto".into(), p.clone()],
        ],
        _ => vec![vec![p.clone()]],
    };
    for args in tries {
        if Command::new("open").args(&args).status().map(|s| s.success()).unwrap_or(false) {
            return Ok(());
        }
    }
    Err(format!("Could not find {app} on this Mac."))
}

#[cfg(not(target_os = "macos"))]
fn open_with(_app: &str, _path: &std::path::Path) -> Result<(), String> {
    Err("Opening in other apps works on the Mac.".into())
}

async fn ws(State(ctx): State<Ctx>, Query(q): Query<KeyQ>, up: WebSocketUpgrade) -> Response {
    if !allowed(&ctx, &q) {
        return StatusCode::FORBIDDEN.into_response();
    }
    up.max_message_size(1 << 20).on_upgrade(move |s| socket(ctx, s))
}

async fn socket(ctx: Ctx, sock: WebSocket) {
    let (mut tx, mut rx) = sock.split();
    let mut hub = ctx.engine.hub.subscribe();
    if tx.send(Message::Text(ctx.engine.snapshot(ctx.role).to_string().into())).await.is_err() {
        return;
    }
    let writer = tokio::spawn(async move {
        loop {
            let m = match hub.recv().await {
                Ok(Out::Text(t)) => Message::Text(t.to_string().into()),
                Ok(Out::Frame(f)) => Message::Binary(f),
                // A slow screen drops frames rather than falling behind.
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return,
            };
            if tx.send(m).await.is_err() {
                return;
            }
        }
    });
    while let Some(Ok(m)) = rx.next().await {
        if let Message::Text(t) = m {
            if let Ok(v) = serde_json::from_str::<Value>(&t) {
                handle(&ctx, v).await;
            }
        }
    }
    writer.abort();
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}
fn f(v: &Value, k: &str) -> f32 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32
}

async fn handle(ctx: &Ctx, v: Value) {
    let e = &ctx.engine;
    let t = s(&v, "t");
    // What a client screen may do.
    if ctx.role != "operator" && !matches!(t.as_str(), "rate") {
        return;
    }
    let cmd = |c: Cmd| {
        let _ = e.cmd.send(c);
    };
    match t.as_str() {
        "connect" => {
            let host = s(&v, "host");
            let port = v.get("port").and_then(|p| p.as_u64()).unwrap_or(ptp::ptpip::PORT as u64) as u16;
            if !host.is_empty() {
                cmd(Cmd::Connect { host, port });
            }
        }
        "cancel" => cmd(Cmd::Cancel),
        "pairConfirm" => cmd(Cmd::PairConfirm),
        "disconnect" => cmd(Cmd::Disconnect),
        "liveView" => cmd(Cmd::LiveView(v.get("on").and_then(|b| b.as_bool()).unwrap_or(true))),
        "set" => cmd(Cmd::Set { key: s(&v, "key"), value: v.get("value").cloned().unwrap_or(Value::Null) }),
        "capture" => cmd(Cmd::Capture),
        "autofocus" => cmd(Cmd::Autofocus),
        "afPoint" => cmd(Cmd::AfPoint(f(&v, "x"), f(&v, "y"))),
        "focus" => cmd(Cmd::Focus(v.get("steps").and_then(|x| x.as_i64()).unwrap_or(0) as i32)),
        "discover" => {
            let e = e.clone();
            tokio::spawn(async move {
                let found = discovery::discover(std::time::Duration::from_millis(2500)).await;
                e.send(json!({"t": "discovered", "cameras": found}));
            });
        }
        "project" => {
            let name = s(&v, "name");
            let r = e.store.lock().unwrap().set_project(&name);
            match r {
                Ok(()) => resend_hello(e),
                Err(err) => e.toast("error", format!("Could not open that project: {err}")),
            }
        }
        "settings" => {
            {
                let mut st = e.store.lock().unwrap();
                let mut cur = serde_json::to_value(&st.settings).unwrap_or_default();
                if let (Some(c), Some(n)) = (cur.as_object_mut(), v.get("settings").and_then(|x| x.as_object())) {
                    for (k, val) in n {
                        if k != "guid" && k != "paired" && k != "project" {
                            c.insert(k.clone(), val.clone());
                        }
                    }
                }
                if let Ok(new) = serde_json::from_value(cur) {
                    st.settings = new;
                    st.save_settings();
                }
            }
            resend_hello(e);
        }
        "rate" => {
            let id = s(&v, "id");
            let shot = {
                let mut st = e.store.lock().unwrap();
                let dir = st.dir.clone();
                let xmp = st.settings.write_xmp;
                let Some(shot) = st.get_mut(&id) else { return };
                if let Some(r) = v.get("rating").and_then(|x| x.as_u64()) {
                    shot.rating = r.min(5) as u8;
                }
                if let Some(p) = v.get("pick").and_then(|x| x.as_i64()) {
                    shot.pick = p.clamp(-1, 1) as i8;
                }
                if let Some(l) = v.get("label").and_then(|x| x.as_str()) {
                    shot.label = l.chars().take(24).collect();
                }
                if let Some(n) = v.get("note").and_then(|x| x.as_str()) {
                    shot.note = n.chars().take(2000).collect();
                }
                let shot = shot.clone();
                if xmp {
                    store::write_xmp(&dir, &shot);
                }
                st.save_index();
                shot
            };
            e.publish_shot(&shot);
        }
        "share" => share(e, v.get("on").and_then(|b| b.as_bool()).unwrap_or(false)).await,
        _ => {}
    }
}

fn resend_hello(e: &Engine) {
    let mut h = e.snapshot("operator");
    h["t"] = json!("project");
    e.send(h);
}

/// Turn the client view on or off.
async fn share(e: &Arc<Engine>, on: bool) {
    if let Some(t) = e.share_task.lock().unwrap().take() {
        t.abort();
    }
    if !on {
        *e.share.lock().unwrap() = Default::default();
        e.send(json!({"t": "share", "share": *e.share.lock().unwrap()}));
        return;
    }
    let key: String = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
    let port = e.config.bind.port().wrapping_add(1).max(1024);
    let ip = if_addrs::get_if_addrs()
        .ok()
        .and_then(|v| v.into_iter().map(|i| i.ip()).find(|ip| ip.is_ipv4() && !ip.is_loopback() && !matches!(ip, std::net::IpAddr::V4(v4) if v4.is_link_local())))
        .map(|ip| ip.to_string());
    let result = async {
        let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
        let port = listener.local_addr()?.port();
        let app = router(Ctx { engine: e.clone(), role: "client", key: Some(key.clone()) });
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        anyhow::Ok((task, port))
    }
    .await;
    let info = match (result, ip) {
        (Ok((task, port)), Some(ip)) => {
            *e.share_task.lock().unwrap() = Some(task);
            crate::Share { on: true, url: format!("http://{ip}:{port}/?k={key}"), error: String::new() }
        }
        (Ok((task, _)), None) => {
            task.abort();
            crate::Share { on: false, url: String::new(), error: "This device is not on a network.".into() }
        }
        (Err(err), _) => crate::Share { on: false, url: String::new(), error: err.to_string() },
    };
    *e.share.lock().unwrap() = info.clone();
    e.send(json!({"t": "share", "share": info}));
}
