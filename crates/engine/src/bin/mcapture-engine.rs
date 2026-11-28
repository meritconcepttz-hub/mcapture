//! Run the engine on its own and open the interface in a browser.
//!
//!   cargo run -p engine --bin mcapture-engine -- [--sim z7ii|zr] [--port 8737] [--root DIR] [--ui ui/dist]
//!
//! With --sim a simulated Nikon starts too, on 127.0.0.1:15740.
use std::path::PathBuf;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into()))
        .init();
    let mut port = 8737u16;
    let mut root = dirs::picture_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("mCapture");
    let mut ui = None;
    let mut sim = None;
    let mut lan = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--port" => port = args.next().and_then(|p| p.parse().ok()).unwrap_or(port),
            "--root" => root = args.next().map(PathBuf::from).unwrap_or(root),
            "--ui" => ui = args.next().map(PathBuf::from),
            "--sim" => sim = args.next(),
            "--lan" => lan = true,
            other => anyhow::bail!("unknown option {other}"),
        }
    }
    if let Some(kind) = sim {
        let cfg = if kind == "zr" {
            ptp::sim::SimConfig::zr()
        } else {
            ptp::sim::SimConfig::z7ii()
        };
        let at = ptp::sim::spawn(cfg, "127.0.0.1:15740").await?;
        println!("Simulated Nikon on {at}");
    }
    let data = root.join(".mcapture-settings");
    let bind = if lan {
        ([0, 0, 0, 0], port)
    } else {
        ([127, 0, 0, 1], port)
    };
    let (_engine, addr) = engine::start(engine::Config {
        root,
        data,
        bind: bind.into(),
        ui_dir: ui,
        host_name: "mCapture".into(),
    })
    .await?;
    println!("mCapture is running: open http://{addr}/");
    tokio::signal::ctrl_c().await?;
    Ok(())
}
