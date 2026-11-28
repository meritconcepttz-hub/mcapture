//! The camera settings mCapture shows, and how their values read.

use ptp::types::{PropDesc, PropForm, PropValue, prop};
use serde::Serialize;
use serde_json::{Value, json};

pub struct Control {
    pub code: u16,
    pub key: &'static str,
    pub label: &'static str,
}

/// In the order the panel lists them.
pub const CONTROLS: &[Control] = &[
    Control {
        code: prop::EXPOSURE_PROGRAM,
        key: "mode",
        label: "Mode",
    },
    Control {
        code: prop::NIKON_SHUTTER_SPEED,
        key: "shutter",
        label: "Shutter",
    },
    Control {
        code: prop::EXPOSURE_TIME,
        key: "shutter",
        label: "Shutter",
    },
    Control {
        code: prop::F_NUMBER,
        key: "aperture",
        label: "Aperture",
    },
    Control {
        code: prop::ISO,
        key: "iso",
        label: "ISO",
    },
    Control {
        code: prop::EXPOSURE_BIAS,
        key: "ev",
        label: "Exposure comp.",
    },
    Control {
        code: prop::WHITE_BALANCE,
        key: "wb",
        label: "White balance",
    },
    Control {
        code: prop::FOCUS_MODE,
        key: "focus",
        label: "Focus mode",
    },
    Control {
        code: prop::EXPOSURE_METERING,
        key: "metering",
        label: "Metering",
    },
    Control {
        code: prop::STILL_CAPTURE_MODE,
        key: "drive",
        label: "Release mode",
    },
    Control {
        code: prop::COMPRESSION,
        key: "quality",
        label: "Image quality",
    },
    Control {
        code: prop::IMAGE_SIZE,
        key: "size",
        label: "Image size",
    },
    Control {
        code: prop::NIKON_RECORDING_MEDIA,
        key: "media",
        label: "Save to",
    },
    Control {
        code: prop::BATTERY_LEVEL,
        key: "battery",
        label: "Battery",
    },
];

#[derive(Serialize, Clone, Debug)]
pub struct Opt {
    pub value: Value,
    pub text: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct PropView {
    pub key: &'static str,
    pub code: u16,
    pub label: &'static str,
    pub value: Value,
    pub text: String,
    pub writable: bool,
    pub options: Vec<Opt>,
}

pub fn raw(v: &PropValue) -> Value {
    match v {
        PropValue::Str(s) => json!(s),
        other => json!(other.as_i64().unwrap_or(0)),
    }
}

pub fn view(c: &Control, d: &PropDesc) -> PropView {
    let options = match &d.form {
        PropForm::Enum(values) => values
            .iter()
            .map(|v| Opt {
                value: raw(v),
                text: text(d.code, v),
            })
            .collect(),
        PropForm::Range { min, max, step } => {
            let (a, b, s) = (
                min.as_i64().unwrap_or(0),
                max.as_i64().unwrap_or(0),
                step.as_i64().unwrap_or(1).max(1),
            );
            if (b - a) / s <= 200 && c.code != prop::BATTERY_LEVEL {
                (0..=((b - a) / s))
                    .filter_map(|i| PropValue::from_i64(d.datatype, a + i * s))
                    .map(|v| Opt {
                        value: raw(&v),
                        text: text(d.code, &v),
                    })
                    .collect()
            } else {
                vec![]
            }
        }
        PropForm::None => vec![],
    };
    PropView {
        key: c.key,
        code: d.code,
        label: c.label,
        value: raw(&d.current),
        text: text(d.code, &d.current),
        writable: d.writable,
        options,
    }
}

/// Make a property value from what the interface sent.
pub fn parse(d: &PropDesc, v: &Value) -> Option<PropValue> {
    match v {
        Value::String(s) if d.datatype == ptp::types::dt::STR => Some(PropValue::Str(s.clone())),
        Value::Number(n) => PropValue::from_i64(d.datatype, n.as_i64()?),
        _ => None,
    }
}

pub fn text(code: u16, v: &PropValue) -> String {
    let n = v.as_i64().unwrap_or(0);
    match code {
        prop::F_NUMBER => {
            let f = n as f64 / 100.0;
            if f >= 10.0 || (f.fract()).abs() < 0.05 {
                format!("f/{:.0}", f)
            } else {
                format!("f/{:.1}", f)
            }
        }
        prop::NIKON_SHUTTER_SPEED => match n as u32 {
            0xFFFF_FFFF => "Bulb".into(),
            0xFFFF_FFFD => "Time".into(),
            0xFFFF_FFFE => "x200".into(),
            x => seconds_text((x >> 16) as f64 / (x & 0xFFFF).max(1) as f64),
        },
        prop::EXPOSURE_TIME => match n as u32 {
            0xFFFF_FFFF => "Bulb".into(),
            0xFFFF_FFFD => "Time".into(),
            x => seconds_text(x as f64 / 10000.0),
        },
        prop::ISO => format!("{n}"),
        prop::EXPOSURE_BIAS => {
            let ev = n as f64 / 1000.0;
            if ev.abs() < 0.05 {
                "0.0".into()
            } else {
                format!("{:+.1}", ev)
            }
        }
        prop::WHITE_BALANCE => match n {
            1 => "Manual",
            2 => "Auto",
            3 => "One-push auto",
            4 => "Daylight",
            5 => "Fluorescent",
            6 => "Incandescent",
            7 => "Flash",
            0x8010 => "Cloudy",
            0x8011 => "Shade",
            0x8012 => "Kelvin",
            0x8013 => "Preset manual",
            0x8016 => "Natural light auto",
            _ => return format!("WB {n:#x}"),
        }
        .into(),
        prop::FOCUS_MODE => match n {
            1 => "Manual (MF)",
            2 => "Auto",
            0x8010 => "Single (AF-S)",
            0x8011 => "Continuous (AF-C)",
            0x8012 => "Auto (AF-A)",
            0x8013 => "Full-time (AF-F)",
            _ => return format!("{n:#x}"),
        }
        .into(),
        prop::EXPOSURE_METERING => match n {
            2 => "Centre-weighted",
            3 => "Matrix",
            4 => "Spot",
            0x8010 => "Highlight-weighted",
            _ => return format!("{n:#x}"),
        }
        .into(),
        prop::EXPOSURE_PROGRAM => match n {
            1 => "M",
            2 => "P",
            3 => "A",
            4 => "S",
            0x8010 => "Auto",
            0x8011 => "Portrait",
            0x8012 => "Landscape",
            0x8016 => "Flash off",
            _ => return format!("{n:#x}"),
        }
        .into(),
        prop::STILL_CAPTURE_MODE => match n {
            1 => "Single frame",
            2 => "Continuous H",
            3 => "Timelapse",
            0x8010 => "Continuous L",
            0x8011 => "Self-timer",
            0x8012 => "Mirror up",
            0x8013 => "Quiet",
            _ => return format!("{n:#x}"),
        }
        .into(),
        prop::COMPRESSION => match n {
            0 => "JPEG Basic",
            1 => "JPEG Normal",
            2 => "JPEG Fine",
            3 => "TIFF",
            4 => "RAW",
            5 => "RAW + JPEG Basic",
            6 => "RAW + JPEG Normal",
            7 => "RAW + JPEG Fine",
            8 => "JPEG Basic*",
            9 => "JPEG Normal*",
            10 => "JPEG Fine*",
            _ => return format!("Quality {n}"),
        }
        .into(),
        prop::NIKON_RECORDING_MEDIA => match n {
            0 => "Card and this device",
            1 => "This device only",
            _ => return format!("{n}"),
        }
        .into(),
        prop::BATTERY_LEVEL => format!("{n}%"),
        _ => match v {
            PropValue::Str(s) => s.replace('x', " × "),
            _ => format!("{n}"),
        },
    }
}

pub fn seconds_text(s: f64) -> String {
    if s <= 0.0 {
        return "—".into();
    }
    if s >= 0.3 {
        let r = (s * 10.0).round() / 10.0;
        if (r.fract()).abs() < 0.05 {
            format!("{:.0}\"", r)
        } else {
            format!("{:.1}\"", r)
        }
    } else {
        format!("1/{}", nice_denominator(1.0 / s))
    }
}

/// Snap 1/x to the shutter speed a camera would print (1/125, not 1/128).
fn nice_denominator(x: f64) -> u32 {
    const STD: [u32; 34] = [
        3, 4, 5, 6, 8, 10, 13, 15, 20, 25, 30, 40, 50, 60, 80, 100, 125, 160, 200, 250, 320, 400,
        500, 640, 800, 1000, 1250, 1600, 2000, 2500, 3200, 4000, 5000, 6400,
    ];
    let mut best = x.round() as u32;
    let mut err = f64::MAX;
    for d in STD.iter().copied().chain([8000]) {
        let e = ((d as f64) / x).ln().abs();
        if e < err {
            err = e;
            best = d;
        }
    }
    if err < 0.25 { best } else { x.round() as u32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_read_like_the_camera() {
        assert_eq!(text(prop::F_NUMBER, &PropValue::U16(560)), "f/5.6");
        assert_eq!(text(prop::F_NUMBER, &PropValue::U16(1100)), "f/11");
        assert_eq!(text(prop::F_NUMBER, &PropValue::U16(800)), "f/8");
        assert_eq!(
            text(prop::NIKON_SHUTTER_SPEED, &PropValue::U32((1 << 16) | 125)),
            "1/125"
        );
        assert_eq!(
            text(prop::NIKON_SHUTTER_SPEED, &PropValue::U32((25 << 16) | 10)),
            "2.5\""
        );
        assert_eq!(
            text(prop::NIKON_SHUTTER_SPEED, &PropValue::U32(0xFFFF_FFFF)),
            "Bulb"
        );
        assert_eq!(text(prop::EXPOSURE_TIME, &PropValue::U32(80)), "1/125");
        assert_eq!(text(prop::EXPOSURE_TIME, &PropValue::U32(1)), "1/8000");
        assert_eq!(text(prop::EXPOSURE_BIAS, &PropValue::I16(-667)), "-0.7");
        assert_eq!(text(prop::EXPOSURE_BIAS, &PropValue::I16(0)), "0.0");
        assert_eq!(
            text(prop::COMPRESSION, &PropValue::U8(7)),
            "RAW + JPEG Fine"
        );
    }
}
