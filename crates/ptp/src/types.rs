//! PTP codes and datasets, with the Nikon vendor extensions mCapture uses.
//!
//! Nikon codes follow libgphoto2's camlibs/ptp2/ptp.h. The two pairing
//! operations (0x952B, 0x935A) are documented in libgphoto2 issue #1314,
//! worked out on a Nikon ZR.

use crate::codec::{Reader, Writer};
use crate::Error;

pub mod op {
    pub const GET_DEVICE_INFO: u16 = 0x1001;
    pub const OPEN_SESSION: u16 = 0x1002;
    pub const CLOSE_SESSION: u16 = 0x1003;
    pub const GET_STORAGE_IDS: u16 = 0x1004;
    pub const GET_OBJECT_HANDLES: u16 = 0x1007;
    pub const GET_OBJECT_INFO: u16 = 0x1008;
    pub const GET_OBJECT: u16 = 0x1009;
    pub const GET_THUMB: u16 = 0x100A;
    pub const DELETE_OBJECT: u16 = 0x100B;
    pub const GET_DEVICE_PROP_DESC: u16 = 0x1014;
    pub const GET_DEVICE_PROP_VALUE: u16 = 0x1015;
    pub const SET_DEVICE_PROP_VALUE: u16 = 0x1016;
    pub const GET_PARTIAL_OBJECT: u16 = 0x101B;

    pub const NIKON_CAPTURE_SDRAM: u16 = 0x90C0;
    pub const NIKON_AF_DRIVE: u16 = 0x90C1;
    pub const NIKON_DEL_IMAGE_SDRAM: u16 = 0x90C3;
    pub const NIKON_GET_LARGE_THUMB: u16 = 0x90C4;
    pub const NIKON_CHECK_EVENT: u16 = 0x90C7;
    pub const NIKON_DEVICE_READY: u16 = 0x90C8;
    pub const NIKON_START_LIVE_VIEW: u16 = 0x9201;
    pub const NIKON_END_LIVE_VIEW: u16 = 0x9202;
    pub const NIKON_GET_LIVE_VIEW_IMAGE: u16 = 0x9203;
    pub const NIKON_MF_DRIVE: u16 = 0x9204;
    pub const NIKON_CHANGE_AF_AREA: u16 = 0x9205;
    pub const NIKON_AF_DRIVE_CANCEL: u16 = 0x9206;
    pub const NIKON_CAPTURE_REC_IN_MEDIA: u16 = 0x9207;
    pub const NIKON_START_MOVIE_REC: u16 = 0x920A;
    pub const NIKON_END_MOVIE_REC: u16 = 0x920B;
    pub const NIKON_PAIRING_CONFIRM: u16 = 0x935A;
    pub const NIKON_PAIRING_CODE: u16 = 0x952B;
}

pub mod rc {
    pub const OK: u16 = 0x2001;
    pub const GENERAL_ERROR: u16 = 0x2002;
    pub const SESSION_NOT_OPEN: u16 = 0x2003;
    pub const OPERATION_NOT_SUPPORTED: u16 = 0x2005;
    pub const INVALID_OBJECT_HANDLE: u16 = 0x2009;
    pub const DEVICE_PROP_NOT_SUPPORTED: u16 = 0x200A;
    pub const ACCESS_DENIED: u16 = 0x200F;
    pub const DEVICE_BUSY: u16 = 0x2019;
    pub const INVALID_DEVICE_PROP_VALUE: u16 = 0x201C;
    pub const PARAMETER_NOT_SUPPORTED: u16 = 0x2006;
    pub const SESSION_ALREADY_OPEN: u16 = 0x201E;
    pub const NIKON_HARDWARE_ERROR: u16 = 0xA001;
    pub const NIKON_OUT_OF_FOCUS: u16 = 0xA002;
    pub const NIKON_INVALID_STATUS: u16 = 0xA004;
    pub const NIKON_NOT_LIVE_VIEW: u16 = 0xA00B;
    pub const NIKON_MF_DRIVE_STEP_END: u16 = 0xA00C;
    pub const NIKON_MF_DRIVE_STEP_INSUFFICIENT: u16 = 0xA00E;
    pub const NIKON_BUSY_D850: u16 = 0xA207;

    pub fn name(code: u16) -> &'static str {
        match code {
            OK => "OK",
            GENERAL_ERROR => "General error",
            SESSION_NOT_OPEN => "Session not open",
            OPERATION_NOT_SUPPORTED => "Operation not supported",
            PARAMETER_NOT_SUPPORTED => "Parameter not supported",
            INVALID_OBJECT_HANDLE => "Invalid object handle",
            DEVICE_PROP_NOT_SUPPORTED => "Property not supported",
            ACCESS_DENIED => "Access denied",
            DEVICE_BUSY => "Camera busy",
            INVALID_DEVICE_PROP_VALUE => "Invalid property value",
            SESSION_ALREADY_OPEN => "Session already open",
            NIKON_HARDWARE_ERROR => "Camera hardware error",
            NIKON_OUT_OF_FOCUS => "Could not focus",
            NIKON_INVALID_STATUS => "Camera not ready for that",
            NIKON_NOT_LIVE_VIEW => "Live view is off",
            NIKON_MF_DRIVE_STEP_END => "Focus at its limit",
            NIKON_MF_DRIVE_STEP_INSUFFICIENT => "Focus at its limit",
            NIKON_BUSY_D850 => "Camera busy",
            _ => "Camera error",
        }
    }
}

pub mod ev {
    pub const OBJECT_ADDED: u16 = 0x4002;
    pub const DEVICE_PROP_CHANGED: u16 = 0x4006;
    pub const DEVICE_INFO_CHANGED: u16 = 0x4008;
    pub const STORE_FULL: u16 = 0x400A;
    pub const CAPTURE_COMPLETE: u16 = 0x400D;
    pub const NIKON_OBJECT_ADDED_IN_SDRAM: u16 = 0xC101;
    pub const NIKON_CAPTURE_COMPLETE_REC_IN_SDRAM: u16 = 0xC102;
}

pub mod prop {
    pub const BATTERY_LEVEL: u16 = 0x5001;
    pub const IMAGE_SIZE: u16 = 0x5003;
    pub const COMPRESSION: u16 = 0x5004;
    pub const WHITE_BALANCE: u16 = 0x5005;
    pub const F_NUMBER: u16 = 0x5007;
    pub const FOCUS_MODE: u16 = 0x500A;
    pub const EXPOSURE_METERING: u16 = 0x500B;
    pub const EXPOSURE_TIME: u16 = 0x500D;
    pub const EXPOSURE_PROGRAM: u16 = 0x500E;
    pub const ISO: u16 = 0x500F;
    pub const EXPOSURE_BIAS: u16 = 0x5010;
    pub const STILL_CAPTURE_MODE: u16 = 0x5013;
    pub const NIKON_SHUTTER_SPEED: u16 = 0xD100;
    pub const NIKON_RECORDING_MEDIA: u16 = 0xD10B;
    pub const NIKON_LIVE_VIEW_STATUS: u16 = 0xD1A2;
    pub const NIKON_LIVE_VIEW_ZOOM: u16 = 0xD1A3;
}

/// PTP data type codes.
pub mod dt {
    pub const UNDEF: u16 = 0x0000;
    pub const I8: u16 = 0x0001;
    pub const U8: u16 = 0x0002;
    pub const I16: u16 = 0x0003;
    pub const U16: u16 = 0x0004;
    pub const I32: u16 = 0x0005;
    pub const U32: u16 = 0x0006;
    pub const I64: u16 = 0x0007;
    pub const U64: u16 = 0x0008;
    pub const STR: u16 = 0xFFFF;
}

pub const NIKON_SDRAM_HANDLE: u32 = 0xFFFF0001;

#[derive(Debug, Clone, PartialEq)]
pub enum PropValue {
    I8(i8),
    U8(u8),
    I16(i16),
    U16(u16),
    I32(i32),
    U32(u32),
    I64(i64),
    U64(u64),
    Str(String),
}

impl PropValue {
    pub fn read(r: &mut Reader, datatype: u16) -> Result<Self, Error> {
        Ok(match datatype {
            dt::I8 => PropValue::I8(r.i8()?),
            dt::U8 => PropValue::U8(r.u8()?),
            dt::I16 => PropValue::I16(r.i16()?),
            dt::U16 => PropValue::U16(r.u16()?),
            dt::I32 => PropValue::I32(r.i32()?),
            dt::U32 => PropValue::U32(r.u32()?),
            dt::I64 => PropValue::I64(r.u64()? as i64),
            dt::U64 => PropValue::U64(r.u64()?),
            dt::STR => PropValue::Str(r.string()?),
            other => return Err(Error::Malformed(format!("unsupported data type 0x{other:04x}"))),
        })
    }

    pub fn write(&self, w: &mut Writer) {
        match self {
            PropValue::I8(v) => {
                w.u8(*v as u8);
            }
            PropValue::U8(v) => {
                w.u8(*v);
            }
            PropValue::I16(v) => {
                w.u16(*v as u16);
            }
            PropValue::U16(v) => {
                w.u16(*v);
            }
            PropValue::I32(v) => {
                w.u32(*v as u32);
            }
            PropValue::U32(v) => {
                w.u32(*v);
            }
            PropValue::I64(v) => {
                w.u64(*v as u64);
            }
            PropValue::U64(v) => {
                w.u64(*v);
            }
            PropValue::Str(s) => {
                w.string(s);
            }
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new();
        self.write(&mut w);
        w.finish()
    }

    pub fn datatype(&self) -> u16 {
        match self {
            PropValue::I8(_) => dt::I8,
            PropValue::U8(_) => dt::U8,
            PropValue::I16(_) => dt::I16,
            PropValue::U16(_) => dt::U16,
            PropValue::I32(_) => dt::I32,
            PropValue::U32(_) => dt::U32,
            PropValue::I64(_) => dt::I64,
            PropValue::U64(_) => dt::U64,
            PropValue::Str(_) => dt::STR,
        }
    }

    /// The value as a number, for the integer types.
    pub fn as_i64(&self) -> Option<i64> {
        Some(match self {
            PropValue::I8(v) => *v as i64,
            PropValue::U8(v) => *v as i64,
            PropValue::I16(v) => *v as i64,
            PropValue::U16(v) => *v as i64,
            PropValue::I32(v) => *v as i64,
            PropValue::U32(v) => *v as i64,
            PropValue::I64(v) => *v,
            PropValue::U64(v) => *v as i64,
            PropValue::Str(_) => return None,
        })
    }

    /// Build a value of the given data type from a number.
    pub fn from_i64(datatype: u16, v: i64) -> Option<Self> {
        Some(match datatype {
            dt::I8 => PropValue::I8(v as i8),
            dt::U8 => PropValue::U8(v as u8),
            dt::I16 => PropValue::I16(v as i16),
            dt::U16 => PropValue::U16(v as u16),
            dt::I32 => PropValue::I32(v as i32),
            dt::U32 => PropValue::U32(v as u32),
            dt::I64 => PropValue::I64(v),
            dt::U64 => PropValue::U64(v as u64),
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PropForm {
    None,
    Range { min: PropValue, max: PropValue, step: PropValue },
    Enum(Vec<PropValue>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PropDesc {
    pub code: u16,
    pub datatype: u16,
    pub writable: bool,
    pub factory: PropValue,
    pub current: PropValue,
    pub form: PropForm,
}

impl PropDesc {
    pub fn parse(data: &[u8]) -> Result<Self, Error> {
        let mut r = Reader::new(data);
        let code = r.u16()?;
        let datatype = r.u16()?;
        let writable = r.u8()? == 1;
        let factory = PropValue::read(&mut r, datatype)?;
        let current = PropValue::read(&mut r, datatype)?;
        let form = match r.u8()? {
            1 => PropForm::Range {
                min: PropValue::read(&mut r, datatype)?,
                max: PropValue::read(&mut r, datatype)?,
                step: PropValue::read(&mut r, datatype)?,
            },
            2 => {
                let n = r.u16()? as usize;
                PropForm::Enum((0..n).map(|_| PropValue::read(&mut r, datatype)).collect::<Result<_, _>>()?)
            }
            _ => PropForm::None,
        };
        Ok(Self { code, datatype, writable, factory, current, form })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.u16(self.code).u16(self.datatype).u8(self.writable as u8);
        self.factory.write(&mut w);
        self.current.write(&mut w);
        match &self.form {
            PropForm::None => {
                w.u8(0);
            }
            PropForm::Range { min, max, step } => {
                w.u8(1);
                min.write(&mut w);
                max.write(&mut w);
                step.write(&mut w);
            }
            PropForm::Enum(values) => {
                w.u8(2).u16(values.len() as u16);
                for v in values {
                    v.write(&mut w);
                }
            }
        }
        w.finish()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeviceInfo {
    pub standard_version: u16,
    pub vendor_extension_id: u32,
    pub vendor_extension_version: u16,
    pub vendor_extension_desc: String,
    pub functional_mode: u16,
    pub operations: Vec<u16>,
    pub events: Vec<u16>,
    pub properties: Vec<u16>,
    pub capture_formats: Vec<u16>,
    pub image_formats: Vec<u16>,
    pub manufacturer: String,
    pub model: String,
    pub device_version: String,
    pub serial_number: String,
}

impl DeviceInfo {
    pub fn parse(data: &[u8]) -> Result<Self, Error> {
        let mut r = Reader::new(data);
        Ok(Self {
            standard_version: r.u16()?,
            vendor_extension_id: r.u32()?,
            vendor_extension_version: r.u16()?,
            vendor_extension_desc: r.string()?,
            functional_mode: r.u16()?,
            operations: r.u16_array()?,
            events: r.u16_array()?,
            properties: r.u16_array()?,
            capture_formats: r.u16_array()?,
            image_formats: r.u16_array()?,
            manufacturer: r.string()?,
            model: r.string()?,
            device_version: r.string()?,
            serial_number: r.string()?,
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.u16(self.standard_version)
            .u32(self.vendor_extension_id)
            .u16(self.vendor_extension_version)
            .string(&self.vendor_extension_desc)
            .u16(self.functional_mode)
            .u16_array(&self.operations)
            .u16_array(&self.events)
            .u16_array(&self.properties)
            .u16_array(&self.capture_formats)
            .u16_array(&self.image_formats)
            .string(&self.manufacturer)
            .string(&self.model)
            .string(&self.device_version)
            .string(&self.serial_number);
        w.finish()
    }

    pub fn supports(&self, opcode: u16) -> bool {
        self.operations.contains(&opcode)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ObjectInfo {
    pub storage_id: u32,
    pub format: u16,
    pub protection: u16,
    pub compressed_size: u32,
    pub thumb_format: u16,
    pub thumb_size: u32,
    pub thumb_width: u32,
    pub thumb_height: u32,
    pub width: u32,
    pub height: u32,
    pub bit_depth: u32,
    pub parent: u32,
    pub association_type: u16,
    pub association_desc: u32,
    pub sequence: u32,
    pub filename: String,
    pub capture_date: String,
    pub modification_date: String,
    pub keywords: String,
}

impl ObjectInfo {
    pub fn parse(data: &[u8]) -> Result<Self, Error> {
        let mut r = Reader::new(data);
        Ok(Self {
            storage_id: r.u32()?,
            format: r.u16()?,
            protection: r.u16()?,
            compressed_size: r.u32()?,
            thumb_format: r.u16()?,
            thumb_size: r.u32()?,
            thumb_width: r.u32()?,
            thumb_height: r.u32()?,
            width: r.u32()?,
            height: r.u32()?,
            bit_depth: r.u32()?,
            parent: r.u32()?,
            association_type: r.u16()?,
            association_desc: r.u32()?,
            sequence: r.u32()?,
            filename: r.string()?,
            capture_date: r.string().unwrap_or_default(),
            modification_date: r.string().unwrap_or_default(),
            keywords: r.string().unwrap_or_default(),
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.u32(self.storage_id)
            .u16(self.format)
            .u16(self.protection)
            .u32(self.compressed_size)
            .u16(self.thumb_format)
            .u32(self.thumb_size)
            .u32(self.thumb_width)
            .u32(self.thumb_height)
            .u32(self.width)
            .u32(self.height)
            .u32(self.bit_depth)
            .u32(self.parent)
            .u16(self.association_type)
            .u32(self.association_desc)
            .u32(self.sequence)
            .string(&self.filename)
            .string(&self.capture_date)
            .string(&self.modification_date)
            .string(&self.keywords);
        w.finish()
    }
}

/// One event, from the PTP/IP event channel or from Nikon's CheckEvent list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub code: u16,
    pub param: u32,
}

/// Nikon CheckEvent (0x90C7) data: u16 count, then (u16 code, u32 param) pairs.
pub fn parse_nikon_events(data: &[u8]) -> Result<Vec<Event>, Error> {
    let mut r = Reader::new(data);
    if r.remaining() < 2 {
        return Ok(vec![]);
    }
    let n = r.u16()? as usize;
    (0..n).map(|_| Ok(Event { code: r.u16()?, param: r.u32()? })).collect()
}

pub fn encode_nikon_events(events: &[Event]) -> Vec<u8> {
    let mut w = Writer::new();
    w.u16(events.len() as u16);
    for e in events {
        w.u16(e.code).u32(e.param);
    }
    w.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prop_desc_roundtrip_enum() {
        let d = PropDesc {
            code: prop::ISO,
            datatype: dt::U16,
            writable: true,
            factory: PropValue::U16(100),
            current: PropValue::U16(400),
            form: PropForm::Enum(vec![PropValue::U16(64), PropValue::U16(100), PropValue::U16(400)]),
        };
        assert_eq!(PropDesc::parse(&d.encode()).unwrap(), d);
    }

    #[test]
    fn prop_desc_roundtrip_range_string() {
        let d = PropDesc {
            code: prop::EXPOSURE_BIAS,
            datatype: dt::I16,
            writable: true,
            factory: PropValue::I16(0),
            current: PropValue::I16(-1000),
            form: PropForm::Range { min: PropValue::I16(-5000), max: PropValue::I16(5000), step: PropValue::I16(333) },
        };
        assert_eq!(PropDesc::parse(&d.encode()).unwrap(), d);
        let s = PropDesc {
            code: prop::IMAGE_SIZE,
            datatype: dt::STR,
            writable: false,
            factory: PropValue::Str("8256x5504".into()),
            current: PropValue::Str("8256x5504".into()),
            form: PropForm::None,
        };
        assert_eq!(PropDesc::parse(&s.encode()).unwrap(), s);
    }

    #[test]
    fn device_info_roundtrip() {
        let d = DeviceInfo {
            standard_version: 100,
            vendor_extension_id: 0xA,
            model: "Z 7_2".into(),
            manufacturer: "Nikon Corporation".into(),
            operations: vec![op::GET_DEVICE_INFO, op::NIKON_START_LIVE_VIEW],
            ..Default::default()
        };
        assert_eq!(DeviceInfo::parse(&d.encode()).unwrap(), d);
    }

    #[test]
    fn nikon_events() {
        let e = vec![Event { code: ev::OBJECT_ADDED, param: 0xFFFF0001 }, Event { code: ev::DEVICE_PROP_CHANGED, param: 0x500F }];
        assert_eq!(parse_nikon_events(&encode_nikon_events(&e)).unwrap(), e);
        assert_eq!(parse_nikon_events(&[]).unwrap(), vec![]);
    }
}
