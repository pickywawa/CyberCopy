//! H.264 in MP4 for Windows and Linux: OpenH264 (built from source) and a pure Rust muxer.
use anyhow::{Context, Result, ensure};
use image::RgbaImage;
use mp4::{
    AvcConfig, FourCC, MediaConfig, Mp4Config, Mp4Sample, Mp4Writer, TrackConfig, TrackType,
};
use openh264::{
    OpenH264API,
    encoder::{BitRate, Encoder, EncoderConfig, FrameRate},
    formats::{RgbSliceU8, YUVBuffer},
};
use std::{io::Cursor, time::Duration};

const TIMESCALE: u32 = 1000;

pub struct Video {
    encoder: Encoder,
    writer: Option<Mp4Writer<Cursor<Vec<u8>>>>,
    size: [u32; 2],
    /// Encoded frame waiting for the next timestamp, which gives its duration.
    pending: Option<(Vec<u8>, bool, Duration)>,
    written: u64,
}

/// NAL units of an Annex B stream, without their start codes.
fn nal_units(stream: &[u8]) -> Vec<&[u8]> {
    let mut starts = vec![];
    let mut i = 0;
    while i + 3 <= stream.len() {
        if stream[i] == 0 && stream[i + 1] == 0 && stream[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    starts
        .iter()
        .enumerate()
        .map(|(n, &s)| {
            let mut end = starts.get(n + 1).map_or(stream.len(), |next| next - 3);
            // A four-byte start code leaves one zero behind.
            while end > s && stream[end - 1] == 0 && n + 1 < starts.len() {
                end -= 1;
            }
            &stream[s..end]
        })
        .filter(|u| !u.is_empty())
        .collect()
}

impl Video {
    pub fn new([w, h]: [u32; 2]) -> Result<Self> {
        ensure!(
            w % 2 == 0 && h % 2 == 0 && w > 0 && h > 0,
            "Dimensions vidéo invalides"
        );
        let config = EncoderConfig::new()
            .bitrate(BitRate::from_bps((w * h * 4).clamp(1_000_000, 8_000_000)))
            .max_frame_rate(FrameRate::from_hz(24.))
            .skip_frames(false);
        let encoder = Encoder::with_api_config(OpenH264API::from_source(), config)
            .context("Encodeur vidéo indisponible")?;
        Ok(Self {
            encoder,
            writer: None,
            size: [w, h],
            pending: None,
            written: 0,
        })
    }

    fn track(&mut self, sps: &[u8], pps: &[u8]) -> Result<()> {
        let mut writer = Mp4Writer::write_start(
            Cursor::new(Vec::new()),
            &Mp4Config {
                major_brand: FourCC::from(*b"isom"),
                minor_version: 512,
                compatible_brands: [b"isom", b"iso2", b"avc1", b"mp41"]
                    .map(|b| FourCC::from(*b))
                    .into(),
                timescale: TIMESCALE,
            },
        )?;
        writer.add_track(&TrackConfig {
            track_type: TrackType::Video,
            timescale: TIMESCALE,
            language: "und".into(),
            media_conf: MediaConfig::AvcConfig(AvcConfig {
                width: self.size[0] as u16,
                height: self.size[1] as u16,
                seq_param_set: sps.to_vec(),
                pic_param_set: pps.to_vec(),
            }),
        })?;
        self.writer = Some(writer);
        Ok(())
    }

    fn flush(&mut self, now: Duration) -> Result<()> {
        if let Some((bytes, sync, start)) = self.pending.take() {
            let duration = now.saturating_sub(start).as_millis().clamp(1, 10_000) as u32;
            self.written += bytes.len() as u64;
            self.writer
                .as_mut()
                .context("Piste absente")?
                .write_sample(
                    1,
                    &Mp4Sample {
                        start_time: start.as_millis() as u64,
                        duration,
                        rendering_offset: 0,
                        is_sync: sync,
                        bytes: bytes.into(),
                    },
                )?;
        }
        Ok(())
    }

    pub fn push(&mut self, frame: &RgbaImage, t: Duration) -> Result<()> {
        let (w, h) = frame.dimensions();
        ensure!([w, h] == self.size, "La résolution a changé");
        let rgb: Vec<u8> = frame.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
        let yuv = YUVBuffer::from_rgb_source(RgbSliceU8::new(&rgb, (w as usize, h as usize)));
        let stream = self.encoder.encode(&yuv)?.to_vec();
        let units = nal_units(&stream);
        let kind = |u: &[u8]| u[0] & 0x1f;
        if self.writer.is_none() {
            let sps = units.iter().find(|u| kind(u) == 7);
            let pps = units.iter().find(|u| kind(u) == 8);
            let (Some(sps), Some(pps)) = (sps, pps) else {
                // The first frame must carry the parameter sets.
                return Ok(());
            };
            self.track(sps, pps)?;
        }
        // MP4 wants length-prefixed slices; parameter sets live in the track header.
        let mut sample = vec![];
        let mut sync = false;
        for u in units.iter().filter(|u| !matches!(kind(u), 7..=9)) {
            sync |= kind(u) == 5;
            sample.extend((u.len() as u32).to_be_bytes());
            sample.extend_from_slice(u);
        }
        if sample.is_empty() {
            return Ok(());
        }
        self.flush(t)?;
        self.pending = Some((sample, sync, t));
        Ok(())
    }

    pub fn bytes(&self) -> u64 {
        self.written + self.pending.as_ref().map_or(0, |p| p.0.len() as u64)
    }

    pub fn finish(mut self, t: Duration) -> Result<Vec<u8>> {
        self.flush(t)?;
        let mut writer = self.writer.take().context("Aucune image encodée")?;
        writer.write_end()?;
        Ok(writer.into_writer().into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_annex_b() {
        let s = [
            0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 4, 5,
        ];
        let u = nal_units(&s);
        assert_eq!(
            u,
            vec![&[0x67, 1, 2][..], &[0x68, 3][..], &[0x65, 4, 5][..]]
        );
    }

    #[test]
    fn encodes_a_short_clip() -> Result<()> {
        let mut v = Video::new([64, 48])?;
        for i in 0..12u8 {
            let frame = RgbaImage::from_pixel(64, 48, image::Rgba([i * 20, 90, 200, 255]));
            v.push(&frame, Duration::from_millis(u64::from(i) * 42))?;
        }
        let bytes = v.finish(Duration::from_millis(520))?;
        assert_eq!(&bytes[4..8], b"ftyp");
        let mp4 = mp4::Mp4Reader::read_header(Cursor::new(&bytes), bytes.len() as u64)?;
        let track = mp4.tracks().get(&1).context("piste")?;
        assert_eq!((track.width(), track.height()), (64, 48));
        assert!(track.sample_count() >= 11);
        Ok(())
    }
}
