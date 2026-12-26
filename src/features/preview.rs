use crate::{
    entities::{Kind, Media, MediaKey},
    shared::video::VideoThread,
};
use anyhow::{Result, ensure};
use async_channel::{Receiver, Sender};
use gpui::{RenderImage, Window};
use image::{AnimationDecoder, Delay, DynamicImage, Frame, ImageDecoder, ImageReader, Limits};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::BufReader,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum PreviewSize {
    Poster,
    Hover,
    Large,
}

#[derive(Clone)]
struct Job {
    key: MediaKey,
    kind: Kind,
    size: PreviewSize,
    epoch: u64,
}

pub struct PreviewResult {
    job: Job,
    image: Option<Arc<RenderImage>>,
}

fn still_frame(image: DynamicImage, limit: (u32, u32), delay: Delay) -> Frame {
    let mut rgba = if image.width() > limit.0 || image.height() > limit.1 {
        image.thumbnail(limit.0, limit.1).into_rgba8()
    } else {
        image.into_rgba8()
    };
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Frame::from_parts(rgba, 0, 0, delay)
}

fn decode(
    job: &Job,
    video: Option<&VideoThread>,
    cancel: &dyn Fn() -> bool,
) -> Result<Arc<RenderImage>> {
    let motion = job.size != PreviewSize::Poster;
    let limit = match (job.size, job.kind) {
        (PreviewSize::Poster, _) => (320, 220),
        (PreviewSize::Hover, _) => (360, 240),
        (PreviewSize::Large, Kind::Image) => (1440, 1080),
        (PreviewSize::Large, _) => (640, 420),
    };
    let path = &*job.key.path;
    let mut limits = Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(192 * 1024 * 1024);
    let frames = match job.kind {
        Kind::Video => video
            .ok_or_else(|| anyhow::anyhow!("Нет Media Foundation"))?
            .frames(path, limit, motion, cancel)?,
        Kind::Gif if motion => {
            let mut gif = image::codecs::gif::GifDecoder::new(BufReader::new(File::open(path)?))?;
            gif.set_limits(limits)?;
            let mut frames = vec![];
            for frame in gif.into_frames().take(32) {
                if cancel() {
                    break;
                }
                let frame = frame?;
                let delay = Duration::from(frame.delay()).max(Duration::from_millis(32));
                frames.push(still_frame(
                    DynamicImage::ImageRgba8(frame.into_buffer()),
                    limit,
                    Delay::from_saturating_duration(delay),
                ));
            }
            frames
        }
        _ => {
            let mut input = ImageReader::open(path)?;
            input.limits(limits);
            let mut decoder = input.into_decoder()?;
            let orientation = decoder
                .orientation()
                .unwrap_or(image::metadata::Orientation::NoTransforms);
            let mut image = DynamicImage::from_decoder(decoder)?;
            image.apply_orientation(orientation);
            vec![still_frame(
                image,
                limit,
                Delay::from_numer_denom_ms(100, 1),
            )]
        }
    };
    ensure!(!frames.is_empty());
    Ok(Arc::new(RenderImage::new(frames)))
}

fn worker(jobs: Receiver<Job>, results: Sender<PreviewResult>, revision: Arc<AtomicU64>) {
    thread::spawn(move || {
        let video = VideoThread::start().ok();
        while let Ok(job) = jobs.recv_blocking() {
            let cancel =
                || job.size != PreviewSize::Poster && job.epoch != revision.load(Ordering::Relaxed);
            if cancel() {
                continue;
            }
            if job.size != PreviewSize::Poster {
                thread::sleep(Duration::from_millis(90));
                if cancel() {
                    continue;
                }
            }
            let image = decode(&job, video.as_ref(), &cancel).ok();
            if cancel() {
                continue;
            }
            if results.send_blocking(PreviewResult { job, image }).is_err() {
                break;
            }
        }
    });
}

struct Poster {
    image: Option<Arc<RenderImage>>,
    used: u64,
}

pub struct Previews {
    posters: HashMap<MediaKey, Poster>,
    pending: HashSet<MediaKey>,
    jobs: Sender<Job>,
    active_jobs: Sender<Job>,
    active: Option<PreviewResult>,
    revision: Arc<AtomicU64>,
    tick: u64,
    capacity: usize,
}

impl Previews {
    pub fn start() -> (Self, Receiver<PreviewResult>) {
        let (jobs, queue) = async_channel::bounded(36);
        let (active_jobs, active_queue) = async_channel::unbounded();
        let (tx, rx) = async_channel::bounded(8);
        let revision = Arc::<AtomicU64>::default();
        for _ in 0..2 {
            worker(queue.clone(), tx.clone(), revision.clone());
        }
        worker(active_queue, tx, revision.clone());
        (
            Self {
                posters: HashMap::new(),
                pending: HashSet::new(),
                jobs,
                active_jobs,
                active: None,
                revision,
                tick: 0,
                capacity: 64,
            },
            rx,
        )
    }

    pub fn set_capacity(&mut self, visible: usize) {
        self.capacity = visible.max(64);
    }

    pub fn present(&mut self, item: Option<&Media>, size: PreviewSize, window: &mut Window) {
        let next = item.filter(|m| size == PreviewSize::Large || m.kind != Kind::Image);
        if self
            .active
            .as_ref()
            .is_some_and(|r| next.is_some_and(|m| m.key == r.job.key) && r.job.size == size)
        {
            return;
        }
        let epoch = self.revision.fetch_add(1, Ordering::Relaxed) + 1;
        if let Some(img) = self.active.take().and_then(|r| r.image) {
            let _ = window.drop_image(img);
        }
        if let Some(item) = next {
            let job = Job {
                key: item.key.clone(),
                kind: item.kind,
                size,
                epoch,
            };
            let _ = self.active_jobs.try_send(job.clone());
            self.active = Some(PreviewResult { job, image: None });
        }
    }

    pub fn accept(&mut self, result: PreviewResult, window: &mut Window) {
        if result.job.size != PreviewSize::Poster {
            if result.job.epoch == self.revision.load(Ordering::Relaxed) {
                self.active = Some(result);
            }
            return;
        }
        self.pending.remove(&result.job.key);
        while self.posters.len() >= self.capacity {
            let key = self
                .posters
                .iter()
                .min_by_key(|(_, p)| p.used)
                .map(|(key, _)| key.clone());
            if let Some(img) = key
                .and_then(|key| self.posters.remove(&key))
                .and_then(|p| p.image)
            {
                let _ = window.drop_image(img);
            }
        }
        self.tick += 1;
        self.posters.insert(
            result.job.key,
            Poster {
                image: result.image,
                used: self.tick,
            },
        );
    }

    pub fn picture(&mut self, item: &Media, size: PreviewSize) -> (Option<Arc<RenderImage>>, bool) {
        if let Some(active) = &self.active
            && active.job.size == size
            && active.job.key == item.key
            && let Some(image) = &active.image
        {
            return (Some(image.clone()), false);
        }
        if let Some(poster) = self.posters.get_mut(&item.key) {
            self.tick += 1;
            poster.used = self.tick;
            return (poster.image.clone(), poster.image.is_none());
        }
        if !self.pending.contains(&item.key) {
            let request = Job {
                key: item.key.clone(),
                kind: item.kind,
                size: PreviewSize::Poster,
                epoch: 0,
            };
            if self.jobs.try_send(request).is_ok() {
                self.pending.insert(item.key.clone());
            }
        }
        (None, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage, codecs::gif::GifEncoder};
    use std::{fs, path::Path};

    fn image_job(path: &Path, size: PreviewSize) -> Job {
        let media = Media::open(path).unwrap();
        Job {
            key: media.key,
            kind: media.kind,
            size,
            epoch: 0,
        }
    }

    #[test]
    fn posters_preserve_aspect_and_convert_to_bgra() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("цвет.png");
        RgbaImage::from_pixel(640, 360, Rgba([212, 19, 63, 255]))
            .save(&path)
            .unwrap();
        let image = decode(&image_job(&path, PreviewSize::Poster), None, &|| false).unwrap();
        let data = image.as_bytes(0).unwrap();
        assert_eq!(data.len(), 320 * 180 * 4);
        assert_eq!(&data[..4], &[63, 19, 212, 255]);
    }

    #[test]
    fn gif_keeps_animation_only_for_active_preview() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reaction.gif");
        {
            let mut gif = GifEncoder::new(File::create(&path).unwrap());
            for red in [0, 255] {
                let rgba = RgbaImage::from_pixel(18, 12, Rgba([red, 32, 55, 255]));
                gif.encode_frame(Frame::from_parts(
                    rgba,
                    0,
                    0,
                    Delay::from_numer_denom_ms(90, 1),
                ))
                .unwrap();
            }
        }
        let still = decode(&image_job(&path, PreviewSize::Poster), None, &|| false).unwrap();
        assert_eq!(still.frame_count(), 1);
        let job = image_job(&path, PreviewSize::Hover);
        let motion = decode(&job, None, &|| false).unwrap();
        assert_eq!(motion.frame_count(), 2);
        assert_ne!(motion.as_bytes(0), motion.as_bytes(1));
        assert_eq!(Duration::from(motion.delay(1)), Duration::from_millis(90));
        assert!(decode(&job, None, &|| true).is_err());
    }

    #[test]
    fn invalid_or_missing_image_is_a_recoverable_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.png");
        fs::write(&path, b"not a PNG").unwrap();
        let job = image_job(&path, PreviewSize::Poster);
        assert!(decode(&job, None, &|| false).is_err());
        fs::rename(&path, dir.path().join("moved.png")).unwrap();
        assert!(decode(&job, None, &|| false).is_err());
    }
}
