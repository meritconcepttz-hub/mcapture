//! A small little-endian TIFF writer: enough for the simulator to make
//! EXIF blocks and NEF-shaped files with an embedded JPEG preview.

#[derive(Clone)]
pub enum Value {
    Ascii(String),
    Short(Vec<u16>),
    Long(Vec<u32>),
    Rational(Vec<(u32, u32)>),
    SRational(Vec<(i32, i32)>),
    Undefined(Vec<u8>),
    /// A pointer to a child IFD (ExifIFD 0x8769, SubIFDs 0x014A).
    Ifds(Vec<Ifd>),
    /// Data placed elsewhere in the file; the entry holds its offset. Used
    /// with a separate length entry (0x0201 + 0x0202).
    Blob(Vec<u8>),
}

#[derive(Clone, Default)]
pub struct Ifd {
    pub entries: Vec<(u16, Value)>,
}

impl Ifd {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn add(mut self, tag: u16, v: Value) -> Self {
        self.entries.push((tag, v));
        self
    }
    /// An embedded JPEG: JPEGInterchangeFormat and its length.
    pub fn jpeg(self, jpeg: Vec<u8>) -> Self {
        let n = jpeg.len() as u32;
        self.add(0x0201, Value::Blob(jpeg)).add(0x0202, Value::Long(vec![n]))
    }
}

/// A whole TIFF file: header, then IFD0 (chained to `next` IFDs, as IFD1).
pub fn build(ifd0: &Ifd, next: &[Ifd]) -> Vec<u8> {
    let mut out = b"II*\0".to_vec();
    out.extend_from_slice(&8u32.to_le_bytes());
    let mut chain = vec![ifd0.clone()];
    chain.extend_from_slice(next);
    write_chain(&mut out, &chain);
    out
}

fn write_chain(out: &mut Vec<u8>, chain: &[Ifd]) -> u32 {
    let mut first = 0;
    let mut prev_next_at: Option<usize> = None;
    for (i, ifd) in chain.iter().enumerate() {
        let (at, next_at) = write_ifd(out, ifd);
        if i == 0 {
            first = at;
        }
        if let Some(p) = prev_next_at {
            out[p..p + 4].copy_from_slice(&at.to_le_bytes());
        }
        prev_next_at = Some(next_at);
    }
    first
}

fn align(out: &mut Vec<u8>) {
    if out.len() % 2 == 1 {
        out.push(0);
    }
}

/// Write one IFD at the end of `out`; returns (its offset, offset of its next-IFD field).
fn write_ifd(out: &mut Vec<u8>, ifd: &Ifd) -> (u32, usize) {
    align(out);
    let mut entries = ifd.entries.clone();
    entries.sort_by_key(|(t, _)| *t);
    let at = out.len();
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    let table = out.len();
    out.resize(table + entries.len() * 12, 0);
    let next_at = out.len();
    out.extend_from_slice(&0u32.to_le_bytes());

    for (i, (tag, v)) in entries.iter().enumerate() {
        let (kind, count, bytes): (u16, u32, Vec<u8>) = match v {
            Value::Ascii(s) => {
                let mut b = s.as_bytes().to_vec();
                b.push(0);
                (2, b.len() as u32, b)
            }
            Value::Short(v) => (3, v.len() as u32, v.iter().flat_map(|x| x.to_le_bytes()).collect()),
            Value::Long(v) => (4, v.len() as u32, v.iter().flat_map(|x| x.to_le_bytes()).collect()),
            Value::Rational(v) => (
                5,
                v.len() as u32,
                v.iter().flat_map(|(a, b)| a.to_le_bytes().into_iter().chain(b.to_le_bytes())).collect(),
            ),
            Value::SRational(v) => (
                10,
                v.len() as u32,
                v.iter().flat_map(|(a, b)| a.to_le_bytes().into_iter().chain(b.to_le_bytes())).collect(),
            ),
            Value::Undefined(b) => (7, b.len() as u32, b.clone()),
            Value::Ifds(children) => {
                let offs: Vec<u32> = children.iter().map(|c| write_chain(out, std::slice::from_ref(c))).collect();
                (4, offs.len() as u32, offs.iter().flat_map(|x| x.to_le_bytes()).collect())
            }
            Value::Blob(data) => {
                align(out);
                let off = out.len() as u32;
                out.extend_from_slice(data);
                (4, 1, off.to_le_bytes().to_vec())
            }
        };
        let mut field = [0u8; 4];
        if bytes.len() <= 4 {
            field[..bytes.len()].copy_from_slice(&bytes);
        } else {
            align(out);
            let off = out.len() as u32;
            out.extend_from_slice(&bytes);
            field = off.to_le_bytes();
        }
        let e = table + i * 12;
        out[e..e + 2].copy_from_slice(&tag.to_le_bytes());
        out[e + 2..e + 4].copy_from_slice(&kind.to_le_bytes());
        out[e + 4..e + 8].copy_from_slice(&count.to_le_bytes());
        out[e + 8..e + 12].copy_from_slice(&field);
    }
    (at as u32, next_at)
}

/// Insert an EXIF APP1 segment (made from `tiff`) right after a JPEG's SOI marker.
pub fn jpeg_with_exif(jpeg: &[u8], tiff: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(jpeg.len() + tiff.len() + 16);
    out.extend_from_slice(&jpeg[..2]);
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&((tiff.len() + 8) as u16).to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(tiff);
    out.extend_from_slice(&jpeg[2..]);
    out
}
