//! Cameras on a USB cable, through Apple's ImageCaptureCore.
//!
//! ImageCaptureCore is how macOS and iPadOS talk to cameras. It finds the
//! camera, opens a session, and passes our PTP commands through
//! (`requestSendPTPCommand`), so the Nikon layer works over USB exactly as it
//! does over Wi-Fi. Going through it (rather than raw USB) means we share the
//! camera politely with the system's own camera service, and the same code
//! runs on the Mac and on an iPad's USB-C port.
//!
//! Elsewhere (Linux, Windows) there are no USB cameras: `watch` reports none.

use std::sync::Arc;

use tokio::sync::mpsc;

use crate::transport::Transport;
use crate::types::Event;
use crate::Error;

#[derive(Debug, Clone)]
pub enum UsbEvent {
    Added { id: String, name: String },
    Removed { id: String },
    /// The person said no to letting mCapture control cameras.
    Denied,
}

#[cfg(target_vendor = "apple")]
pub use apple::{open, watch};

#[cfg(not(target_vendor = "apple"))]
pub fn watch() -> mpsc::UnboundedReceiver<UsbEvent> {
    mpsc::unbounded_channel().1
}

#[cfg(not(target_vendor = "apple"))]
pub async fn open(_id: &str) -> Result<(Arc<dyn Transport>, mpsc::UnboundedReceiver<Event>), Error> {
    Err(Error::Malformed("USB cameras are only supported on Mac and iPad".into()))
}

#[cfg(target_vendor = "apple")]
mod apple {
    use super::*;
    use std::collections::HashMap;
    use std::ptr::NonNull;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    use block2::RcBlock;
    use dispatch2::DispatchQueue;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{define_class, msg_send, AllocAnyThread, Message};
    use objc2_core_graphics::CGImage;
    use objc2_foundation::{NSArray, NSData, NSDictionary, NSError};
    use objc2_image_capture_core::{
        ICCameraDevice, ICCameraDeviceDelegate, ICCameraItem, ICDevice, ICDeviceBrowser, ICDeviceBrowserDelegate, ICDeviceDelegate,
        ICDeviceLocationTypeMask, ICDeviceTypeMask,
    };
    #[cfg(target_os = "ios")]
    use objc2::sel;
    #[cfg(target_os = "ios")]
    use objc2_image_capture_core::{ICAuthorizationStatus, ICAuthorizationStatusAuthorized};

    use crate::ptpip::{Progress, Response};
    use crate::transport::BoxFut;

    /// Apple objects are used only on the main queue; this lets them be
    /// carried there from other threads.
    struct OnMain<T>(T);
    unsafe impl<T> Send for OnMain<T> {}
    unsafe impl<T> Sync for OnMain<T> {}

    struct Watch {
        tx: mpsc::UnboundedSender<UsbEvent>,
        devices: Mutex<HashMap<String, Arc<OnMain<Retained<ICCameraDevice>>>>>,
        events: Mutex<HashMap<String, mpsc::UnboundedSender<Event>>>,
    }

    static WATCH: OnceLock<Watch> = OnceLock::new();
    static KEEP: OnceLock<OnMain<(Retained<ICDeviceBrowser>, Retained<Delegate>)>> = OnceLock::new();

    fn id_of(device: &ICDevice) -> String {
        unsafe { device.UUIDString() }.map(|s| s.to_string()).unwrap_or_else(|| format!("{:p}", device))
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "MCaptureUSBDelegate"]
        struct Delegate;

        unsafe impl NSObjectProtocol for Delegate {}

        unsafe impl ICDeviceBrowserDelegate for Delegate {
            #[unsafe(method(deviceBrowser:didAddDevice:moreComing:))]
            fn did_add(&self, _browser: &ICDeviceBrowser, device: &ICDevice, _more: bool) {
                added(device);
            }

            #[unsafe(method(deviceBrowser:didRemoveDevice:moreGoing:))]
            fn did_remove(&self, _browser: &ICDeviceBrowser, device: &ICDevice, _more: bool) {
                removed(device);
            }
        }

        unsafe impl ICDeviceDelegate for Delegate {
            #[unsafe(method(didRemoveDevice:))]
            fn device_removed(&self, device: &ICDevice) {
                removed(device);
            }

            #[unsafe(method(device:didOpenSessionWithError:))]
            fn opened(&self, _device: &ICDevice, _error: Option<&NSError>) {}

            #[unsafe(method(device:didCloseSessionWithError:))]
            fn closed(&self, device: &ICDevice, _error: Option<&NSError>) {
                if let Some(w) = WATCH.get() {
                    w.events.lock().unwrap().remove(&id_of(device));
                }
            }
        }

        unsafe impl ICCameraDeviceDelegate for Delegate {
            #[unsafe(method(cameraDevice:didAddItems:))]
            fn add_items(&self, _camera: &ICCameraDevice, _items: &NSArray<ICCameraItem>) {}

            #[unsafe(method(cameraDevice:didRemoveItems:))]
            fn remove_items(&self, _camera: &ICCameraDevice, _items: &NSArray<ICCameraItem>) {}

            #[unsafe(method(cameraDevice:didReceiveThumbnail:forItem:error:))]
            fn thumbnail(&self, _camera: &ICCameraDevice, _thumbnail: Option<&CGImage>, _item: &ICCameraItem, _error: Option<&NSError>) {}

            #[unsafe(method(cameraDevice:didReceiveMetadata:forItem:error:))]
            fn metadata(&self, _camera: &ICCameraDevice, _metadata: Option<&NSDictionary>, _item: &ICCameraItem, _error: Option<&NSError>) {}

            #[unsafe(method(cameraDevice:didRenameItems:))]
            fn rename_items(&self, _camera: &ICCameraDevice, _items: &NSArray<ICCameraItem>) {}

            #[unsafe(method(cameraDeviceDidChangeCapability:))]
            fn capability(&self, _camera: &ICCameraDevice) {}

            #[unsafe(method(cameraDevice:didReceivePTPEvent:))]
            fn ptp_event(&self, camera: &ICCameraDevice, data: &NSData) {
                event(camera, data);
            }

            #[unsafe(method(deviceDidBecomeReadyWithCompleteContentCatalog:))]
            fn catalog_ready(&self, _device: &ICCameraDevice) {}

            #[unsafe(method(cameraDeviceDidRemoveAccessRestriction:))]
            fn unrestricted(&self, _device: &ICDevice) {}

            #[unsafe(method(cameraDeviceDidEnableAccessRestriction:))]
            fn restricted(&self, _device: &ICDevice) {}

            // Don't fetch a thumbnail and metadata for every picture on the
            // card: over USB that would hold up live view and downloads.
            #[unsafe(method(cameraDevice:shouldGetThumbnailOfItem:))]
            fn should_thumbnail(&self, _camera: &ICCameraDevice, _item: &ICCameraItem) -> bool {
                false
            }

            #[unsafe(method(cameraDevice:shouldGetMetadataOfItem:))]
            fn should_metadata(&self, _camera: &ICCameraDevice, _item: &ICCameraItem) -> bool {
                false
            }
        }
    );

    fn added(device: &ICDevice) {
        let Some(w) = WATCH.get() else { return };
        if unsafe { device.r#type() }.0 & ICDeviceTypeMask::Camera.0 == 0 {
            return;
        }
        let any: &AnyObject = device.as_ref();
        let Some(camera) = any.downcast_ref::<ICCameraDevice>() else { return };
        let id = id_of(device);
        let name = unsafe { device.name() }.map(|s| s.to_string()).unwrap_or_else(|| "Camera".into());
        w.devices.lock().unwrap().insert(id.clone(), Arc::new(OnMain(camera.retain())));
        let _ = w.tx.send(UsbEvent::Added { id, name });
    }

    fn removed(device: &ICDevice) {
        let Some(w) = WATCH.get() else { return };
        let id = id_of(device);
        let known = w.devices.lock().unwrap().remove(&id).is_some();
        // Dropping the event sender ends the session on our side.
        w.events.lock().unwrap().remove(&id);
        if known {
            let _ = w.tx.send(UsbEvent::Removed { id });
        }
    }

    /// A PTP event container: length (4), type (2), code (2), transaction (4), parameters.
    fn event(camera: &ICCameraDevice, data: &NSData) {
        let Some(w) = WATCH.get() else { return };
        let b = data.to_vec();
        if b.len() < 12 {
            return;
        }
        let code = u16::from_le_bytes([b[6], b[7]]);
        let param = if b.len() >= 16 { u32::from_le_bytes([b[12], b[13], b[14], b[15]]) } else { 0 };
        if let Some(tx) = w.events.lock().unwrap().get(&id_of(camera)) {
            let _ = tx.send(Event { code, param });
        }
    }

    /// Start watching for cameras on USB. Call once.
    pub fn watch() -> mpsc::UnboundedReceiver<UsbEvent> {
        let (tx, rx) = mpsc::unbounded_channel();
        if WATCH.set(Watch { tx, devices: Mutex::new(HashMap::new()), events: Mutex::new(HashMap::new()) }).is_err() {
            return mpsc::unbounded_channel().1;
        }
        DispatchQueue::main().exec_async(|| unsafe {
            let browser = ICDeviceBrowser::new();
            let delegate: Retained<Delegate> = msg_send![Delegate::alloc(), init];
            browser.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            browser.setBrowsedDeviceTypeMask(ICDeviceTypeMask(ICDeviceTypeMask::Camera.0 | ICDeviceLocationTypeMask::Local.0));
            // On iPad, sending commands to a camera needs the person's permission (asked
            // once). macOS and the iPad simulator have no such call: making it there
            // crashes the app.
            #[cfg(target_os = "ios")]
            if browser.respondsToSelector(sel!(requestControlAuthorizationWithCompletion:)) {
                let ask = RcBlock::new(|status: NonNull<ICAuthorizationStatus>| {
                    let ok = status.as_ref().isEqualToString(ICAuthorizationStatusAuthorized);
                    if !ok {
                        if let Some(w) = WATCH.get() {
                            let _ = w.tx.send(UsbEvent::Denied);
                        }
                    }
                });
                browser.requestControlAuthorizationWithCompletion(&ask);
            }
            browser.start();
            let _ = KEEP.set(OnMain((browser, delegate)));
        });
        rx
    }

    pub async fn open(id: &str) -> Result<(Arc<dyn Transport>, mpsc::UnboundedReceiver<Event>), Error> {
        let w = WATCH.get().ok_or(Error::Disconnected)?;
        let dev = w.devices.lock().unwrap().get(id).cloned().ok_or(Error::Disconnected)?;
        let (ev_tx, ev_rx) = mpsc::unbounded_channel();
        w.events.lock().unwrap().insert(id.to_string(), ev_tx);

        let (tx, rx) = tokio::sync::oneshot::channel::<Result<(), String>>();
        let d = dev.clone();
        DispatchQueue::main().exec_async(move || unsafe {
            if let Some(keep) = KEEP.get() {
                d.0.setDelegate(Some(ProtocolObject::from_ref(&*keep.0 .1)));
            }
            let tx = Mutex::new(Some(tx));
            let done = RcBlock::new(move |err: *mut NSError| {
                let r = if err.is_null() { Ok(()) } else { Err((*err).localizedDescription().to_string()) };
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send(r);
                }
            });
            d.0.requestOpenSessionWithOptions_completion(None, &done);
        });
        match tokio::time::timeout(Duration::from_secs(20), rx).await {
            Ok(Ok(Ok(()))) => {}
            Ok(Ok(Err(e))) => return Err(Error::Malformed(format!("the camera would not open a session: {e}"))),
            _ => return Err(Error::Timeout),
        }
        let link: Arc<dyn Transport> = Arc::new(UsbLink { id: id.to_string(), dev, tid: AtomicU32::new(1) });
        Ok((link, ev_rx))
    }

    struct UsbLink {
        id: String,
        dev: Arc<OnMain<Retained<ICCameraDevice>>>,
        tid: AtomicU32,
    }

    impl UsbLink {
        async fn send(&self, code: u16, params: &[u32], data_out: Option<&[u8]>) -> Result<Response, Error> {
            let tid = self.tid.fetch_add(1, Ordering::SeqCst);
            // A PTP command container: length, type 1 (command), code, transaction, parameters.
            let mut cmd = Vec::with_capacity(12 + params.len() * 4);
            cmd.extend_from_slice(&((12 + params.len() * 4) as u32).to_le_bytes());
            cmd.extend_from_slice(&1u16.to_le_bytes());
            cmd.extend_from_slice(&code.to_le_bytes());
            cmd.extend_from_slice(&tid.to_le_bytes());
            for p in params.iter().take(5) {
                cmd.extend_from_slice(&p.to_le_bytes());
            }
            let out = data_out.map(|d| d.to_vec());
            let (tx, rx) = tokio::sync::oneshot::channel::<Result<(Vec<u8>, Vec<u8>), String>>();
            let dev = self.dev.clone();
            DispatchQueue::main().exec_async(move || unsafe {
                let cmd = NSData::with_bytes(&cmd);
                let out = out.map(|d| NSData::with_bytes(&d));
                let tx = Mutex::new(Some(tx));
                let done = RcBlock::new(move |data: NonNull<NSData>, response: NonNull<NSData>, err: *mut NSError| {
                    let r = if err.is_null() {
                        Ok((data.as_ref().to_vec(), response.as_ref().to_vec()))
                    } else {
                        Err((*err).localizedDescription().to_string())
                    };
                    if let Some(tx) = tx.lock().unwrap().take() {
                        let _ = tx.send(r);
                    }
                });
                dev.0.requestSendPTPCommand_outData_completion(&cmd, out.as_deref(), &done);
            });
            let (data, response) = match tokio::time::timeout(Duration::from_secs(90), rx).await {
                Ok(Ok(Ok(r))) => r,
                Ok(Ok(Err(e))) => {
                    // A camera that has gone away fails every command.
                    let gone = !WATCH.get().is_some_and(|w| w.devices.lock().unwrap().contains_key(&self.id));
                    return Err(if gone { Error::Disconnected } else { Error::Malformed(format!("USB: {e}")) });
                }
                Ok(Err(_)) => return Err(Error::Disconnected),
                Err(_) => return Err(Error::Timeout),
            };
            // The response container: length, type 3, code, transaction, parameters.
            if response.len() < 8 {
                return Err(Error::Malformed("short USB response".into()));
            }
            let code = u16::from_le_bytes([response[6], response[7]]);
            let params = response.get(12..).unwrap_or_default().chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            Ok(Response { code, params, data })
        }
    }

    impl Transport for UsbLink {
        fn exchange<'a>(&'a self, code: u16, params: &'a [u32], data_out: Option<&'a [u8]>, progress: Option<Progress<'a>>) -> BoxFut<'a, Result<Response, Error>> {
            Box::pin(async move {
                let r = self.send(code, params, data_out).await?;
                if let Some(f) = progress {
                    f(r.data.len() as u64, r.data.len() as u64);
                }
                Ok(r)
            })
        }

        fn shutdown(&self) -> BoxFut<'_, ()> {
            Box::pin(async move {
                if let Some(w) = WATCH.get() {
                    w.events.lock().unwrap().remove(&self.id);
                }
                let dev = self.dev.clone();
                DispatchQueue::main().exec_async(move || unsafe {
                    dev.0.requestCloseSession();
                });
            })
        }
    }
}
