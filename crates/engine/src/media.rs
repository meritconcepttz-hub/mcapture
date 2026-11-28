//! Reading what a camera file holds: the largest embedded JPEG of a NEF,
//! and the EXIF shooting data.

use serde::{Deserialize, Serialize};

/// The best JPEG to look at for a file: the file itself for a JPEG, the
/// largest embedded preview for a NEF (or other TIFF-based raw).
pub fn preview_jpeg(data: &[u8]) -> Option<&[u8]> {
    if data.starts_with(&[0xFF, 0xD8]) {
        return Some(data);
    }
    if data.starts_with(b"II*\0") || data.starts_with(b"MM\0*") {
        if let Some(j) = tiff_largest_jpeg(data) {
            return Some(j);
        }
    }
    scan_largest_jpeg(data)
}

fn tiff_largest_jpeg(data: &[u8]) -> Option<&[u8]> {
    let le = data.starts_with(b"II");
    let u16_at = |o: usize| -> Option<u16> {
        let b = data.get(o..o + 2)?;
        Some(if le {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        })
    };
    let u32_at = |o: usize| -> Option<u32> {
        let b = data.get(o..o + 4)?;
        let a = [b[0], b[1], b[2], b[3]];
        Some(if le {
            u32::from_le_bytes(a)
        } else {
            u32::from_be_bytes(a)
        })
    };

    let mut best: Option<(usize, usize)> = None;
    let mut todo = vec![u32_at(4)? as usize];
    let mut seen = 0;
    while let Some(at) = todo.pop() {
        seen += 1;
        if at == 0 || seen > 32 {
            continue;
        }
        let Some(n) = u16_at(at) else { continue };
        let (mut off, mut len, mut strip, mut strip_len, mut compression) =
            (None, None, None, None, None);
        for i in 0..n as usize {
            let e = at + 2 + i * 12;
            let (Some(tag), Some(kind), Some(count)) = (u16_at(e), u16_at(e + 2), u32_at(e + 4))
            else {
                break;
            };
            let value = if kind == 3 && count == 1 {
                u16_at(e + 8).map(|v| v as u32)
            } else {
                u32_at(e + 8)
            };
            match tag {
                0x0201 => off = value,
                0x0202 => len = value,
                0x0103 => compression = value,
                0x0111 if count == 1 => strip = value,
                0x0117 if count == 1 => strip_len = value,
                0x014A => {
                    if count == 1 {
                        todo.extend(value.map(|v| v as usize));
                    } else if let Some(base) = u32_at(e + 8) {
                        for k in 0..count.min(8) as usize {
                            todo.extend(u32_at(base as usize + k * 4).map(|v| v as usize));
                        }
                    }
                }
                0x8769 => todo.extend(value.map(|v| v as usize)),
                _ => {}
            }
        }
        let mut consider = |o: Option<u32>, l: Option<u32>| {
            if let (Some(o), Some(l)) = (o, l) {
                let (o, l) = (o as usize, l as usize);
                if l > 0
                    && o + l <= data.len()
                    && data[o..].starts_with(&[0xFF, 0xD8])
                    && best.is_none_or(|(_, bl)| l > bl)
                {
                    best = Some((o, l));
                }
            }
        };
        consider(off, len);
        // Some raws keep a JPEG preview as a single strip with compression 6 or 7.
        if matches!(compression, Some(6) | Some(7)) {
            consider(strip, strip_len);
        }
        if let Some(next) = u32_at(at + 2 + n as usize * 12) {
            todo.push(next as usize);
        }
    }
    best.map(|(o, l)| &data[o..o + l])
}

/// Last resort: the largest SOI..EOI run in the file.
fn scan_largest_jpeg(data: &[u8]) -> Option<&[u8]> {
    let mut best: Option<&[u8]> = None;
    let mut i = 0;
    while i + 3 < data.len() {
        if data[i] == 0xFF && data[i + 1] == 0xD8 && data[i + 2] == 0xFF {
            let rest = &data[i..];
            if let Some(end) = rest.windows(2).rposition(|w| w == [0xFF, 0xD9]) {
                let cand = &rest[..end + 2];
                if best.is_none_or(|b| cand.len() > b.len()) {
                    best = Some(cand);
                }
                i += end + 2;
                continue;
            }
        }
        i += 1;
    }
    best.filter(|b| b.len() > 4096)
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Exif {
    pub camera: String,
    pub lens: String,
    pub shutter: String,
    pub aperture: String,
    pub iso: String,
    pub focal: String,
    pub ev: String,
    pub taken: String,
    pub width: u32,
    pub height: u32,
}

pub fn read_exif(data: &[u8]) -> Exif {
    let reader = exif::Reader::new();
    let parsed = if data.starts_with(&[0xFF, 0xD8]) {
        reader.read_from_container(&mut std::io::Cursor::new(data))
    } else {
        reader.read_raw(data.to_vec())
    };
    let Ok(x) = parsed else {
        return Exif::default();
    };
    let s = |tag| {
        x.get_field(tag, exif::In::PRIMARY)
            .map(|f| match &f.value {
                exif::Value::Ascii(v) => v
                    .first()
                    .map(|b| String::from_utf8_lossy(b).trim().to_string())
                    .unwrap_or_default(),
                _ => f.display_value().to_string(),
            })
            .unwrap_or_default()
    };
    let rational = |tag| -> Option<f64> {
        match &x.get_field(tag, exif::In::PRIMARY)?.value {
            exif::Value::Rational(v) => v.first().map(|r| r.to_f64()),
            exif::Value::SRational(v) => v.first().map(|r| r.to_f64()),
            _ => None,
        }
    };
    let uint = |tag| {
        x.get_field(tag, exif::In::PRIMARY)
            .and_then(|f| f.value.get_uint(0))
    };
    let make = s(exif::Tag::Make);
    let mut camera = s(exif::Tag::Model);
    if !make.is_empty()
        && !camera
            .to_uppercase()
            .starts_with(&make.split_whitespace().next().unwrap_or("").to_uppercase())
    {
        camera = format!(
            "{} {}",
            make.split_whitespace().next().unwrap_or(""),
            camera
        );
    }
    Exif {
        camera,
        lens: s(exif::Tag::LensModel),
        shutter: rational(exif::Tag::ExposureTime)
            .map(crate::props::seconds_text)
            .unwrap_or_default(),
        aperture: rational(exif::Tag::FNumber)
            .map(|f| {
                if f >= 10.0 || f.fract() < 0.05 {
                    format!("f/{f:.0}")
                } else {
                    format!("f/{f:.1}")
                }
            })
            .unwrap_or_default(),
        iso: uint(exif::Tag::PhotographicSensitivity)
            .map(|v| v.to_string())
            .unwrap_or_default(),
        focal: rational(exif::Tag::FocalLength)
            .map(|f| format!("{f:.0} mm"))
            .unwrap_or_default(),
        ev: rational(exif::Tag::ExposureBiasValue)
            .map(|e| {
                if e.abs() < 0.05 {
                    "0.0".into()
                } else {
                    format!("{e:+.1}")
                }
            })
            .unwrap_or_default(),
        taken: s(exif::Tag::DateTimeOriginal),
        width: uint(exif::Tag::PixelXDimension).unwrap_or(0),
        height: uint(exif::Tag::PixelYDimension).unwrap_or(0),
    }
}
