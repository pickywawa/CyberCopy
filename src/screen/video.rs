//! AVFoundation H.264 writer. Only owned by the recording worker.
use anyhow::{Context, Result, anyhow, ensure};
use image::RgbaImage;
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_av_foundation::*;
use objc2_core_foundation::CFRetained;
use objc2_core_media::CMTime;
use objc2_core_video::*;
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
use std::{ptr::NonNull, time::Duration};

pub struct Video {
    writer: Retained<AVAssetWriter>,
    input: Retained<AVAssetWriterInput>,
    adaptor: Retained<AVAssetWriterInputPixelBufferAdaptor>,
    temp: tempfile::TempDir,
    last: Option<i64>,
}
impl Video {
    pub fn new([w, h]: [u32; 2]) -> Result<Self> {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::Builder::new()
            .prefix("CyberCopy-")
            .permissions(std::fs::Permissions::from_mode(0o700))
            .tempdir()?;
        let url = NSURL::from_path(&temp.path().join("capture.mp4"), false, None)
            .context("Fichier vidéo inaccessible")?;
        // System constants and output types are available on macOS 13+.
        unsafe {
            let writer =
                AVAssetWriter::assetWriterWithURL_fileType_error(&url, AVFileTypeMPEG4.unwrap())
                    .map_err(|_| anyhow!("Création MP4 impossible"))?;
            let settings = NSDictionary::<NSString, AnyObject>::from_slices(
                &[
                    AVVideoCodecKey.unwrap(),
                    AVVideoWidthKey.unwrap(),
                    AVVideoHeightKey.unwrap(),
                ],
                &[
                    AVVideoCodecTypeH264.unwrap().as_ref(),
                    (*NSNumber::new_u32(w)).as_ref(),
                    (*NSNumber::new_u32(h)).as_ref(),
                ],
            );
            let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                AVMediaTypeVideo.unwrap(),
                Some(&settings),
            );
            input.setExpectsMediaDataInRealTime(true);
            let adaptor=AVAssetWriterInputPixelBufferAdaptor::assetWriterInputPixelBufferAdaptorWithAssetWriterInput_sourcePixelBufferAttributes(&input,None);
            ensure!(writer.canAddInput(&input), "Format vidéo indisponible");
            writer.addInput(&input);
            ensure!(writer.startWriting(), "Encodeur vidéo indisponible");
            writer.startSessionAtSourceTime(CMTime::new(0, 1000));
            Ok(Self {
                writer,
                input,
                adaptor,
                temp,
                last: None,
            })
        }
    }
    pub fn push(&mut self, frame: &RgbaImage, t: Duration) -> Result<()> {
        // The adaptor may retain buffers. Allocate a separate owned surface for each accepted frame.
        unsafe {
            ensure!(
                self.writer.status() == AVAssetWriterStatus::Writing,
                "Interruption de l’encodage vidéo"
            );
            if !self.input.isReadyForMoreMediaData() {
                return Ok(());
            }
            let stamp = if let Some(last) = self.last {
                (t.as_millis() as i64).max(last + 1)
            } else {
                0
            };
            let (w, h) = (frame.width() as usize, frame.height() as usize);
            let mut raw = std::ptr::null_mut();
            ensure!(
                CVPixelBufferCreate(
                    None,
                    w,
                    h,
                    kCVPixelFormatType_32BGRA,
                    None,
                    NonNull::from(&mut raw)
                ) == 0,
                "Mémoire vidéo insuffisante"
            );
            let buf = CFRetained::from_raw(NonNull::new(raw).context("Surface vidéo absente")?);
            let flags = CVPixelBufferLockFlags::empty();
            ensure!(
                CVPixelBufferLockBaseAddress(&buf, flags) == 0,
                "Surface vidéo inaccessible"
            );
            let base = CVPixelBufferGetBaseAddress(&buf).cast::<u8>();
            let stride = CVPixelBufferGetBytesPerRow(&buf);
            if base.is_null() || stride < w * 4 {
                CVPixelBufferUnlockBaseAddress(&buf, flags);
                anyhow::bail!("Surface vidéo invalide")
            }
            for (row, src) in frame.as_raw().chunks_exact(w * 4).enumerate() {
                let dst = std::slice::from_raw_parts_mut(base.add(row * stride), w * 4);
                dst.copy_from_slice(src);
                for px in dst.as_chunks_mut::<4>().0 {
                    px.swap(0, 2);
                }
            }
            CVPixelBufferUnlockBaseAddress(&buf, flags);
            ensure!(
                self.adaptor
                    .appendPixelBuffer_withPresentationTime(&buf, CMTime::new(stamp, 1000)),
                "Image vidéo refusée"
            );
            self.last = Some(stamp);
        }
        Ok(())
    }
    pub fn bytes(&self) -> u64 {
        std::fs::metadata(self.temp.path().join("capture.mp4"))
            .map(|m| m.len())
            .unwrap_or_default()
    }
    pub fn finish(self, t: Duration) -> Result<Vec<u8>> {
        let last = self.last.context("Aucune image encodée")?;
        let (tx, rx) = std::sync::mpsc::channel();
        let reply = block2::RcBlock::new(move || {
            let _ = tx.send(());
        });
        unsafe {
            self.writer
                .endSessionAtSourceTime(CMTime::new((t.as_millis() as i64).max(last + 100), 1000));
            self.input.markAsFinished();
            self.writer.finishWritingWithCompletionHandler(&reply);
            rx.recv_timeout(Duration::from_secs(20))?;
            ensure!(
                self.writer.status() == AVAssetWriterStatus::Completed,
                "Finalisation de la vidéo impossible"
            );
        }
        ensure!(
            self.bytes() <= crate::history::MAX_RECORDING as u64,
            "Vidéo trop grande"
        );
        Ok(std::fs::read(self.temp.path().join("capture.mp4"))?)
    }
}

#[cfg(test)]
#[test]
fn encode_synthetic_mp4() -> Result<()> {
    objc2::rc::autoreleasepool(|_| {
        let mut v = Video::new([320, 200])?;
        for i in 0..10 {
            v.push(
                &RgbaImage::from_pixel(320, 200, image::Rgba([i * 25, 128, 64, 255])),
                Duration::from_millis(i as u64 * 100),
            )?;
        }
        let bytes = v.finish(Duration::from_secs(1))?;
        assert_eq!(&bytes[4..8], b"ftyp");
        assert!(bytes.windows(4).any(|s| s == b"moov") && bytes.windows(4).any(|s| s == b"mdat"));
        Ok(())
    })
}
