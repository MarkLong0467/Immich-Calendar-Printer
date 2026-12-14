//! Photo preparation: orient, crop to the page's photo box, resize, encode JPEG.
//! Pure Rust (no libvips); one photo at a time to keep memory low.

use anyhow::{anyhow, Context, Result};
use fast_image_resize as fr;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageReader};
use std::io::Cursor;

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Crop {
    pub const FULL: Crop = Crop { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };
    pub fn clamped(self) -> Crop {
        let w = self.w.clamp(0.02, 1.0);
        let h = self.h.clamp(0.02, 1.0);
        Crop { x: self.x.clamp(0.0, 1.0 - w), y: self.y.clamp(0.0, 1.0 - h), w, h }
    }
}

/// Below this many dots per inch a photo may print blurry.
pub const MIN_DPI: f64 = 150.0;

/// Roughly what `prepare` will report, worked out from the photo's size alone.
/// Immich may give the size before rotation, so use whichever way round suits the crop's shape.
pub fn estimate_dpi(size: (f64, f64), crop: Crop, box_mm: (f64, f64)) -> f64 {
    let c = crop.clamped();
    let aspect = box_mm.0 / box_mm.1;
    let off = |(w, h): (f64, f64)| ((w * c.w) / (h * c.h) / aspect).ln().abs();
    let turned = (size.1, size.0);
    // A crop fitted to the frame shows which way up the photo is; otherwise trust the size given.
    let (w, h) = if off(turned) < 0.005 && off(turned) < off(size) { turned } else { size };
    (w * c.w).min(h * c.h * aspect) / (box_mm.0 / 25.4)
}

pub struct Prepared {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Resolution the photo will print at, in dots per inch.
    pub dpi: f64,
}

/// Decode any supported image (JPEG, PNG, WebP), applying EXIF orientation.
pub fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().context("reading image")?;
    let mut decoder = reader.into_decoder().map_err(|e| anyhow!("unsupported image: {e}"))?;
    let orientation = decoder.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| anyhow!("couldn't decode image: {e}"))?;
    img.apply_orientation(orientation);
    Ok(img)
}

/// Pixel size of an image after orientation, without keeping it decoded.
pub fn dimensions(bytes: &[u8]) -> Result<(u32, u32)> {
    let img = decode(bytes)?;
    Ok((img.width(), img.height()))
}

/// A box `width` mm wide in the image's own shape, so `prepare` crops nothing.
/// Reads only the header, so pass a stored upload (already turned the right way up).
pub fn whole_box(bytes: &[u8], width: f64) -> Result<(f64, f64)> {
    let (w, h) = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_dimensions()?;
    Ok((width, width * h as f64 / w as f64))
}

/// Crop to `crop` (fractions of the oriented image), adjusted to the box's aspect
/// ratio, then scale down to at most `dpi_target` at `box_mm` and encode as JPEG.
pub fn prepare(bytes: &[u8], crop: Crop, box_mm: (f64, f64), dpi_target: f64, quality: u8) -> Result<Prepared> {
    let img = decode(bytes)?;
    let (iw, ih) = (img.width() as f64, img.height() as f64);
    let c = crop.clamped();
    let (mut cx, mut cy, mut cw, mut ch) = (c.x * iw, c.y * ih, c.w * iw, c.h * ih);

    // Make the crop match the box's aspect ratio, keeping its centre.
    let target_aspect = box_mm.0 / box_mm.1;
    if cw / ch > target_aspect {
        let nw = ch * target_aspect;
        cx += (cw - nw) / 2.0;
        cw = nw;
    } else {
        let nh = cw / target_aspect;
        cy += (ch - nh) / 2.0;
        ch = nh;
    }
    let (cx, cy) = (cx.max(0.0).floor() as u32, cy.max(0.0).floor() as u32);
    let cw = (cw.floor() as u32).clamp(1, img.width() - cx);
    let ch = (ch.floor() as u32).clamp(1, img.height() - cy);
    let cropped = img.crop_imm(cx, cy, cw, ch).to_rgb8();
    drop(img);

    let want_w = (box_mm.0 / 25.4 * dpi_target).round() as u32;
    let (out_w, out_h) = if cw > want_w {
        (want_w, ((want_w as f64) * (ch as f64) / (cw as f64)).round().max(1.0) as u32)
    } else {
        (cw, ch)
    };

    let rgb = if (out_w, out_h) != (cw, ch) {
        let src = fr::images::Image::from_vec_u8(cw, ch, cropped.into_raw(), fr::PixelType::U8x3)?;
        let mut dst = fr::images::Image::new(out_w, out_h, fr::PixelType::U8x3);
        let mut resizer = fr::Resizer::new();
        resizer.resize(&src, &mut dst, &fr::ResizeOptions::new().resize_alg(fr::ResizeAlg::Convolution(fr::FilterType::Lanczos3)))?;
        dst.into_vec()
    } else {
        cropped.into_raw()
    };

    let mut jpeg = Vec::with_capacity((out_w * out_h / 4) as usize);
    JpegEncoder::new_with_quality(&mut jpeg, quality).encode(&rgb, out_w, out_h, image::ExtendedColorType::Rgb8)?;
    let dpi = out_w as f64 / (box_mm.0 / 25.4);
    Ok(Prepared { jpeg, width: out_w, height: out_h, dpi })
}

/// Re-encode an upload (any supported format) as a JPEG, max 8000 px a side.
pub fn normalise_upload(bytes: &[u8]) -> Result<Prepared> {
    let img = decode(bytes)?;
    let (w, h) = (img.width(), img.height());
    let scale = (8000.0 / w.max(h) as f64).min(1.0);
    let img = if scale < 1.0 { img.resize((w as f64 * scale) as u32, (h as f64 * scale) as u32, image::imageops::FilterType::Lanczos3) } else { img };
    let rgb = img.to_rgb8();
    let (w, h) = (rgb.width(), rgb.height());
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 92).encode(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)?;
    Ok(Prepared { jpeg, width: w, height: h, dpi: 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 128]));
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, 90).encode(img.as_raw(), w, h, image::ExtendedColorType::Rgb8).unwrap();
        out
    }
    #[test]
    fn crops_to_box_aspect_and_limits_dpi() {
        let src = sample(4000, 3000);
        let p = prepare(&src, Crop::FULL, (210.0, 148.5), 300.0, 85).unwrap();
        assert_eq!(p.width, 2480);
        assert!((p.width as f64 / p.height as f64 - 210.0 / 148.5).abs() < 0.01);
        assert!((p.dpi - 300.0).abs() < 1.0);
    }
    #[test]
    fn estimate_matches_what_prints() {
        let bx = (210.0, 148.5);
        let crop = Crop { x: 0.1, y: 0.1, w: 0.5, h: 0.5 * 1000.0 / 700.0 / (210.0 / 148.5) };
        let printed = prepare(&sample(1000, 700), crop, bx, 300.0, 85).unwrap().dpi;
        assert!((estimate_dpi((1000.0, 700.0), crop, bx) - printed).abs() < 1.0);
        // The same photo with its size given before rotation.
        assert!((estimate_dpi((700.0, 1000.0), crop, bx) - printed).abs() < 1.0);
        // A tall photo in a wide frame, never positioned.
        let tall = prepare(&sample(700, 1000), Crop::FULL, bx, 300.0, 85).unwrap().dpi;
        assert!((estimate_dpi((700.0, 1000.0), Crop::FULL, bx) - tall).abs() < 1.0);
    }
    #[test]
    fn whole_box_keeps_every_edge() {
        let src = sample(1600, 900);
        let p = prepare(&src, Crop::FULL, whole_box(&src, 210.0).unwrap(), 300.0, 85).unwrap();
        assert!(p.width >= 1599 && p.height >= 899);
    }
    #[test]
    fn small_photo_reports_low_dpi() {
        let src = sample(1000, 700);
        let p = prepare(&src, Crop::FULL, (210.0, 148.5), 300.0, 85).unwrap();
        assert!(p.dpi < 200.0);
    }
}
