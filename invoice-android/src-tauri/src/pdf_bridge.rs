use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use invoice_core::models::{CloudSettingsResponse, InvoicePreviewInput, InvoiceRenderData};
use invoice_core::renderer::{default_logo_data_uri, render_invoice_pdf_bytes};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static PDF_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

const MAX_IMAGE_UPLOAD_BYTES: usize = 512_000;
const PNG_MAGIC: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
const JPEG_MAGIC: &[u8] = &[0xFF, 0xD8, 0xFF];

fn sanitize_filename_segment(raw: &str, max_chars: usize) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            out.push(ch);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches(['_', '-']);
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    trimmed
        .chars()
        .take(max_chars)
        .collect::<String>()
        .trim_end_matches(['_', '-'])
        .to_string()
}

/// Builds a path-safe PDF filename from `invoice_no` and `bill_to`.
pub fn build_pdf_filename(invoice_no: &str, bill_to: &str) -> String {
    let no_part = sanitize_filename_segment(invoice_no, 64);
    let no_clean = if no_part.is_empty() {
        "DRAFT".to_string()
    } else {
        no_part
    };
    let bill_part = sanitize_filename_segment(bill_to, 64);
    if bill_part.is_empty() {
        format!("Invoice_{}.pdf", no_clean)
    } else {
        format!("Invoice_{}_{}.pdf", no_clean, bill_part)
    }
}

/// Validates base64 image uploads (raw base64 or `data:image/...;base64,...`) against 500 KB and PNG/JPEG magic bytes.
pub fn validate_image_upload(data_base64: &str) -> Result<(&'static str, String), String> {
    let trimmed = data_base64.trim();
    let payload = if trimmed.to_ascii_lowercase().starts_with("data:") {
        let lower = trimmed.to_ascii_lowercase();
        let marker_idx = lower
            .find(";base64,")
            .ok_or_else(|| "Format data URI gambar harus menggunakan encoding base64.".to_string())?;
        &trimmed[marker_idx + ";base64,".len()..]
    } else {
        trimmed
    };

    let clean_b64: String = payload
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    if clean_b64.is_empty() {
        return Err("Berkas gambar tidak boleh kosong.".to_string());
    }

    let decoded = BASE64
        .decode(&clean_b64)
        .map_err(|_| "Data gambar base64 tidak valid.".to_string())?;

    if decoded.len() > MAX_IMAGE_UPLOAD_BYTES {
        return Err(
            "Ukuran gambar melebihi batas maksimum 500 KB (512.000 byte).".to_string(),
        );
    }

    if decoded.starts_with(PNG_MAGIC) {
        Ok(("image/png", clean_b64))
    } else if decoded.starts_with(JPEG_MAGIC) {
        Ok(("image/jpeg", clean_b64))
    } else {
        Err("Format gambar harus PNG atau JPEG yang valid.".to_string())
    }
}

/// Builds `InvoiceRenderData` from preview input + cloud settings, falling back to the bundled default logo.
pub fn build_render_data(
    input: &InvoicePreviewInput,
    settings: &CloudSettingsResponse,
) -> InvoiceRenderData {
    let settings_map = settings.to_settings_map();
    let logo_data_uri = if settings.logo_data_uri.trim().is_empty() {
        default_logo_data_uri()
    } else {
        settings.logo_data_uri.clone()
    };
    let signature_data_uri = settings
        .signature_data_uri
        .as_ref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    InvoiceRenderData::from_preview_input_with_assets(
        input,
        &settings_map,
        logo_data_uri,
        signature_data_uri,
    )
}

/// Renders an A4 invoice PDF into `<cache_dir>/shared_invoices/<sanitized>.pdf`.
pub fn render_pdf_to_temp_file(
    cache_dir: &Path,
    input: &InvoicePreviewInput,
    settings: &CloudSettingsResponse,
) -> Result<(PathBuf, String), String> {
    let render_data = build_render_data(input, settings);
    let pdf_bytes = render_invoice_pdf_bytes(&render_data)?;
    let file_name = build_pdf_filename(&render_data.invoice_no, &render_data.bill_to);

    let shared_dir = cache_dir.join("shared_invoices");
    fs::create_dir_all(&shared_dir)
        .map_err(|e| format!("Gagal membuat direktori cache PDF: {}", e))?;

    let temp_path = shared_dir.join(&file_name);
    let seq = PDF_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let partial_path = shared_dir.join(format!(
        ".{}.{}.{}.tmp",
        file_name,
        std::process::id(),
        seq
    ));
    fs::write(&partial_path, &pdf_bytes)
        .map_err(|e| format!("Gagal menyimpan berkas PDF sementara: {}", e))?;
    fs::rename(&partial_path, &temp_path)
        .map_err(|e| format!("Gagal memfinalisasi berkas PDF sementara: {}", e))?;

    Ok((temp_path, file_name))
}

/// Copies a rendered PDF to a target directory (used on host and unit tests).
pub fn save_pdf_to_dir(
    temp_path: &Path,
    target_dir: &Path,
    file_name: &str,
) -> Result<PathBuf, String> {
    fs::create_dir_all(target_dir)
        .map_err(|e| format!("Gagal membuat direktori tujuan PDF: {}", e))?;
    let safe_name = Path::new(file_name)
        .file_name()
        .ok_or_else(|| "Nama berkas PDF tidak valid.".to_string())?;
    let dest = target_dir.join(safe_name);
    fs::copy(temp_path, &dest)
        .map_err(|e| format!("Gagal menyimpan berkas PDF ke Downloads: {}", e))?;
    Ok(dest)
}

#[cfg(target_os = "android")]
pub struct SharePdfHandle<R: tauri::Runtime>(pub tauri::plugin::PluginHandle<R>);

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SharePdfArgs<'a> {
    path: &'a str,
    title: &'a str,
}

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SavePdfArgs<'a> {
    path: &'a str,
    file_name: &'a str,
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
struct SavePdfResult {
    #[serde(default)]
    location: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

#[cfg(target_os = "android")]
pub fn save_pdf_to_downloads_file<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    temp_path: &Path,
    file_name: &str,
) -> Result<String, String> {
    use tauri::Manager;
    let bridge = app.state::<SharePdfHandle<R>>();
    let path_str = temp_path
        .to_str()
        .ok_or_else(|| "Path berkas PDF tidak valid.".to_string())?;
    let res: SavePdfResult = bridge
        .0
        .run_mobile_plugin(
            "savePdfToDownloads",
            SavePdfArgs {
                path: path_str,
                file_name,
            },
        )
        .map_err(|e| format!("Gagal menyimpan PDF ke Downloads Android: {}", e))?;
    Ok(res
        .location
        .or(res.message)
        .unwrap_or_else(|| format!("Downloads/{}", file_name)))
}

#[cfg(target_os = "android")]
pub fn share_pdf_file<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    temp_path: &Path,
    title: &str,
) -> Result<(), String> {
    use tauri::Manager;
    let bridge = app.state::<SharePdfHandle<R>>();
    let path_str = temp_path
        .to_str()
        .ok_or_else(|| "Path berkas PDF tidak valid.".to_string())?;
    bridge
        .0
        .run_mobile_plugin::<serde_json::Value>(
            "sharePdf",
            SharePdfArgs {
                path: path_str,
                title,
            },
        )
        .map(|_| ())
        .map_err(|e| format!("Gagal membuka dialog Bagikan PDF Android: {}", e))
}

#[cfg(not(target_os = "android"))]
pub fn save_pdf_to_downloads_file<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    temp_path: &Path,
    file_name: &str,
) -> Result<String, String> {
    use tauri::Manager;
    let downloads_dir = app
        .path()
        .download_dir()
        .or_else(|_| {
            temp_path
                .parent()
                .map(Path::to_path_buf)
                .ok_or_else(|| tauri::Error::InvalidIcon(std::io::Error::other("missing dir")))
        })
        .map_err(|e| format!("Gagal menentukan folder Downloads: {}", e))?;
    let dest = save_pdf_to_dir(temp_path, &downloads_dir, file_name)?;
    Ok(dest.to_string_lossy().to_string())
}

#[cfg(not(target_os = "android"))]
pub fn share_pdf_file<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
    temp_path: &Path,
    _title: &str,
) -> Result<(), String> {
    if !temp_path.is_file() {
        return Err("Berkas PDF sementara tidak ditemukan.".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use base64::Engine;
    use invoice_core::models::InvoiceItemInput;
    use invoice_core::renderer::default_logo_data_uri;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestTempDir {
        path: PathBuf,
    }

    impl TestTempDir {
        fn new(prefix: &str) -> Self {
            let id = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "anda_invoice_pdf_test_{}_{}_{}",
                prefix,
                std::process::id(),
                id
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TestTempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn sample_settings(logo_data_uri: &str) -> CloudSettingsResponse {
        CloudSettingsResponse {
            business_name: "ANDA BUNGALOWS".to_string(),
            business_address: "Jl. Pariwisata Pantai Kuta, Lombok".to_string(),
            contact_number: "+62 818-0000-0000".to_string(),
            bank_name: "Bank BRI".to_string(),
            bank_account_name: "Muhammad Syahid Rama".to_string(),
            bank_account_number: "0191-0109-2262-508".to_string(),
            payment_note: "Transfer".to_string(),
            default_tax_rate: 10.0,
            issued_city: "Kuta".to_string(),
            signer_name: "Agus Sumardi Wijaya".to_string(),
            signer_title: "Manager".to_string(),
            signature_mode: "digital".to_string(),
            has_custom_logo: !logo_data_uri.is_empty(),
            has_custom_signature: false,
            logo_data_uri: logo_data_uri.to_string(),
            signature_data_uri: None,
        }
    }

    fn sample_preview_input() -> InvoicePreviewInput {
        InvoicePreviewInput {
            invoice_no: Some("INV/ABR-RM/XII/2026/001".to_string()),
            invoice_type: "room".to_string(),
            bill_to: "PT Bali Tour".to_string(),
            bill_to_contact: Some("+62 812-1111-2222".to_string()),
            issue_date: "2026-12-02".to_string(),
            payment_due: "2026-12-03".to_string(),
            check_in_date: Some("2026-12-02".to_string()),
            check_out_date: Some("2026-12-04".to_string()),
            event_date: None,
            discount_type: "none".to_string(),
            discount_value: 0.0,
            tax_enabled: false,
            tax_rate: 10.0,
            down_payment: 0.0,
            settlement_amount: 0.0,
            notes: None,
            signature_mode: Some("none".to_string()),
            signer_name: None,
            signer_title: None,
            issued_city: None,
            status: None,
            bank_name: None,
            bank_account_name: None,
            bank_account_number: None,
            payment_note: None,
            items: vec![InvoiceItemInput {
                description: "Deluxe Bungalow".to_string(),
                qty: 1.0,
                duration: Some(2.0),
                unit_price: 850_000.0,
            }],
        }
    }

    #[test]
    fn test_build_pdf_filename_sanitizes_slashes_and_traversal() {
        assert_eq!(
            build_pdf_filename("INV/ABR-RM/XII/2026/001", "../PT Bali / Tour"),
            "Invoice_INV_ABR-RM_XII_2026_001_PT_Bali_Tour.pdf"
        );
    }

    #[test]
    fn test_validate_image_upload_enforces_size_and_magic_bytes() {
        // Valid PNG magic bytes
        let png_bytes = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x01];
        let png_b64 = BASE64.encode(&png_bytes);
        assert_eq!(
            validate_image_upload(&png_b64).expect("valid raw png"),
            ("image/png", png_b64.clone())
        );

        // Valid JPEG magic bytes via data URI
        let jpg_bytes = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        let jpg_b64 = BASE64.encode(&jpg_bytes);
        let jpg_uri = format!("data:image/jpeg;base64,{}", jpg_b64);
        assert_eq!(
            validate_image_upload(&jpg_uri).expect("valid data uri jpeg"),
            ("image/jpeg", jpg_b64)
        );

        // Non-PNG/JPEG bytes must be rejected
        let plain_b64 = BASE64.encode(b"<html>not an image</html>");
        assert!(validate_image_upload(&plain_b64).is_err());

        // > 512_000 decoded bytes must be rejected
        let mut oversized = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        oversized.resize(512_001, 0xAA);
        let oversized_b64 = BASE64.encode(&oversized);
        assert!(validate_image_upload(&oversized_b64).is_err());
    }

    #[test]
    fn test_build_render_data_default_logo_fallback_and_render_pdf_to_temp_file() {
        let preview = sample_preview_input();
        let settings = sample_settings("");

        let render_data = build_render_data(&preview, &settings);
        assert_eq!(render_data.logo_data_uri, default_logo_data_uri());

        let temp = TestTempDir::new("pdf_temp");
        let (pdf_path, file_name) =
            render_pdf_to_temp_file(&temp.path, &preview, &settings).expect("render pdf");

        assert_eq!(file_name, "Invoice_INV_ABR-RM_XII_2026_001_PT_Bali_Tour.pdf");
        assert!(
            pdf_path.starts_with(temp.path.join("shared_invoices")),
            "expected path inside shared_invoices: {:?}",
            pdf_path
        );
        let bytes = std::fs::read(&pdf_path).expect("read pdf file");
        assert!(bytes.starts_with(b"%PDF-"));
    }
}
