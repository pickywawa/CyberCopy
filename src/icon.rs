//! Two offset sheets. Coordinates are in points on an 18 pt menu-bar canvas.
use image::{Rgba, RgbaImage};

const SIZE: u32 = 18;

fn rounded_sheet(x: f32, y: f32) -> f32 {
    let dx = x.abs() - 2.45;
    let dy = y.abs() - 2.95;
    dx.max(0.).hypot(dy.max(0.)) + dx.max(dy).min(0.) - 2.1
}

pub fn artwork(scale: u32) -> RgbaImage {
    let pixels = SIZE * scale;
    RgbaImage::from_fn(pixels, pixels, |x, y| {
        let x = (x as f32 + 0.5) / scale as f32;
        let y = (y as f32 + 0.5) / scale as f32;
        let front = rounded_sheet(x - 10.9, y - 10.7);
        let back = rounded_sheet(x - 7.1, y - 7.3);
        // Keep a sliver of negative space between the strokes.
        let distance = front.abs().min(back.abs().max(2.45 - front));
        let coverage = ((0.625 - distance) * scale as f32 + 0.5).clamp(0., 1.);
        let alpha = (255. * coverage).round() as u8;
        if cfg!(target_os = "macos") {
            Rgba([0, 0, 0, alpha])
        } else {
            Rgba([132, 112, 246, alpha])
        }
    })
}

pub fn tray() -> Result<tray_icon::Icon, tray_icon::BadIcon> {
    let image = artwork(2);
    let (w, h) = image.dimensions();
    tray_icon::Icon::from_rgba_with_scale(image.into_raw(), w, h, 2.)
}
