//! A picture of what one of the app's own web views shows, taken by the system's web view: WebView2's
//! CapturePreview on Windows, WKWebView's takeSnapshot on macOS and WebKitGTK's snapshot on Linux.
//! It is how Google's embedded map, which the window cannot read, gets into a printed page
//! (`print::google`). The picture never leaves the app; only the part the print needs is kept.

use image::RgbImage;
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;

/// How long the web view may take to answer.
const WAIT: Duration = Duration::from_secs(15);

type Reply = Sender<Result<RgbImage, String>>;

/// The window's picture as RGB, transparent parts on white.
pub async fn take(webview: &tauri::Webview) -> Result<RgbImage, String> {
    let (tx, rx) = channel();
    let failed = tx.clone();
    webview
        .with_webview(move |view| {
            if let Err(e) = platform::start(view, tx) {
                let _ = failed.send(Err(e));
            }
        })
        .map_err(|e| format!("The window could not be captured ({e})."))?;
    tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(WAIT))
        .await
        .map_err(|e| format!("Capturing the window stopped unexpectedly: {e}"))?
        .map_err(|_| "The window did not answer when asked for a picture of the map.".to_string())?
}

/// A PNG or other picture the web view wrote, on white.
#[cfg(any(windows, target_os = "macos", test))]
fn decode(bytes: &[u8]) -> Result<RgbImage, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("The window picture could not be read ({e})."))?
        .to_rgba8();
    Ok(RgbImage::from_fn(img.width(), img.height(), |x, y| {
        let [r, g, b, a] = img.get_pixel(x, y).0;
        let over = |c: u8| ((u16::from(c) * u16::from(a) + 255 * (255 - u16::from(a))) / 255) as u8;
        image::Rgb([over(r), over(g), over(b)])
    }))
}

/// Cairo's 32-bit pixels (blue, green, red, alpha in memory on little-endian machines, with
/// colour already multiplied by alpha) as RGB on white. `alpha` is false for Cairo's RGB24.
#[cfg(any(target_os = "linux", test))]
fn from_cairo(data: &[u8], width: u32, height: u32, stride: usize, alpha: bool) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        let i = y as usize * stride + x as usize * 4;
        let px = u32::from_ne_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
        let a = if alpha { (px >> 24) as u8 } else { 255 };
        let white = 255 - a;
        let c = |shift: u32| ((px >> shift) as u8).saturating_add(white);
        image::Rgb([c(16), c(8), c(0)])
    })
}

#[cfg(windows)]
mod platform {
    use super::{decode, Reply};
    use webview2_com::CapturePreviewCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
    use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};
    use windows::Win32::UI::Shell::SHCreateMemStream;

    pub fn start(view: tauri::webview::PlatformWebview, reply: Reply) -> Result<(), String> {
        let fail = |e: windows::core::Error| format!("The window could not be captured ({e}).");
        // SAFETY: called on the window's own thread, as `with_webview` runs it; the stream and the
        // handler stay alive until WebView2 calls the handler.
        unsafe {
            let core = view.controller().CoreWebView2().map_err(fail)?;
            let stream = SHCreateMemStream(None).ok_or("The window could not be captured.")?;
            let written = stream.clone();
            let handler = CapturePreviewCompletedHandler::create(Box::new(move |done| {
                let result = done
                    .map_err(|e| format!("The window could not be captured ({e})."))
                    .and_then(|()| read_all(&written))
                    .and_then(|png| decode(&png));
                let _ = reply.send(result);
                Ok(())
            }));
            core.CapturePreview(
                COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                &stream,
                &handler,
            )
            .map_err(fail)
        }
    }

    /// Everything WebView2 wrote into the stream.
    unsafe fn read_all(stream: &IStream) -> Result<Vec<u8>, String> {
        let fail = |e: windows::core::Error| format!("The window picture could not be read ({e}).");
        let mut out = Vec::new();
        let mut buf = vec![0u8; 1 << 16];
        // SAFETY: the buffer outlives each call and the count read is checked against its size.
        unsafe {
            stream.Seek(0, STREAM_SEEK_SET, None).map_err(fail)?;
            loop {
                let mut read = 0u32;
                stream
                    .Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut read))
                    .ok()
                    .map_err(fail)?;
                if read == 0 {
                    break;
                }
                out.extend_from_slice(&buf[..(read as usize).min(buf.len())]);
            }
        }
        Ok(out)
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::{decode, Reply};
    use block2::RcBlock;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
    use objc2_foundation::{NSDictionary, NSError};
    use objc2_web_kit::WKWebView;

    pub fn start(view: tauri::webview::PlatformWebview, reply: Reply) -> Result<(), String> {
        let ptr = view.inner().cast::<WKWebView>();
        // SAFETY: Tauri hands over its live WKWebView, on the main thread, for this call.
        let web = unsafe { ptr.as_ref() }.ok_or("The window could not be captured.")?;
        let done = RcBlock::new(move |image: *mut NSImage, _error: *mut NSError| {
            // SAFETY: WebKit passes a valid image or null.
            let result = unsafe { image.as_ref() }
                .ok_or_else(|| "The window could not be captured.".to_string())
                .and_then(png)
                .and_then(|bytes| decode(&bytes));
            let _ = reply.send(result);
        });
        // SAFETY: no configuration means the whole visible view; the block is kept by WebKit.
        unsafe { web.takeSnapshotWithConfiguration_completionHandler(None, &done) };
        Ok(())
    }

    /// The image as PNG bytes, through its bitmap.
    fn png(image: &NSImage) -> Result<Vec<u8>, String> {
        let fail = || "The window picture could not be read.".to_string();
        let tiff = image.TIFFRepresentation().ok_or_else(fail)?;
        let rep = NSBitmapImageRep::imageRepWithData(&tiff).ok_or_else(fail)?;
        // SAFETY: an empty property dictionary is valid for PNG.
        let data = unsafe {
            rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
        }
        .ok_or_else(fail)?;
        Ok(data.to_vec())
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::{from_cairo, Reply};
    use webkit2gtk::{SnapshotOptions, SnapshotRegion, WebViewExt};

    pub fn start(view: tauri::webview::PlatformWebview, reply: Reply) -> Result<(), String> {
        view.inner().snapshot(
            SnapshotRegion::Visible,
            SnapshotOptions::empty(),
            None::<&webkit2gtk::gio::Cancellable>,
            move |result| {
                let _ = reply.send(
                    result
                        .map_err(|e| format!("The window could not be captured ({e})."))
                        .and_then(rgb),
                );
            },
        );
        Ok(())
    }

    fn rgb(surface: cairo::Surface) -> Result<image::RgbImage, String> {
        let fail = || "The window picture could not be read.".to_string();
        let img = cairo::ImageSurface::try_from(surface).map_err(|_| fail())?;
        let alpha = match img.format() {
            cairo::Format::ARgb32 => true,
            cairo::Format::Rgb24 => false,
            _ => return Err(fail()),
        };
        let (w, h) = (img.width().max(0) as u32, img.height().max(0) as u32);
        let stride = img.stride().max(0) as usize;
        let mut out = None;
        img.with_data(|data| {
            if data.len() >= stride * h as usize && stride >= w as usize * 4 {
                out = Some(from_cairo(data, w, h, stride, alpha));
            }
        })
        .map_err(|_| fail())?;
        out.ok_or_else(fail)
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod platform {
    use super::Reply;

    pub fn start(_view: tauri::webview::PlatformWebview, _reply: Reply) -> Result<(), String> {
        Err("Capturing the window is not supported on this system.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cairo_pixels_are_unpremultiplied_onto_white() {
        // Two pixels: opaque red, and half-transparent blue (premultiplied 0x80 blue, alpha 0x80).
        let px = [0xffff_0000u32, 0x8000_0080u32];
        let data: Vec<u8> = px.iter().flat_map(|p| p.to_ne_bytes()).collect();
        let img = from_cairo(&data, 2, 1, 8, true);
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0]);
        assert_eq!(img.get_pixel(1, 0).0, [127, 127, 255]);
        let opaque = from_cairo(&data, 2, 1, 8, false);
        assert_eq!(opaque.get_pixel(1, 0).0, [0, 0, 128]);
    }

    #[test]
    fn a_png_with_transparency_lands_on_white() {
        let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 0]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(decode(&png).unwrap().get_pixel(0, 0).0, [255, 255, 255]);
    }
}
