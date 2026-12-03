use crate::models::{
    ComputedInvoice, ComputedItem, InvoiceInput, InvoiceItemInput, InvoicePreviewInput,
    InvoiceRenderData,
};
use chrono::NaiveDate;
use std::collections::HashMap;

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

pub(crate) fn non_empty_opt(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

pub(crate) fn setting_or_default(
    settings: &HashMap<String, String>,
    key: &str,
    fallback: &str,
) -> String {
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

/// Returns the canonical invoice type code (`"ABR-RM"` or `"ABR-RST"`).
pub fn invoice_type_code(invoice_type: &str) -> &'static str {
    if invoice_type == "room" {
        "ABR-RM"
    } else {
        "ABR-RST"
    }
}

/// Returns the legacy invoice type code (`"KMR"` or `"RST"`).
pub fn legacy_invoice_type_code(invoice_type: &str) -> &'static str {
    if invoice_type == "room" {
        "KMR"
    } else {
        "RST"
    }
}

/// Normalizes `"room"` or `"restaurant"`/`"resto"`, rejecting unknown types.
pub fn normalize_invoice_type_strict(raw: &str) -> Result<&'static str, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "room" => Ok("room"),
        "restaurant" | "resto" => Ok("restaurant"),
        _ => Err("Tipe invoice harus 'room' atau 'restaurant'.".to_string()),
    }
}

/// Parses `(seq, year)` from canonical (`ABR-RM`/`ABR-RST`) or legacy (`KMR`/`RST`) invoice numbers.
pub fn parse_seq_and_year_from_invoice_no(invoice_no: &str, invoice_type: &str) -> Option<(u32, i32)> {
    let expected_code = invoice_type_code(invoice_type);
    let legacy_code = legacy_invoice_type_code(invoice_type);
    let parts: Vec<&str> = invoice_no.trim().split('/').collect();
    if parts.len() != 5 {
        return None;
    }
    if !parts[0].eq_ignore_ascii_case("INV")
        || (!parts[1].eq_ignore_ascii_case(expected_code)
            && !parts[1].eq_ignore_ascii_case(legacy_code))
    {
        return None;
    }
    let year = parts[3].parse::<i32>().ok()?;
    let seq = parts[4].parse::<u32>().ok()?;
    Some((seq, year))
}

/// Formats an invoice number as `INV/ABR-RM/{ROMAN}/{YEAR}/{NNN}` or `INV/ABR-RST/{ROMAN}/{YEAR}/{NNN}`.
pub fn format_invoice_no(invoice_type: &str, month: u32, year: i32, seq: u32) -> String {
    format!(
        "INV/{}/{}/{}/{:03}",
        invoice_type_code(invoice_type),
        roman_month(month),
        year,
        seq
    )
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

    if !input.settlement_amount.is_finite() || input.settlement_amount < 0.0 {
        return Err("Pelunasan tidak boleh negatif.".to_string());
    }
    let settlement_amount = input.settlement_amount.round();
    if down_payment + settlement_amount > total_amount {
        return Err("Total DP dan Pelunasan tidak boleh melebihi Total tagihan.".to_string());
    }

    let balance_due = (total_amount - down_payment - settlement_amount).max(0.0);
    let status = if total_amount > 0.0 && balance_due <= 0.0 {
        "paid".to_string()
    } else if down_payment > 0.0 || settlement_amount > 0.0 {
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
        settlement_amount,
        balance_due,
        status,
        notes: non_empty_opt(input.notes.as_deref()),
        signature_mode,
        items: computed_items,
    })
}

fn render_data_from_parts(
    input: &InvoicePreviewInput,
    computed: &ComputedInvoice,
    settings: &HashMap<String, String>,
) -> InvoiceRenderData {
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

    InvoiceRenderData {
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
        settlement_amount: computed.settlement_amount,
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
        bank_account_number: non_empty_opt(input.bank_account_number.as_deref()).unwrap_or_else(
            || {
                setting_or_default(
                    settings,
                    "invBankAccountNumber",
                    DEFAULT_BANK_ACCOUNT_NUMBER,
                )
            },
        ),
        payment_note: non_empty_opt(input.payment_note.as_deref())
            .unwrap_or_else(|| setting_or_default(settings, "invPaymentNote", DEFAULT_PAYMENT_NOTE)),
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

/// Computes preview totals while gracefully keeping empty/draft UI inputs renderable.
pub fn compute_preview_lenient(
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
        settlement_amount: input.settlement_amount.max(0.0),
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
        return render_data_from_parts(input, &computed, settings);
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
    let settlement_amount = input
        .settlement_amount
        .max(0.0)
        .round()
        .min((total_amount - down_payment).max(0.0));
    let balance_due = (total_amount - down_payment - settlement_amount).max(0.0);
    let auto_status = if total_amount > 0.0 && balance_due <= 0.0 {
        "paid"
    } else if down_payment > 0.0 || settlement_amount > 0.0 {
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
        settlement_amount,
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

    render_data_from_parts(input, &fallback, settings)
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
