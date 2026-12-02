use crate::certificate::{
    load_certificate_fontdb, load_logo_data_uri, load_signature_data_uri,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use svg2pdf::usvg;

pub const DEFAULT_BANK_NAME: &str = "Bank BRI";
pub const DEFAULT_BANK_ACCOUNT_NAME: &str = "Muhammad Syahid Rama";
pub const DEFAULT_BANK_ACCOUNT_NUMBER: &str = "0191-0109-2262-508";
pub const DEFAULT_PAYMENT_NOTE: &str =
    "Payment can be made on-site or via bank transfer to:";
pub const DEFAULT_TAX_RATE: f64 = 10.0;
pub const DEFAULT_SIGNER_NAME: &str = "Agus Sumardi Wijaya";
pub const DEFAULT_SIGNER_TITLE: &str = "Manager";
pub const DEFAULT_ISSUED_CITY: &str = "Kuta";
pub const DEFAULT_SIGNATURE_MODE: &str = "digital";
pub const MAX_INVOICE_ITEMS: usize = 25;

const MM_PER_PT: f64 = 25.4 / 72.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceItemInput {
    pub description: String,
    pub qty: f64,
    pub duration: Option<f64>,
    pub unit_price: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceItemRow {
    pub id: i64,
    pub invoice_id: i64,
    pub sort_order: i64,
    pub description: String,
    pub qty: f64,
    pub duration: Option<f64>,
    pub unit_price: f64,
    pub line_total: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceInput {
    pub invoice_no: Option<String>,
    pub invoice_type: String,
    pub bill_to: String,
    pub bill_to_contact: Option<String>,
    pub issue_date: String,
    pub payment_due: String,
    pub check_in_date: Option<String>,
    pub check_out_date: Option<String>,
    pub event_date: Option<String>,
    pub discount_type: String,
    pub discount_value: f64,
    pub tax_enabled: bool,
    pub tax_rate: f64,
    pub down_payment: f64,
    pub notes: Option<String>,
    pub signature_mode: Option<String>,
    pub signer_name: Option<String>,
    pub signer_title: Option<String>,
    pub issued_city: Option<String>,
    #[serde(default)]
    pub bank_name: Option<String>,
    #[serde(default)]
    pub bank_account_name: Option<String>,
    #[serde(default)]
    pub bank_account_number: Option<String>,
    pub items: Vec<InvoiceItemInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoicePreviewInput {
    pub invoice_no: Option<String>,
    pub invoice_type: String,
    pub bill_to: String,
    pub bill_to_contact: Option<String>,
    pub issue_date: String,
    pub payment_due: String,
    pub check_in_date: Option<String>,
    pub check_out_date: Option<String>,
    pub event_date: Option<String>,
    pub discount_type: String,
    pub discount_value: f64,
    pub tax_enabled: bool,
    pub tax_rate: f64,
    pub down_payment: f64,
    pub notes: Option<String>,
    pub signature_mode: Option<String>,
    pub signer_name: Option<String>,
    pub signer_title: Option<String>,
    pub issued_city: Option<String>,
    pub status: Option<String>,
    pub bank_name: Option<String>,
    pub bank_account_name: Option<String>,
    pub bank_account_number: Option<String>,
    pub payment_note: Option<String>,
    pub items: Vec<InvoiceItemInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceRow {
    pub id: i64,
    pub invoice_no: String,
    pub invoice_type: String,
    pub bill_to: String,
    pub bill_to_contact: Option<String>,
    pub issue_date: String,
    pub payment_due: String,
    pub check_in_date: Option<String>,
    pub check_out_date: Option<String>,
    pub event_date: Option<String>,
    pub discount_type: String,
    pub discount_value: f64,
    pub discount_amount: f64,
    pub tax_enabled: bool,
    pub tax_rate: f64,
    pub tax_amount: f64,
    pub subtotal: f64,
    pub total_amount: f64,
    pub down_payment: f64,
    pub balance_due: f64,
    pub status: String,
    pub notes: Option<String>,
    pub bank_name: String,
    pub bank_account_name: String,
    pub bank_account_number: String,
    pub payment_note: String,
    pub issued_city: String,
    pub signer_name: String,
    pub signer_title: String,
    pub signature_mode: String,
    pub created_by: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub items: Vec<InvoiceItemRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaginatedInvoices {
    pub items: Vec<InvoiceRow>,
    pub total_count: usize,
    pub unpaid_count: usize,
    pub dp_count: usize,
    pub paid_count: usize,
    pub void_count: usize,
    pub page: usize,
    pub page_size: usize,
    pub total_pages: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceHoldRow {
    pub id: i64,
    pub invoice_type: String,
    pub bill_to: String,
    pub total_amount: f64,
    pub payload_json: String,
    pub created_by: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceHoldInput {
    pub id: Option<i64>,
    pub invoice_type: String,
    pub bill_to: String,
    pub total_amount: f64,
    pub payload_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceCatalogItemRow {
    pub id: i64,
    pub item_type: String,
    pub name: String,
    pub unit_price: f64,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceCatalogItemInput {
    pub id: Option<i64>,
    pub item_type: String,
    pub name: String,
    pub unit_price: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceBankAccountRow {
    pub id: i64,
    pub bank_name: String,
    pub account_name: String,
    pub account_number: String,
    pub is_default: bool,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceBankAccountInput {
    pub id: Option<i64>,
    pub bank_name: String,
    pub account_name: String,
    pub account_number: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceSettingsPayload {
    pub bank_name: String,
    pub bank_account_name: String,
    pub bank_account_number: String,
    pub payment_note: String,
    pub default_tax_rate: f64,
    pub issued_city: String,
    pub signer_name: String,
    pub signer_title: String,
    pub signature_mode: String,
    pub has_custom_logo: bool,
    pub has_custom_signature: bool,
    pub logo_data_uri: String,
    pub signature_data_uri: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ComputedItem {
    pub sort_order: i64,
    pub description: String,
    pub qty: f64,
    pub duration: Option<f64>,
    pub unit_price: f64,
    pub line_total: f64,
}

#[derive(Debug, Clone)]
pub struct ComputedInvoice {
    pub invoice_type: String,
    pub bill_to: String,
    pub bill_to_contact: Option<String>,
    pub issue_date: String,
    pub payment_due: String,
    pub check_in_date: Option<String>,
    pub check_out_date: Option<String>,
    pub event_date: Option<String>,
    pub discount_type: String,
    pub discount_value: f64,
    pub discount_amount: f64,
    pub tax_enabled: bool,
    pub tax_rate: f64,
    pub tax_amount: f64,
    pub subtotal: f64,
    pub total_amount: f64,
    pub down_payment: f64,
    pub balance_due: f64,
    pub status: String,
    pub notes: Option<String>,
    pub signature_mode: String,
    pub items: Vec<ComputedItem>,
}

#[derive(Debug, Clone)]
pub struct InvoiceRenderData {
    pub invoice_no: String,
    pub invoice_type: String,
    pub bill_to: String,
    pub bill_to_contact: Option<String>,
    pub issue_date: String,
    pub payment_due: String,
    pub check_in_date: Option<String>,
    pub check_out_date: Option<String>,
    pub event_date: Option<String>,
    pub items: Vec<ComputedItem>,
    pub subtotal: f64,
    pub discount_type: String,
    pub discount_value: f64,
    pub discount_amount: f64,
    pub tax_enabled: bool,
    pub tax_rate: f64,
    pub tax_amount: f64,
    pub total_amount: f64,
    pub down_payment: f64,
    pub balance_due: f64,
    pub status: String,
    pub notes: Option<String>,
    pub business_name: String,
    pub business_address: String,
    pub contact_number: String,
    pub bank_name: String,
    pub bank_account_name: String,
    pub bank_account_number: String,
    pub payment_note: String,
    pub issued_city: String,
    pub signer_name: String,
    pub signer_title: String,
    pub signature_mode: String,
    pub logo_data_uri: String,
    pub signature_data_uri: Option<String>,
}

fn non_empty_opt(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

fn setting_or_default(settings: &HashMap<String, String>, key: &str, fallback: &str) -> String {
    settings
        .get(key)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| fallback.to_string())
}

/// Validates and normalizes `signature_mode` (`"digital"`, `"wet"`, or `"none"`).
pub fn normalize_signature_mode(raw: Option<&str>, fallback: &str) -> Result<String, String> {
    let val = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
        .to_ascii_lowercase();
    match val.as_str() {
        "digital" | "wet" | "none" => Ok(val),
        _ => Err("Mode tanda tangan harus 'digital', 'wet', atau 'none'.".to_string()),
    }
}

/// Returns uppercase Roman numeral for month `1..=12`.
pub fn roman_month(month: u32) -> &'static str {
    match month {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        6 => "VI",
        7 => "VII",
        8 => "VIII",
        9 => "IX",
        10 => "X",
        11 => "XI",
        12 => "XII",
        _ => "I",
    }
}

/// Computes all invoice totals, validates boundaries, and derives status (`unpaid`/`dp`/`paid`).
pub fn compute_invoice_totals(input: &InvoiceInput) -> Result<ComputedInvoice, String> {
    let invoice_type = match input.invoice_type.trim().to_ascii_lowercase().as_str() {
        "room" => "room".to_string(),
        "restaurant" | "resto" => "restaurant".to_string(),
        _ => return Err("Tipe invoice harus 'room' atau 'restaurant'.".to_string()),
    };

    let bill_to = input.bill_to.trim().to_string();
    if bill_to.is_empty() {
        return Err("Nama tamu / agen (Bill to) wajib diisi.".to_string());
    }

    let issue_date_raw = input.issue_date.trim();
    NaiveDate::parse_from_str(issue_date_raw, "%Y-%m-%d")
        .map_err(|_| "Tanggal terbit harus berformat YYYY-MM-DD.".to_string())?;
    let payment_due_raw = input.payment_due.trim();
    NaiveDate::parse_from_str(payment_due_raw, "%Y-%m-%d")
        .map_err(|_| "Tanggal jatuh tempo harus berformat YYYY-MM-DD.".to_string())?;

    let (check_in_date, check_out_date, event_date) = if invoice_type == "room" {
        let ci_str = non_empty_opt(input.check_in_date.as_deref())
            .ok_or_else(|| "Tanggal Check-in wajib diisi untuk Invoice Kamar.".to_string())?;
        let co_str = non_empty_opt(input.check_out_date.as_deref())
            .ok_or_else(|| "Tanggal Check-out wajib diisi untuk Invoice Kamar.".to_string())?;
        let ci = NaiveDate::parse_from_str(&ci_str, "%Y-%m-%d")
            .map_err(|_| "Tanggal Check-in harus berformat YYYY-MM-DD.".to_string())?;
        let co = NaiveDate::parse_from_str(&co_str, "%Y-%m-%d")
            .map_err(|_| "Tanggal Check-out harus berformat YYYY-MM-DD.".to_string())?;
        if co < ci {
            return Err("Tanggal Check-out tidak boleh lebih awal dari Check-in.".to_string());
        }
        (Some(ci_str), Some(co_str), None)
    } else {
        let ev = non_empty_opt(input.event_date.as_deref())
            .unwrap_or_else(|| issue_date_raw.to_string());
        NaiveDate::parse_from_str(&ev, "%Y-%m-%d")
            .map_err(|_| "Tanggal Order / Acara harus berformat YYYY-MM-DD.".to_string())?;
        (None, None, Some(ev))
    };

    if input.items.is_empty() {
        return Err("Minimal harus ada 1 baris item pada invoice.".to_string());
    }
    if input.items.len() > MAX_INVOICE_ITEMS {
        return Err(format!(
            "Maksimal {} baris item per invoice agar dokumen tetap rapi 1 halaman A4.",
            MAX_INVOICE_ITEMS
        ));
    }

    let mut computed_items = Vec::with_capacity(input.items.len());
    let mut subtotal = 0.0_f64;

    for (idx, item) in input.items.iter().enumerate() {
        let desc = item.description.trim();
        if desc.is_empty() {
            return Err(format!("Deskripsi item baris #{} wajib diisi.", idx + 1));
        }
        if !item.qty.is_finite() || item.qty <= 0.0 {
            return Err(format!("Qty item baris #{} harus lebih dari 0.", idx + 1));
        }
        if !item.unit_price.is_finite() || item.unit_price < 0.0 {
            return Err(format!("Harga item baris #{} tidak boleh negatif.", idx + 1));
        }

        let (norm_duration, line_total) = if invoice_type == "room" {
            let n = item.duration.ok_or_else(|| {
                format!("Jumlah malam (Nights) wajib diisi pada baris #{}.", idx + 1)
            })?;
            if !n.is_finite() || n <= 0.0 {
                return Err(format!(
                    "Jumlah malam (Nights) baris #{} harus lebih dari 0.",
                    idx + 1
                ));
            }
            (Some(n), (item.qty * n * item.unit_price).round())
        } else {
            match item.duration {
                Some(d) => {
                    if !d.is_finite() || d < 0.0 {
                        return Err(format!(
                            "Jumlah hari (Days) baris #{} tidak boleh negatif.",
                            idx + 1
                        ));
                    }
                    if d > 0.0 {
                        (Some(d), (item.qty * d * item.unit_price).round())
                    } else {
                        (None, (item.qty * item.unit_price).round())
                    }
                }
                None => (None, (item.qty * item.unit_price).round()),
            }
        };

        subtotal += line_total;
        computed_items.push(ComputedItem {
            sort_order: idx as i64,
            description: desc.to_string(),
            qty: item.qty,
            duration: norm_duration,
            unit_price: item.unit_price.round(),
            line_total,
        });
    }

    let discount_type = match input.discount_type.trim().to_ascii_lowercase().as_str() {
        "" | "none" => "none".to_string(),
        "percent" => "percent".to_string(),
        "amount" => "amount".to_string(),
        _ => return Err("Jenis diskon harus 'none', 'percent', atau 'amount'.".to_string()),
    };

    if !input.discount_value.is_finite() || input.discount_value < 0.0 {
        return Err("Nilai diskon tidak boleh negatif.".to_string());
    }

    let (discount_value, discount_amount) = match discount_type.as_str() {
        "none" => (0.0, 0.0),
        "percent" => {
            if input.discount_value > 100.0 {
                return Err("Persentase diskon tidak boleh melebihi 100%.".to_string());
            }
            (
                input.discount_value,
                (subtotal * input.discount_value / 100.0).round(),
            )
        }
        "amount" => {
            let amt = input.discount_value.round();
            if amt > subtotal {
                return Err("Nominal diskon tidak boleh melebihi Subtotal.".to_string());
            }
            (amt, amt)
        }
        _ => (0.0, 0.0),
    };

    if !input.tax_rate.is_finite() || !(0.0..=100.0).contains(&input.tax_rate) {
        return Err("Tarif pajak harus berada di antara 0% dan 100%.".to_string());
    }

    let tax_base = (subtotal - discount_amount).max(0.0);
    let tax_amount = if input.tax_enabled {
        (tax_base * input.tax_rate / 100.0).round()
    } else {
        0.0
    };
    let total_amount = tax_base + tax_amount;

    if !input.down_payment.is_finite() || input.down_payment < 0.0 {
        return Err("Down Payment (DP) tidak boleh negatif.".to_string());
    }
    let down_payment = input.down_payment.round();
    if down_payment > total_amount {
        return Err("Down Payment (DP) tidak boleh melebihi Total tagihan.".to_string());
    }

    let balance_due = (total_amount - down_payment).max(0.0);
    let status = if total_amount > 0.0 && balance_due <= 0.0 {
        "paid".to_string()
    } else if down_payment > 0.0 {
        "dp".to_string()
    } else {
        "unpaid".to_string()
    };

    let signature_mode =
        normalize_signature_mode(input.signature_mode.as_deref(), DEFAULT_SIGNATURE_MODE)?;

    Ok(ComputedInvoice {
        invoice_type,
        bill_to,
        bill_to_contact: non_empty_opt(input.bill_to_contact.as_deref()),
        issue_date: issue_date_raw.to_string(),
        payment_due: payment_due_raw.to_string(),
        check_in_date,
        check_out_date,
        event_date,
        discount_type,
        discount_value,
        discount_amount,
        tax_enabled: input.tax_enabled,
        tax_rate: input.tax_rate,
        tax_amount,
        subtotal,
        total_amount,
        down_payment,
        balance_due,
        status,
        notes: non_empty_opt(input.notes.as_deref()),
        signature_mode,
        items: computed_items,
    })
}

/// Computes preview totals while gracefully keeping empty/draft UI inputs renderable.
fn compute_preview_lenient(
    input: &InvoicePreviewInput,
    settings: &HashMap<String, String>,
) -> InvoiceRenderData {
    let default_sig_mode = setting_or_default(settings, "invSignatureMode", DEFAULT_SIGNATURE_MODE);
    let as_invoice_input = InvoiceInput {
        invoice_no: input.invoice_no.clone(),
        invoice_type: input.invoice_type.clone(),
        bill_to: if input.bill_to.trim().is_empty() {
            "[Guest / Agency Name]".to_string()
        } else {
            input.bill_to.clone()
        },
        bill_to_contact: input.bill_to_contact.clone(),
        issue_date: if input.issue_date.trim().is_empty() {
            "2026-12-01".to_string()
        } else {
            input.issue_date.clone()
        },
        payment_due: if input.payment_due.trim().is_empty() {
            "2026-12-01".to_string()
        } else {
            input.payment_due.clone()
        },
        check_in_date: non_empty_opt(input.check_in_date.as_deref())
            .or_else(|| Some(input.issue_date.clone()))
            .filter(|s| !s.trim().is_empty())
            .or_else(|| Some("2026-12-01".to_string())),
        check_out_date: non_empty_opt(input.check_out_date.as_deref())
            .or_else(|| Some(input.payment_due.clone()))
            .filter(|s| !s.trim().is_empty())
            .or_else(|| Some("2026-12-02".to_string())),
        event_date: non_empty_opt(input.event_date.as_deref()),
        discount_type: input.discount_type.clone(),
        discount_value: input.discount_value.max(0.0),
        tax_enabled: input.tax_enabled,
        tax_rate: input.tax_rate.clamp(0.0, 100.0),
        down_payment: input.down_payment.max(0.0),
        notes: input.notes.clone(),
        signature_mode: input.signature_mode.clone().or(Some(default_sig_mode)),
        signer_name: input.signer_name.clone(),
        signer_title: input.signer_title.clone(),
        issued_city: input.issued_city.clone(),
        bank_name: input.bank_name.clone(),
        bank_account_name: input.bank_account_name.clone(),
        bank_account_number: input.bank_account_number.clone(),
        items: if input.items.is_empty() {
            vec![InvoiceItemInput {
                description: "[Item Description]".to_string(),
                qty: 1.0,
                duration: if input.invoice_type.trim() == "room" {
                    Some(1.0)
                } else {
                    None
                },
                unit_price: 0.0,
            }]
        } else {
            input
                .items
                .iter()
                .map(|it| InvoiceItemInput {
                    description: if it.description.trim().is_empty() {
                        "[Item Description]".to_string()
                    } else {
                        it.description.clone()
                    },
                    qty: if it.qty.is_finite() && it.qty > 0.0 {
                        it.qty
                    } else {
                        1.0
                    },
                    duration: if input.invoice_type.trim() == "room" {
                        Some(it.duration.filter(|d| d.is_finite() && *d > 0.0).unwrap_or(1.0))
                    } else {
                        it.duration.filter(|d| d.is_finite() && *d > 0.0)
                    },
                    unit_price: if it.unit_price.is_finite() && it.unit_price >= 0.0 {
                        it.unit_price
                    } else {
                        0.0
                    },
                })
                .collect()
        },
    };

    if let Ok(computed) = compute_invoice_totals(&as_invoice_input) {
        return InvoiceRenderData::from_parts(input, &computed, settings);
    }

    let is_room = input.invoice_type.trim().eq_ignore_ascii_case("room");
    let items: Vec<ComputedItem> = as_invoice_input
        .items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let line_total = if is_room {
                (it.qty * it.duration.unwrap_or(1.0) * it.unit_price).round()
            } else if let Some(d) = it.duration.filter(|v| *v > 0.0) {
                (it.qty * d * it.unit_price).round()
            } else {
                (it.qty * it.unit_price).round()
            };
            ComputedItem {
                sort_order: i as i64,
                description: it.description.clone(),
                qty: it.qty,
                duration: it.duration,
                unit_price: it.unit_price.round(),
                line_total,
            }
        })
        .collect();
    let subtotal: f64 = items.iter().map(|i| i.line_total).sum();
    let discount_type = match input.discount_type.trim().to_ascii_lowercase().as_str() {
        "percent" => "percent".to_string(),
        "amount" => "amount".to_string(),
        _ => "none".to_string(),
    };
    let discount_value = input.discount_value.max(0.0);
    let discount_amount = match discount_type.as_str() {
        "percent" => (subtotal * discount_value.clamp(0.0, 100.0) / 100.0).round(),
        "amount" => discount_value.round().min(subtotal),
        _ => 0.0,
    };
    let tax_base = (subtotal - discount_amount).max(0.0);
    let tax_amount = if input.tax_enabled {
        (tax_base * input.tax_rate.clamp(0.0, 100.0) / 100.0).round()
    } else {
        0.0
    };
    let total_amount = tax_base + tax_amount;
    let down_payment = input.down_payment.max(0.0).round().min(total_amount);
    let balance_due = (total_amount - down_payment).max(0.0);
    let auto_status = if total_amount > 0.0 && balance_due <= 0.0 {
        "paid"
    } else if down_payment > 0.0 {
        "dp"
    } else {
        "unpaid"
    };

    let fallback = ComputedInvoice {
        invoice_type: if is_room {
            "room".to_string()
        } else {
            "restaurant".to_string()
        },
        bill_to: as_invoice_input.bill_to,
        bill_to_contact: non_empty_opt(input.bill_to_contact.as_deref()),
        issue_date: as_invoice_input.issue_date,
        payment_due: as_invoice_input.payment_due,
        check_in_date: if is_room {
            as_invoice_input.check_in_date
        } else {
            None
        },
        check_out_date: if is_room {
            as_invoice_input.check_out_date
        } else {
            None
        },
        event_date: if !is_room {
            as_invoice_input
                .event_date
                .or_else(|| Some(input.issue_date.clone()))
        } else {
            None
        },
        discount_type,
        discount_value,
        discount_amount,
        tax_enabled: input.tax_enabled,
        tax_rate: input.tax_rate.clamp(0.0, 100.0),
        tax_amount,
        subtotal,
        total_amount,
        down_payment,
        balance_due,
        status: auto_status.to_string(),
        notes: non_empty_opt(input.notes.as_deref()),
        signature_mode: normalize_signature_mode(
            input.signature_mode.as_deref(),
            &setting_or_default(settings, "invSignatureMode", DEFAULT_SIGNATURE_MODE),
        )
        .unwrap_or_else(|_| DEFAULT_SIGNATURE_MODE.to_string()),
        items,
    };

    InvoiceRenderData::from_parts(input, &fallback, settings)
}

impl InvoiceRenderData {
    fn from_parts(
        input: &InvoicePreviewInput,
        computed: &ComputedInvoice,
        settings: &HashMap<String, String>,
    ) -> Self {
        let is_void = input
            .status
            .as_deref()
            .map(|s| s.trim().eq_ignore_ascii_case("void"))
            .unwrap_or(false);

        let default_no = if computed.invoice_type == "room" {
            "INV/ABR-RM/XII/2026/001"
        } else {
            "INV/ABR-RST/XII/2026/001"
        };

        Self {
            invoice_no: non_empty_opt(input.invoice_no.as_deref())
                .unwrap_or_else(|| default_no.to_string()),
            invoice_type: computed.invoice_type.clone(),
            bill_to: computed.bill_to.clone(),
            bill_to_contact: computed.bill_to_contact.clone(),
            issue_date: computed.issue_date.clone(),
            payment_due: computed.payment_due.clone(),
            check_in_date: computed.check_in_date.clone(),
            check_out_date: computed.check_out_date.clone(),
            event_date: computed.event_date.clone(),
            items: computed.items.clone(),
            subtotal: computed.subtotal,
            discount_type: computed.discount_type.clone(),
            discount_value: computed.discount_value,
            discount_amount: computed.discount_amount,
            tax_enabled: computed.tax_enabled,
            tax_rate: computed.tax_rate,
            tax_amount: computed.tax_amount,
            total_amount: computed.total_amount,
            down_payment: computed.down_payment,
            balance_due: computed.balance_due,
            status: if is_void {
                "void".to_string()
            } else {
                computed.status.clone()
            },
            notes: computed.notes.clone(),
            business_name: setting_or_default(
                settings,
                "businessName",
                "ANDA BUNGALOWS & RESTAURANT",
            ),
            business_address: setting_or_default(
                settings,
                "businessAddress",
                "Jalan Pariwisata Pantai Kuta, Kecamatan Pujut, Lombok Tengah, NTB",
            ),
            contact_number: setting_or_default(
                settings,
                "contactNumber",
                "HP/WhatsApp: +62818-0578-3810",
            ),
            bank_name: non_empty_opt(input.bank_name.as_deref())
                .unwrap_or_else(|| setting_or_default(settings, "invBankName", DEFAULT_BANK_NAME)),
            bank_account_name: non_empty_opt(input.bank_account_name.as_deref()).unwrap_or_else(
                || setting_or_default(settings, "invBankAccountName", DEFAULT_BANK_ACCOUNT_NAME),
            ),
            bank_account_number: non_empty_opt(input.bank_account_number.as_deref())
                .unwrap_or_else(|| {
                    setting_or_default(
                        settings,
                        "invBankAccountNumber",
                        DEFAULT_BANK_ACCOUNT_NUMBER,
                    )
                }),
            payment_note: non_empty_opt(input.payment_note.as_deref()).unwrap_or_else(|| {
                setting_or_default(settings, "invPaymentNote", DEFAULT_PAYMENT_NOTE)
            }),
            issued_city: non_empty_opt(input.issued_city.as_deref())
                .unwrap_or_else(|| setting_or_default(settings, "invIssuedCity", DEFAULT_ISSUED_CITY)),
            signer_name: non_empty_opt(input.signer_name.as_deref())
                .unwrap_or_else(|| setting_or_default(settings, "invSignerName", DEFAULT_SIGNER_NAME)),
            signer_title: non_empty_opt(input.signer_title.as_deref()).unwrap_or_else(|| {
                setting_or_default(settings, "invSignerTitle", DEFAULT_SIGNER_TITLE)
            }),
            signature_mode: computed.signature_mode.clone(),
            logo_data_uri: String::new(),
            signature_data_uri: None,
        }
    }

    pub fn from_preview_input(
        input: &InvoicePreviewInput,
        cert_assets_dir: &Path,
        settings: &HashMap<String, String>,
    ) -> Self {
        let mut data = compute_preview_lenient(input, settings);
        let logo_file = settings.get("certLogoFile").map(String::as_str);
        let sig_file = settings.get("certSignatureFile").map(String::as_str);
        data.logo_data_uri = load_logo_data_uri(cert_assets_dir, logo_file);
        data.signature_data_uri = if data.signature_mode == "digital" {
            load_signature_data_uri(cert_assets_dir, sig_file)
        } else {
            None
        };
        data
    }
}

pub fn build_invoice_settings_payload(
    cert_assets_dir: &Path,
    settings: &HashMap<String, String>,
) -> InvoiceSettingsPayload {
    let logo_file = settings.get("certLogoFile").map(String::as_str);
    let sig_file = settings.get("certSignatureFile").map(String::as_str);
    let default_logo = load_logo_data_uri(cert_assets_dir, None);
    let logo_uri = load_logo_data_uri(cert_assets_dir, logo_file);
    let has_custom_logo = logo_file.map(|s| !s.trim().is_empty()).unwrap_or(false)
        && logo_uri != default_logo;
    let signature_data_uri = load_signature_data_uri(cert_assets_dir, sig_file);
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

/// Formats a numeric amount using Indonesian dot thousand separators (e.g. `1.700.000`).
pub fn format_idr(value: f64) -> String {
    let rounded = value.round() as i64;
    let negative = rounded < 0;
    let digits = rounded.unsigned_abs().to_string();
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3 + 1);
    if negative {
        out.push('-');
    }
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx) % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// Formats quantity or nights/days cleanly without trailing `.0` when integral.
pub fn format_qty(value: f64) -> String {
    if (value - value.round()).abs() < 1e-6 {
        format!("{}", value.round() as i64)
    } else {
        format!("{:.2}", value)
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

/// Formats ISO `YYYY-MM-DD` as `01 Dec 2026`.
pub fn format_display_date(raw: &str) -> String {
    if let Ok(d) = NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d") {
        d.format("%d %b %Y").to_string()
    } else {
        raw.trim().to_string()
    }
}

fn escape_xml(input: &str) -> String {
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

    // Header: Logo + Company Profile on left; INVOICE + Status Badge + Meta on right
    let mut svg_body = String::with_capacity(8192);

    // Top accent bar & white background
    svg_body.push_str(&format!(
        "<rect x=\"0\" y=\"0\" width=\"{page_w:.2}\" height=\"{page_h:.2}\" fill=\"#FFFFFF\"/>\
<rect x=\"0\" y=\"0\" width=\"{page_w:.2}\" height=\"2.4\" fill=\"#C67D24\"/>",
    ));

    if !data.logo_data_uri.is_empty() {
        svg_body.push_str(&format!(
            "<image x=\"{margin_x:.2}\" y=\"10.00\" width=\"30.00\" height=\"15.00\" preserveAspectRatio=\"xMinYMid meet\" href=\"{}\"/>",
            escape_xml(&data.logo_data_uri)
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
    let col_no_cx = 21.0_f64;      // 16..26 (10 mm)
    let col_desc_x = 27.5_f64;     // 26..106 (80 mm)
    let col_qty_cx = 114.0_f64;    // 106..122 (16 mm)
    let col_dur_cx = 131.0_f64;    // 122..140 (18 mm)
    let col_price_rx = 165.0_f64;  // 140..167 (27 mm)
    let col_total_rx = 192.0_f64;  // 167..194 (27 mm)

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
                svg_body.push_str(&format!(
                    "<image x=\"{sx:.2}\" y=\"{sy:.2}\" width=\"42.00\" height=\"16.00\" preserveAspectRatio=\"xMidYMid meet\" href=\"{uri}\"/>",
                    sx = sig_cx - 21.0,
                    sy = footer_y + 6.0,
                    uri = escape_xml(sig_uri),
                ));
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
    *options.fontdb_mut() = load_certificate_fontdb();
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

/// Writes a vector PDF invoice file to `dest_path`.
pub fn export_invoice_pdf(data: &InvoiceRenderData, dest_path: &Path) -> Result<(), String> {
    let bytes = render_invoice_pdf_bytes(data)?;
    fs::write(dest_path, bytes)
        .map_err(|e| format!("Gagal menyimpan berkas PDF invoice: {}", e))
}
