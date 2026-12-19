use super::{
    ink::{Layer, Mark},
    native::{Display, Frames},
    video::Video,
};
use crate::history::{Clip, Format, MAX_RECORDING, MIB, png};
use anyhow::{Context, Result, ensure};
use egui::Rect;
use image::{RgbaImage, imageops};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

struct Gif {
    encoder: gif::Encoder<Vec<u8>>,
    pending: Option<(gif::Frame<'static>, Duration)>,
}
impl Gif {
    fn new([w, h]: [u32; 2]) -> Result<Self> {
        // Shared palette, with a dedicated gray ramp for text and UI.
        let mut palette = Vec::with_capacity(768);
        for r in 0..6 {
            for g in 0..6 {
                for b in 0..6 {
                    palette.extend([r * 51, g * 51, b * 51]);
                }
            }
        }
        for i in 0..40 {
            palette.extend([(i * 255 / 39) as u8; 3]);
        }
        let mut encoder = gif::Encoder::new(vec![], w as _, h as _, &palette)?;
        encoder.set_repeat(gif::Repeat::Infinite)?;
        Ok(Self {
            encoder,
            pending: None,
        })
    }
    fn flush(&mut self, now: Duration) -> Result<()> {
        if let Some((mut f, start)) = self.pending.take() {
            f.delay = ((now.saturating_sub(start).as_millis() + 5) / 10).clamp(2, 65535) as u16;
            self.encoder.write_frame(&f)?;
        }
        Ok(())
    }
    fn push(&mut self, img: &RgbaImage, t: Duration) -> Result<()> {
        let px: Vec<u8> = img
            .pixels()
            .map(|p| {
                let [r, g, b, _] = p.0;
                if r.max(g).max(b) - r.min(g).min(b) < 9 {
                    216 + ((r as u16 * 39 + 127) / 255) as u8
                } else {
                    let v = |x: u8| ((x as u16 + 25) / 51) as u8;
                    36 * v(r) + 6 * v(g) + v(b)
                }
            })
            .collect();
        if self
            .pending
            .as_ref()
            .is_some_and(|(f, _)| f.buffer.as_ref() == px)
        {
            return Ok(());
        }
        self.flush(t)?;
        let frame = gif::Frame {
            width: img.width() as u16,
            height: img.height() as u16,
            buffer: px.into(),
            ..Default::default()
        };
        self.pending = Some((frame, t));
        Ok(())
    }
    fn finish(mut self, t: Duration) -> Result<Vec<u8>> {
        self.flush(t)?;
        Ok(self.encoder.into_inner()?)
    }
}

enum Encoder {
    Gif(Box<Gif>),
    Video(Box<Video>),
}
pub fn dimensions(rect: Rect, mode: Format, screen: Display) -> [u32; 2] {
    let max = if mode == Format::Gif { 960. } else { 1920. };
    let scale =
        (screen.pixels()[0] as f32 / screen.bounds().width()).min(max / rect.size().max_elem());
    [rect.width(), rect.height()].map(|v| ((v * scale).round() as u32 & !1).max(2))
}

pub fn record(
    screen: Display,
    rect: Rect,
    marks: Vec<Mark>,
    mode: Format,
    stop: Receiver<bool>,
    demo: bool,
    limit: usize,
) -> Result<Option<Clip>> {
    let gif = mode == Format::Gif;
    let dims = dimensions(rect, mode, screen);
    let fps = if gif { 10 } else { 24 };
    let layer = Layer::new(&marks, rect, dims);
    let mut encoder = if gif {
        Encoder::Gif(Box::new(Gif::new(dims)?))
    } else {
        Encoder::Video(Box::new(Video::new(dims)?))
    };
    if stop.try_recv().is_ok() {
        return Ok(None);
    }
    let stream = if demo {
        None
    } else {
        Some(Frames::start(screen, rect, dims, fps, true)?)
    };
    let start = Instant::now();
    let mut thumb = None;
    let mut first = None;
    let limit = limit.min(MAX_RECORDING);
    loop {
        match stop.try_recv() {
            Ok(false) | Err(TryRecvError::Disconnected) => return Ok(None),
            Ok(true) => break,
            _ => {}
        }
        let elapsed = start.elapsed();
        ensure!(
            first.is_some() || elapsed < Duration::from_secs(6),
            "Aucune image reçue. Vérifie l’autorisation d’enregistrer l’écran."
        );
        if elapsed.as_secs() >= if gif { 60 } else { 300 } {
            break;
        }
        let mut frame = if let Some(source) = &stream {
            if source.interrupted.try_recv().is_ok() {
                ensure!(first.is_some(), "Enregistrement interrompu par le système.");
                break;
            }
            match source.rx.recv_timeout(Duration::from_millis(40)) {
                Ok(img) => img,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => anyhow::bail!("Écran déconnecté"),
            }
        } else {
            std::thread::sleep(Duration::from_millis(1000 / fps as u64));
            RgbaImage::from_pixel(
                dims[0],
                dims[1],
                image::Rgba([(elapsed.as_millis() / 5) as u8, 126, 192, 255]),
            )
        };
        ensure!(
            frame.dimensions() == (dims[0], dims[1]),
            "La résolution a changé"
        );
        let timestamp = first.get_or_insert_with(Instant::now).elapsed();
        layer.apply(&mut frame);
        if thumb.is_none() {
            thumb = Some(png(&imageops::thumbnail(&frame, 112, 84).into())?);
        }
        let size = match &mut encoder {
            Encoder::Gif(g) => {
                g.push(&frame, timestamp)?;
                g.encoder.get_ref().len()
            }
            Encoder::Video(v) => {
                super::pool(|| v.push(&frame, timestamp))?;
                v.bytes() as usize
            }
        };
        if size + 3 * MIB >= limit {
            break;
        }
    }
    drop(stream);
    let Some(first) = first else { return Ok(None) };
    let duration = first.elapsed().max(Duration::from_millis(100));
    let bytes = match encoder {
        Encoder::Gif(g) => g.finish(duration)?,
        Encoder::Video(v) => v.finish(duration)?,
    };
    ensure!(
        bytes.len() <= MAX_RECORDING,
        "Enregistrement trop volumineux"
    );
    Ok(Some(Clip::Motion {
        format: mode,
        bytes,
        thumb: thumb.context("Aperçu absent")?,
    }))
}

#[cfg(test)]
#[test]
fn gif_frames_keep_real_delays_and_merge_identical_frames() -> Result<()> {
    let mut g = Gif::new([10, 10])?;
    for (time, c) in [(0, 0), (100, 0), (400, 255)] {
        g.push(
            &RgbaImage::from_pixel(10, 10, image::Rgba([c, 0, 0, 255])),
            Duration::from_millis(time),
        )?;
    }
    let bytes = g.finish(Duration::from_millis(600))?;
    let mut decoder = gif::DecodeOptions::new().read_info(&bytes[..])?;
    assert_eq!(decoder.read_next_frame()?.unwrap().delay, 40);
    assert_eq!(decoder.read_next_frame()?.unwrap().delay, 20);
    assert!(decoder.read_next_frame()?.is_none());
    Ok(())
}
