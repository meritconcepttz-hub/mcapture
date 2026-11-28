//! Finding cameras on the network.
//!
//! Nikon bodies in Connect to computer mode advertise `_ptp._tcp` over
//! Bonjour, with `apps=PAIR` while unpaired and `apps=$DSC` once paired.
//! Bonjour from our own sockets needs a special entitlement on iPad, so we
//! also knock on port 15740 across the local /24, and always try the
//! camera's own access point address (192.168.1.1).

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub name: String,
    pub host: String,
    pub port: u16,
    /// From Bonjour: Some(true) when the camera says it is paired.
    pub paired: Option<bool>,
    pub via: String,
}

pub async fn discover(wait: Duration) -> Vec<Found> {
    let (a, b) = tokio::join!(bonjour(wait), sweep(wait));
    let mut by_host: BTreeMap<String, Found> = BTreeMap::new();
    for f in b.into_iter().chain(a) {
        // Bonjour results carry names, so they win.
        by_host.insert(f.host.clone(), f);
    }
    by_host.into_values().collect()
}

async fn bonjour(wait: Duration) -> Vec<Found> {
    tokio::task::spawn_blocking(move || {
        let Ok(mdns) = mdns_sd::ServiceDaemon::new() else {
            return vec![];
        };
        let Ok(rx) = mdns.browse("_ptp._tcp.local.") else {
            return vec![];
        };
        let deadline = std::time::Instant::now() + wait;
        let mut out = vec![];
        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(mdns_sd::ServiceEvent::ServiceResolved(info)) => {
                    let Some(ip) = info
                        .get_addresses()
                        .iter()
                        .find(|a| a.is_ipv4())
                        .map(|a| a.to_string())
                    else {
                        continue;
                    };
                    let apps = info.get_property_val_str("apps").unwrap_or("").to_string();
                    let name = info
                        .get_fullname()
                        .split("._ptp")
                        .next()
                        .unwrap_or("Camera")
                        .replace('_', " ");
                    out.push(Found {
                        name,
                        host: ip,
                        port: info.get_port(),
                        paired: if apps.is_empty() {
                            None
                        } else {
                            Some(apps != "PAIR")
                        },
                        via: "bonjour".into(),
                    });
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        let _ = mdns.shutdown();
        out
    })
    .await
    .unwrap_or_default()
}

fn candidates() -> Vec<Ipv4Addr> {
    let mut v = vec![Ipv4Addr::new(192, 168, 1, 1), Ipv4Addr::LOCALHOST];
    if let Ok(ifs) = if_addrs::get_if_addrs() {
        for i in ifs {
            if let IpAddr::V4(ip) = i.ip() {
                if ip.is_loopback() || ip.is_link_local() {
                    continue;
                }
                let o = ip.octets();
                for last in 1..=254u8 {
                    if last != o[3] {
                        v.push(Ipv4Addr::new(o[0], o[1], o[2], last));
                    }
                }
            }
        }
    }
    v.sort();
    v.dedup();
    v
}

async fn sweep(wait: Duration) -> Vec<Found> {
    use futures::stream::{self, StreamExt};
    let per = wait.min(Duration::from_millis(700));
    stream::iter(candidates())
        .map(|ip| async move {
            let addr = (ip, ptp::ptpip::PORT);
            match tokio::time::timeout(per, tokio::net::TcpStream::connect(addr)).await {
                Ok(Ok(_)) => Some(Found {
                    name: if ip.is_loopback() {
                        "Camera on this computer".into()
                    } else {
                        "Camera".into()
                    },
                    host: ip.to_string(),
                    port: ptp::ptpip::PORT,
                    paired: None,
                    via: "scan".into(),
                }),
                _ => None,
            }
        })
        .buffer_unordered(96)
        .filter_map(|x| async move { x })
        .collect()
        .await
}
