//! A Nikon camera over PTP/IP: session, pairing, properties, live view,
//! capture, events and downloads.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;

use crate::codec::Reader;
use crate::ptpip::{Progress, PtpIpClient, Response};
use crate::transport::Transport;
use crate::types::*;
use crate::Error;

/// GetPartialObject chunk size. Small enough that live view frames and
/// property changes can slip in between chunks of a big RAW file.
pub const CHUNK: u32 = 2 * 1024 * 1024;

pub struct Camera {
    /// Wi-Fi (PTP/IP) or USB: the commands are the same.
    pub link: Arc<dyn Transport>,
    pub info: DeviceInfo,
    /// The camera's own identity, as pairing remembers it (Wi-Fi only).
    pub guid: [u8; 16],
}

/// What the camera said when we opened a session.
pub enum Opened {
    /// Ready to control.
    Ready(Camera),
    /// This body wants a one-time PIN pairing first (Nikon ZR, Z8, Z9, Zf
    /// and other recent bodies). Show `code`; the camera shows the same.
    NeedsPairing { camera: Camera, code: String },
}

impl Camera {
    /// Connect, open a session and read DeviceInfo.
    ///
    /// A camera whose GUID `paired` does not know is asked for a pairing
    /// code straight after OpenSession, as recent bodies require; a camera
    /// that has no such operation (Z 7II and older) says so and we carry on.
    pub async fn open(
        host: &str,
        port: u16,
        guid: [u8; 16],
        name: &str,
        paired: &(dyn Fn(&[u8; 16]) -> bool + Send + Sync),
    ) -> Result<(Opened, mpsc::UnboundedReceiver<Event>), Error> {
        let (client, events) = PtpIpClient::connect(host, port, guid, name, Duration::from_secs(6)).await?;
        // Only a camera we have not paired with before is asked for a code:
        // asking a paired body again would start a new pairing.
        let try_pairing = !paired(&client.camera.guid);
        let guid = client.camera.guid;
        let r = client.transact(op::OPEN_SESSION, &[1], None).await?;
        if r.code != rc::OK && r.code != rc::SESSION_ALREADY_OPEN {
            r.ok()?;
        }

        // The pairing code must be the first operation after OpenSession.
        let mut code = None;
        if try_pairing {
            let r = client.transact(op::NIKON_PAIRING_CODE, &[], None).await?;
            if r.code == rc::OK {
                code = parse_pairing_code(&r.data);
            }
        }

        let info = DeviceInfo::parse(&client.transact(op::GET_DEVICE_INFO, &[], None).await?.ok()?.data)?;
        let camera = Camera { link: client, info, guid };
        Ok((
            match code {
                Some(code) => Opened::NeedsPairing { camera, code },
                None => Opened::Ready(camera),
            },
            events,
        ))
    }

    /// The person saw the same code on both screens: tell the camera. The
    /// camera then asks them to confirm on its own screen and sends
    /// DeviceInfoChanged (0x4008) when they do.
    pub async fn confirm_pairing(&self) -> Result<(), Error> {
        self.link.exchange(op::NIKON_PAIRING_CONFIRM, &[rc::OK as u32], None, None).await?.ok()?;
        Ok(())
    }

    /// The model as people write it: Nikon reports the Z 7II as "Z 7_2".
    pub fn model(&self) -> String {
        let m = self.info.model.trim();
        if m.is_empty() {
            return "Nikon camera".into();
        }
        m.replace("_2", "II").replace("_3", "III")
    }

    async fn simple(&self, code: u16, params: &[u32]) -> Result<Response, Error> {
        self.link.exchange(code, params, None, None).await?.ok()
    }

    pub async fn prop_desc(&self, code: u16) -> Result<PropDesc, Error> {
        PropDesc::parse(&self.simple(op::GET_DEVICE_PROP_DESC, &[code as u32]).await?.data)
    }

    pub async fn set_prop(&self, code: u16, value: &PropValue) -> Result<(), Error> {
        let data = value.to_bytes();
        self.link.exchange(op::SET_DEVICE_PROP_VALUE, &[code as u32], Some(&data), None).await?.ok()?;
        Ok(())
    }

    /// Wait while the camera reports busy (after capture, live view start, focus).
    pub async fn wait_ready(&self, max: Duration) -> Result<(), Error> {
        let start = tokio::time::Instant::now();
        loop {
            let r = self.link.exchange(op::NIKON_DEVICE_READY, &[], None, None).await?;
            match r.code {
                rc::OK => return Ok(()),
                // Cameras that do not know DeviceReady are taken as ready.
                rc::OPERATION_NOT_SUPPORTED => return Ok(()),
                rc::DEVICE_BUSY | rc::NIKON_BUSY_D850 => {}
                other => return Err(Error::Response { code: other, name: rc::name(other) }),
            }
            if start.elapsed() > max {
                return Err(Error::Timeout);
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    }

    pub async fn start_live_view(&self) -> Result<(), Error> {
        let r = self.link.exchange(op::NIKON_START_LIVE_VIEW, &[], None, None).await?;
        if r.code != rc::OK && r.code != rc::DEVICE_BUSY {
            r.ok()?;
        }
        self.wait_ready(Duration::from_secs(5)).await
    }

    pub async fn end_live_view(&self) -> Result<(), Error> {
        let _ = self.link.exchange(op::NIKON_END_LIVE_VIEW, &[], None, None).await?;
        Ok(())
    }

    /// One live view frame: the JPEG and the bytes of Nikon's header before it.
    pub async fn live_view_frame(&self) -> Result<LiveFrame, Error> {
        let r = self.link.exchange(op::NIKON_GET_LIVE_VIEW_IMAGE, &[], None, None).await?;
        match r.code {
            rc::OK => LiveFrame::split(r.data),
            rc::DEVICE_BUSY => Err(Error::Busy),
            other => Err(Error::Response { code: other, name: rc::name(other) }),
        }
    }

    /// Release the shutter. `to_sdram` keeps the picture in the camera's
    /// memory only (the computer gets the only copy); otherwise it is written
    /// to the card as well.
    pub async fn capture(&self, autofocus: bool, to_sdram: bool) -> Result<(), Error> {
        let mut tries = 0;
        loop {
            // Newer bodies take 0x9207 (AF flag, SDRAM or card); older ones
            // only 0x90C0. Over Wi-Fi some bodies list neither in DeviceInfo,
            // so ask and fall back rather than trusting the list.
            let af = if autofocus { 0xFFFF_FFFE } else { 0xFFFF_FFFF };
            let mut r = self.link.exchange(op::NIKON_CAPTURE_REC_IN_MEDIA, &[af, to_sdram as u32], None, None).await?;
            if r.code == rc::OPERATION_NOT_SUPPORTED || r.code == rc::PARAMETER_NOT_SUPPORTED {
                r = self.link.exchange(op::NIKON_CAPTURE_SDRAM, &[0xFFFF_FFFF], None, None).await?;
            }
            match r.code {
                rc::OK => return Ok(()),
                rc::DEVICE_BUSY | rc::NIKON_INVALID_STATUS | rc::NIKON_BUSY_D850 if tries < 100 => {
                    tries += 1;
                    tokio::time::sleep(Duration::from_millis(30)).await;
                }
                other => return Err(Error::Response { code: other, name: rc::name(other) }),
            }
        }
    }

    pub async fn autofocus(&self) -> Result<(), Error> {
        self.simple(op::NIKON_AF_DRIVE, &[]).await?;
        self.wait_ready(Duration::from_secs(5)).await
    }

    /// Move the AF area; x and y are in the live view image's pixels.
    pub async fn set_af_area(&self, x: u32, y: u32) -> Result<(), Error> {
        self.simple(op::NIKON_CHANGE_AF_AREA, &[x, y]).await?;
        Ok(())
    }

    /// Drive focus by `steps`. Positive is towards infinity.
    pub async fn manual_focus(&self, steps: i32) -> Result<(), Error> {
        let dir = if steps >= 0 { 2 } else { 1 };
        let r = self.link.exchange(op::NIKON_MF_DRIVE, &[dir, steps.unsigned_abs()], None, None).await?;
        match r.code {
            rc::OK | rc::NIKON_MF_DRIVE_STEP_END | rc::NIKON_MF_DRIVE_STEP_INSUFFICIENT => {
                let _ = self.wait_ready(Duration::from_secs(3)).await;
                Ok(())
            }
            other => Err(Error::Response { code: other, name: rc::name(other) }),
        }
    }

    /// Nikon's event queue (polled; complements the PTP/IP event channel).
    pub async fn check_events(&self) -> Result<Vec<Event>, Error> {
        let r = self.link.exchange(op::NIKON_CHECK_EVENT, &[], None, None).await?;
        if r.code == rc::OK { parse_nikon_events(&r.data) } else { Ok(vec![]) }
    }

    pub async fn object_info(&self, handle: u32) -> Result<ObjectInfo, Error> {
        ObjectInfo::parse(&self.simple(op::GET_OBJECT_INFO, &[handle]).await?.data)
    }

    /// Download an object in chunks, so other commands can run in between.
    pub async fn download(&self, handle: u32, size: u32, progress: Progress<'_>) -> Result<Vec<u8>, Error> {
        let mut out = Vec::with_capacity(size as usize);
        // Some bodies refuse GetPartialObject on SDRAM images: fall back to GetObject.
        while (out.len() as u32) < size {
            let want = CHUNK.min(size - out.len() as u32);
            let r = self.link.exchange(op::GET_PARTIAL_OBJECT, &[handle, out.len() as u32, want], None, None).await?;
            if r.code == rc::OPERATION_NOT_SUPPORTED && out.is_empty() {
                let base = 0u64;
                let total = size as u64;
                let f = move |n: u64, _t: u64| progress(base + n, total);
                let r = self.link.exchange(op::GET_OBJECT, &[handle], None, Some(&f)).await?.ok()?;
                return Ok(r.data);
            }
            let r = r.ok()?;
            if r.data.is_empty() {
                break;
            }
            out.extend_from_slice(&r.data);
            progress(out.len() as u64, size as u64);
        }
        Ok(out)
    }

    /// Nikon's larger embedded preview (when the body has one); a quick look
    /// before the full file arrives.
    pub async fn large_thumb(&self, handle: u32) -> Result<Vec<u8>, Error> {
        Ok(self.simple(op::NIKON_GET_LARGE_THUMB, &[handle]).await?.data)
    }

    pub async fn delete_sdram_image(&self, handle: u32) -> Result<(), Error> {
        let _ = self.link.exchange(op::NIKON_DEL_IMAGE_SDRAM, &[handle], None, None).await?;
        Ok(())
    }

    pub async fn close(&self) {
        let _ = self.link.exchange(op::CLOSE_SESSION, &[], None, None).await;
        self.link.shutdown().await;
    }

    /// Close the link without CloseSession (what a camera about to restart its Wi-Fi expects).
    pub async fn shutdown(&self) {
        self.link.shutdown().await;
    }

    /// A camera on a USB cable: the session is opened through the link.
    pub async fn over(link: Arc<dyn Transport>) -> Result<Camera, Error> {
        let r = link.exchange(op::OPEN_SESSION, &[1], None, None).await?;
        if r.code != rc::OK && r.code != rc::SESSION_ALREADY_OPEN {
            r.ok()?;
        }
        let info = DeviceInfo::parse(&link.exchange(op::GET_DEVICE_INFO, &[], None, None).await?.ok()?.data)?;
        Ok(Camera { link, info, guid: [0; 16] })
    }
}

/// Pairing code data: u32 digit count, then one byte per digit holding the
/// digit's value (not ASCII). `04 00 00 00 01 06 05 02` is "1652".
pub fn parse_pairing_code(data: &[u8]) -> Option<String> {
    let mut r = Reader::new(data);
    let n = r.u32().ok()? as usize;
    if n == 0 || n > 12 {
        return None;
    }
    let digits = r.take(n).ok()?;
    if digits.iter().any(|d| *d > 9) {
        return None;
    }
    Some(digits.iter().map(|d| char::from(b'0' + d)).collect())
}

pub fn encode_pairing_code(code: &str) -> Vec<u8> {
    let mut out = (code.len() as u32).to_le_bytes().to_vec();
    out.extend(code.bytes().map(|b| b - b'0'));
    out
}

pub struct LiveFrame {
    pub header: Vec<u8>,
    pub jpeg: Vec<u8>,
}

/// What Nikon's live view header says about the frame: the size of the whole
/// imaging area (the coordinate space ChangeAfArea uses) and where the AF
/// frame is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveInfo {
    pub jpeg: (u32, u32),
    pub whole: (u32, u32),
    pub af_center: (u32, u32),
    pub af_size: (u32, u32),
}

impl LiveInfo {
    /// The header starts: JPEG width, height, whole width, height, display
    /// width, height, display centre x, y, AF frame width, height, AF centre
    /// x, y, as 16-bit values (big-endian on the bodies documented; the other
    /// order is tried too). Only believed when the numbers make sense.
    pub fn parse(header: &[u8], jpeg: Option<(u32, u32)>) -> Option<Self> {
        if header.len() < 24 {
            return None;
        }
        for big in [true, false] {
            let u = |i: usize| -> u32 {
                let b = [header[i], header[i + 1]];
                (if big { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) }) as u32
            };
            let info = LiveInfo { jpeg: (u(0), u(2)), whole: (u(4), u(6)), af_size: (u(16), u(18)), af_center: (u(20), u(22)) };
            let (ww, wh) = info.whole;
            if !(320..=20000).contains(&ww) || !(200..=20000).contains(&wh) {
                continue;
            }
            if let Some((jw, jh)) = jpeg {
                let a = jw as f32 / jh.max(1) as f32;
                let b = ww as f32 / wh as f32;
                if (a / b - 1.0).abs() > 0.2 || ww < jw / 2 {
                    continue;
                }
            }
            if info.af_center.0 > ww || info.af_center.1 > wh {
                continue;
            }
            return Some(info);
        }
        None
    }
}

impl LiveFrame {
    /// Nikon puts a model-specific header before the JPEG; find the JPEG by
    /// its start-of-image marker.
    pub fn split(mut data: Vec<u8>) -> Result<Self, Error> {
        let at = data
            .windows(3)
            .position(|w| w == [0xFF, 0xD8, 0xFF])
            .ok_or_else(|| Error::Malformed("live view frame has no JPEG".into()))?;
        let jpeg = data.split_off(at);
        Ok(Self { header: data, jpeg })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_code_from_the_zr_example() {
        assert_eq!(parse_pairing_code(&[4, 0, 0, 0, 1, 6, 5, 2]).as_deref(), Some("1652"));
        assert_eq!(parse_pairing_code(&encode_pairing_code("0937")).as_deref(), Some("0937"));
        assert_eq!(parse_pairing_code(&[]), None);
        assert_eq!(parse_pairing_code(&[1, 0, 0, 0, 0x31]), None);
    }

    #[test]
    fn live_info_from_a_nikon_header() {
        let mut h = vec![0u8; 384];
        for (i, v) in [1024u16, 682, 6048, 4032, 1024, 682, 3024, 2016, 400, 400, 3000, 2100].iter().enumerate() {
            h[i * 2..i * 2 + 2].copy_from_slice(&v.to_be_bytes());
        }
        let info = LiveInfo::parse(&h, Some((1024, 682))).unwrap();
        assert_eq!(info.whole, (6048, 4032));
        assert_eq!(info.af_center, (3000, 2100));
        // Nonsense is not believed.
        assert!(LiveInfo::parse(&[0u8; 384], Some((1024, 682))).is_none());
        assert!(LiveInfo::parse(&[1, 2, 3], None).is_none());
    }

    #[test]
    fn live_frame_split() {
        let mut d = vec![0u8; 384];
        d.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xE0, 1, 2]);
        let f = LiveFrame::split(d).unwrap();
        assert_eq!(f.header.len(), 384);
        assert_eq!(&f.jpeg[..3], &[0xFF, 0xD8, 0xFF]);
        assert!(LiveFrame::split(vec![1, 2, 3]).is_err());
    }
}
