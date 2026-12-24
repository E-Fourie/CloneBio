//! Image decoding for the Gel Image Editor. The JS used UTIF.js for TIFF and the browser for PNG/JPEG/WebP/BMP; here the `image` crate
//! with only the png, jpeg and tiff features does all three. Pixels are kept as 16-bit values (8-bit values times 257), one channel for a
//! grey picture and three for colour, exactly as `setImage` does.
use image::DynamicImage;

pub struct Decoded { pub w: usize, pub h: usize, pub nc: usize, pub data: Vec<u16>, pub bits: u32 }

pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 { return Err("empty picture".into()); }
    Ok(match img {
        DynamicImage::ImageLuma8(b) => Decoded { w, h, nc: 1, data: b.as_raw().iter().map(|&v| v as u16 * 257).collect(), bits: 8 },
        DynamicImage::ImageLumaA8(_) => { let g = img.to_luma8(); Decoded { w, h, nc: 1, data: g.as_raw().iter().map(|&v| v as u16 * 257).collect(), bits: 8 } }
        DynamicImage::ImageLuma16(b) => Decoded { w, h, nc: 1, data: b.into_raw(), bits: 16 },
        DynamicImage::ImageLumaA16(_) => Decoded { w, h, nc: 1, data: img.to_luma16().into_raw(), bits: 16 },
        DynamicImage::ImageRgb16(_) | DynamicImage::ImageRgba16(_) => {
            let d = img.to_rgb16().into_raw();
            let step = (w * h / 20000).max(1);
            if is_grey16(&d, step) { Decoded { w, h, nc: 1, data: d.as_chunks::<3>().0.iter().map(|p| p[0]).collect(), bits: 16 } } else { Decoded { w, h, nc: 3, data: d, bits: 16 } }
        }
        DynamicImage::ImageRgb32F(_) | DynamicImage::ImageRgba32F(_) => {
            // 32-bit float TIFF: scaled from its own minimum and maximum, like the JS did
            let f = img.to_rgb32f().into_raw();
            let (mut mn, mut mx) = (f32::INFINITY, f32::NEG_INFINITY);
            for &v in &f { if v < mn { mn = v } if v > mx { mx = v } }
            let sc = if mx > mn { 65535.0 / (mx - mn) } else { 1.0 };
            let d: Vec<u16> = f.iter().map(|&v| ((v - mn) * sc).clamp(0.0, 65535.0) as u16).collect();
            let step = (w * h / 20000).max(1);
            if is_grey16(&d, step) { Decoded { w, h, nc: 1, data: d.as_chunks::<3>().0.iter().map(|p| p[0]).collect(), bits: 32 } } else { Decoded { w, h, nc: 3, data: d, bits: 32 } }
        }
        other => {
            let d = other.to_rgb8().into_raw();
            let n = w * h; let step = (n / 20000).max(1);
            let mut grey = true; let mut i = 0;
            while i < n { let o = i * 3; if (d[o] as i32 - d[o + 1] as i32).abs() > 2 || (d[o] as i32 - d[o + 2] as i32).abs() > 2 { grey = false; break; } i += step; }
            if grey { Decoded { w, h, nc: 1, data: d.as_chunks::<3>().0.iter().map(|p| p[0] as u16 * 257).collect(), bits: 8 } }
            else { Decoded { w, h, nc: 3, data: d.iter().map(|&v| v as u16 * 257).collect(), bits: 8 } }
        }
    })
}

fn is_grey16(d: &[u16], step: usize) -> bool {
    let n = d.len() / 3; let mut i = 0;
    while i < n { let o = i * 3; if (d[o] as i32 - d[o + 1] as i32).abs() > 600 || (d[o] as i32 - d[o + 2] as i32).abs() > 600 { return false; } i += step; }
    true
}
