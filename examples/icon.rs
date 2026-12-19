//! Generate the application icons (macOS icon set, Windows and Linux packages).
use image::{
    Rgba, RgbaImage,
    imageops::{FilterType, resize},
};
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    (x.abs() - w + r).max(0.).hypot((y.abs() - h + r).max(0.)) < r
}
fn main() -> image::ImageResult<()> {
    std::fs::create_dir_all("target/CyberCopy.iconset").map_err(image::ImageError::IoError)?;
    let tile = RgbaImage::from_fn(2048, 2048, |x, y| {
        let (x, y) = (x as f32 / 2. - 512., y as f32 / 2. - 512.);
        let t = (x + y + 820.) / 1640.;
        let mut c = [(144. - 80. * t) as u8, (117. - 70. * t) as u8, 232, 255];
        if !rounded(x, y, 416., 416., 185.) {
            c = [0; 4];
        } else if rounded(x + 61., y + 47., 183., 222., 58.) {
            c = [202, 197, 255, 255];
        }
        if rounded(x - 58., y - 46., 185., 221., 58.) {
            c = [255, 255, 255, 255];
            if rounded(x - 58., y - 26., 102., 17., 15.)
                || rounded(x - 22., y - 109., 66., 17., 15.)
            {
                c = [99, 76, 216, 255];
            }
        }
        Rgba(c)
    });
    for n in [16, 32, 128, 256, 512] {
        for (k, suffix) in [(1, ""), (2, "@2x")] {
            resize(&tile, k * n, k * n, FilterType::Lanczos3)
                .save(format!("target/CyberCopy.iconset/icon_{n}x{n}{suffix}.png"))?;
        }
    }
    Ok(())
}
