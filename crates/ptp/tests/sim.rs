//! The Nikon client against the simulated camera, over real TCP.
use std::time::Duration;

use ptp::nikon::{Camera, Opened};
use ptp::sim::{self, SimConfig};
use ptp::types::*;

const GUID: [u8; 16] = *b"mCapture-test-01";

fn quick(mut cfg: SimConfig) -> SimConfig {
    cfg.capture_size = (900, 600);
    cfg.live_size = (480, 320);
    cfg.raw_bytes = 64 * 1024;
    cfg.confirm_delay = Duration::from_millis(200);
    cfg
}

async fn wait_objects(cam: &Camera) -> Vec<u32> {
    for _ in 0..200 {
        let evs = cam.check_events().await.unwrap();
        let added: Vec<u32> = evs.iter().filter(|e| e.code == ev::OBJECT_ADDED).map(|e| e.param).collect();
        if !added.is_empty() {
            return added;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("no ObjectAdded");
}

#[tokio::test]
async fn z7ii_live_view_capture_and_download() {
    let addr = sim::spawn(quick(SimConfig::z7ii()), "127.0.0.1:0").await.unwrap();
    let (opened, _events) = Camera::open("127.0.0.1", addr.port(), GUID, "test", &|_| false).await.unwrap();
    let Opened::Ready(cam) = opened else { panic!("Z 7II should not ask for pairing") };
    assert_eq!(cam.model(), "Z 7_2");

    let iso = cam.prop_desc(prop::ISO).await.unwrap();
    assert_eq!(iso.current, PropValue::U16(100));
    cam.set_prop(prop::ISO, &PropValue::U16(400)).await.unwrap();
    assert_eq!(cam.prop_desc(prop::ISO).await.unwrap().current, PropValue::U16(400));
    assert!(cam.set_prop(prop::ISO, &PropValue::U16(123)).await.is_err());

    cam.start_live_view().await.unwrap();
    let f = cam.live_view_frame().await.unwrap();
    assert_eq!(f.header.len(), 384);
    let img = image::load_from_memory(&f.jpeg).unwrap();
    assert_eq!(img.width(), 480);

    // RAW + JPEG Fine: two files, NEF first.
    cam.set_prop(prop::COMPRESSION, &PropValue::U8(7)).await.unwrap();
    cam.capture(true, true).await.unwrap();
    cam.wait_ready(Duration::from_secs(10)).await.unwrap();
    let handles = wait_objects(&cam).await;
    assert_eq!(handles.len(), 2);
    let info = cam.object_info(handles[0]).await.unwrap();
    assert!(info.filename.ends_with(".NEF"), "{}", info.filename);
    let data = cam.download(handles[0], info.compressed_size, &|_, _| {}).await.unwrap();
    assert_eq!(data.len(), info.compressed_size as usize);
    assert_eq!(&data[..4], b"II*\0");
    let jpg = cam.object_info(handles[1]).await.unwrap();
    assert!(jpg.filename.ends_with(".JPG"));
    let data = cam.download(handles[1], jpg.compressed_size, &|_, _| {}).await.unwrap();
    assert_eq!(&data[..2], &[0xFF, 0xD8]);
    cam.close().await;
}

#[tokio::test]
async fn zr_pin_pairing_then_reconnect() {
    let addr = sim::spawn(quick(SimConfig::zr()), "127.0.0.1:0").await.unwrap();
    let (opened, mut events) = Camera::open("127.0.0.1", addr.port(), GUID, "test", &|_| false).await.unwrap();
    let Opened::NeedsPairing { camera, code } = opened else { panic!("ZR should ask for pairing") };
    assert_eq!(code.len(), 4);
    let cam_guid = camera.client.camera.guid;
    camera.confirm_pairing().await.unwrap();
    let e = tokio::time::timeout(Duration::from_secs(3), events.recv()).await.unwrap().unwrap();
    assert_eq!(e.code, ev::DEVICE_INFO_CHANGED);
    drop(camera);
    tokio::time::sleep(Duration::from_millis(500)).await;

    // Another computer is now refused during the handshake.
    let other = Camera::open("127.0.0.1", addr.port(), *b"some-other-host!", "x", &|_| false).await;
    assert!(matches!(other, Err(ptp::Error::InitFail(1))));

    // We reconnect with the same GUID, and are not asked again.
    let (opened, _) = Camera::open("127.0.0.1", addr.port(), GUID, "test", &|g| *g == cam_guid).await.unwrap();
    let Opened::Ready(cam) = opened else { panic!("should be paired now") };
    // DeviceInfo is restricted over Wi-Fi on a ZR, but properties still work.
    assert!(!cam.info.supports(op::GET_DEVICE_PROP_DESC));
    assert!(cam.prop_desc(prop::F_NUMBER).await.is_ok());
    cam.capture(false, true).await.unwrap();
    assert!(!wait_objects(&cam).await.is_empty());
}
