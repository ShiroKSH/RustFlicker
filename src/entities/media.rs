use std::{fs, path::Path, sync::Arc, time::SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Image,
    Gif,
    Video,
}

impl Kind {
    pub fn from_path(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "bmp" => Some(Self::Image),
            "gif" => Some(Self::Gif),
            "mp4" | "mov" | "m4v" | "webm" | "mkv" | "avi" => Some(Self::Video),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Hash, Eq, PartialEq)]
pub struct MediaKey {
    pub path: Arc<Path>,
    pub modified: SystemTime,
    pub bytes: u64,
}

#[derive(Clone, Debug)]
pub struct Media {
    pub key: MediaKey,
    pub kind: Kind,
    pub title: String,
    pub search: String,
}

impl Media {
    pub fn open(path: &Path) -> Option<Self> {
        let kind = Kind::from_path(path)?;
        let meta = fs::symlink_metadata(path).ok()?;
        if !meta.is_file() || meta.len() == 0 || !path.is_absolute() {
            return None;
        }
        let title = path.file_stem()?.to_str()?.to_owned();
        let folder = path
            .parent()
            .and_then(Path::file_name)
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let name = path.file_name()?.to_str()?;
        Some(Self {
            key: MediaKey {
                path: path.into(),
                modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                bytes: meta.len(),
            },
            kind,
            title,
            search: format!("{name} {folder}").to_lowercase().replace('ё', "е"),
        })
    }

    pub fn extension(&self) -> String {
        self.key
            .path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_uppercase()
    }

    pub fn size_label(&self) -> String {
        let kb = self.key.bytes as f64 / 1024.;
        if kb >= 1024. {
            format!("{:.1} МБ", kb / 1024.)
        } else {
            format!("{:.0} КБ", kb.ceil())
        }
    }
}
