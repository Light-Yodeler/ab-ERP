use crate::calculator::{
    compute_preview_lenient, format_display_date, format_idr, format_qty, normalize_signature_mode,
    setting_or_default, DEFAULT_BANK_ACCOUNT_NAME, DEFAULT_BANK_ACCOUNT_NUMBER, DEFAULT_BANK_NAME,
    DEFAULT_ISSUED_CITY, DEFAULT_PAYMENT_NOTE, DEFAULT_SIGNATURE_MODE, DEFAULT_SIGNER_NAME,
    DEFAULT_SIGNER_TITLE, DEFAULT_TAX_RATE,
};
use crate::models::{InvoicePreviewInput, InvoiceRenderData, InvoiceSettingsPayload};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use chrono::NaiveDate;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use svg2pdf::usvg;

const DEFAULT_LOGO_PNG: &[u8] = include_bytes!("../assets/cert_logo_default.png");

const FONT_NUNITO_SANS_CONDENSED: &[u8] =
    include_bytes!("../assets/fonts/NunitoSansCondensed-Regular.ttf");
const FONT_SOURCE_SERIF_REGULAR: &[u8] =
    include_bytes!("../assets/fonts/SourceSerifPro-Regular.ttf");
const FONT_SOURCE_SERIF_BOLD: &[u8] =
    include_bytes!("../assets/fonts/SourceSerifPro-Bold.ttf");
const FONT_LIBRE_BASKERVILLE: &[u8] =
    include_bytes!("../assets/fonts/LibreBaskerville-Regular.ttf");
const FONT_ROBOTO_REGULAR: &[u8] =
    include_bytes!("../assets/fonts/Roboto-Regular.ttf");

const MM_PER_PT: f64 = 25.4 / 72.0;
const ALLOWED_LOGO_FILES: &[&str] = &["custom_logo.png", "custom_logo.jpg"];
const ALLOWED_SIGNATURE_FILES: &[&str] = &["custom_signature.png", "custom_signature.jpg"];

/// Loads all 5 bundled OpenType/TrueType fonts into an isolated fontdb.
pub fn load_bundled_fontdb() -> usvg::fontdb::Database {
    let mut db = usvg::fontdb::Database::new();
    db.load_font_data(FONT_NUNITO_SANS_CONDENSED.to_vec());
    db.load_font_data(FONT_SOURCE_SERIF_REGULAR.to_vec());
    db.load_font_data(FONT_SOURCE_SERIF_BOLD.to_vec());
    db.load_font_data(FONT_LIBRE_BASKERVILLE.to_vec());
    db.load_font_data(FONT_ROBOTO_REGULAR.to_vec());
    db
}

/// Returns the bundled default logo as a `data:image/png;base64,...` URI.
pub fn default_logo_data_uri() -> String {
    format!("data:image/png;base64,{}", BASE64.encode(DEFAULT_LOGO_PNG))
}

fn read_safe_asset_data_uri(
    cert_assets_dir: &Path,
    file_name: Option<&str>,
    allowed: &[&str],
) -> Option<String> {
    let clean = file_name?.trim();
    if !allowed.contains(&clean) {
        return None;
    }
    let path = cert_assets_dir.join(clean);
    let bytes = fs::read(path).ok()?;
    let mime = if clean.ends_with(".jpg") {
        "image/jpeg"
    } else {
        "image/png"
    };
    Some(format!("data:{};base64,{}", mime, BASE64.encode(&bytes)))
}

/// Loads a custom logo from `cert_assets_dir` or falls back to the bundled default logo PNG.
pub fn load_logo_data_uri_from_dir(cert_assets_dir: &Path, custom_file: Option<&str>) -> String {
    read_safe_asset_data_uri(cert_assets_dir, custom_file, ALLOWED_LOGO_FILES)
        .unwrap_or_else(default_logo_data_uri)
}

/// Loads a custom signature/stamp from `cert_assets_dir` if present and allowlisted.
pub fn load_signature_data_uri_from_dir(
    cert_assets_dir: &Path,
    custom_file: Option<&str>,
) -> Option<String> {
    read_safe_asset_data_uri(cert_assets_dir, custom_file, ALLOWED_SIGNATURE_FILES)
}

impl InvoiceRenderData {
    /// Builds render-ready invoice data using pre-resolved asset data URIs (cloud/mobile/desktop).
    pub fn from_preview_input_with_assets(
        input: &InvoicePreviewInput,
        settings: &HashMap<String, String>,
        logo_data_uri: String,
        signature_data_uri: Option<String>,
    ) -> Self {
        let mut data = compute_preview_lenient(input, settings);
        data.logo_data_uri = logo_data_uri;
        data.signature_data_uri = if data.signature_mode == "digital" {
            signature_data_uri
        } else {
            None
        };
        data
    }

    /// Builds render-ready invoice data from live form input and local desktop asset files.
    pub fn from_preview_input(
        input: &InvoicePreviewInput,
        cert_assets_dir: &Path,
        settings: &HashMap<String, String>,
    ) -> Self {
        let logo_file = settings.get("certLogoFile").map(String::as_str);
        let sig_file = settings.get("certSignatureFile").map(String::as_str);
        let logo_uri = load_logo_data_uri_from_dir(cert_assets_dir, logo_file);
        let sig_uri = load_signature_data_uri_from_dir(cert_assets_dir, sig_file);
        Self::from_preview_input_with_assets(input, settings, logo_uri, sig_uri)
    }
}

/// Builds the full invoice settings payload including inline logo and signature preview URIs.
pub fn build_invoice_settings_payload(
    cert_assets_dir: &Path,
    settings: &HashMap<String, String>,
) -> InvoiceSettingsPayload {
    let logo_file = settings.get("certLogoFile").map(String::as_str);
    let sig_file = settings.get("certSignatureFile").map(String::as_str);
    let default_logo = default_logo_data_uri();
    let logo_uri = load_logo_data_uri_from_dir(cert_assets_dir, logo_file);
    let has_custom_logo = logo_file.map(|s| !s.trim().is_empty()).unwrap_or(false)
        && logo_uri != default_logo;
    let signature_data_uri = load_signature_data_uri_from_dir(cert_assets_dir, sig_file);
    let has_custom_signature = signature_data_uri.is_some();

    let default_tax_rate = settings
        .get("invDefaultTaxRate")
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && (0.0..=100.0).contains(v))
        .unwrap_or(DEFAULT_TAX_RATE);

    let signature_mode = normalize_signature_mode(
        settings.get("invSignatureMode").map(String::as_str),
        DEFAULT_SIGNATURE_MODE,
    )
    .unwrap_or_else(|_| DEFAULT_SIGNATURE_MODE.to_string());

    InvoiceSettingsPayload {
        bank_name: setting_or_default(settings, "invBankName", DEFAULT_BANK_NAME),
        bank_account_name: setting_or_default(
            settings,
            "invBankAccountName",
            DEFAULT_BANK_ACCOUNT_NAME,
        ),
        bank_account_number: setting_or_default(
            settings,
            "invBankAccountNumber",
            DEFAULT_BANK_ACCOUNT_NUMBER,
        ),
        payment_note: setting_or_default(settings, "invPaymentNote", DEFAULT_PAYMENT_NOTE),
        default_tax_rate,
        issued_city: setting_or_default(settings, "invIssuedCity", DEFAULT_ISSUED_CITY),
        signer_name: setting_or_default(settings, "invSignerName", DEFAULT_SIGNER_NAME),
        signer_title: setting_or_default(settings, "invSignerTitle", DEFAULT_SIGNER_TITLE),
        signature_mode,
        has_custom_logo,
        has_custom_signature,
        logo_data_uri: logo_uri,
        signature_data_uri,
    }
}

fn is_safe_raster_data_uri(uri: &str) -> bool {
    let trimmed = uri.trim();
    let rest = if let Some(b64) = trimmed.strip_prefix("data:image/png;base64,") {
        b64
    } else if let Some(b64) = trimmed.strip_prefix("data:image/jpeg;base64,") {
        b64
    } else {
        return false;
    };
    !rest.is_empty()
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
}

pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_string();
    }
    if max_chars <= 3 {
        return chars.into_iter().take(max_chars).collect();
    }
    let mut s: String = chars.into_iter().take(max_chars - 3).collect();
    s.push_str("...");
    s
}

fn wrap_lines(text: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    let clean = text.trim();
    if clean.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in clean.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.chars().count() + 1 + word.chars().count() <= max_chars {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(current);
            current = word.to_string();
            if lines.len() >= max_lines {
                break;
            }
        }
    }
    if !current.is_empty() && lines.len() < max_lines {
        lines.push(current);
    } else if !current.is_empty() && lines.len() == max_lines {
        if let Some(last) = lines.last_mut() {
            *last = truncate_chars(last, max_chars);
        }
    }
    lines
}

/// Renders the canonical A4 Portrait (`210 x 297 mm`) invoice SVG shared by UI preview, PDF export, and print.
pub fn render_invoice_svg(data: &InvoiceRenderData) -> String {
    let page_w = 210.0_f64;
    let page_h = 297.0_f64;
    let margin_x = 16.0_f64;
    let content_w = page_w - 2.0 * margin_x; // 178.0 mm
    let right_x = page_w - margin_x; // 194.0 mm
    let pt = |p: f64| p * MM_PER_PT;

    let mut svg_body = String::with_capacity(8192);

    // Top accent bar & white background
    svg_body.push_str(&format!(
        "<rect x=\"0\" y=\"0\" width=\"{page_w:.2}\" height=\"{page_h:.2}\" fill=\"#FFFFFF\"/>\
<rect x=\"0\" y=\"0\" width=\"{page_w:.2}\" height=\"2.4\" fill=\"#C67D24\"/>",
    ));

    let safe_logo_uri = if is_safe_raster_data_uri(&data.logo_data_uri) {
        Some(data.logo_data_uri.trim().to_string())
    } else if !data.logo_data_uri.trim().is_empty() {
        Some(default_logo_data_uri())
    } else {
        None
    };

    if let Some(logo_uri) = safe_logo_uri {
        svg_body.push_str(&format!(
            "<image x=\"{margin_x:.2}\" y=\"10.00\" width=\"30.00\" height=\"15.00\" preserveAspectRatio=\"xMinYMid meet\" href=\"{}\"/>",
            escape_xml(&logo_uri)
        ));
    }

    let biz_name_fs = pt(11.5);
    svg_body.push_str(&format!(
        "<text x=\"{margin_x:.2}\" y=\"30.00\" font-family=\"'Source Serif Pro', serif\" font-weight=\"700\" font-size=\"{biz_name_fs:.3}\" fill=\"#111827\">{}</text>",
        escape_xml(&truncate_chars(&data.business_name, 46))
    ));

    let addr_fs = pt(7.8);
    let mut header_info_y = 34.4;
    for line in wrap_lines(&data.business_address, 52, 2) {
        svg_body.push_str(&format!(
            "<text x=\"{margin_x:.2}\" y=\"{header_info_y:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{addr_fs:.3}\" fill=\"#4B5563\">{}</text>",
            escape_xml(&line)
        ));
        header_info_y += 3.5;
    }
    svg_body.push_str(&format!(
        "<text x=\"{margin_x:.2}\" y=\"{header_info_y:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{addr_fs:.3}\" fill=\"#4B5563\">{}</text>",
        escape_xml(&truncate_chars(&data.contact_number, 52))
    ));

    // Right Header: INVOICE + Subtitle + Status Pill + Meta rows
    let inv_title_fs = pt(20.0);
    let subtitle = if data.invoice_type == "room" {
        "ROOM INVOICE"
    } else {
        "RESTAURANT INVOICE"
    };
    let sub_fs = pt(7.6);
    svg_body.push_str(&format!(
        "<text x=\"{right_x:.2}\" y=\"17.50\" text-anchor=\"end\" font-family=\"'Source Serif Pro', serif\" font-weight=\"700\" font-size=\"{inv_title_fs:.3}\" letter-spacing=\"0.6\" fill=\"#111827\">INVOICE</text>\
<text x=\"{right_x:.2}\" y=\"21.80\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{sub_fs:.3}\" letter-spacing=\"0.5\" fill=\"#B45309\">{subtitle}</text>"
    ));

    let status_badge = match data.status.as_str() {
        "paid" => Some(("PAID", "#DCFCE7", "#16A34A", "#166534")),
        "dp" => Some(("DP", "#DBEAFE", "#2563EB", "#1E40AF")),
        "void" => Some(("VOID", "#FEE2E2", "#DC2626", "#991B1B")),
        _ => None,
    };
    let mut meta_y = 29.0;
    if let Some((badge_label, badge_bg, badge_stroke, badge_text)) = status_badge {
        let badge_w = 20.0;
        let badge_x = right_x - badge_w;
        let badge_fs = pt(7.0);
        svg_body.push_str(&format!(
            "<rect x=\"{badge_x:.2}\" y=\"24.00\" width=\"{badge_w:.2}\" height=\"5.20\" rx=\"1.4\" fill=\"{badge_bg}\" stroke=\"{badge_stroke}\" stroke-width=\"0.3\"/>\
<text x=\"{bx:.2}\" y=\"27.55\" text-anchor=\"middle\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{badge_fs:.3}\" fill=\"{badge_text}\">{badge_label}</text>",
            bx = badge_x + badge_w / 2.0
        ));
        meta_y = 34.4;
    }

    let meta_fs = pt(8.2);
    let meta_label_x = 124.0_f64;
    let meta_rows = [
        ("Invoice No.", data.invoice_no.as_str()),
        ("Issued Date", &format_display_date(&data.issue_date)),
        ("Payment Due", &format_display_date(&data.payment_due)),
    ];
    for (lbl, val) in meta_rows {
        svg_body.push_str(&format!(
            "<text x=\"{meta_label_x:.2}\" y=\"{meta_y:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{meta_fs:.3}\" fill=\"#6B7280\">{lbl}</text>\
<text x=\"{right_x:.2}\" y=\"{meta_y:.2}\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{meta_fs:.3}\" fill=\"#111827\">{val}</text>",
            val = escape_xml(&truncate_chars(val, 26))
        ));
        meta_y += 4.3;
    }

    // Metadata Card (Bill To + Stay / Order Date)
    let card_y = 49.5_f64;
    let card_h = 20.5_f64;
    svg_body.push_str(&format!(
        "<rect x=\"{margin_x:.2}\" y=\"{card_y:.2}\" width=\"{content_w:.2}\" height=\"{card_h:.2}\" rx=\"1.8\" fill=\"#F9FAFB\" stroke=\"#E5E7EB\" stroke-width=\"0.35\"/>"
    ));

    let cap_fs = pt(7.2);
    let bill_fs = pt(10.2);
    let submeta_fs = pt(8.2);
    svg_body.push_str(&format!(
        "<text x=\"20.00\" y=\"54.50\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{cap_fs:.3}\" letter-spacing=\"0.4\" fill=\"#B45309\">BILL TO</text>\
<text x=\"20.00\" y=\"60.20\" font-family=\"'Source Serif Pro', serif\" font-weight=\"700\" font-size=\"{bill_fs:.3}\" fill=\"#111827\">{}</text>",
        escape_xml(&truncate_chars(&data.bill_to, 44))
    ));
    if let Some(contact) = &data.bill_to_contact {
        svg_body.push_str(&format!(
            "<text x=\"20.00\" y=\"65.20\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{submeta_fs:.3}\" fill=\"#4B5563\">{}</text>",
            escape_xml(&truncate_chars(contact, 50))
        ));
    }

    let detail_label_x = 118.0_f64;
    if data.invoice_type == "room" {
        let ci_raw = data.check_in_date.as_deref().unwrap_or("");
        let co_raw = data.check_out_date.as_deref().unwrap_or("");
        let stay_nights = match (
            NaiveDate::parse_from_str(ci_raw, "%Y-%m-%d"),
            NaiveDate::parse_from_str(co_raw, "%Y-%m-%d"),
        ) {
            (Ok(ci), Ok(co)) => {
                let nights = (co - ci).num_days().max(0);
                if nights == 1 {
                    "1 Night".to_string()
                } else {
                    format!("{} Nights", nights)
                }
            }
            _ => "-".to_string(),
        };
        svg_body.push_str(&format!(
            "<text x=\"{detail_label_x:.2}\" y=\"54.50\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{cap_fs:.3}\" letter-spacing=\"0.4\" fill=\"#B45309\">STAY DETAILS</text>\
<text x=\"{detail_label_x:.2}\" y=\"59.60\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{submeta_fs:.3}\" fill=\"#6B7280\">Check-in</text>\
<text x=\"190.00\" y=\"59.60\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{submeta_fs:.3}\" fill=\"#111827\">{ci}</text>\
<text x=\"{detail_label_x:.2}\" y=\"64.00\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{submeta_fs:.3}\" fill=\"#6B7280\">Check-out</text>\
<text x=\"190.00\" y=\"64.00\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{submeta_fs:.3}\" fill=\"#111827\">{co} ({stay_nights})</text>",
            ci = escape_xml(&format_display_date(ci_raw)),
            co = escape_xml(&format_display_date(co_raw)),
        ));
    } else {
        let ev_raw = data.event_date.as_deref().unwrap_or(&data.issue_date);
        svg_body.push_str(&format!(
            "<text x=\"{detail_label_x:.2}\" y=\"54.50\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{cap_fs:.3}\" letter-spacing=\"0.4\" fill=\"#B45309\">ORDER / EVENT</text>\
<text x=\"{detail_label_x:.2}\" y=\"60.20\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{submeta_fs:.3}\" fill=\"#6B7280\">Date</text>\
<text x=\"190.00\" y=\"60.20\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{submeta_fs:.3}\" fill=\"#111827\">{ev}</text>",
            ev = escape_xml(&format_display_date(ev_raw))
        ));
    }

    // Items Table
    let table_top = 74.5_f64;
    let th_h = 7.4_f64;
    let dur_col_label = if data.invoice_type == "room" {
        "Nights"
    } else {
        "Days"
    };

    // Column layout (total 178 mm: x = 16..194)
    let col_no_cx = 21.0_f64;
    let col_desc_x = 27.5_f64;
    let col_qty_cx = 114.0_f64;
    let col_dur_cx = 131.0_f64;
    let col_price_rx = 165.0_f64;
    let col_total_rx = 192.0_f64;

    let th_fs = pt(8.2);
    let th_y = table_top + th_h / 2.0 + th_fs * 0.34;
    svg_body.push_str(&format!(
        "<rect x=\"{margin_x:.2}\" y=\"{table_top:.2}\" width=\"{content_w:.2}\" height=\"{th_h:.2}\" rx=\"1.2\" fill=\"#1F2937\"/>\
<text x=\"{col_no_cx:.2}\" y=\"{th_y:.2}\" text-anchor=\"middle\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{th_fs:.3}\" fill=\"#FFFFFF\">No</text>\
<text x=\"{col_desc_x:.2}\" y=\"{th_y:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{th_fs:.3}\" fill=\"#FFFFFF\">Items</text>\
<text x=\"{col_qty_cx:.2}\" y=\"{th_y:.2}\" text-anchor=\"middle\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{th_fs:.3}\" fill=\"#FFFFFF\">Qty</text>\
<text x=\"{col_dur_cx:.2}\" y=\"{th_y:.2}\" text-anchor=\"middle\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{th_fs:.3}\" fill=\"#FFFFFF\">{dur_col_label}</text>\
<text x=\"{col_price_rx:.2}\" y=\"{th_y:.2}\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{th_fs:.3}\" fill=\"#FFFFFF\">Price (Rp)</text>\
<text x=\"{col_total_rx:.2}\" y=\"{th_y:.2}\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{th_fs:.3}\" fill=\"#FFFFFF\">Total (Rp)</text>"
    ));

    let count = data.items.len();
    let compact = count >= 17;
    let (row_h, td_pt, max_desc_chars) = match count {
        0..=10 => (8.0_f64, 8.5_f64, 46usize),
        11..=16 => (6.2_f64, 7.8_f64, 50usize),
        _ => (4.7_f64, 7.0_f64, 54usize),
    };
    let td_fs = pt(td_pt);
    let mut cur_y = table_top + th_h;

    for (idx, item) in data.items.iter().enumerate() {
        let row_bg = if idx % 2 == 1 { "#F9FAFB" } else { "#FFFFFF" };
        let text_y = cur_y + row_h / 2.0 + td_fs * 0.34;
        let dur_str = item
            .duration
            .filter(|v| *v > 0.0)
            .map(format_qty)
            .unwrap_or_else(|| "-".to_string());
        let line_bottom = cur_y + row_h;

        svg_body.push_str(&format!(
            "<rect x=\"{margin_x:.2}\" y=\"{cur_y:.2}\" width=\"{content_w:.2}\" height=\"{row_h:.2}\" fill=\"{row_bg}\"/>\
<line x1=\"{margin_x:.2}\" y1=\"{line_bottom:.2}\" x2=\"{right_x:.2}\" y2=\"{line_bottom:.2}\" stroke=\"#E5E7EB\" stroke-width=\"0.28\"/>\
<text x=\"{col_no_cx:.2}\" y=\"{text_y:.2}\" text-anchor=\"middle\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{td_fs:.3}\" fill=\"#6B7280\">{no}</text>\
<text x=\"{col_desc_x:.2}\" y=\"{text_y:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{td_fs:.3}\" fill=\"#111827\">{desc}</text>\
<text x=\"{col_qty_cx:.2}\" y=\"{text_y:.2}\" text-anchor=\"middle\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{td_fs:.3}\" fill=\"#111827\">{qty}</text>\
<text x=\"{col_dur_cx:.2}\" y=\"{text_y:.2}\" text-anchor=\"middle\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{td_fs:.3}\" fill=\"#111827\">{dur}</text>\
<text x=\"{col_price_rx:.2}\" y=\"{text_y:.2}\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{td_fs:.3}\" fill=\"#111827\">{price}</text>\
<text x=\"{col_total_rx:.2}\" y=\"{text_y:.2}\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{td_fs:.3}\" fill=\"#111827\">{total}</text>",
            no = idx + 1,
            desc = escape_xml(&truncate_chars(&item.description, max_desc_chars)),
            qty = escape_xml(&format_qty(item.qty)),
            dur = escape_xml(&dur_str),
            price = escape_xml(&format_idr(item.unit_price)),
            total = escape_xml(&format_idr(item.line_total)),
        ));
        cur_y = line_bottom;
    }

    // Summary Block (right aligned below items table)
    let sum_label_x = 114.0_f64;
    let sum_fs = pt(if compact { 8.0 } else { 8.6 });
    let sum_step = if compact { 4.4 } else { 5.0 };
    let mut sum_y = cur_y + if compact { 5.2 } else { 6.0 };

    let mut summary_rows: Vec<(String, String, bool, &str)> = Vec::new();
    summary_rows.push((
        "Subtotal".to_string(),
        format!("Rp {}", format_idr(data.subtotal)),
        false,
        "#374151",
    ));
    if data.discount_amount > 0.0 {
        let lbl = if data.discount_type == "percent" {
            format!("Discount ({}%)", format_qty(data.discount_value))
        } else {
            "Discount".to_string()
        };
        summary_rows.push((
            lbl,
            format!("-Rp {}", format_idr(data.discount_amount)),
            false,
            "#B91C1C",
        ));
    }
    if data.tax_enabled {
        summary_rows.push((
            format!("Tax / PB1 ({}%)", format_qty(data.tax_rate)),
            format!("Rp {}", format_idr(data.tax_amount)),
            false,
            "#374151",
        ));
    }

    for (lbl, val, is_bold, color) in &summary_rows {
        let fw = if *is_bold { "700" } else { "400" };
        svg_body.push_str(&format!(
            "<text x=\"{sum_label_x:.2}\" y=\"{sum_y:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"{fw}\" font-size=\"{sum_fs:.3}\" fill=\"#4B5563\">{lbl}</text>\
<text x=\"{col_total_rx:.2}\" y=\"{sum_y:.2}\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"{fw}\" font-size=\"{sum_fs:.3}\" fill=\"{color}\">{val}</text>",
            lbl = escape_xml(lbl),
            val = escape_xml(val),
        ));
        sum_y += sum_step;
    }

    // Divider before Total
    let tot_line_y = sum_y - 2.4;
    svg_body.push_str(&format!(
        "<line x1=\"{sum_label_x:.2}\" y1=\"{tot_line_y:.2}\" x2=\"{right_x:.2}\" y2=\"{tot_line_y:.2}\" stroke=\"#D1D5DB\" stroke-width=\"0.35\"/>"
    ));
    sum_y += 1.5;

    svg_body.push_str(&format!(
        "<text x=\"{sum_label_x:.2}\" y=\"{sum_y:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{sum_fs:.3}\" fill=\"#111827\">Total</text>\
<text x=\"{col_total_rx:.2}\" y=\"{sum_y:.2}\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{sum_fs:.3}\" fill=\"#111827\">Rp {val}</text>",
        val = escape_xml(&format_idr(data.total_amount)),
    ));
    sum_y += sum_step + 0.2;

    if data.down_payment > 0.0 {
        svg_body.push_str(&format!(
            "<text x=\"{sum_label_x:.2}\" y=\"{sum_y:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{sum_fs:.3}\" fill=\"#4B5563\">Down Payment</text>\
<text x=\"{col_total_rx:.2}\" y=\"{sum_y:.2}\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{sum_fs:.3}\" fill=\"#1E40AF\">-Rp {dp}</text>",
            dp = escape_xml(&format_idr(data.down_payment)),
        ));
        sum_y += sum_step;
    }

    if data.settlement_amount > 0.0 {
        let st_label = if data.down_payment > 0.0 {
            "Settlement"
        } else {
            "Amount Paid"
        };
        svg_body.push_str(&format!(
            "<text x=\"{sum_label_x:.2}\" y=\"{sum_y:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{sum_fs:.3}\" fill=\"#4B5563\">{st_label}</text>\
<text x=\"{col_total_rx:.2}\" y=\"{sum_y:.2}\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{sum_fs:.3}\" fill=\"#15803D\">-Rp {st}</text>",
            st = escape_xml(&format_idr(data.settlement_amount)),
        ));
        sum_y += sum_step;
    }

    // Bold Total Due row (no surrounding box)
    let due_line_y = sum_y - 2.6;
    let due_fs = pt(if compact { 9.2 } else { 10.0 });
    let due_text_y = sum_y + 1.4;
    svg_body.push_str(&format!(
        "<line x1=\"{sum_label_x:.2}\" y1=\"{due_line_y:.2}\" x2=\"{right_x:.2}\" y2=\"{due_line_y:.2}\" stroke=\"#D1D5DB\" stroke-width=\"0.35\"/>\
<text x=\"{sum_label_x:.2}\" y=\"{due_text_y:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{due_fs:.3}\" fill=\"#111827\">TOTAL DUE</text>\
<text x=\"{col_total_rx:.2}\" y=\"{due_text_y:.2}\" text-anchor=\"end\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{due_fs:.3}\" fill=\"#111827\">Rp {bal}</text>",
        bal = escape_xml(&format_idr(data.balance_due)),
    ));

    // Notes block on left side aligned near summary if provided
    let mut notes_bottom = cur_y;
    if let Some(notes_txt) = &data.notes {
        let mut ny = cur_y + if compact { 5.2 } else { 6.0 };
        let note_cap_fs = pt(7.4);
        let note_fs = pt(8.0);
        svg_body.push_str(&format!(
            "<text x=\"{margin_x:.2}\" y=\"{ny:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{note_cap_fs:.3}\" letter-spacing=\"0.3\" fill=\"#6B7280\">NOTES</text>"
        ));
        ny += 4.2;
        for line in wrap_lines(notes_txt, 52, 4) {
            svg_body.push_str(&format!(
                "<text x=\"{margin_x:.2}\" y=\"{ny:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{note_fs:.3}\" fill=\"#374151\">{}</text>",
                escape_xml(&line)
            ));
            ny += 3.8;
        }
        notes_bottom = ny;
    }

    // Bottom section: Payment Information (left) & Signature Mode (right)
    let summary_bottom = due_text_y + 2.4;
    let content_bottom = summary_bottom.max(notes_bottom);
    let footer_y = (content_bottom + 14.0).max(142.0).min(244.0);

    svg_body.push_str(&format!(
        "<line x1=\"{margin_x:.2}\" y1=\"{line_y:.2}\" x2=\"{right_x:.2}\" y2=\"{line_y:.2}\" stroke=\"#E5E7EB\" stroke-width=\"0.35\"/>",
        line_y = footer_y - 4.0
    ));

    let pay_cap_fs = pt(7.6);
    let pay_fs = pt(8.2);
    let mut py = footer_y;
    svg_body.push_str(&format!(
        "<text x=\"{margin_x:.2}\" y=\"{py:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{pay_cap_fs:.3}\" letter-spacing=\"0.4\" fill=\"#B45309\">PAYMENT INFORMATION</text>"
    ));
    py += 4.4;
    for line in wrap_lines(&data.payment_note, 52, 2) {
        svg_body.push_str(&format!(
            "<text x=\"{margin_x:.2}\" y=\"{py:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{pay_fs:.3}\" fill=\"#4B5563\">{}</text>",
            escape_xml(&line)
        ));
        py += 3.8;
    }
    py += 1.0;
    svg_body.push_str(&format!(
        "<text x=\"{margin_x:.2}\" y=\"{py:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{pay_fs:.3}\" fill=\"#111827\">{bank}</text>\
<text x=\"{margin_x:.2}\" y=\"{ay:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{pay_fs:.3}\" fill=\"#374151\">Account Name : {an}</text>\
<text x=\"{margin_x:.2}\" y=\"{ry:.2}\" font-family=\"'Roboto', sans-serif\" font-weight=\"700\" font-size=\"{pay_fs:.3}\" fill=\"#111827\">Account No. : {rek}</text>",
        bank = escape_xml(&data.bank_name),
        ay = py + 4.1,
        an = escape_xml(&data.bank_account_name),
        ry = py + 8.2,
        rek = escape_xml(&data.bank_account_number),
    ));

    let sig_cx = 162.0_f64;
    let sig_fs = pt(8.4);
    if data.signature_mode == "digital" || data.signature_mode == "wet" {
        svg_body.push_str(&format!(
            "<text x=\"{sig_cx:.2}\" y=\"{footer_y:.2}\" text-anchor=\"middle\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{sig_fs:.3}\" fill=\"#374151\">{city}, {date}</text>\
<text x=\"{sig_cx:.2}\" y=\"{hy:.2}\" text-anchor=\"middle\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{sig_fs:.3}\" fill=\"#374151\">Sincerely,</text>",
            city = escape_xml(&data.issued_city),
            date = escape_xml(&format_display_date(&data.issue_date)),
            hy = footer_y + 4.2,
        ));

        if data.signature_mode == "digital" {
            if let Some(sig_uri) = &data.signature_data_uri {
                if is_safe_raster_data_uri(sig_uri) {
                    svg_body.push_str(&format!(
                        "<image x=\"{sx:.2}\" y=\"{sy:.2}\" width=\"42.00\" height=\"16.00\" preserveAspectRatio=\"xMidYMid meet\" href=\"{uri}\"/>",
                        sx = sig_cx - 21.0,
                        sy = footer_y + 6.0,
                        uri = escape_xml(sig_uri.trim()),
                    ));
                }
            }
        }

        let name_y = footer_y + 25.5;
        let line_y = name_y + 1.8;
        let title_y = line_y + 3.8;
        svg_body.push_str(&format!(
            "<text x=\"{sig_cx:.2}\" y=\"{name_y:.2}\" text-anchor=\"middle\" font-family=\"'Source Serif Pro', serif\" font-weight=\"700\" font-size=\"{nfs:.3}\" fill=\"#111827\">{name}</text>\
<line x1=\"{lx1:.2}\" y1=\"{line_y:.2}\" x2=\"{lx2:.2}\" y2=\"{line_y:.2}\" stroke=\"#9CA3AF\" stroke-width=\"0.3\"/>\
<text x=\"{sig_cx:.2}\" y=\"{title_y:.2}\" text-anchor=\"middle\" font-family=\"'Roboto', sans-serif\" font-weight=\"400\" font-size=\"{tfs:.3}\" fill=\"#4B5563\">{title}</text>",
            nfs = pt(9.0),
            name = escape_xml(&data.signer_name),
            lx1 = sig_cx - 22.0,
            lx2 = sig_cx + 22.0,
            tfs = pt(8.0),
            title = escape_xml(&data.signer_title),
        ));
    }

    let pay_bottom = py + 8.2;
    let footer_bottom = if data.signature_mode == "digital" || data.signature_mode == "wet" {
        (footer_y + 31.1).max(pay_bottom)
    } else {
        pay_bottom
    };
    let ty_line_y = (footer_bottom + 7.5).min(280.0);
    let ty_text_y = (ty_line_y + 5.5).min(286.0);
    let ty_cx = page_w / 2.0;
    let ty_msg = if data.invoice_type == "room" {
        "Thank you for staying with us. We look forward to welcoming you again."
    } else {
        "Thank you for dining with us. We look forward to welcoming you again."
    };
    svg_body.push_str(&format!(
        "<line x1=\"{x1:.2}\" y1=\"{ty_line_y:.2}\" x2=\"{x2:.2}\" y2=\"{ty_line_y:.2}\" stroke=\"#C67D24\" stroke-width=\"0.45\"/>\
<text x=\"{ty_cx:.2}\" y=\"{ty_text_y:.2}\" text-anchor=\"middle\" font-family=\"'Source Serif Pro', serif\" font-style=\"italic\" font-weight=\"400\" font-size=\"{ty_fs:.3}\" fill=\"#4B5563\">{ty_msg}</text>",
        x1 = ty_cx - 18.0,
        x2 = ty_cx + 18.0,
        ty_fs = pt(9.0),
    ));

    if data.status == "void" {
        svg_body.push_str(&format!(
            "<text x=\"{cx:.2}\" y=\"{cy:.2}\" text-anchor=\"middle\" font-family=\"'Source Serif Pro', serif\" font-weight=\"700\" font-size=\"28\" letter-spacing=\"5\" fill=\"#B91C1C\" fill-opacity=\"0.16\" transform=\"rotate(-25 {cx:.2} {cy:.2})\">VOID</text>",
            cx = page_w / 2.0,
            cy = page_h / 2.0,
        ));
    }

    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{page_w:.0}mm\" height=\"{page_h:.0}mm\" viewBox=\"0 0 {page_w:.2} {page_h:.2}\">{body}</svg>",
        body = svg_body
    )
}

fn parse_invoice_tree(svg: &str) -> Result<usvg::Tree, String> {
    let mut options = usvg::Options::default();
    options.dpi = 96.0;
    *options.fontdb_mut() = load_bundled_fontdb();
    usvg::Tree::from_str(svg, &options)
        .map_err(|e| format!("Gagal memproses tata letak SVG invoice: {}", e))
}

/// Converts rendered A4 Portrait invoice SVG into a vector PDF byte buffer.
pub fn render_invoice_pdf_bytes(data: &InvoiceRenderData) -> Result<Vec<u8>, String> {
    let svg = render_invoice_svg(data);
    let tree = parse_invoice_tree(&svg)?;
    svg2pdf::to_pdf(
        &tree,
        svg2pdf::ConversionOptions::default(),
        svg2pdf::PageOptions { dpi: 96.0 },
    )
    .map_err(|e| format!("Gagal menghasilkan berkas PDF invoice: {}", e))
}
