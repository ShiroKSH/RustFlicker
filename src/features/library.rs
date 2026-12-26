use crate::entities::{Kind, Media};
use anyhow::{Context, Result, ensure};
use async_channel::{Receiver, Sender};
use notify::{EventKind, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;
use std::{fs, thread};
use walkdir::WalkDir;

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub roots: Vec<PathBuf>,
    pub favorites: BTreeSet<PathBuf>,
    pub by_name: bool,
}

impl Settings {
    pub fn load(file: &Path) -> Result<Self> {
        match fs::read(file) {
            Ok(data) => Ok(serde_json::from_slice(&data)?),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err.into()),
        }
    }

    pub fn save(&self, file: &Path) -> Result<()> {
        fs::create_dir_all(file.parent().context("Нет каталога настроек")?)?;
        let temp = file.with_extension("tmp");
        fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temp, file)?;
        Ok(())
    }

    pub fn add(&mut self, path: PathBuf) -> Result<bool> {
        let path = std::path::absolute(path)?;
        ensure!(
            path.is_dir() || (path.is_file() && Kind::from_path(&path).is_some()),
            "Неподдерживаемый формат"
        );
        if self.roots.iter().any(|r| path.starts_with(r)) {
            return Ok(false);
        }
        self.roots.retain(|r| !r.starts_with(&path));
        self.roots.push(path);
        Ok(true)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Images,
    Gifs,
    Clips,
    Stars,
}

impl Filter {
    pub const TABS: [(Self, &'static str); 5] = [
        (Self::All, "Все"),
        (Self::Images, "Фото"),
        (Self::Gifs, "GIF"),
        (Self::Clips, "Клипы"),
        (Self::Stars, "Избранное"),
    ];

    fn matches(self, m: &Media, prefs: &Settings) -> bool {
        match self {
            Self::All => true,
            Self::Images => m.kind == Kind::Image,
            Self::Gifs => m.kind == Kind::Gif,
            Self::Clips => m.kind == Kind::Video,
            Self::Stars => prefs.favorites.contains(m.key.path.as_ref()),
        }
    }
}

#[derive(Default)]
pub struct Catalog {
    files: Vec<Media>,
    visible: Vec<usize>,
    pub filter: Filter,
    pub cursor: usize,
}

impl Catalog {
    pub fn len(&self) -> usize {
        self.visible.len()
    }

    pub fn get(&self, pos: usize) -> Option<&Media> {
        self.files.get(*self.visible.get(pos)?)
    }

    pub fn selected(&self) -> Option<&Media> {
        self.get(self.cursor)
    }

    pub fn replace(&mut self, files: Vec<Media>, query: &str, settings: &Settings) {
        let chosen = self.selected().map(|m| m.key.path.clone());
        self.files = files;
        self.refine(query, settings, false);
        if let Some(path) = chosen
            && let Some(pos) = self
                .visible
                .iter()
                .position(|&i| self.files[i].key.path == path)
        {
            self.cursor = pos;
        }
    }

    pub fn refine(&mut self, query: &str, settings: &Settings, reset: bool) {
        let q = query.to_lowercase().replace('ё', "е");
        let terms: Vec<_> = q.split_whitespace().collect();
        self.visible.clear();
        self.visible
            .extend(self.files.iter().enumerate().filter_map(|(i, m)| {
                (self.filter.matches(m, settings)
                    && terms.iter().all(|term| m.search.contains(term)))
                .then_some(i)
            }));
        self.cursor = if reset {
            0
        } else {
            self.cursor.min(self.len().saturating_sub(1))
        };
    }

    pub fn step(&mut self, delta: isize) {
        self.cursor = self
            .cursor
            .saturating_add_signed(delta)
            .min(self.len().saturating_sub(1));
    }
}

pub struct Scan {
    pub items: Vec<Media>,
    pub missed: usize,
    pub version: u64,
}

fn scan(roots: &[PathBuf], by_name: bool, version: u64) -> Scan {
    let mut items = Vec::new();
    let mut missed = 0;
    for root in roots {
        for entry in WalkDir::new(root)
            .follow_links(false)
            .follow_root_links(false)
        {
            match entry {
                Ok(e) if e.file_type().is_file() => {
                    if let Some(item) = Media::open(e.path()) {
                        items.push(item);
                    }
                }
                Err(_) => missed += 1,
                _ => {}
            }
        }
    }
    items.sort_unstable_by(|a, b| {
        let order = if by_name {
            a.search.cmp(&b.search)
        } else {
            b.key.modified.cmp(&a.key.modified)
        };
        order.then_with(|| a.key.path.cmp(&b.key.path))
    });
    items.dedup_by(|a, b| a.key.path == b.key.path);
    Scan {
        items,
        missed,
        version,
    }
}

enum Update {
    Sources(Vec<PathBuf>, bool, u64),
    Dirty,
    Stop,
}

pub struct Index {
    tx: mpsc::Sender<Update>,
    pub version: u64,
}

impl Index {
    pub fn start() -> (Self, Receiver<Scan>) {
        let (tx, rx) = mpsc::channel();
        let (publish, results) = async_channel::bounded(2);
        let change = tx.clone();
        thread::spawn(move || watch(change, rx, publish));
        (Self { tx, version: 0 }, results)
    }

    pub fn refresh(&mut self, settings: &Settings) {
        self.version += 1;
        let _ = self.tx.send(Update::Sources(
            settings.roots.clone(),
            settings.by_name,
            self.version,
        ));
    }
}

impl Drop for Index {
    fn drop(&mut self) {
        let _ = self.tx.send(Update::Stop);
    }
}

fn watch(change: mpsc::Sender<Update>, requests: mpsc::Receiver<Update>, results: Sender<Scan>) {
    let mut roots: Vec<PathBuf> = vec![];
    let mut sort = false;
    let mut version = 0;
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if event.is_ok_and(|e| {
            !matches!(e.kind, EventKind::Access(_))
                && e.paths
                    .iter()
                    .any(|p| Kind::from_path(p).is_some() || p.extension().is_none() || p.is_dir())
        }) {
            let _ = change.send(Update::Dirty);
        }
    })
    .ok();
    while let Ok(mut update) = requests.recv() {
        loop {
            match update {
                Update::Stop => return,
                Update::Dirty => {}
                Update::Sources(next, by_name, id) => {
                    if let Some(w) = &mut watcher {
                        for root in &roots {
                            let _ = w.unwatch(root);
                        }
                        for root in &next {
                            let _ = w.watch(root, RecursiveMode::Recursive);
                        }
                    }
                    roots = next;
                    sort = by_name;
                    version = id;
                }
            }
            match requests.recv_timeout(Duration::from_millis(160)) {
                Ok(next) => update = next,
                Err(_) => break,
            }
        }
        if results.send_blocking(scan(&roots, sort, version)).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_sort_selection_and_favorites() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Мемы");
        fs::create_dir(&folder).unwrap();
        let first = folder.join("ёжик.MP4");
        let second = folder.join("БАРСИК.gif");
        for file in [&first, &second, &folder.join("private.png.exe")] {
            fs::write(file, "sample").unwrap();
        }
        let mut settings = Settings::default();
        settings.add(first.clone()).unwrap();
        settings.add(dir.path().into()).unwrap();
        assert!(!settings.add(folder.clone()).unwrap());
        assert_eq!(settings.roots.len(), 1);
        let mut lib = Catalog::default();
        lib.replace(scan(&settings.roots, true, 1).items, "мем Еж", &settings);
        assert_eq!(lib.len(), 1);
        assert_eq!(&*lib.selected().unwrap().key.path, &first);
        settings.favorites.insert(second.clone());
        lib.filter = Filter::Stars;
        lib.refine("", &settings, true);
        assert_eq!(lib.len(), 1);
        assert_eq!(&*lib.selected().unwrap().key.path, &second);
        lib.filter = Filter::All;
        lib.refine("", &settings, true);
        assert_eq!(lib.len(), 2);
        lib.step(20);
        let chosen = lib.selected().unwrap().key.clone();
        let mut refreshed = scan(&settings.roots, true, 2).items;
        refreshed.reverse();
        lib.replace(refreshed, "", &settings);
        assert_eq!(lib.selected().unwrap().key, chosen);
        lib.step(-8);
        assert_eq!(lib.cursor, 0);
        lib.refine("несуществующий", &settings, true);
        assert!(lib.selected().is_none());
    }

    #[test]
    fn preferences_survive_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("library.json");
        let mut prefs = Settings::load(&file).unwrap();
        prefs.save(&file).unwrap();
        prefs.by_name = true;
        prefs.save(&file).unwrap();
        assert!(Settings::load(&file).unwrap().by_name);
    }

    #[test]
    fn reloading_a_saved_folder_and_watching_for_new_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Gallery");
        fs::create_dir(&root).unwrap();
        let file = dir.path().join("library.json");
        let mut settings = Settings::default();
        settings.add(root.clone()).unwrap();
        settings.save(&file).unwrap();
        let mut restored = Settings::load(&file).unwrap();
        assert!(!restored.add(root.clone()).unwrap());

        let (mut index, scans) = Index::start();
        index.refresh(&restored);
        let next = || {
            let start = std::time::Instant::now();
            loop {
                if let Ok(scan) = scans.try_recv() {
                    return scan;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(8),
                    "Индекс не обновился"
                );
                thread::sleep(Duration::from_millis(25));
            }
        };
        assert!(next().items.is_empty());
        let clip = root.join("Реакция.mp4");
        fs::write(&clip, b"recording").unwrap();
        let updated = next();
        assert_eq!(updated.version, index.version);
        assert_eq!(updated.items.len(), 1);
        assert_eq!(updated.items[0].key.path.as_ref(), clip.as_path());
    }

    #[test]
    fn aliases_executables_and_incomplete_downloads_are_not_indexed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        for name in [
            "movie.mp4.lnk",
            "movie.mp4.exe",
            "picture.jpg.part",
            "data.txt",
        ] {
            fs::write(root.join(name), b"unrelated").unwrap();
        }
        fs::write(root.join("recording.mp4"), b"").unwrap();
        assert!(scan(&[root], false, 1).items.is_empty());
    }
}
