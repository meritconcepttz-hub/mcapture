//! Run a simulated Nikon camera: `cargo run -p ptp --bin mcapture-sim -- [z7ii|zr] [address]`.
use ptp::sim::{self, SimConfig};

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let kind = args.next().unwrap_or_else(|| "z7ii".into());
    let addr = args.next().unwrap_or_else(|| "127.0.0.1:15740".into());
    let cfg = if kind == "zr" { SimConfig::zr() } else { SimConfig::z7ii() };
    let model = cfg.model.clone();
    let local = sim::spawn(cfg, &addr).await.expect("could not listen");
    println!("Simulated Nikon {model} listening on {local} (PTP/IP)");
    futures_pending().await;
}

async fn futures_pending() {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
    }
}
