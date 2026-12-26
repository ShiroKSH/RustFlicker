use anyhow::{Result, ensure};
use image::{Delay, Frame, RgbaImage};
use std::path::Path;
use windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    },
    core::HSTRING,
};

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

pub struct VideoThread;

impl VideoThread {
    pub fn start() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
                CoUninitialize();
                return Err(e.into());
            }
        }
        Ok(Self)
    }
}

impl Drop for VideoThread {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

pub fn fit(w: u32, h: u32, limit: (u32, u32)) -> (u32, u32) {
    let k = (limit.0 as f64 / w.max(1) as f64)
        .min(limit.1 as f64 / h.max(1) as f64)
        .min(1.0);
    (
        ((w as f64 * k).round() as u32).max(1),
        ((h as f64 * k).round() as u32).max(1),
    )
}

struct Layout {
    width: u32,
    height: u32,
    stored_height: u32,
    stride: i32,
    rotation: u32,
}

impl Layout {
    fn read(reader: &IMFSourceReader) -> Result<Self> {
        unsafe {
            let media = reader.GetCurrentMediaType(STREAM)?;
            ensure!(media.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_RGB32);
            let shape = media.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (width, height) = ((shape >> 32) as u32, shape as u32);
            ensure!((1..=16384).contains(&width) && (1..=16384).contains(&height));
            let stride = media
                .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                .map(|s| s as i32)
                .or_else(|_| MFGetStrideForBitmapInfoHeader(MFVideoFormat_RGB32.data1, width))?;
            ensure!(stride.unsigned_abs() >= width * 4);
            let rotation = media.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or_default();
            // Some H.264 decoders pad the output to whole macroblocks.
            let stored_height = height;
            let native = reader
                .GetNativeMediaType(STREAM, 0)
                .and_then(|native| native.GetUINT64(&MF_MT_FRAME_SIZE))
                .unwrap_or(shape);
            let (nw, nh) = ((native >> 32) as u32, native as u32);
            let width = if nw > 0 && nw <= width && width - nw < 32 {
                nw
            } else {
                width
            };
            let height = if nh > 0 && nh <= height && height - nh < 32 {
                nh
            } else {
                height
            };
            Ok(Self {
                width,
                height,
                stored_height,
                stride,
                rotation,
            })
        }
    }

    fn render(&self, sample: &IMFSample, limit: (u32, u32)) -> Result<Frame> {
        let bytes = unsafe { sample.ConvertToContiguousBuffer()? };
        let mut ptr = std::ptr::null_mut();
        let mut len = 0;
        unsafe {
            bytes.Lock(&mut ptr, None, Some(&mut len))?;
        }
        let pitch = self.stride.unsigned_abs() as usize;
        let (w, h) = (self.width as usize, self.height as usize);
        let (dw, dh) = fit(self.width, self.height, limit);
        let rows = self.stored_height as usize;
        if ptr.is_null() || (len as usize) < pitch * (rows - 1) + w * 4 {
            unsafe {
                bytes.Unlock()?;
            }
            anyhow::bail!("Кадр неполный");
        }
        // RGB32 is BGRX in memory. Bound every source row by the locked length.
        let bgra = {
            let data = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
            RgbaImage::from_fn(dw, dh, |x, y| {
                let row = y as usize * h / dh as usize;
                let row = if self.stride < 0 { rows - 1 - row } else { row };
                let offset = row * pitch + (x as usize * w / dw as usize) * 4;
                image::Rgba([data[offset], data[offset + 1], data[offset + 2], 255])
            })
        };
        unsafe {
            bytes.Unlock()?;
        }
        let image = match self.rotation {
            90 => image::imageops::rotate90(&bgra),
            180 => image::imageops::rotate180(&bgra),
            270 => image::imageops::rotate270(&bgra),
            _ => bgra,
        };
        Ok(Frame::from_parts(
            image,
            0,
            0,
            Delay::from_numer_denom_ms(100, 1),
        ))
    }
}

impl VideoThread {
    pub fn frames(
        &self,
        path: &Path,
        limit: (u32, u32),
        motion: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Frame>> {
        let reader = unsafe {
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 1)?;
            let attrs = attrs.unwrap();
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            let stream = MFCreateFile(
                MF_ACCESSMODE_READ,
                MF_OPENMODE_FAIL_IF_NOT_EXIST,
                MF_FILEFLAGS_NONE,
                &HSTRING::from(path.as_os_str()),
            )?;
            let reader = MFCreateSourceReaderFromByteStream(&stream, &attrs)?;
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(STREAM, true)?;
            let output = MFCreateMediaType()?;
            output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            reader.SetCurrentMediaType(STREAM, None, &output)?;
            reader
        };
        let mut layout = Layout::read(&reader)?;
        let mut frames = Vec::new();
        let mut next = i64::MIN;
        for _ in 0..360 {
            if cancelled() {
                break;
            }
            let (mut flags, mut stamp, mut sample) = (0, 0, None);
            unsafe {
                reader.ReadSample(
                    STREAM,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut stamp),
                    Some(&mut sample),
                )?;
            }
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                layout = Layout::read(&reader)?;
            }
            if let Some(sample) = sample
                && stamp >= next
            {
                frames.push(layout.render(&sample, limit)?);
                if frames.len() == 24 || !motion {
                    break;
                }
                if next == i64::MIN {
                    next = stamp;
                }
                next = next.saturating_add(1_000_000);
            }
        }
        ensure!(!frames.is_empty(), "Нет видеокадров");
        Ok(frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_aspect() {
        assert_eq!(fit(1920, 1080, (320, 300)), (320, 180));
        assert_eq!(fit(2160, 3840, (340, 320)), (180, 320));
        assert_eq!(fit(12, 1, (20, 20)), (12, 1));
    }

    #[test]
    #[ignore = "Set FLICKER_TEST_VIDEO to a two-second H.264 test pattern"]
    fn animated_h264() {
        let path = std::env::var_os("FLICKER_TEST_VIDEO").unwrap();
        let worker = VideoThread::start().unwrap();
        let frames = worker
            .frames(Path::new(&path), (320, 215), true, &|| false)
            .unwrap();
        assert!(frames.len() >= 15);
        assert_ne!(frames[0].buffer(), frames[10].buffer());
        assert_eq!(frames[0].buffer().dimensions(), (320, 180));
    }
}
