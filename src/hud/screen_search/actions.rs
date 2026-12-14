use arboard::{Clipboard, ImageData};
use image::{codecs::jpeg::JpegEncoder, imageops, DynamicImage, RgbaImage};
use std::borrow::Cow;
use std::time::Duration;
use url::Url;

pub(super) const LENS_PAGE: &str = "https://images.google.com/";
const LENS_UPLOAD: &str = "https://lens.google.com/v3/upload";

#[derive(PartialEq, Eq)]
pub(super) enum QrAction {
    OpenLink(String),
    CopyWifiPassword { network: String, password: String },
    CopyText(String),
}

pub(super) fn detect_qr(image: &RgbaImage) -> Vec<QrAction> {
    let gray = imageops::grayscale(image);
    let mut decoder = quircs::Quirc::default();
    let mut actions = Vec::new();
    for code in decoder
        .identify(gray.width() as usize, gray.height() as usize, gray.as_raw())
        .flatten()
    {
        let Ok(result) = code.decode() else {
            continue;
        };
        let Ok(text) = String::from_utf8(result.payload) else {
            continue;
        };
        if let Some(action) = qr_action(&text) {
            if !actions.contains(&action) {
                actions.push(action);
            }
        }
    }
    actions
}

fn qr_action(text: &str) -> Option<QrAction> {
    if let Some(payload) = text.strip_prefix("WIFI:") {
        let fields = wifi_fields(payload);
        let network = fields.iter().find(|(key, _)| key == "S")?.1.clone();
        let password = fields.iter().find(|(key, _)| key == "P")?.1.clone();
        return (!password.is_empty()).then_some(QrAction::CopyWifiPassword { network, password });
    }

    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if let Ok(url) = Url::parse(text) {
        if matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
        {
            return Some(QrAction::OpenLink(url.into()));
        }
    }
    Some(QrAction::CopyText(text.to_owned()))
}

fn wifi_fields(payload: &str) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    let mut key = String::new();
    let mut value = String::new();
    let mut in_value = false;
    let mut escape = false;
    for ch in payload.chars() {
        match ch {
            ':' if !escape && !in_value => in_value = true,
            ';' if !escape => {
                if in_value {
                    fields.push((std::mem::take(&mut key), std::mem::take(&mut value)));
                } else {
                    key.clear();
                }
                in_value = false;
            }
            '\\' if !escape => escape = true,
            _ => {
                if in_value {
                    value.push(ch);
                } else {
                    key.push(ch);
                }
                escape = false;
            }
        }
    }
    if in_value && !escape {
        fields.push((key, value));
    }
    fields
}

pub(super) fn copy_image(clipboard: &mut Clipboard, image: &RgbaImage) -> Result<(), String> {
    clipboard
        .set_image(ImageData {
            width: image.width() as usize,
            height: image.height() as usize,
            bytes: Cow::Borrowed(image.as_raw()),
        })
        .map_err(|error| error.to_string())
}

pub(super) fn save_image(
    image: &RgbaImage,
    dir: &std::path::Path,
    file_name: &str,
    save_without_asking: bool,
) -> Result<Option<String>, String> {
    let path = if save_without_asking {
        std::fs::create_dir_all(dir)
            .map_err(|error| format!("Couldn't create the save folder. {error}"))?;
        dir.join(file_name)
    } else {
        let _ = std::fs::create_dir_all(dir);
        let Some(path) = rfd::FileDialog::new()
            .set_title("Save screen selection")
            .set_directory(dir)
            .set_file_name(file_name)
            .add_filter("PNG image", &["png"])
            .save_file()
        else {
            return Ok(None);
        };
        path
    };
    image
        .save_with_format(&path, image::ImageFormat::Png)
        .map(|()| Some(format!("Saved {}", path.display())))
        .map_err(|error| format!("Couldn't save the image. {error}"))
}

pub(crate) fn read_text(image: &RgbaImage) -> Result<String, String> {
    let text = recognize_text(image)?;
    if text.trim().is_empty() {
        return Err("No text was found in the selection.".into());
    }
    Ok(text)
}

#[cfg(target_os = "windows")]
fn recognize_text(image: &RgbaImage) -> Result<String, String> {
    native_ocr(image).or_else(|windows_error| {
        tesseract_ocr(image).map_err(|error| format!("{windows_error} {error}"))
    })
}

#[cfg(target_os = "windows")]
fn native_ocr(image: &RgbaImage) -> Result<String, String> {
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    struct ComApartment;
    impl Drop for ComApartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
        .ok()
        .map_err(|error| format!("Couldn't initialize Windows OCR. {error}"))?;
    let _apartment = ComApartment;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .or_else(|_| {
            OcrEngine::AvailableRecognizerLanguages()?
                .GetAt(0)
                .and_then(|language| OcrEngine::TryCreateFromLanguage(&language))
        })
        .map_err(|_| {
            "Windows OCR requires an installed language pack with OCR support.".to_owned()
        })?;

    let gray = imageops::grayscale(image);
    let max = OcrEngine::MaxImageDimension().unwrap_or(2048).max(64);
    let gray = if gray.width().max(gray.height()) > max {
        DynamicImage::ImageLuma8(gray)
            .resize(max, max, imageops::FilterType::Triangle)
            .into_luma8()
    } else {
        gray
    };
    let result = (|| -> windows::core::Result<String> {
        let writer = DataWriter::new()?;
        writer.WriteBytes(gray.as_raw())?;
        let buffer = writer.DetachBuffer()?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &buffer,
            BitmapPixelFormat::Gray8,
            gray.width() as i32,
            gray.height() as i32,
        )?;
        let lines = engine.RecognizeAsync(&bitmap)?.get()?.Lines()?;
        let mut text = Vec::new();
        for line in lines {
            text.push(line.Text()?.to_string_lossy());
        }
        Ok(text.join("\n"))
    })();
    result.map_err(|error| format!("Windows OCR failed. {error}"))
}

#[cfg(not(target_os = "windows"))]
fn recognize_text(image: &RgbaImage) -> Result<String, String> {
    tesseract_ocr(image)
}

fn tesseract_ocr(image: &RgbaImage) -> Result<String, String> {
    use image::{codecs::png::PngEncoder, ImageEncoder};
    use std::process::{Command, Stdio};

    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|error| error.to_string())?;
    let mut command = Command::new("tesseract");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .args(["stdin", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Install Tesseract with a recognition language and add it to PATH to use text recognition.".to_owned())?;
    // Drain stdout while sending the image, so large OCR results cannot block
    // the subprocess on a full pipe.
    let input = child.stdin.take();
    let output = std::thread::scope(|scope| {
        scope.spawn(move || {
            if let Some(mut input) = input {
                use std::io::Write;
                let _ = input.write_all(&png);
            }
        });
        child.wait_with_output()
    })
    .map_err(|error| format!("Couldn't read Tesseract output. {error}"))?;
    if !output.status.success() {
        return Err(
            "Tesseract couldn't read this selection. Check that its language data is installed."
                .into(),
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

pub(super) fn translate_url(text: &str) -> String {
    format!(
        "https://translate.google.com/?sl=auto&tl=en&op=translate&text={}",
        urlencoding::encode(text)
    )
}

pub(super) fn search_image(image: &RgbaImage) -> Result<String, String> {
    let image = DynamicImage::ImageRgba8(image.clone());
    let image = if image.width().max(image.height()) > 1200 {
        image
            .resize(1200, 1200, imageops::FilterType::Triangle)
            .into_rgb8()
    } else {
        image.into_rgb8()
    };
    let boundary = format!(
        "skar-crop-{}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
    );
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"processed_image_dimensions\"\r\n\r\n{},{}\r\n\
         --{boundary}\r\nContent-Disposition: form-data; name=\"encoded_image\"; filename=\"selection.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n",
        image.width(), image.height()
    )
    .into_bytes();
    JpegEncoder::new_with_quality(&mut body, 85)
        .encode_image(&image)
        .map_err(|error| format!("Couldn't prepare the image. {error}"))?;
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let upload = format!(
        "{LENS_UPLOAD}?ep=ccm&st={}",
        chrono::Utc::now().timestamp_millis()
    );
    let response = ureq::AgentBuilder::new()
        .tls_connector(std::sync::Arc::new(
            native_tls::TlsConnector::new().map_err(|error| error.to_string())?,
        ))
        .redirects(0)
        .timeout(Duration::from_secs(12))
        .build()
        .post(&upload)
        .set(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        )
        .send_bytes(&body)
        .map_err(|error| format!("Google Lens upload failed. {error}"))?;
    let result = response
        .header("Location")
        .and_then(|target| Url::parse(LENS_UPLOAD).ok()?.join(target).ok())
        .filter(|url| {
            url.scheme() == "https"
                && matches!(url.host_str(), Some("lens.google.com" | "www.google.com"))
                && url.path() == "/search"
        });
    result
        .map(Into::into)
        .ok_or_else(|| "Google Lens didn't return a search result.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wifi_fields_handle_escaped_delimiters_and_preserve_spaces() {
        let action = qr_action(r"WIFI:T:WPA;S:Ridge\;Hut;P: pass\:word\\x ;;");
        assert!(matches!(
            action,
            Some(QrAction::CopyWifiPassword { network, password })
                if network == "Ridge;Hut" && password == " pass:word\\x "
        ));
        assert!(qr_action("WIFI:T:nopass;S:Visitors;;").is_none());
    }

    #[test]
    fn qr_links_only_open_http_and_https() {
        assert!(matches!(
            qr_action("https://example.com"),
            Some(QrAction::OpenLink(_))
        ));
        for text in [
            "file:///C:/test",
            "javascript:alert(1)",
            "https://name:pw@example.com",
        ] {
            assert!(matches!(qr_action(text), Some(QrAction::CopyText(_))));
        }
    }

    #[test]
    fn scans_a_generated_wifi_qr_at_screenshot_scale() {
        let code = qrcode::QrCode::new("WIFI:T:WPA;S:Test network;P:demo1234;;").unwrap();
        let margin = 4;
        let grid = code.width() + margin * 2;
        let scale = 5;
        let mut pixels = RgbaImage::from_pixel(
            (grid * scale) as u32,
            (grid * scale) as u32,
            image::Rgba([255, 255, 255, 255]),
        );
        for y in 0..code.width() {
            for x in 0..code.width() {
                if code[(x, y)] == qrcode::Color::Dark {
                    let left = (x + margin) * scale;
                    let top = (y + margin) * scale;
                    for j in top..top + scale {
                        for i in left..left + scale {
                            pixels.put_pixel(i as u32, j as u32, image::Rgba([0, 0, 0, 255]));
                        }
                    }
                }
            }
        }
        assert!(matches!(
            detect_qr(&pixels).as_slice(),
            [QrAction::CopyWifiPassword { network, password }] if network == "Test network" && password == "demo1234"
        ));
    }
}
