//! The clipboard side of the Gel Image Editor: Copy image (done through the window library, `Context::copy_image`) and Paste a picture
//! (a screenshot or a copied image becomes a new picture; `openImage({ name, bytes })` in the JS).
use std::sync::atomic::{AtomicBool, Ordering};

static PASTE_REQUEST: AtomicBool = AtomicBool::new(false);
/// The Mac menu's Paste found no text on the clipboard: the picture view in front, if any, tries a picture (egui turns Cmd+V into a text
/// paste only, so a picture on the clipboard would otherwise be ignored).
pub fn request_paste() { PASTE_REQUEST.store(true, Ordering::SeqCst); }
pub(crate) fn take_paste_request() -> bool { PASTE_REQUEST.swap(false, Ordering::SeqCst) }

/// A picture on the system clipboard as PNG bytes, or `None` (no picture there, or no clipboard on this system).
#[cfg(any(target_os = "macos", windows))]
pub fn read_image_png() -> Option<Vec<u8>> {
    let mut cb = arboard::Clipboard::new().ok()?;
    let img = cb.get_image().ok()?;
    rgba_to_png(img.width as u32, img.height as u32, img.bytes.into_owned())
}
#[cfg(not(any(target_os = "macos", windows)))]
pub fn read_image_png() -> Option<Vec<u8>> { None }

/// RGBA pixels as a PNG file.
pub fn rgba_to_png(w: u32, h: u32, rgba: Vec<u8>) -> Option<Vec<u8>> {
    let buf = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(w, h, rgba)?;
    let mut out = std::io::Cursor::new(Vec::new());
    buf.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}
/// PNG (or any decodable) bytes as the window library's picture, for Copy image.
pub fn to_color_image(bytes: &[u8]) -> Option<eframe::egui::ColorImage> {
    let im = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some(eframe::egui::ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw()))
}
