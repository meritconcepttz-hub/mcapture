//! Where shots go: one folder per project, files named by a template,
//! previews and the shot list kept beside them in `.mcapture/`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::analysis::{self, Analysis};
use crate::media::{self, Exif};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// This computer's PTP/IP identity. It must never change: Nikon bodies
    /// pair with it.
    pub guid: String,
    /// Cameras (by their GUID) that have completed PIN pairing with us.
    pub paired: Vec<String>,
    pub last_host: String,
    pub project: String,
    /// {project}, {seq}, {camera} (the camera's own name), {date}.
    pub naming: String,
    /// Seconds a new shot stays on screen before live view returns; 0 holds it.
    pub review_seconds: u32,
    pub autofocus_on_capture: bool,
    /// Also copy each original here (a folder Lightroom Auto Import watches).
    pub lightroom_folder: String,
    /// Write .xmp sidecars with ratings and labels beside raw files.
    pub write_xmp: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            guid: String::new(),
            paired: vec![],
            last_host: String::new(),
            project: "Untitled shoot".into(),
            naming: "{project}_{seq}".into(),
            review_seconds: 3,
            autofocus_on_capture: true,
            lightroom_folder: String::new(),
            write_xmp: true,
        }
    }
}

impl Settings {
    pub fn guid_bytes(&self) -> [u8; 16] {
        let mut g = [0u8; 16];
        let hex: Vec<u8> = (0..self.guid.len() / 2)
            .filter_map(|i| u8::from_str_radix(&self.guid[i * 2..i * 2 + 2], 16).ok())
            .collect();
        g[..hex.len().min(16)].copy_from_slice(&hex[..hex.len().min(16)]);
        g
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[derive(Serialize, Clone, Debug)]
pub struct ProjectInfo {
    pub name: String,
    pub count: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ShotFile {
    pub name: String,
    pub kind: String,
    pub size: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Shot {
    pub id: String,
    pub seq: u32,
    /// The file name without extension.
    pub name: String,
    /// The camera's own name for it (DSC_1234), which pairs RAW and JPEG.
    pub camera_name: String,
    pub files: Vec<ShotFile>,
    pub arrived: String,
    pub exif: Exif,
    pub analysis: Option<Analysis>,
    /// Focus point at capture, as a fraction of the frame.
    pub af: (f32, f32),
    pub rating: u8,
    /// 1 pick, -1 reject, 0 neither.
    pub pick: i8,
    pub label: String,
    pub note: String,
    /// "incoming", "ready" or "error".
    pub status: String,
    pub has_preview: bool,
    pub preview_w: u32,
    pub preview_h: u32,
    /// Bumped when the preview changes, to defeat caches.
    pub ver: u32,
    pub tag: String,
}

pub struct Store {
    pub root: PathBuf,
    pub data: PathBuf,
    pub settings: Settings,
    pub shots: Vec<Shot>,
    pub dir: PathBuf,
}

fn safe(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_.()&".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    let s = s.trim().trim_matches('.').to_string();
    if s.is_empty() {
        "Untitled shoot".into()
    } else {
        s
    }
}

impl Store {
    pub fn open(root: PathBuf, data: PathBuf) -> std::io::Result<Self> {
        std::fs::create_dir_all(&root)?;
        std::fs::create_dir_all(&data)?;
        let mut settings: Settings = std::fs::read(data.join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if settings.guid.len() != 32 {
            settings.guid = hex(uuid::Uuid::new_v4().as_bytes());
        }
        let mut s = Self {
            dir: PathBuf::new(),
            root,
            data,
            settings,
            shots: vec![],
        };
        s.save_settings();
        let project = s.settings.project.clone();
        s.set_project(&project)?;
        Ok(s)
    }

    pub fn save_settings(&self) {
        if let Ok(b) = serde_json::to_vec_pretty(&self.settings) {
            let _ = std::fs::write(self.data.join("settings.json"), b);
        }
    }

    pub fn set_project(&mut self, name: &str) -> std::io::Result<()> {
        let name = safe(name);
        self.dir = self.root.join(&name);
        std::fs::create_dir_all(self.dir.join(".mcapture/previews"))?;
        std::fs::create_dir_all(self.dir.join(".mcapture/thumbs"))?;
        self.shots = std::fs::read(self.dir.join(".mcapture/shots.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        for s in &mut self.shots {
            if s.status == "incoming" {
                s.status = "error".into();
            }
        }
        self.settings.project = name;
        self.save_settings();
        Ok(())
    }

    /// Every project, newest first, with how many shots it holds.
    pub fn projects(&self) -> Vec<ProjectInfo> {
        let mut v: Vec<(std::time::SystemTime, ProjectInfo)> = std::fs::read_dir(&self.root)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| e.path().join(".mcapture").is_dir())
                    .map(|e| {
                        let index = e.path().join(".mcapture/shots.json");
                        let when = std::fs::metadata(&index)
                            .and_then(|m| m.modified())
                            .or_else(|_| e.metadata().and_then(|m| m.modified()))
                            .unwrap_or(std::time::UNIX_EPOCH);
                        let count = std::fs::read(&index)
                            .ok()
                            .and_then(|b| serde_json::from_slice::<Vec<serde_json::Value>>(&b).ok())
                            .map(|v| v.len())
                            .unwrap_or(0);
                        (
                            when,
                            ProjectInfo {
                                name: e.file_name().to_string_lossy().to_string(),
                                count,
                            },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by(|a, b| b.0.cmp(&a.0));
        v.into_iter().map(|(_, p)| p).collect()
    }

    pub fn save_index(&self) {
        if let Ok(b) = serde_json::to_vec(&self.shots) {
            let tmp = self.dir.join(".mcapture/shots.json.tmp");
            if std::fs::write(&tmp, b).is_ok() {
                let _ = std::fs::rename(tmp, self.dir.join(".mcapture/shots.json"));
            }
        }
    }

    pub fn preview_path(&self, id: &str) -> PathBuf {
        self.dir
            .join(".mcapture/previews")
            .join(format!("{id}.jpg"))
    }
    pub fn thumb_path(&self, id: &str) -> PathBuf {
        self.dir.join(".mcapture/thumbs").join(format!("{id}.jpg"))
    }
    pub fn file_path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub fn get(&self, id: &str) -> Option<&Shot> {
        self.shots.iter().find(|s| s.id == id)
    }
    pub fn get_mut(&mut self, id: &str) -> Option<&mut Shot> {
        self.shots.iter_mut().find(|s| s.id == id)
    }

    /// A shot for a file that is starting to arrive. A JPEG that follows its
    /// NEF (same camera name) joins the same shot.
    pub fn begin(&mut self, camera_file: &str) -> Shot {
        let stem = camera_file
            .rsplit_once('.')
            .map(|(s, _)| s)
            .unwrap_or(camera_file)
            .to_string();
        if let Some(s) = self
            .shots
            .iter()
            .rev()
            .take(4)
            .find(|s| s.camera_name == stem && !stem.is_empty())
        {
            return s.clone();
        }
        let seq = self.shots.iter().map(|s| s.seq).max().unwrap_or(0) + 1;
        let now = chrono::Local::now();
        let name = self
            .settings
            .naming
            .replace("{project}", &self.settings.project.replace(' ', "-"))
            .replace("{seq}", &format!("{seq:04}"))
            .replace("{camera}", &stem)
            .replace("{date}", &now.format("%Y%m%d").to_string());
        let shot = Shot {
            id: uuid::Uuid::new_v4().simple().to_string()[..12].to_string(),
            seq,
            name: safe(&name),
            camera_name: stem,
            arrived: now.to_rfc3339(),
            status: "incoming".into(),
            af: (0.5, 0.5),
            ..Default::default()
        };
        self.shots.push(shot.clone());
        shot
    }

    pub fn put(&mut self, shot: Shot) {
        if let Some(s) = self.get_mut(&shot.id) {
            *s = shot;
        } else {
            self.shots.push(shot);
        }
        self.save_index();
    }
}

/// What saving one file produced (done off the async threads).
pub struct Saved {
    pub file: ShotFile,
    pub preview: Option<(Vec<u8>, u32, u32)>,
    pub thumb: Option<Vec<u8>>,
    pub exif: Exif,
    pub analysis: Option<Analysis>,
}

/// Write the original, and work out its preview, EXIF and analysis.
pub fn save_file(
    dir: &Path,
    lightroom: &str,
    shot_name: &str,
    camera_file: &str,
    data: &[u8],
    af: (f32, f32),
) -> std::io::Result<Saved> {
    let ext = camera_file
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_uppercase())
        .unwrap_or_else(|| "BIN".into());
    let file = format!("{shot_name}.{ext}");
    let path = dir.join(&file);
    let tmp = dir.join(format!(".{file}.part"));
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, &path)?;
    if !lightroom.is_empty() {
        let lr = Path::new(lightroom);
        if lr.is_dir() {
            let _ = std::fs::copy(&path, lr.join(&file));
        }
    }
    let kind = match ext.as_str() {
        "NEF" | "NRW" | "RAW" => "raw",
        "JPG" | "JPEG" => "jpeg",
        "HEIF" | "HIF" => "heif",
        "MOV" | "MP4" => "video",
        _ => "other",
    };
    let exif = media::read_exif(data);
    let mut out = Saved {
        file: ShotFile {
            name: file,
            kind: kind.into(),
            size: data.len() as u64,
        },
        preview: None,
        thumb: None,
        exif,
        analysis: None,
    };
    if let Some(jpeg) = media::preview_jpeg(data) {
        if let Ok(img) = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg) {
            let rgb = img.to_rgb8();
            let (w, h) = (rgb.width(), rgb.height());
            if out.exif.width == 0 {
                out.exif.width = w;
                out.exif.height = h;
            }
            out.analysis = Some(analysis::analyse(&rgb, af));
            // Previews are capped at 3000 px: plenty to judge focus at 100%
            // on a Retina screen, and quick to load on an iPad.
            let preview = if w > 3000 {
                let small = image::imageops::resize(
                    &rgb,
                    3000,
                    (h as u64 * 3000 / w as u64) as u32,
                    image::imageops::FilterType::Triangle,
                );
                let (pw, ph) = (small.width(), small.height());
                (encode(&small, 88), pw, ph)
            } else {
                (jpeg.to_vec(), w, h)
            };
            let t = image::imageops::resize(
                &rgb,
                360,
                (h as u64 * 360 / w.max(1) as u64) as u32,
                image::imageops::FilterType::Triangle,
            );
            out.thumb = Some(encode(&t, 78));
            out.preview = Some(preview);
        }
    }
    Ok(out)
}

fn encode(img: &image::RgbImage, q: u8) -> Vec<u8> {
    let mut v = Vec::new();
    let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, q).encode_image(img);
    v
}

/// An XMP sidecar with the rating, pick and colour label, which Lightroom
/// reads when it imports the raw file.
pub fn write_xmp(dir: &Path, shot: &Shot) {
    let Some(raw) = shot.files.iter().find(|f| f.kind == "raw") else {
        return;
    };
    let stem = raw
        .name
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(&raw.name);
    // Stars are Lightroom's rating, Reject its rejected (-1), and a favourite a keyword.
    let rating: i32 = if shot.pick == -1 { -1 } else { shot.rating as i32 };
    let keywords = if shot.pick == 1 {
        "\n   <dc:subject><rdf:Bag><rdf:li>Favourite</rdf:li></rdf:Bag></dc:subject>"
    } else {
        ""
    };
    let label = if shot.label.is_empty() {
        String::new()
    } else {
        format!(" xmp:Label=\"{}\"", shot.label)
    };
    let note = shot
        .note
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;");
    let xml = format!(
        r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="mCapture">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmp:Rating="{rating}"{label}>
   <dc:description><rdf:Alt><rdf:li xml:lang="x-default">{note}</rdf:li></rdf:Alt></dc:description>{keywords}
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>
"#
    );
    let _ = std::fs::write(dir.join(format!("{stem}.xmp")), xml);
}

/// Recently downloaded camera objects, so an event seen twice (on the
/// event channel and in Nikon's queue) is fetched once.
#[derive(Default)]
pub struct Seen(HashMap<String, std::time::Instant>);

impl Seen {
    pub fn first_time(&mut self, key: String) -> bool {
        let now = std::time::Instant::now();
        self.0.retain(|_, t| now.duration_since(*t).as_secs() < 600);
        self.0.insert(key, now).is_none()
    }
}
