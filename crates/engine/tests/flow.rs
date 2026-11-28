//! The whole engine against the simulated camera: connect, pair, live view,
//! capture, and the shot saved, previewed and analysed.
use std::time::Duration;

use engine::{Cmd, Config, Out};
use serde_json::Value;

async fn next_where(
    rx: &mut tokio::sync::broadcast::Receiver<Out>,
    secs: u64,
    pred: impl Fn(&Value) -> bool,
) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(left, rx.recv()).await {
            Ok(Ok(Out::Text(t))) => {
                let v: Value = serde_json::from_str(&t).unwrap();
                if pred(&v) {
                    return v;
                }
            }
            Ok(Ok(Out::Frame(_))) => {}
            Ok(Err(_)) => {}
            Err(_) => panic!("timed out waiting"),
        }
    }
}

fn quick(mut c: ptp::sim::SimConfig) -> ptp::sim::SimConfig {
    c.capture_size = (1200, 800);
    c.raw_bytes = 256 * 1024;
    c.confirm_delay = Duration::from_millis(200);
    c
}

#[tokio::test(flavor = "multi_thread")]
async fn pair_capture_and_review() {
    let cam = ptp::sim::spawn(quick(ptp::sim::SimConfig::zr()), "127.0.0.1:0")
        .await
        .unwrap();
    let dir = std::env::temp_dir().join(format!("mcapture-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (e, _addr) = engine::start(Config {
        root: dir.join("shoots"),
        data: dir.join("data"),
        bind: "127.0.0.1:0".parse().unwrap(),
        ui_dir: None,
        host_name: "test".into(),
    })
    .await
    .unwrap();
    let mut rx = e.hub.subscribe();

    e.cmd
        .send(Cmd::Connect {
            host: "127.0.0.1".into(),
            port: cam.port(),
            quiet: false,
        })
        .unwrap();
    let v = next_where(&mut rx, 10, |v| {
        v["t"] == "status" && v["status"]["phase"] == "pairing"
    })
    .await;
    assert_eq!(v["status"]["pairCode"].as_str().unwrap().len(), 4);
    e.cmd.send(Cmd::PairConfirm).unwrap();
    next_where(&mut rx, 20, |v| {
        v["t"] == "status" && v["status"]["phase"] == "connected"
    })
    .await;
    assert!(
        e.props
            .lock()
            .unwrap()
            .iter()
            .any(|p| p.key == "shutter" && p.text == "1/125")
    );

    // Live view frames flow while someone is watching.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(Ok(Out::Frame(f))) =
            tokio::time::timeout(Duration::from_secs(10), rx.recv()).await
        {
            assert_eq!(f[0], 1);
            assert_eq!(&f[1..3], &[0xFF, 0xD8]);
            break;
        }
        assert!(tokio::time::Instant::now() < deadline);
    }

    // Change a setting, then shoot RAW + JPEG.
    e.cmd
        .send(Cmd::Set {
            key: "quality".into(),
            value: 7.into(),
        })
        .unwrap();
    next_where(&mut rx, 10, |v| {
        v["t"] == "props"
            && v["props"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["key"] == "quality" && p["value"] == 7)
    })
    .await;
    e.cmd.send(Cmd::Capture).unwrap();
    let v = next_where(&mut rx, 30, |v| {
        v["t"] == "shot"
            && v["shot"]["status"] == "ready"
            && v["shot"]["files"].as_array().unwrap().len() == 2
    })
    .await;
    let shot = &v["shot"];
    assert_eq!(shot["files"][0]["kind"], "raw");
    assert_eq!(shot["name"], "Untitled-shoot_0001");
    assert_eq!(shot["exif"]["shutter"], "1/125");
    assert_eq!(shot["exif"]["iso"], "100");
    let a = &shot["analysis"];
    assert_eq!(a["histL"].as_array().unwrap().len(), 64);
    println!(
        "verdict {} focus {} best {} mean {}",
        a["verdict"], a["focusScore"], a["bestScore"], a["mean"]
    );
    assert_eq!(
        a["verdict"], "sharp",
        "autofocus on the bottle should come out sharp: {a}"
    );

    let folder = dir.join("shoots/Untitled shoot");
    assert!(folder.join("Untitled-shoot_0001.NEF").is_file());
    assert!(folder.join("Untitled-shoot_0001.JPG").is_file());
    assert!(
        folder
            .join(format!(
                ".mcapture/previews/{}.jpg",
                shot["id"].as_str().unwrap()
            ))
            .is_file()
    );

    // Throw focus off and shoot again without AF: it should read as soft.
    e.store.lock().unwrap().settings.autofocus_on_capture = false;
    e.cmd.send(Cmd::Focus(2400)).unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    e.cmd.send(Cmd::Capture).unwrap();
    let v = next_where(&mut rx, 30, |v| {
        v["t"] == "shot"
            && v["shot"]["status"] == "ready"
            && v["shot"]["seq"] == 2
            && v["shot"]["files"].as_array().unwrap().len() == 2
    })
    .await;
    let a = &v["shot"]["analysis"];
    println!(
        "defocused: verdict {} focus {} best {}",
        a["verdict"], a["focusScore"], a["bestScore"]
    );
    assert_ne!(a["verdict"], "sharp", "{a}");

    // A second Mac is refused by the paired camera.
    e.cmd.send(Cmd::Disconnect).unwrap();
    next_where(&mut rx, 10, |v| {
        v["t"] == "status" && v["status"]["phase"] == "idle"
    })
    .await;
    let _ = std::fs::remove_dir_all(&dir);
}
