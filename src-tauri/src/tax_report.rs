use chrono::{Datelike, NaiveDate, Weekday};
use invoice_core::calculator::format_idr;
use invoice_core::renderer::{escape_xml, load_bundled_fontdb};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use svg2pdf::usvg;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyRecapItem {
    pub day: u32,
    pub date: String,
    pub day_name: String,
    pub revenue: f64,
    pub is_active: bool,
    pub cumulative_revenue: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxRecapReport {
    pub unit: String,
    pub unit_name: String,
    pub month: String, // "YYYY-MM"
    pub month_name: String, // e.g. "Agustus 2026"
    pub year: i32,
    pub month_number: u32,
    pub days_in_month: u32,
    pub total_revenue: f64,
    pub tax_rate: f64,
    pub tax_due: f64,
    pub net_revenue: f64,
    pub active_days: usize,
    pub zero_days: usize,
    pub max_daily_revenue: f64,
    pub min_daily_revenue_non_zero: f64,
    pub avg_per_day: f64,
    pub document_number: String,
    pub npwpd: String,
    pub business_name: String,
    pub business_address: String,
    pub business_contact: String,
    pub sign_position: String,
    pub sign_name: String,
    pub officer_name: String,
    pub officer_nip: String,
    pub generated_at: String,
    pub daily_items: Vec<DailyRecapItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TourismWeeklyRow {
    pub week_number: u32,
    pub label: String,
    pub days_count: i64,
    pub domestic_check_in: i64,
    pub domestic_check_out: i64,
    pub foreign_check_in: i64,
    pub foreign_check_out: i64,
    pub room_occupied: i64,
    pub room_vacant: i64,
    pub bed_check_out: i64,
    pub bed_occupied: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TourismOriginItem {
    pub rank: usize,
    pub origin_name: String,
    pub guest_count: i64,
    pub reservation_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TourismFormReport {
    pub unit: String,
    pub accommodation_name: String,
    pub accommodation_type: String,
    pub room_capacity: i64,
    pub month: String,
    pub month_name: String,
    pub year: i32,
    pub days_in_month: u32,
    pub total_reservations: usize,
    pub total_guests: i64,
    pub domestic_guests: i64,
    pub foreign_guests: i64,
    pub total_room_nights: i64,
    pub total_bed_nights: i64,
    pub occupancy_rate_pct: f64,
    pub avg_stay_nights: f64,
    pub stay_category: String,
    pub weekly_rows: Vec<TourismWeeklyRow>,
    pub weekly_total: TourismWeeklyRow,
    pub foreign_origins: Vec<TourismOriginItem>,
    pub domestic_origins: Vec<TourismOriginItem>,
}

fn indonesian_day_name(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Mon => "Senin",
        Weekday::Tue => "Selasa",
        Weekday::Wed => "Rabu",
        Weekday::Thu => "Kamis",
        Weekday::Fri => "Jumat",
        Weekday::Sat => "Sabtu",
        Weekday::Sun => "Minggu",
    }
}

fn indonesian_month_name(month: u32) -> &'static str {
    match month {
        1 => "Januari",
        2 => "Februari",
        3 => "Maret",
        4 => "April",
        5 => "Mei",
        6 => "Juni",
        7 => "Juli",
        8 => "Agustus",
        9 => "September",
        10 => "Oktober",
        11 => "November",
        12 => "Desember",
        _ => "",
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let Some(first_of_this) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return 31;
    };
    let next_month_date = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    if let Some(next) = next_month_date {
        (next - first_of_this).num_days() as u32
    } else {
        31
    }
}

fn parse_year_month(month_str: &str) -> Result<(i32, u32), String> {
    let parts: Vec<&str> = month_str.split('-').collect();
    if parts.len() != 2 {
        return Err("Format bulan harus YYYY-MM (contoh: 2026-08)".to_string());
    }
    let year: i32 = parts[0]
        .parse()
        .map_err(|_| "Tahun tidak valid".to_string())?;
    let month_num: u32 = parts[1]
        .parse()
        .map_err(|_| "Bulan tidak valid".to_string())?;

    if !(1900..=2100).contains(&year) {
        return Err("Tahun harus antara 1900 dan 2100".to_string());
    }
    if !(1..=12).contains(&month_num) {
        return Err("Nomor bulan harus antara 01 dan 12".to_string());
    }
    Ok((year, month_num))
}

pub fn generate_tax_recap(
    conn: &Connection,
    unit: &str,
    month_str: &str, // "YYYY-MM"
) -> Result<TaxRecapReport, String> {
    let (year, month_num) = parse_year_month(month_str)?;

    let total_days = days_in_month(year, month_num);
    let start_date = format!("{}-{:02}-01", year, month_num);
    let end_date = format!("{}-{:02}-{:02}", year, month_num, total_days);

    // Fetch transactions grouped by day
    let mut stmt = conn
        .prepare(
            "SELECT date, SUM(amount) FROM transactions WHERE unit = ?1 AND date BETWEEN ?2 AND ?3 GROUP BY date ORDER BY date ASC",
        )
        .map_err(|e| format!("Query transaksi gagal: {}", e))?;

    let rows = stmt
        .query_map(params![unit, start_date, end_date], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))
        })
        .map_err(|e| format!("Eksekusi transaksi gagal: {}", e))?;

    let mut day_revenue_map: HashMap<String, f64> = HashMap::new();
    for r in rows {
        let (d, amt) = r.map_err(|e| e.to_string())?;
        if !amt.is_finite() {
            return Err(format!(
                "Data nominal transaksi non-finit terdeteksi pada tanggal {}.",
                d
            ));
        }
        day_revenue_map.insert(d, amt);
    }

    // Fetch Unit details
    let unit_info: (String, f64, Option<String>, Option<String>) = conn
        .query_row(
            "SELECT name, tax_rate, address, npwpd FROM units WHERE code = ?1",
            params![unit],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap_or_else(|_| (format!("ANDA {}", unit.to_uppercase()), 0.10, None, None));

    let (unit_name, tax_rate, unit_address, unit_npwpd) = unit_info;

    // Fetch Global Settings
    let mut settings_map: HashMap<String, String> = HashMap::new();
    if let Ok(mut set_stmt) = conn.prepare("SELECT key, value FROM settings") {
        if let Ok(s_rows) = set_stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))) {
            for sr in s_rows.flatten() {
                settings_map.insert(sr.0, sr.1);
            }
        }
    }

    let business_name = settings_map
        .get("businessName")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ANDA BUNGALOWS & RESTAURANT".to_string());
    let business_address = unit_address.unwrap_or_else(|| {
        settings_map
            .get("businessAddress")
            .cloned()
            .unwrap_or_else(|| "Jalan Pariwisata Pantai Kuta, Lombok Tengah".to_string())
    });
    let business_contact = settings_map
        .get("contactNumber")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "HP/WhatsApp: +62818-0578-3810".to_string());
    let npwpd = unit_npwpd.unwrap_or_else(|| {
        settings_map
            .get("npwpd")
            .cloned()
            .unwrap_or_else(|| "P.2.0001234.01.23".to_string())
    });
    let sign_position = settings_map
        .get("signPosition")
        .cloned()
        .unwrap_or_else(|| "Wajib Pajak Daerah".to_string());
    let sign_name = settings_map
        .get("signName")
        .cloned()
        .unwrap_or_else(|| "Pimpinan / Pengelola".to_string());
    let officer_name = settings_map
        .get("officerName")
        .cloned()
        .unwrap_or_else(|| "Petugas Bapenda Lombok Tengah".to_string());
    let officer_nip = settings_map
        .get("officerNip")
        .cloned()
        .unwrap_or_else(|| "NIP. 19800101 200501 1 001".to_string());

    // Build 1..total_days daily items
    let mut daily_items: Vec<DailyRecapItem> = Vec::with_capacity(total_days as usize);
    let mut cumulative_revenue = 0.0;
    let mut active_days = 0;
    let mut zero_days = 0;
    let mut max_daily_revenue: f64 = 0.0;
    let mut min_daily_revenue_non_zero: f64 = f64::MAX;

    for day in 1..=total_days {
        let date_obj = NaiveDate::from_ymd_opt(year, month_num, day).unwrap();
        let date_str = date_obj.format("%Y-%m-%d").to_string();
        let day_name = indonesian_day_name(date_obj.weekday()).to_string();

        let rev = day_revenue_map.get(&date_str).copied().unwrap_or(0.0);
        cumulative_revenue += rev;

        if rev > 0.0 {
            active_days += 1;
            if rev > max_daily_revenue {
                max_daily_revenue = rev;
            }
            if rev < min_daily_revenue_non_zero {
                min_daily_revenue_non_zero = rev;
            }
        } else {
            zero_days += 1;
        }

        daily_items.push(DailyRecapItem {
            day,
            date: date_str,
            day_name,
            revenue: rev,
            is_active: rev > 0.0,
            cumulative_revenue,
        });
    }

    if min_daily_revenue_non_zero == f64::MAX {
        min_daily_revenue_non_zero = 0.0;
    }

    let total_revenue = cumulative_revenue;
    let tax_due = (total_revenue * tax_rate).round();
    let net_revenue = total_revenue - tax_due;
    if !total_revenue.is_finite() || !tax_due.is_finite() || !net_revenue.is_finite() {
        return Err("Kalkulasi total pendapatan melebihi batas numerik finit.".to_string());
    }
    let avg_per_day = if total_days > 0 {
        total_revenue / (total_days as f64)
    } else {
        0.0
    };

    // Deterministic document number hash matching legacy format: No: ANDA-BGW/2026-09/XXXX
    let fallback_code: String = unit.chars().take(3).collect();
    let unit_code = match unit.to_lowercase().as_str() {
        "bungalows" | "bungalow" | "bgw" => "BGW",
        "restaurant" | "resto" | "rst" => "RST",
        _ => fallback_code.as_str(),
    };

    let doc_hash_src = format!("{}-{}-{}-{}", unit_code, year, month_num, total_revenue as u64);
    let doc_hash = {
        let mut h: u32 = 5381;
        for b in doc_hash_src.bytes() {
            h = ((h << 5).wrapping_add(h)).wrapping_add(b as u32);
        }
        format!("{:04X}", h & 0xFFFF)
    };

    let document_number = format!(
        "No: ANDA-{}/{}-{:02}/{}",
        unit_code,
        year,
        month_num,
        doc_hash
    );
    let month_name = format!("{} {}", indonesian_month_name(month_num), year);
    let generated_at = chrono::Local::now().format("%d-%m-%Y %H:%M:%S").to_string();

    Ok(TaxRecapReport {
        unit: unit.to_string(),
        unit_name,
        month: month_str.to_string(),
        month_name,
        year,
        month_number: month_num,
        days_in_month: total_days,
        total_revenue,
        tax_rate,
        tax_due,
        net_revenue,
        active_days,
        zero_days,
        max_daily_revenue,
        min_daily_revenue_non_zero,
        avg_per_day,
        document_number,
        npwpd,
        business_name,
        business_address,
        business_contact,
        sign_position,
        sign_name,
        officer_name,
        officer_nip,
        generated_at,
        daily_items,
    })
}

fn split_origin_prefix(raw: &str) -> (Option<bool>, &str) {
    let trimmed = raw.trim();
    const PREFIXES: &[(&str, bool)] = &[
        ("idn", true),
        ("domestik", true),
        ("domestic", true),
        ("wni", true),
        ("lokal", true),
        ("nusantara", true),
        ("intl", false),
        ("mancanegara", false),
        ("wna", false),
        ("foreign", false),
        ("asing", false),
    ];

    for (pfx, is_dom) in PREFIXES {
        if let Some(head) = trimmed.get(..pfx.len()) {
            if head.eq_ignore_ascii_case(pfx) {
                let rest = trimmed[pfx.len()..].trim_start();
                if let Some(after_sep) = rest.strip_prefix(['-', ':', '/', '|']) {
                    return (Some(*is_dom), after_sep.trim());
                }
            }
        }
    }
    (None, trimmed)
}

fn is_domestic_origin(origin: &str) -> bool {
    let (prefix_dom, stripped) = split_origin_prefix(origin);
    if let Some(dom) = prefix_dom {
        return dom;
    }
    let lower = stripped.to_lowercase();
    if lower.is_empty() || lower == "-" {
        return false;
    }
    const FOREIGN_OVERRIDES: &[&str] = &[
        "papua nugini",
        "papua new guinea",
    ];
    if FOREIGN_OVERRIDES.iter().any(|fw| lower.contains(fw)) {
        return false;
    }
    const DOMESTIC_KEYWORDS: &[&str] = &[
        "indonesia",
        "idn",
        "wni",
        "lokal",
        "domestik",
        "nusantara",
        "mataram",
        "praya",
        "selong",
        "lombok",
        "sumbawa",
        "bima",
        "dompu",
        "taliwang",
        "ntb",
        "ntt",
        "nusa tenggara",
        "kupang",
        "flores",
        "sumba",
        "bali",
        "denpasar",
        "badung",
        "gianyar",
        "ubud",
        "kuta",
        "singaraja",
        "jakarta",
        "bogor",
        "depok",
        "tangerang",
        "bekasi",
        "bandung",
        "cirebon",
        "tasikmalaya",
        "sukabumi",
        "karawang",
        "jawa",
        "semarang",
        "solo",
        "surakarta",
        "magelang",
        "purwokerto",
        "tegal",
        "pekalongan",
        "yogyakarta",
        "jogja",
        "sleman",
        "bantul",
        "surabaya",
        "malang",
        "sidoarjo",
        "gresik",
        "banyuwangi",
        "kediri",
        "banten",
        "serang",
        "cilegon",
        "aceh",
        "medan",
        "sumatera",
        "sumatra",
        "padang",
        "pekanbaru",
        "riau",
        "batam",
        "jambi",
        "bengkulu",
        "palembang",
        "bangka",
        "belitung",
        "lampung",
        "pontianak",
        "palangkaraya",
        "banjarmasin",
        "samarinda",
        "balikpapan",
        "tarakan",
        "kalimantan",
        "makassar",
        "manado",
        "palu",
        "kendari",
        "mamuju",
        "gorontalo",
        "sulawesi",
        "ambon",
        "maluku",
        "ternate",
        "papua",
        "jayapura",
        "sorong",
        "merauke",
        "nabire",
        "timika",
    ];
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect();
    DOMESTIC_KEYWORDS.iter().any(|kw| {
        if kw.len() <= 4 {
            tokens.contains(kw)
        } else {
            lower.contains(kw)
        }
    })
}

fn normalize_origin_label(raw: &str, is_domestic: bool) -> String {
    let (prefix_dom, stripped) = split_origin_prefix(raw);
    if stripped.is_empty() || stripped == "-" {
        if prefix_dom == Some(true) {
            return "Indonesia".to_string();
        }
        return "Tidak Tercatat".to_string();
    }
    if is_domestic {
        let lower = stripped.to_lowercase();
        if lower == "idn"
            || lower == "wni"
            || lower == "lokal"
            || lower == "domestik"
            || lower == "indonesia"
        {
            return "Indonesia".to_string();
        }
        if let Some(canonical) = crate::excel::INDONESIAN_REGIONS
            .iter()
            .find(|r| r.eq_ignore_ascii_case(stripped))
        {
            return (*canonical).to_string();
        }
    } else if let Some(canonical) = crate::excel::ALL_WORLD_COUNTRIES
        .iter()
        .find(|c| c.eq_ignore_ascii_case(stripped))
    {
        return (*canonical).to_string();
    }
    stripped.to_string()
}

fn aggregate_origins(map: HashMap<String, (String, i64, usize)>) -> Vec<TourismOriginItem> {
    let mut list: Vec<(String, i64, usize)> = map.into_values().collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    list.into_iter()
        .enumerate()
        .map(|(idx, (origin_name, guest_count, reservation_count))| TourismOriginItem {
            rank: idx + 1,
            origin_name,
            guest_count,
            reservation_count,
        })
        .collect()
}

fn classify_stay_category(total_reservations: usize, avg_stay_nights: f64) -> &'static str {
    if total_reservations == 0 {
        "BELUM ADA DATA"
    } else if avg_stay_nights < 2.5 {
        "1-2 MALAM"
    } else if avg_stay_nights < 3.5 {
        "3 MALAM"
    } else {
        "> 3 MALAM"
    }
}

/// Generates monthly tourism statistics for Dinas Pariwisata Form 1 from 13-column reservations.
pub fn generate_tourism_report(
    conn: &Connection,
    unit: &str,
    month_str: &str,
    room_capacity: i64,
) -> Result<TourismFormReport, String> {
    let (year, month_num) = parse_year_month(month_str)?;
    let cap = room_capacity.max(1);
    let total_days = days_in_month(year, month_num);
    let month_start = NaiveDate::from_ymd_opt(year, month_num, 1)
        .ok_or_else(|| "Tanggal awal bulan tidak valid".to_string())?;
    let month_end = NaiveDate::from_ymd_opt(year, month_num, total_days)
        .ok_or_else(|| "Tanggal akhir bulan tidak valid".to_string())?;
    let start_str = month_start.format("%Y-%m-%d").to_string();
    let end_str = month_end.format("%Y-%m-%d").to_string();

    let unit_name: String = conn
        .query_row(
            "SELECT name FROM units WHERE code = ?1",
            params![unit],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| format!("ANDA {}", unit.to_uppercase()));

    let mut stmt = conn
        .prepare(
            "SELECT date, COALESCE(total_person, 1), nationality, total_rooms, check_in_date, check_out_date, total_nights
             FROM room_reservations
             WHERE unit = ?1
               AND ((date BETWEEN ?2 AND ?3) OR (check_in_date <= ?3 AND check_out_date > ?2))",
        )
        .map_err(|e| format!("Query reservasi wisata gagal: {}", e))?;

    struct ResItem {
        ci: NaiveDate,
        co: NaiveDate,
        pax: i64,
        rooms: i64,
        nights: i64,
        is_domestic: bool,
        origin_label: String,
    }

    let rows = stmt
        .query_map(params![unit, start_str, end_str], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, Option<i64>>(6)?,
            ))
        })
        .map_err(|e| format!("Eksekusi query wisata gagal: {}", e))?;

    let mut reservations: Vec<ResItem> = Vec::new();
    for row_res in rows {
        let (date_s, raw_pax, nat_opt, raw_rooms, ci_s, co_s, nights_opt) =
            row_res.map_err(|e| e.to_string())?;

        let fallback_d = NaiveDate::parse_from_str(&date_s, "%Y-%m-%d").unwrap_or(month_start);
        let ci = NaiveDate::parse_from_str(&ci_s, "%Y-%m-%d").unwrap_or(fallback_d);
        let mut co = NaiveDate::parse_from_str(&co_s, "%Y-%m-%d").unwrap_or_else(|_| {
            let n = nights_opt.unwrap_or(1).max(1);
            ci + chrono::Duration::days(n)
        });
        if co <= ci {
            let n = nights_opt.unwrap_or(1).max(1);
            co = ci + chrono::Duration::days(n);
        }
        let nights = nights_opt
            .filter(|&n| n > 0)
            .unwrap_or_else(|| (co - ci).num_days().max(1))
            .max(1);
        let pax = raw_pax.max(1);
        let rooms = raw_rooms.max(1);
        let raw_nat = nat_opt.as_deref().unwrap_or("");
        let is_domestic = is_domestic_origin(raw_nat);
        let origin_label = normalize_origin_label(raw_nat, is_domestic);

        reservations.push(ResItem {
            ci,
            co,
            pax,
            rooms,
            nights,
            is_domestic,
            origin_label,
        });
    }

    let week_ranges: [(u32, u32, u32); 4] = [
        (1, 1, 7),
        (2, 8, 14),
        (3, 15, 21),
        (4, 22, total_days),
    ];

    let mut weekly_rows: Vec<TourismWeeklyRow> = Vec::with_capacity(4);
    let mut weekly_total = TourismWeeklyRow {
        week_number: 0,
        label: "TOTAL".to_string(),
        days_count: total_days as i64,
        domestic_check_in: 0,
        domestic_check_out: 0,
        foreign_check_in: 0,
        foreign_check_out: 0,
        room_occupied: 0,
        room_vacant: 0,
        bed_check_out: 0,
        bed_occupied: 0,
    };

    for (w_num, d_start, d_end) in week_ranges {
        let w_start = NaiveDate::from_ymd_opt(year, month_num, d_start).unwrap();
        let w_end = NaiveDate::from_ymd_opt(year, month_num, d_end).unwrap();
        let days_count = (d_end - d_start + 1) as i64;

        let mut dom_ci = 0_i64;
        let mut dom_co = 0_i64;
        let mut intl_ci = 0_i64;
        let mut intl_co = 0_i64;
        let mut room_occ = 0_i64;
        let mut bed_occ = 0_i64;

        for res in &reservations {
            if res.ci >= w_start && res.ci <= w_end {
                if res.is_domestic {
                    dom_ci += res.pax;
                } else {
                    intl_ci += res.pax;
                }
            }
            if res.co >= w_start && res.co <= w_end {
                if res.is_domestic {
                    dom_co += res.pax;
                } else {
                    intl_co += res.pax;
                }
            }
        }

        for d in d_start..=d_end {
            let cur = NaiveDate::from_ymd_opt(year, month_num, d).unwrap();
            for res in &reservations {
                if res.ci <= cur && cur < res.co {
                    room_occ += res.rooms;
                    bed_occ += res.pax;
                }
            }
        }

        let room_vac = (cap * days_count - room_occ).max(0);
        let bed_co = dom_co + intl_co;

        weekly_total.domestic_check_in += dom_ci;
        weekly_total.domestic_check_out += dom_co;
        weekly_total.foreign_check_in += intl_ci;
        weekly_total.foreign_check_out += intl_co;
        weekly_total.room_occupied += room_occ;
        weekly_total.room_vacant += room_vac;
        weekly_total.bed_check_out += bed_co;
        weekly_total.bed_occupied += bed_occ;

        weekly_rows.push(TourismWeeklyRow {
            week_number: w_num,
            label: format!("Minggu {} ({}-{})", w_num, d_start, d_end),
            days_count,
            domestic_check_in: dom_ci,
            domestic_check_out: dom_co,
            foreign_check_in: intl_ci,
            foreign_check_out: intl_co,
            room_occupied: room_occ,
            room_vacant: room_vac,
            bed_check_out: bed_co,
            bed_occupied: bed_occ,
        });
    }

    let mut total_reservations = 0_usize;
    let mut domestic_guests = 0_i64;
    let mut foreign_guests = 0_i64;
    let mut total_stay_nights_sum = 0_i64;
    let mut foreign_map: HashMap<String, (String, i64, usize)> = HashMap::new();
    let mut domestic_map: HashMap<String, (String, i64, usize)> = HashMap::new();

    for res in &reservations {
        if res.ci >= month_start && res.ci <= month_end {
            total_reservations += 1;
            total_stay_nights_sum += res.nights;
            let key = res.origin_label.to_lowercase();
            let target_map = if res.is_domestic {
                domestic_guests += res.pax;
                &mut domestic_map
            } else {
                foreign_guests += res.pax;
                &mut foreign_map
            };
            let entry = target_map
                .entry(key)
                .or_insert_with(|| (res.origin_label.clone(), 0, 0));
            entry.1 += res.pax;
            entry.2 += 1;
        }
    }

    let total_guests = domestic_guests + foreign_guests;
    let total_room_nights = weekly_total.room_occupied;
    let total_bed_nights = weekly_total.bed_occupied;
    let available_room_nights = (cap * total_days as i64) as f64;
    let occupancy_rate_pct = if available_room_nights > 0.0 {
        (total_room_nights as f64 / available_room_nights) * 100.0
    } else {
        0.0
    };
    let avg_stay_nights = if total_reservations > 0 {
        total_stay_nights_sum as f64 / total_reservations as f64
    } else {
        0.0
    };
    let stay_category = classify_stay_category(total_reservations, avg_stay_nights).to_string();

    Ok(TourismFormReport {
        unit: unit.to_string(),
        accommodation_name: unit_name,
        accommodation_type: "Hotel Non Bintang".to_string(),
        room_capacity: cap,
        month: month_str.to_string(),
        month_name: indonesian_month_name(month_num).to_uppercase(),
        year,
        days_in_month: total_days,
        total_reservations,
        total_guests,
        domestic_guests,
        foreign_guests,
        total_room_nights,
        total_bed_nights,
        occupancy_rate_pct,
        avg_stay_nights,
        stay_category,
        weekly_rows,
        weekly_total,
        foreign_origins: aggregate_origins(foreign_map),
        domestic_origins: aggregate_origins(domestic_map),
    })
}

fn format_rp(amount: f64) -> String {
    format!("Rp {}", format_idr(amount))
}

fn format_y_axis(value: f64) -> String {
    if value >= 1_000_000.0 {
        format!("{:.1}M", value / 1_000_000.0)
    } else if value >= 1_000.0 {
        format!("{:.0}k", value / 1_000.0)
    } else {
        format!("{:.0}", value)
    }
}

fn truncate_with_ellipsis(input: &str, max_chars: usize) -> String {
    let trimmed = input.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let mut out: String = trimmed.chars().take(keep).collect();
    out.push('…');
    out
}

/// Renders an A4 Landscape (`297mm x 210mm`) official revenue & tax report SVG.
pub fn render_tax_report_svg(report: &TaxRecapReport, include_signatures: bool) -> String {
    use std::fmt::Write;

    let tax_pct = format!("{:.0}%", report.tax_rate * 100.0);
    let month_only = report
        .month_name
        .split_whitespace()
        .next()
        .unwrap_or(report.month.as_str());
    let contact = report.business_contact.trim();
    let raw_meta = if contact.is_empty() {
        format!("NPWPD: {} • {}", report.npwpd, report.business_address)
    } else {
        format!(
            "NPWPD: {} • {} • {}",
            report.npwpd, report.business_address, contact
        )
    };
    let meta_line = truncate_with_ellipsis(&raw_meta, 118);

    let officer_name = if report.officer_name.trim().is_empty() {
        "............................................"
    } else {
        report.officer_name.trim()
    };
    let raw_nip = report.officer_nip.trim();
    let officer_nip = if raw_nip.is_empty() {
        "NIP. ........................................".to_string()
    } else if raw_nip
        .get(..3)
        .map(|p| p.eq_ignore_ascii_case("nip"))
        .unwrap_or(false)
    {
        raw_nip.to_string()
    } else {
        format!("NIP. {}", raw_nip)
    };
    let sign_name = if report.sign_name.trim().is_empty() {
        "Pimpinan / Pengelola"
    } else {
        report.sign_name.trim()
    };

    let mut table_rows = String::with_capacity(report.daily_items.len() * 320);
    let table_x = 8.0_f64;
    let table_w = 154.0_f64;
    let header_y = 54.0_f64;
    let header_h = 5.0_f64;
    let body_y = header_y + header_h;
    let row_h = 4.15_f64;

    // Column edges: No (8) | Tanggal (23) | Hari (19) | Pendapatan (33) | Status (37) | Akumulasi (34)
    let col_edges = [8.0_f64, 16.0, 39.0, 58.0, 91.0, 128.0, 162.0];

    for (idx, item) in report.daily_items.iter().enumerate() {
        let ry = body_y + (idx as f64) * row_h;
        let ty = ry + 2.95;
        let rev_fill = if item.revenue > 0.0 { "#111827" } else { "#9ca3af" };
        let status_label = if item.is_active {
            "Ada Pendapatan"
        } else {
            "Tidak Ada Pendapatan"
        };
        let status_fill = if item.is_active { "#15803d" } else { "#9ca3af" };
        let status_weight = if item.is_active { "600" } else { "400" };

        let _ = write!(
            table_rows,
            r##"<rect x="{x:.2}" y="{ry:.2}" width="{w:.2}" height="{h:.2}" fill="#ffffff" stroke="#d1d5db" stroke-width="0.22"/>
<text x="12.00" y="{ty:.2}" text-anchor="middle" font-size="2.2" fill="#111827">{day}</text>
<text x="17.50" y="{ty:.2}" font-size="2.2" fill="#111827">{date}</text>
<text x="40.50" y="{ty:.2}" font-size="2.2" fill="#111827">{day_name}</text>
<text x="89.50" y="{ty:.2}" text-anchor="end" font-size="2.2" fill="{rev_fill}">{rev}</text>
<text x="109.50" y="{ty:.2}" text-anchor="middle" font-size="2.15" font-weight="{status_weight}" fill="{status_fill}">{status_label}</text>
<text x="160.50" y="{ty:.2}" text-anchor="end" font-size="2.2" fill="#111827">{cum}</text>
"##,
            x = table_x,
            w = table_w,
            h = row_h,
            ry = ry,
            ty = ty,
            day = item.day,
            date = escape_xml(&item.date),
            day_name = escape_xml(&item.day_name),
            rev_fill = rev_fill,
            rev = escape_xml(&format_rp(item.revenue)),
            status_weight = status_weight,
            status_fill = status_fill,
            status_label = status_label,
            cum = escape_xml(&format_rp(item.cumulative_revenue)),
        );
    }

    let foot_y = body_y + (report.daily_items.len() as f64) * row_h;
    let foot_h = 5.4_f64;
    let foot_ty = foot_y + 3.55;
    let body_bottom_y = foot_y + foot_h;

    let mut col_lines = String::with_capacity(256);
    for &cx in &col_edges[1..col_edges.len() - 1] {
        // Skip internal col lines inside footer's colspan="3" cells (`cx = 16.0, 39.0`)
        let line_bottom = if (cx - 16.0).abs() < 0.01 || (cx - 39.0).abs() < 0.01 {
            foot_y
        } else {
            body_bottom_y
        };
        let _ = write!(
            col_lines,
            r##"<line x1="{cx:.2}" y1="{header_y:.2}" x2="{cx:.2}" y2="{line_bottom:.2}" stroke="#d1d5db" stroke-width="0.22"/>
"##
        );
    }

    // Bar chart geometry inside Right Card 1 (x = 166..289)
    let n = report.daily_items.len();
    let ceiling = if report.max_daily_revenue > 0.0 {
        report.max_daily_revenue * 1.1
    } else {
        1_000_000.0
    };
    let plot_x = 177.5_f64;
    let plot_w = 107.0_f64;
    let plot_top = 64.0_f64;
    let baseline_y = 99.5_f64;
    let plot_h = baseline_y - plot_top;
    let mut bars_svg = String::with_capacity(n * 180);
    if n > 0 {
        let step = plot_w / (n as f64);
        let bar_w = (step * 0.68).max(1.2);
        let offset = (step - bar_w) * 0.5;
        for (idx, item) in report.daily_items.iter().enumerate() {
            let bx = plot_x + (idx as f64) * step + offset;
            let bar_h = if item.revenue > 0.0 {
                ((item.revenue / ceiling) * (plot_h - 1.5)).max(0.9)
            } else {
                0.6
            };
            let by = baseline_y - bar_h;
            let fill = if item.is_active { "#1e293b" } else { "#d1d5db" };
            let _ = write!(
                bars_svg,
                r##"<rect x="{bx:.2}" y="{by:.2}" width="{bar_w:.2}" height="{bar_h:.2}" rx="0.25" fill="{fill}"/>
"##
            );
            let d = item.day;
            if d == 1 || d % 3 == 1 || d == report.days_in_month {
                let lx = bx + bar_w * 0.5;
                let ly = baseline_y + 3.4;
                let _ = write!(
                    bars_svg,
                    r##"<text x="{lx:.2}" y="{ly:.2}" text-anchor="middle" font-size="2.0" fill="#4b5563">{d}</text>
"##
                );
            }
        }
    }

    let sig_markup = if include_signatures {
        format!(
            r##"<line x1="166.00" y1="146.50" x2="289.00" y2="146.50" stroke="#e5e7eb" stroke-width="0.3"/>
<text x="166.00" y="150.50" font-size="2.1" fill="#4b5563">Catatan: Pajak {unit} dihitung {tax_pct} dari pendapatan kotor pada periode yang dipilih sesuai</text>
<text x="166.00" y="153.50" font-size="2.1" fill="#4b5563">ketentuan perpajakan daerah Kabupaten Lombok Tengah.</text>
<text x="195.00" y="160.00" text-anchor="middle" font-size="2.25" fill="#111827">Mengetahui / Menyetujui,</text>
<text x="195.00" y="163.50" text-anchor="middle" font-size="2.25" font-weight="700" fill="#111827">Petugas Pajak Daerah Bapenda</text>
<text x="195.00" y="179.00" text-anchor="middle" font-size="2.25" font-weight="700" fill="#111827">( {officer_name} )</text>
<text x="195.00" y="182.50" text-anchor="middle" font-size="2.1" fill="#6b7280">{officer_nip}</text>
<text x="260.00" y="160.00" text-anchor="middle" font-size="2.25" fill="#111827">Lombok Tengah, {days_in_month} {month_only} {year}</text>
<text x="260.00" y="163.50" text-anchor="middle" font-size="2.25" font-weight="700" fill="#111827">Wajib Pajak / Pengelola</text>
<text x="260.00" y="179.00" text-anchor="middle" font-size="2.25" font-weight="700" fill="#111827">( {sign_name} )</text>
<text x="260.00" y="182.50" text-anchor="middle" font-size="2.1" fill="#6b7280">Penanggung Jawab Usaha</text>
"##,
            unit = escape_xml(&report.unit),
            tax_pct = escape_xml(&tax_pct),
            officer_name = escape_xml(officer_name),
            officer_nip = escape_xml(&officer_nip),
            days_in_month = report.days_in_month,
            month_only = escape_xml(month_only),
            year = report.year,
            sign_name = escape_xml(sign_name),
        )
    } else {
        String::new()
    };

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="297mm" height="210mm" viewBox="0 0 297 210" font-family="Roboto, sans-serif">
<rect x="0" y="0" width="297" height="210" fill="#ffffff"/>

<!-- Top Header Badges & Title -->
<rect x="8.00" y="8.00" width="54.00" height="6.80" fill="#ffffff" stroke="#111827" stroke-width="0.32"/>
<text x="35.00" y="12.35" text-anchor="middle" font-size="2.4" font-weight="700" fill="#111827">{doc_num}</text>

<rect x="239.00" y="8.00" width="50.00" height="6.80" fill="#ffffff" stroke="#111827" stroke-width="0.32"/>
<text x="264.00" y="12.35" text-anchor="middle" font-size="2.4" font-weight="700" fill="#111827">Periode: {month_name}</text>

<text x="150.50" y="11.20" text-anchor="middle" font-size="4.0" font-weight="700" fill="#111827">LAPORAN PENDAPATAN {unit_upper}</text>
<text x="150.50" y="15.60" text-anchor="middle" font-size="3.0" font-weight="700" text-decoration="underline" fill="#111827">{business_name}</text>
<text x="150.50" y="19.50" text-anchor="middle" font-size="2.15" fill="#374151">{meta_line}</text>

<line x1="8.00" y1="22.40" x2="289.00" y2="22.40" stroke="#111827" stroke-width="0.45"/>

<!-- Subline -->
<text x="8.00" y="26.00" font-size="2.45" fill="#111827">NPWPD: <tspan font-weight="700">{npwpd}</tspan>  |  Bulan: <tspan font-weight="700">{month_only}</tspan>  |  Tahun: <tspan font-weight="700">{year}</tspan></text>
<text x="289.00" y="26.00" text-anchor="end" font-size="2.45" fill="#111827">Tarif Pajak Daerah: <tspan font-weight="700">{tax_pct}</tspan></text>

<!-- 3 KPI Boxes -->
<rect x="8.00" y="28.30" width="92.00" height="11.40" rx="1.1" fill="#f9fafb" stroke="#e5e7eb" stroke-width="0.3"/>
<text x="54.00" y="32.20" text-anchor="middle" font-size="2.2" font-weight="700" fill="#4b5563">TOTAL PENDAPATAN KOTOR</text>
<text x="54.00" y="37.40" text-anchor="middle" font-size="3.9" font-weight="700" fill="#111827">{kpi_gross}</text>

<rect x="102.50" y="28.30" width="92.00" height="11.40" rx="1.1" fill="#f9fafb" stroke="#e5e7eb" stroke-width="0.3"/>
<text x="148.50" y="32.20" text-anchor="middle" font-size="2.2" font-weight="700" fill="#4b5563">PAJAK TERUTANG ({tax_pct})</text>
<text x="148.50" y="37.40" text-anchor="middle" font-size="3.9" font-weight="700" fill="#dc2626">{kpi_tax}</text>

<rect x="197.00" y="28.30" width="92.00" height="11.40" rx="1.1" fill="#f9fafb" stroke="#e5e7eb" stroke-width="0.3"/>
<text x="243.00" y="32.20" text-anchor="middle" font-size="2.2" font-weight="700" fill="#4b5563">PENDAPATAN SETELAH PAJAK</text>
<text x="243.00" y="37.40" text-anchor="middle" font-size="3.9" font-weight="700" fill="#16a34a">{kpi_net}</text>

<!-- 6-Stat Summary Bar -->
<rect x="8.00" y="41.80" width="281.00" height="9.40" rx="0.9" fill="#f3f4f6"/>
<text x="11.00" y="45.40" font-size="2.25" fill="#374151">Jumlah Hari: <tspan font-weight="700" fill="#111827">{days_in_month} Hari</tspan></text>
<text x="105.00" y="45.40" font-size="2.25" fill="#374151">Hari Berpendapatan: <tspan font-weight="700" fill="#111827">{active_days} Hari</tspan></text>
<text x="199.00" y="45.40" font-size="2.25" fill="#374151">Hari Tanpa Pendapatan: <tspan font-weight="700" fill="#111827">{zero_days} Hari</tspan></text>
<text x="11.00" y="49.30" font-size="2.25" fill="#374151">Rata-rata per Hari: <tspan font-weight="700" fill="#111827">{stat_avg}</tspan></text>
<text x="105.00" y="49.30" font-size="2.25" fill="#374151">Pendapatan Tertinggi: <tspan font-weight="700" fill="#111827">{stat_max}</tspan></text>
<text x="199.00" y="49.30" font-size="2.25" fill="#374151">Pendapatan Terendah &gt; 0: <tspan font-weight="700" fill="#111827">{stat_min}</tspan></text>

<!-- Left Table Header -->
<rect x="8.00" y="54.00" width="154.00" height="5.00" fill="#f3f4f6" stroke="#d1d5db" stroke-width="0.25"/>
<text x="12.00" y="57.30" text-anchor="middle" font-size="2.25" font-weight="700" fill="#111827">No.</text>
<text x="17.50" y="57.30" font-size="2.25" font-weight="700" fill="#111827">Tanggal</text>
<text x="40.50" y="57.30" font-size="2.25" font-weight="700" fill="#111827">Hari</text>
<text x="89.50" y="57.30" text-anchor="end" font-size="2.25" font-weight="700" fill="#111827">Pendapatan (Rp)</text>
<text x="109.50" y="57.30" text-anchor="middle" font-size="2.25" font-weight="700" fill="#111827">Status</text>
<text x="160.50" y="57.30" text-anchor="end" font-size="2.25" font-weight="700" fill="#111827">Akumulasi (Rp)</text>

<!-- Left Table Body -->
{table_rows}

<!-- Left Table Footer -->
<rect x="8.00" y="{foot_y:.2}" width="154.00" height="{foot_h:.2}" fill="#e5e7eb" stroke="#d1d5db" stroke-width="0.25"/>
<text x="33.00" y="{foot_ty:.2}" text-anchor="middle" font-size="2.25" font-weight="700" fill="#111827">TOTAL PERIODE</text>
<text x="89.50" y="{foot_ty:.2}" text-anchor="end" font-size="2.25" font-weight="700" fill="#111827">{kpi_gross}</text>
<text x="109.50" y="{foot_ty:.2}" text-anchor="middle" font-size="2.25" font-weight="700" fill="#dc2626">PAJAK {tax_pct}</text>
<text x="160.50" y="{foot_ty:.2}" text-anchor="end" font-size="2.25" font-weight="700" fill="#dc2626">{kpi_tax}</text>
{col_lines}

<!-- Right Card 1: Bar Chart -->
<rect x="166.00" y="54.00" width="123.00" height="56.00" rx="1.1" fill="#ffffff" stroke="#d1d5db" stroke-width="0.3"/>
<text x="169.00" y="58.60" font-size="2.35" font-weight="700" fill="#111827">GRAFIK PENDAPATAN HARIAN</text>
<text x="286.00" y="58.60" text-anchor="end" font-size="2.25" fill="#4b5563">1 - {days_in_month} {month_only}</text>
<line x1="176.50" y1="99.50" x2="285.50" y2="99.50" stroke="#d1d5db" stroke-width="0.3"/>
<text x="175.00" y="65.00" text-anchor="end" font-size="2.0" fill="#6b7280">{y_top}</text>
<text x="175.00" y="82.50" text-anchor="end" font-size="2.0" fill="#6b7280">{y_mid}</text>
<text x="175.00" y="99.50" text-anchor="end" font-size="2.0" fill="#6b7280">0</text>
{bars_svg}
<text x="227.50" y="107.60" text-anchor="middle" font-size="1.95" fill="#6b7280">*Grafik mengambil data langsung dari kolom Tanggal dan Pendapatan pada tabel laporan.</text>

<!-- Right Card 2: Monthly Tax Summary -->
<rect x="166.00" y="113.00" width="123.00" height="30.00" rx="1.1" fill="#ffffff" stroke="#d1d5db" stroke-width="0.3"/>
<text x="227.50" y="118.00" text-anchor="middle" font-size="2.45" font-weight="700" fill="#111827">RINGKASAN PAJAK BULANAN</text>

<text x="169.50" y="123.30" font-size="2.25" fill="#111827">Pendapatan Kotor</text>
<text x="285.50" y="123.30" text-anchor="end" font-size="2.25" fill="#111827">{kpi_gross}</text>
<line x1="169.00" y1="125.00" x2="286.00" y2="125.00" stroke="#f3f4f6" stroke-width="0.25"/>

<text x="169.50" y="128.80" font-size="2.25" fill="#111827">Tarif Pajak</text>
<text x="285.50" y="128.80" text-anchor="end" font-size="2.25" fill="#111827">{tax_pct}</text>
<line x1="169.00" y1="130.50" x2="286.00" y2="130.50" stroke="#f3f4f6" stroke-width="0.25"/>

<text x="169.50" y="134.30" font-size="2.25" font-weight="700" fill="#dc2626">Pajak yang Harus Dibayarkan</text>
<text x="285.50" y="134.30" text-anchor="end" font-size="2.25" font-weight="700" fill="#dc2626">{kpi_tax}</text>
<line x1="169.00" y1="136.00" x2="286.00" y2="136.00" stroke="#f3f4f6" stroke-width="0.25"/>

<text x="169.50" y="139.80" font-size="2.25" font-weight="700" fill="#16a34a">Pendapatan Setelah Pajak</text>
<text x="285.50" y="139.80" text-anchor="end" font-size="2.25" font-weight="700" fill="#16a34a">{kpi_net}</text>

<!-- Optional Signatures -->
{sig_markup}
</svg>"##,
        doc_num = escape_xml(&truncate_with_ellipsis(&report.document_number, 32)),
        month_name = escape_xml(&report.month_name),
        unit_upper = escape_xml(&report.unit.to_uppercase()),
        business_name = escape_xml(&report.business_name),
        meta_line = escape_xml(&meta_line),
        npwpd = escape_xml(&report.npwpd),
        month_only = escape_xml(month_only),
        year = report.year,
        tax_pct = escape_xml(&tax_pct),
        kpi_gross = escape_xml(&format_rp(report.total_revenue)),
        kpi_tax = escape_xml(&format_rp(report.tax_due)),
        kpi_net = escape_xml(&format_rp(report.net_revenue)),
        days_in_month = report.days_in_month,
        active_days = report.active_days,
        zero_days = report.zero_days,
        stat_avg = escape_xml(&format_rp(report.avg_per_day)),
        stat_max = escape_xml(&format_rp(report.max_daily_revenue)),
        stat_min = escape_xml(&format_rp(report.min_daily_revenue_non_zero)),
        table_rows = table_rows,
        foot_y = foot_y,
        foot_h = foot_h,
        foot_ty = foot_ty,
        col_lines = col_lines,
        y_top = escape_xml(&format_y_axis(report.max_daily_revenue)),
        y_mid = escape_xml(&format_y_axis(report.max_daily_revenue * 0.5)),
        bars_svg = bars_svg,
        sig_markup = sig_markup,
    )
}

fn parse_tax_report_tree(svg: &str) -> Result<usvg::Tree, String> {
    let mut options = usvg::Options::default();
    options.dpi = 96.0;
    *options.fontdb_mut() = load_bundled_fontdb();
    usvg::Tree::from_str(svg, &options)
        .map_err(|e| format!("Gagal memproses tata letak SVG laporan: {}", e))
}

/// Converts the official A4 Landscape revenue & tax report SVG into a vector PDF buffer.
pub fn render_tax_report_pdf_bytes(
    report: &TaxRecapReport,
    include_signatures: bool,
) -> Result<Vec<u8>, String> {
    let svg = render_tax_report_svg(report, include_signatures);
    let tree = parse_tax_report_tree(&svg)?;
    svg2pdf::to_pdf(
        &tree,
        svg2pdf::ConversionOptions::default(),
        svg2pdf::PageOptions { dpi: 96.0 },
    )
    .map_err(|e| format!("Gagal menghasilkan berkas PDF laporan: {}", e))
}

/// Writes an A4 Landscape vector PDF revenue & tax report to `dest_path`.
pub fn export_tax_report_pdf(
    report: &TaxRecapReport,
    include_signatures: bool,
    dest_path: &Path,
) -> Result<(), String> {
    let bytes = render_tax_report_pdf_bytes(report, include_signatures)?;
    fs::write(dest_path, bytes)
        .map_err(|e| format!("Gagal menyimpan berkas PDF laporan: {}", e))
}

fn format_month_title_case(month_upper: &str) -> String {
    let mut chars = month_upper.trim().chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
    }
}

fn render_svg_checkbox(x: f64, y: f64, checked: bool, label: &str) -> String {
    let box_fill = if checked { "#111827" } else { "#ffffff" };
    let tick = if checked {
        format!(
            "<path d=\"M{:.2} {:.2} L{:.2} {:.2} L{:.2} {:.2}\" fill=\"none\" stroke=\"#ffffff\" stroke-width=\"0.55\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
            x + 0.72,
            y + 1.68,
            x + 1.38,
            y + 2.34,
            x + 2.48,
            y + 0.92
        )
    } else {
        String::new()
    };
    format!(
        "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"3.20\" height=\"3.20\" rx=\"0.4\" fill=\"{box_fill}\" stroke=\"#111827\" stroke-width=\"0.35\"/>\
{tick}\
<text x=\"{lx:.2}\" y=\"{ly:.2}\" font-size=\"2.35\" font-weight=\"700\" fill=\"#111827\">{lbl}</text>",
        lx = x + 4.4,
        ly = y + 2.45,
        lbl = escape_xml(label),
    )
}

/// Renders an A4 Portrait (`210mm x 297mm`) Form 1 Dinas Pariwisata tourism report SVG.
pub fn render_tourism_report_svg(report: &TourismFormReport, sign_name: &str) -> String {
    use std::fmt::Write;

    let acc_name = if report.accommodation_name.trim().is_empty() {
        "-"
    } else {
        report.accommodation_name.trim()
    };
    let occ_pct = format!("{:.1}%", report.occupancy_rate_pct).replace('.', ",");
    let avg_stay = format!("{:.2} Malam", report.avg_stay_nights).replace('.', ",");
    let month_title = format_month_title_case(&report.month_name);
    let signer = if sign_name.trim().is_empty() {
        "Pimpinan / Pengelola"
    } else {
        sign_name.trim()
    };

    let chk_bintang = render_svg_checkbox(
        52.0,
        41.0,
        report.accommodation_type.eq_ignore_ascii_case("Hotel Bintang"),
        "HOTEL BINTANG",
    );
    let chk_non_bintang = render_svg_checkbox(
        95.0,
        41.0,
        report
            .accommodation_type
            .eq_ignore_ascii_case("Hotel Non Bintang"),
        "HOTEL NON BINTANG",
    );
    let chk_homestay = render_svg_checkbox(
        148.0,
        41.0,
        report.accommodation_type.eq_ignore_ascii_case("Homestay"),
        "HOMESTAY",
    );

    // Table 1: Weekly rows (Minggu 1..4)
    let t1_top = 77.0_f64;
    let t1_h1 = 5.4_f64;
    let t1_h2 = 5.4_f64;
    let t1_body_y = t1_top + t1_h1 + t1_h2; // 87.8
    let t1_row_h = 5.6_f64;
    let mut t1_rows_svg = String::with_capacity(2048);

    for (idx, w) in report.weekly_rows.iter().enumerate() {
        let ry = t1_body_y + (idx as f64) * t1_row_h;
        let ty = ry + 3.75;
        let bg = if idx % 2 == 1 { "#f9fafb" } else { "#ffffff" };
        let _ = write!(
            t1_rows_svg,
            r##"<rect x="10.00" y="{ry:.2}" width="190.00" height="{t1_row_h:.2}" fill="{bg}" stroke="#d1d5db" stroke-width="0.22"/>
<text x="12.20" y="{ty:.2}" font-size="2.3" font-weight="700" fill="#111827">{label}</text>
<text x="55.50" y="{ty:.2}" text-anchor="middle" font-size="2.35" fill="#111827">{d_ci}</text>
<text x="70.50" y="{ty:.2}" text-anchor="middle" font-size="2.35" fill="#111827">{d_co}</text>
<text x="85.50" y="{ty:.2}" text-anchor="middle" font-size="2.35" fill="#111827">{f_ci}</text>
<text x="100.50" y="{ty:.2}" text-anchor="middle" font-size="2.35" fill="#111827">{f_co}</text>
<text x="117.00" y="{ty:.2}" text-anchor="middle" font-size="2.35" font-weight="700" fill="#111827">{r_occ}</text>
<text x="135.00" y="{ty:.2}" text-anchor="middle" font-size="2.35" fill="#4b5563">{r_vac}</text>
<text x="154.00" y="{ty:.2}" text-anchor="middle" font-size="2.35" fill="#111827">{b_co}</text>
<text x="174.00" y="{ty:.2}" text-anchor="middle" font-size="2.35" font-weight="700" fill="#111827">{b_occ}</text>
<text x="192.00" y="{ty:.2}" text-anchor="middle" font-size="2.15" fill="#4b5563">{days} hr</text>
"##,
            label = escape_xml(&truncate_with_ellipsis(&w.label, 22)),
            d_ci = w.domestic_check_in,
            d_co = w.domestic_check_out,
            f_ci = w.foreign_check_in,
            f_co = w.foreign_check_out,
            r_occ = w.room_occupied,
            r_vac = w.room_vacant,
            b_co = w.bed_check_out,
            b_occ = w.bed_occupied,
            days = w.days_count,
        );
    }

    let t1_foot_y = t1_body_y + (report.weekly_rows.len() as f64) * t1_row_h;
    let t1_foot_h = 6.0_f64;
    let t1_foot_ty = t1_foot_y + 4.0;
    let t1_bottom = t1_foot_y + t1_foot_h;

    let mut t1_lines = String::with_capacity(256);
    // Vertical column dividers across body + footer
    for cx in [48.0_f64, 63.0, 78.0, 93.0, 108.0, 126.0, 144.0, 164.0, 184.0] {
        let top_y = if [63.0, 93.0, 126.0, 164.0].contains(&cx) {
            t1_top + t1_h1
        } else {
            t1_top
        };
        let _ = write!(
            t1_lines,
            "<line x1=\"{cx:.2}\" y1=\"{top_y:.2}\" x2=\"{cx:.2}\" y2=\"{t1_bottom:.2}\" stroke=\"#d1d5db\" stroke-width=\"0.22\"/>"
        );
    }

    // Table 2: Top 10 Origins
    let t2_top = t1_bottom + 9.5;
    let t2_h1 = 5.4_f64;
    let t2_h2 = 5.4_f64;
    let t2_body_y = t2_top + t2_h1 + t2_h2;
    let t2_row_h = 5.6_f64;
    let mut t2_rows_svg = String::with_capacity(2560);

    for i in 0..10 {
        let ry = t2_body_y + (i as f64) * t2_row_h;
        let ty = ry + 3.75;
        let bg = if i % 2 == 1 { "#f9fafb" } else { "#ffffff" };
        let (f_name, f_count, f_fill) = match report.foreign_origins.get(i) {
            Some(item) => (
                truncate_with_ellipsis(&item.origin_name, 30),
                format!("{} Orang", item.guest_count),
                "#111827",
            ),
            None => ("-".to_string(), "-".to_string(), "#9ca3af"),
        };
        let (d_name, d_count, d_fill) = match report.domestic_origins.get(i) {
            Some(item) => (
                truncate_with_ellipsis(&item.origin_name, 30),
                format!("{} Orang", item.guest_count),
                "#111827",
            ),
            None => ("-".to_string(), "-".to_string(), "#9ca3af"),
        };

        let _ = write!(
            t2_rows_svg,
            r##"<rect x="10.00" y="{ry:.2}" width="190.00" height="{t2_row_h:.2}" fill="{bg}" stroke="#d1d5db" stroke-width="0.22"/>
<text x="16.00" y="{ty:.2}" text-anchor="middle" font-size="2.3" fill="#4b5563">{no}.</text>
<text x="24.20" y="{ty:.2}" font-size="2.3" font-weight="600" fill="{f_fill}">{f_name}</text>
<text x="109.00" y="{ty:.2}" text-anchor="end" font-size="2.3" fill="{f_fill}">{f_count}</text>
<text x="113.20" y="{ty:.2}" font-size="2.3" font-weight="600" fill="{d_fill}">{d_name}</text>
<text x="198.00" y="{ty:.2}" text-anchor="end" font-size="2.3" fill="{d_fill}">{d_count}</text>
"##,
            no = i + 1,
            f_fill = f_fill,
            f_name = escape_xml(&f_name),
            f_count = escape_xml(&f_count),
            d_fill = d_fill,
            d_name = escape_xml(&d_name),
            d_count = escape_xml(&d_count),
        );
    }

    let t2_bottom = t2_body_y + 10.0 * t2_row_h;
    let mut t2_lines = String::with_capacity(192);
    for cx in [22.0_f64, 84.0, 111.0, 173.0] {
        let top_y = if cx == 84.0 || cx == 173.0 {
            t2_top + t2_h1
        } else {
            t2_top
        };
        let _ = write!(
            t2_lines,
            "<line x1=\"{cx:.2}\" y1=\"{top_y:.2}\" x2=\"{cx:.2}\" y2=\"{t2_bottom:.2}\" stroke=\"#d1d5db\" stroke-width=\"0.22\"/>"
        );
    }

    let origins_note_y = t2_bottom + 4.3;
    let origins_note = if report.foreign_origins.len() > 10 || report.domestic_origins.len() > 10 {
        format!(
            "Total terdata: {} Negara Mancanegara | {} Daerah Nusantara (tabel mencetak 10 besar sesuai blanko Form 1).",
            report.foreign_origins.len(),
            report.domestic_origins.len()
        )
    } else {
        format!(
            "Total terdata: {} Negara Mancanegara | {} Daerah Nusantara.",
            report.foreign_origins.len(),
            report.domestic_origins.len()
        )
    };

    let stay_box_y = origins_note_y + 3.5;
    let chk_stay_1 = render_svg_checkbox(88.0, stay_box_y + 5.8, report.stay_category == "1-2 MALAM", "1-2 MALAM");
    let chk_stay_2 = render_svg_checkbox(125.0, stay_box_y + 5.8, report.stay_category == "3 MALAM", "3 MALAM");
    let chk_stay_3 = render_svg_checkbox(160.0, stay_box_y + 5.8, report.stay_category == "> 3 MALAM", "> 3 MALAM");

    let sig_y = stay_box_y + 23.0;
    let tot = &report.weekly_total;

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="210mm" height="297mm" viewBox="0 0 210 297" font-family="Roboto, sans-serif">
<rect x="0" y="0" width="210" height="297" fill="#ffffff"/>

<!-- Header -->
<text x="10.00" y="14.20" font-size="4.3" font-weight="700" fill="#111827">PENDATAAN WISATAWAN PER BULAN</text>
<text x="10.00" y="18.80" font-size="2.55" font-weight="600" fill="#4b5563">DINAS PARIWISATA KABUPATEN LOMBOK TENGAH • BLANKO FORM 1</text>

<rect x="158.00" y="10.00" width="42.00" height="7.40" rx="0.8" fill="#ffffff" stroke="#111827" stroke-width="0.35"/>
<text x="179.00" y="14.60" text-anchor="middle" font-size="2.5" font-weight="700" fill="#111827">RAHASIA · FORM 1</text>

<line x1="10.00" y1="22.30" x2="200.00" y2="22.30" stroke="#111827" stroke-width="0.45"/>

<!-- Identity & Accommodation Type Box -->
<rect x="10.00" y="25.20" width="190.00" height="25.00" rx="1.1" fill="#f9fafb" stroke="#d1d5db" stroke-width="0.3"/>
<text x="14.00" y="29.80" font-size="2.0" font-weight="700" fill="#6b7280">NAMA AKOMODASI</text>
<text x="14.00" y="34.00" font-size="2.8" font-weight="700" fill="#111827">{acc_name}</text>

<text x="95.00" y="29.80" font-size="2.0" font-weight="700" fill="#6b7280">BULAN / TAHUN</text>
<text x="95.00" y="34.00" font-size="2.8" font-weight="700" fill="#111827">{month_name} {year}</text>

<text x="140.00" y="29.80" font-size="2.0" font-weight="700" fill="#6b7280">JUMLAH KAMAR</text>
<text x="140.00" y="34.00" font-size="2.8" font-weight="700" fill="#111827">{room_capacity} Kamar</text>

<text x="172.00" y="29.80" font-size="2.0" font-weight="700" fill="#6b7280">TINGKAT HUNIAN</text>
<text x="172.00" y="34.00" font-size="2.8" font-weight="700" fill="#111827">{occ_pct}</text>

<line x1="14.00" y1="37.40" x2="196.00" y2="37.40" stroke="#e5e7eb" stroke-width="0.28"/>
<text x="14.00" y="43.45" font-size="2.15" font-weight="700" fill="#4b5563">JENIS AKOMODASI:</text>
{chk_bintang}
{chk_non_bintang}
{chk_homestay}

<!-- 4 KPI Cards -->
<rect x="10.00" y="53.20" width="45.25" height="14.50" rx="1.0" fill="#f9fafb" stroke="#d1d5db" stroke-width="0.28"/>
<text x="13.00" y="57.20" font-size="2.0" font-weight="700" fill="#6b7280">TOTAL RESERVASI</text>
<text x="13.00" y="62.20" font-size="3.4" font-weight="700" fill="#111827">{total_res}</text>
<text x="13.00" y="65.70" font-size="1.9" fill="#6b7280">Data check-in periode ini</text>

<rect x="58.25" y="53.20" width="45.25" height="14.50" rx="1.0" fill="#f9fafb" stroke="#d1d5db" stroke-width="0.28"/>
<text x="61.25" y="57.20" font-size="2.0" font-weight="700" fill="#6b7280">TOTAL WISATAWAN</text>
<text x="61.25" y="62.20" font-size="3.4" font-weight="700" fill="#111827">{total_guests} Orang</text>
<text x="61.25" y="65.70" font-size="1.9" fill="#6b7280">Dom: {dom_guests} | Mnc: {intl_guests}</text>

<rect x="106.50" y="53.20" width="45.25" height="14.50" rx="1.0" fill="#f9fafb" stroke="#d1d5db" stroke-width="0.28"/>
<text x="109.50" y="57.20" font-size="2.0" font-weight="700" fill="#6b7280">KAMAR TERISI</text>
<text x="109.50" y="62.20" font-size="3.2" font-weight="700" fill="#111827">{total_rn} Room-Night</text>
<text x="109.50" y="65.70" font-size="1.9" fill="#6b7280">Vacant: {tot_vac} Room-Night</text>

<rect x="154.75" y="53.20" width="45.25" height="14.50" rx="1.0" fill="#f9fafb" stroke="#d1d5db" stroke-width="0.28"/>
<text x="157.75" y="57.20" font-size="2.0" font-weight="700" fill="#6b7280">TEMPAT TIDUR TERISI</text>
<text x="157.75" y="62.20" font-size="3.2" font-weight="700" fill="#111827">{total_bn} Bed-Night</text>
<text x="157.75" y="65.70" font-size="1.9" fill="#6b7280">Check Out (Bed): {tot_bco}</text>

<!-- Table 1 Header -->
<text x="10.00" y="74.60" font-size="2.65" font-weight="700" fill="#111827">TABEL 1: REKAPITULASI MINGGUAN (MINGGU 1 s/d 4)</text>
<text x="200.00" y="74.60" text-anchor="end" font-size="2.2" fill="#4b5563">{days_in_month} Hari Kalender</text>

<rect x="10.00" y="{t1_top:.2}" width="190.00" height="{t1_head_h:.2}" fill="#f3f4f6" stroke="#d1d5db" stroke-width="0.25"/>
<line x1="48.00" y1="{t1_r2_y:.2}" x2="184.00" y2="{t1_r2_y:.2}" stroke="#d1d5db" stroke-width="0.22"/>
<text x="29.00" y="{t1_r1_mid_ty:.2}" text-anchor="middle" font-size="2.2" font-weight="700" fill="#111827">Periode Mingguan</text>
<text x="63.00" y="{t1_r1_ty:.2}" text-anchor="middle" font-size="2.15" font-weight="700" fill="#111827">Wis. Domestik</text>
<text x="93.00" y="{t1_r1_ty:.2}" text-anchor="middle" font-size="2.15" font-weight="700" fill="#111827">Wis. Mancanegara</text>
<text x="126.00" y="{t1_r1_ty:.2}" text-anchor="middle" font-size="2.15" font-weight="700" fill="#111827">Total Kamar</text>
<text x="164.00" y="{t1_r1_ty:.2}" text-anchor="middle" font-size="2.15" font-weight="700" fill="#111827">Total Tempat Tidur</text>
<text x="192.00" y="{t1_r1_mid_ty:.2}" text-anchor="middle" font-size="2.2" font-weight="700" fill="#111827">Ket.</text>

<text x="55.50" y="{t1_r2_ty:.2}" text-anchor="middle" font-size="2.05" font-weight="700" fill="#374151">In</text>
<text x="70.50" y="{t1_r2_ty:.2}" text-anchor="middle" font-size="2.05" font-weight="700" fill="#374151">Out</text>
<text x="85.50" y="{t1_r2_ty:.2}" text-anchor="middle" font-size="2.05" font-weight="700" fill="#374151">In</text>
<text x="100.50" y="{t1_r2_ty:.2}" text-anchor="middle" font-size="2.05" font-weight="700" fill="#374151">Out</text>
<text x="117.00" y="{t1_r2_ty:.2}" text-anchor="middle" font-size="2.05" font-weight="700" fill="#374151">Occ</text>
<text x="135.00" y="{t1_r2_ty:.2}" text-anchor="middle" font-size="2.05" font-weight="700" fill="#374151">Vac</text>
<text x="154.00" y="{t1_r2_ty:.2}" text-anchor="middle" font-size="2.05" font-weight="700" fill="#374151">CO Bed</text>
<text x="174.00" y="{t1_r2_ty:.2}" text-anchor="middle" font-size="2.05" font-weight="700" fill="#374151">Occ Bed</text>

{t1_rows_svg}

<rect x="10.00" y="{t1_foot_y:.2}" width="190.00" height="{t1_foot_h:.2}" fill="#e5e7eb" stroke="#d1d5db" stroke-width="0.25"/>
<text x="12.20" y="{t1_foot_ty:.2}" font-size="2.3" font-weight="700" fill="#111827">TOTAL ({days_in_month} Hari)</text>
<text x="55.50" y="{t1_foot_ty:.2}" text-anchor="middle" font-size="2.35" font-weight="700" fill="#111827">{tot_d_ci}</text>
<text x="70.50" y="{t1_foot_ty:.2}" text-anchor="middle" font-size="2.35" font-weight="700" fill="#111827">{tot_d_co}</text>
<text x="85.50" y="{t1_foot_ty:.2}" text-anchor="middle" font-size="2.35" font-weight="700" fill="#111827">{tot_f_ci}</text>
<text x="100.50" y="{t1_foot_ty:.2}" text-anchor="middle" font-size="2.35" font-weight="700" fill="#111827">{tot_f_co}</text>
<text x="117.00" y="{t1_foot_ty:.2}" text-anchor="middle" font-size="2.35" font-weight="700" fill="#111827">{tot_r_occ}</text>
<text x="135.00" y="{t1_foot_ty:.2}" text-anchor="middle" font-size="2.35" font-weight="700" fill="#111827">{tot_vac}</text>
<text x="154.00" y="{t1_foot_ty:.2}" text-anchor="middle" font-size="2.35" font-weight="700" fill="#111827">{tot_bco}</text>
<text x="174.00" y="{t1_foot_ty:.2}" text-anchor="middle" font-size="2.35" font-weight="700" fill="#111827">{tot_b_occ}</text>
<text x="192.00" y="{t1_foot_ty:.2}" text-anchor="middle" font-size="2.2" font-weight="700" fill="#111827">-</text>
{t1_lines}

<!-- Table 2 Header -->
<text x="10.00" y="{t2_title_y:.2}" font-size="2.65" font-weight="700" fill="#111827">TABEL 2: KUNJUNGAN WISATAWAN BERDASARKAN NEGARA / DAERAH ASAL (TOP 10 FORM 1)</text>
<rect x="10.00" y="{t2_top:.2}" width="190.00" height="{t2_head_h:.2}" fill="#f3f4f6" stroke="#d1d5db" stroke-width="0.25"/>
<line x1="22.00" y1="{t2_r2_y:.2}" x2="200.00" y2="{t2_r2_y:.2}" stroke="#d1d5db" stroke-width="0.22"/>
<text x="16.00" y="{t2_r1_mid_ty:.2}" text-anchor="middle" font-size="2.2" font-weight="700" fill="#111827">No.</text>
<text x="66.50" y="{t2_r1_ty:.2}" text-anchor="middle" font-size="2.2" font-weight="700" fill="#111827">Mancanegara</text>
<text x="155.50" y="{t2_r1_ty:.2}" text-anchor="middle" font-size="2.2" font-weight="700" fill="#111827">Nusantara</text>

<text x="24.20" y="{t2_r2_ty:.2}" font-size="2.1" font-weight="700" fill="#374151">Negara Asal</text>
<text x="109.00" y="{t2_r2_ty:.2}" text-anchor="end" font-size="2.1" font-weight="700" fill="#374151">Jumlah (Orang)</text>
<text x="113.20" y="{t2_r2_ty:.2}" font-size="2.1" font-weight="700" fill="#374151">Daerah Asal</text>
<text x="198.00" y="{t2_r2_ty:.2}" text-anchor="end" font-size="2.1" font-weight="700" fill="#374151">Jumlah (Orang)</text>

{t2_rows_svg}
{t2_lines}
<text x="10.00" y="{origins_note_y:.2}" font-size="2.05" fill="#4b5563">{origins_note}</text>

<!-- Average Stay Section -->
<rect x="10.00" y="{stay_box_y:.2}" width="190.00" height="14.50" rx="1.0" fill="#f9fafb" stroke="#d1d5db" stroke-width="0.28"/>
<text x="14.00" y="{stay_lbl_y:.2}" font-size="2.05" font-weight="700" fill="#6b7280">RATA-RATA TINGGAL (MALAM)</text>
<text x="14.00" y="{stay_val_y:.2}" font-size="3.4" font-weight="700" fill="#111827">{avg_stay}</text>
{chk_stay_1}
{chk_stay_2}
{chk_stay_3}

<!-- Signature & Footer -->
<text x="162.00" y="{sig_date_y:.2}" text-anchor="middle" font-size="2.3" fill="#111827">Lombok Tengah, {days_in_month} {month_title} {year}</text>
<text x="162.00" y="{sig_role_y:.2}" text-anchor="middle" font-size="2.3" font-weight="700" fill="#111827">Pimpinan / Pengelola Akomodasi</text>
<text x="162.00" y="{sig_name_y:.2}" text-anchor="middle" font-size="2.4" font-weight="700" fill="#111827">( {signer} )</text>
<line x1="134.00" y1="{sig_line_y:.2}" x2="190.00" y2="{sig_line_y:.2}" stroke="#9ca3af" stroke-width="0.28"/>

<text x="10.00" y="286.00" font-size="2.0" fill="#6b7280">Dokumen Form 1 Dinas Pariwisata Kabupaten Lombok Tengah • Anda ERP</text>
</svg>"##,
        acc_name = escape_xml(&truncate_with_ellipsis(acc_name, 42)),
        month_name = escape_xml(&report.month_name),
        year = report.year,
        room_capacity = report.room_capacity,
        occ_pct = escape_xml(&occ_pct),
        chk_bintang = chk_bintang,
        chk_non_bintang = chk_non_bintang,
        chk_homestay = chk_homestay,
        total_res = report.total_reservations,
        total_guests = report.total_guests,
        dom_guests = report.domestic_guests,
        intl_guests = report.foreign_guests,
        total_rn = report.total_room_nights,
        tot_vac = tot.room_vacant,
        total_bn = report.total_bed_nights,
        tot_bco = tot.bed_check_out,
        days_in_month = report.days_in_month,
        t1_top = t1_top,
        t1_head_h = t1_h1 + t1_h2,
        t1_r2_y = t1_top + t1_h1,
        t1_r1_ty = t1_top + 3.65,
        t1_r1_mid_ty = t1_top + 6.3,
        t1_r2_ty = t1_top + t1_h1 + 3.65,
        t1_rows_svg = t1_rows_svg,
        t1_foot_y = t1_foot_y,
        t1_foot_h = t1_foot_h,
        t1_foot_ty = t1_foot_ty,
        tot_d_ci = tot.domestic_check_in,
        tot_d_co = tot.domestic_check_out,
        tot_f_ci = tot.foreign_check_in,
        tot_f_co = tot.foreign_check_out,
        tot_r_occ = tot.room_occupied,
        tot_b_occ = tot.bed_occupied,
        t1_lines = t1_lines,
        t2_title_y = t1_bottom + 7.1,
        t2_top = t2_top,
        t2_head_h = t2_h1 + t2_h2,
        t2_r2_y = t2_top + t2_h1,
        t2_r1_ty = t2_top + 3.65,
        t2_r1_mid_ty = t2_top + 6.3,
        t2_r2_ty = t2_top + t2_h1 + 3.65,
        t2_rows_svg = t2_rows_svg,
        t2_lines = t2_lines,
        origins_note_y = origins_note_y,
        origins_note = escape_xml(&origins_note),
        stay_box_y = stay_box_y,
        stay_lbl_y = stay_box_y + 4.8,
        stay_val_y = stay_box_y + 10.6,
        avg_stay = escape_xml(&avg_stay),
        chk_stay_1 = chk_stay_1,
        chk_stay_2 = chk_stay_2,
        chk_stay_3 = chk_stay_3,
        sig_date_y = sig_y,
        sig_role_y = sig_y + 4.2,
        sig_name_y = sig_y + 21.5,
        sig_line_y = sig_y + 23.2,
        month_title = escape_xml(&month_title),
        signer = escape_xml(signer),
    )
}

/// Converts the A4 Portrait Form 1 tourism report SVG into a vector PDF buffer.
pub fn render_tourism_report_pdf_bytes(
    report: &TourismFormReport,
    sign_name: &str,
) -> Result<Vec<u8>, String> {
    let svg = render_tourism_report_svg(report, sign_name);
    let tree = parse_tax_report_tree(&svg)?;
    svg2pdf::to_pdf(
        &tree,
        svg2pdf::ConversionOptions::default(),
        svg2pdf::PageOptions { dpi: 96.0 },
    )
    .map_err(|e| format!("Gagal menghasilkan berkas PDF Form 1: {}", e))
}

/// Writes an A4 Portrait vector PDF Form 1 tourism report to `dest_path`.
pub fn export_tourism_report_pdf(
    report: &TourismFormReport,
    sign_name: &str,
    dest_path: &Path,
) -> Result<(), String> {
    let bytes = render_tourism_report_pdf_bytes(report, sign_name)?;
    fs::write(dest_path, bytes)
        .map_err(|e| format!("Gagal menyimpan berkas PDF Form 1: {}", e))
}

#[cfg(test)]
mod tests {
    use super::{
        classify_stay_category, is_domestic_origin, normalize_origin_label,
        render_tax_report_pdf_bytes, render_tax_report_svg, render_tourism_report_pdf_bytes,
        render_tourism_report_svg, DailyRecapItem, TaxRecapReport, TourismFormReport,
        TourismOriginItem, TourismWeeklyRow,
    };

    fn sample_report(days: u32, with_revenue: bool) -> TaxRecapReport {
        let mut daily_items = Vec::with_capacity(days as usize);
        let mut cumulative = 0.0;
        let mut active_days = 0;
        let mut max_rev = 0.0_f64;
        let mut min_rev = f64::MAX;
        for d in 1..=days {
            let rev = if with_revenue && d % 3 != 0 {
                1_500_000.0 + (d as f64) * 100_000.0
            } else {
                0.0
            };
            cumulative += rev;
            if rev > 0.0 {
                active_days += 1;
                max_rev = max_rev.max(rev);
                min_rev = min_rev.min(rev);
            }
            daily_items.push(DailyRecapItem {
                day: d,
                date: format!("2026-08-{:02}", d),
                day_name: "Senin".to_string(),
                revenue: rev,
                is_active: rev > 0.0,
                cumulative_revenue: cumulative,
            });
        }
        if min_rev == f64::MAX {
            min_rev = 0.0;
        }
        let tax_due = (cumulative * 0.10).round();
        TaxRecapReport {
            unit: "Bungalows".to_string(),
            unit_name: "ANDA BUNGALOWS".to_string(),
            month: "2026-08".to_string(),
            month_name: "Agustus 2026".to_string(),
            year: 2026,
            month_number: 8,
            days_in_month: days,
            total_revenue: cumulative,
            tax_rate: 0.10,
            tax_due,
            net_revenue: cumulative - tax_due,
            active_days,
            zero_days: (days as usize) - active_days,
            max_daily_revenue: max_rev,
            min_daily_revenue_non_zero: min_rev,
            avg_per_day: cumulative / (days as f64),
            document_number: "No: ANDA-BGW/2026-08/A1B2".to_string(),
            npwpd: "1206020001128".to_string(),
            business_name: "ANDA BUNGALOWS & RESTAURANT <TEST>".to_string(),
            business_address: "Jl. Pantai Kuta & Sekitarnya".to_string(),
            business_contact: "+62818-0578-3810".to_string(),
            sign_position: "Wajib Pajak".to_string(),
            sign_name: "Agus Sumardi Wijaya".to_string(),
            officer_name: "Petugas Bapenda".to_string(),
            officer_nip: "19800101 200501 1 001".to_string(),
            generated_at: "01-09-2026 10:00:00".to_string(),
            daily_items,
        }
    }

    #[test]
    fn test_render_tax_report_svg_and_pdf_with_and_without_signatures() {
        let report_31 = sample_report(31, true);
        let svg_sig = render_tax_report_svg(&report_31, true);
        assert!(svg_sig.contains("width=\"297mm\" height=\"210mm\""));
        assert!(svg_sig.contains("ANDA BUNGALOWS &amp; RESTAURANT &lt;TEST&gt;"));
        assert!(svg_sig.contains("Petugas Pajak Daerah Bapenda"));
        assert!(svg_sig.contains("NIP. 19800101 200501 1 001"));

        let pdf_sig = render_tax_report_pdf_bytes(&report_31, true)
            .expect("PDF rendering with 31 days should succeed");
        assert!(pdf_sig.starts_with(b"%PDF-"));
        assert!(pdf_sig.len() > 2_000);

        let report_28_zero = sample_report(28, false);
        let svg_no_sig = render_tax_report_svg(&report_28_zero, false);
        assert!(!svg_no_sig.contains("Petugas Pajak Daerah Bapenda"));

        let pdf_no_sig = render_tax_report_pdf_bytes(&report_28_zero, false)
            .expect("PDF rendering with 28 zero days should succeed");
        assert!(pdf_no_sig.starts_with(b"%PDF-"));
    }

    #[test]
    fn test_world_countries_and_domestic_regions_detection() {
        for &country in crate::excel::ALL_WORLD_COUNTRIES {
            assert!(
                !is_domestic_origin(country),
                "Negara '{}' dari ALL_WORLD_COUNTRIES seharusnya terdeteksi sebagai Mancanegara",
                country
            );
        }

        let extra_foreign = [
            "Papua New Guinea",
            "Solomon Islands",
            "United States",
            "United Kingdom",
            "Netherlands",
            "France",
            "Germany",
            "New Zealand",
            "Timor-Leste",
            "Skotlandia",
            "Puerto Riko",
            "INTL - Papua",
        ];
        for country in extra_foreign {
            assert!(
                !is_domestic_origin(country),
                "Negara/wilayah '{}' seharusnya terdeteksi sebagai Mancanegara",
                country
            );
        }

        for &region in crate::excel::INDONESIAN_REGIONS {
            assert!(
                is_domestic_origin(region),
                "Daerah '{}' dari INDONESIAN_REGIONS seharusnya terdeteksi sebagai Domestik (Nusantara)",
                region
            );
        }

        let extra_domestic = ["IDN - Kota Baru", "Domestik - Kupang", "WNI - Surabaya"];
        for region in extra_domestic {
            assert!(
                is_domestic_origin(region),
                "Daerah '{}' seharusnya terdeteksi sebagai Domestik (Nusantara)",
                region
            );
        }

        assert_eq!(normalize_origin_label("IDN - Kota Baru", true), "Kota Baru");
        assert_eq!(normalize_origin_label("INTL - Papua Nugini", false), "Papua Nugini");
        assert_eq!(normalize_origin_label("Puerto Riko", false), "Puerto Riko");
        assert_eq!(normalize_origin_label("AUSTRALIA", false), "Australia");
        assert_eq!(normalize_origin_label("mataram", true), "Mataram");
    }

    #[test]
    fn test_classify_stay_category_rounding() {
        assert_eq!(classify_stay_category(0, 0.0), "BELUM ADA DATA");
        assert_eq!(classify_stay_category(1, 1.0), "1-2 MALAM");
        assert_eq!(classify_stay_category(29, 2.0), "1-2 MALAM");
        assert_eq!(classify_stay_category(29, 2.24), "1-2 MALAM");
        assert_eq!(classify_stay_category(10, 2.49), "1-2 MALAM");
        assert_eq!(classify_stay_category(10, 2.5), "3 MALAM");
        assert_eq!(classify_stay_category(18, 2.75), "3 MALAM");
        assert_eq!(classify_stay_category(10, 3.0), "3 MALAM");
        assert_eq!(classify_stay_category(10, 3.49), "3 MALAM");
        assert_eq!(classify_stay_category(10, 3.5), "> 3 MALAM");
        assert_eq!(classify_stay_category(10, 4.0), "> 3 MALAM");
    }

    #[test]
    fn test_render_tourism_report_svg_and_pdf() {
        let weekly_rows = vec![
            TourismWeeklyRow {
                week_number: 1,
                label: "Minggu 1 (1-7)".to_string(),
                days_count: 7,
                domestic_check_in: 4,
                domestic_check_out: 2,
                foreign_check_in: 12,
                foreign_check_out: 8,
                room_occupied: 40,
                room_vacant: 58,
                bed_check_out: 10,
                bed_occupied: 62,
            },
            TourismWeeklyRow {
                week_number: 2,
                label: "Minggu 2 (8-14)".to_string(),
                days_count: 7,
                domestic_check_in: 2,
                domestic_check_out: 3,
                foreign_check_in: 10,
                foreign_check_out: 11,
                room_occupied: 35,
                room_vacant: 63,
                bed_check_out: 14,
                bed_occupied: 50,
            },
            TourismWeeklyRow {
                week_number: 3,
                label: "Minggu 3 (15-21)".to_string(),
                days_count: 7,
                domestic_check_in: 0,
                domestic_check_out: 0,
                foreign_check_in: 6,
                foreign_check_out: 5,
                room_occupied: 20,
                room_vacant: 78,
                bed_check_out: 5,
                bed_occupied: 30,
            },
            TourismWeeklyRow {
                week_number: 4,
                label: "Minggu 4 (22-31)".to_string(),
                days_count: 10,
                domestic_check_in: 1,
                domestic_check_out: 2,
                foreign_check_in: 8,
                foreign_check_out: 9,
                room_occupied: 30,
                room_vacant: 110,
                bed_check_out: 11,
                bed_occupied: 45,
            },
        ];
        let weekly_total = TourismWeeklyRow {
            week_number: 0,
            label: "TOTAL".to_string(),
            days_count: 31,
            domestic_check_in: 7,
            domestic_check_out: 7,
            foreign_check_in: 36,
            foreign_check_out: 33,
            room_occupied: 125,
            room_vacant: 309,
            bed_check_out: 40,
            bed_occupied: 187,
        };
        let foreign_origins: Vec<TourismOriginItem> = (1..=12)
            .map(|i| TourismOriginItem {
                rank: i,
                origin_name: format!("Negara <{}> & Co", i),
                guest_count: (20 - i) as i64,
                reservation_count: 2,
            })
            .collect();
        let domestic_origins = vec![TourismOriginItem {
            rank: 1,
            origin_name: "Jakarta".to_string(),
            guest_count: 7,
            reservation_count: 3,
        }];

        let report_filled = TourismFormReport {
            unit: "Bungalows".to_string(),
            accommodation_name: "ANDA BUNGALOWS & <TEST>".to_string(),
            accommodation_type: "Homestay".to_string(),
            room_capacity: 14,
            month: "2026-08".to_string(),
            month_name: "AGUSTUS".to_string(),
            year: 2026,
            days_in_month: 31,
            total_reservations: 18,
            total_guests: 43,
            domestic_guests: 7,
            foreign_guests: 36,
            total_room_nights: 125,
            total_bed_nights: 187,
            occupancy_rate_pct: 28.8,
            avg_stay_nights: 2.75,
            stay_category: "3 MALAM".to_string(),
            weekly_rows,
            weekly_total: weekly_total.clone(),
            foreign_origins,
            domestic_origins,
        };

        let svg_filled = render_tourism_report_svg(&report_filled, "Agus Sumardi");
        assert!(svg_filled.contains("width=\"210mm\" height=\"297mm\""));
        assert!(svg_filled.contains("ANDA BUNGALOWS &amp; &lt;TEST&gt;"));
        assert!(svg_filled.contains("Negara &lt;1&gt; &amp; Co"));
        assert!(svg_filled.contains("10 besar sesuai blanko Form 1"));
        assert!(svg_filled.contains("( Agus Sumardi )"));
        assert!(svg_filled.contains("Lombok Tengah, 31 Agustus 2026"));

        let pdf_filled = render_tourism_report_pdf_bytes(&report_filled, "Agus Sumardi")
            .expect("Tourism Form 1 PDF rendering should succeed");
        assert!(pdf_filled.starts_with(b"%PDF-"));
        assert!(pdf_filled.len() > 2_000);

        let report_empty = TourismFormReport {
            unit: "Bungalows".to_string(),
            accommodation_name: "".to_string(),
            accommodation_type: "Hotel Non Bintang".to_string(),
            room_capacity: 14,
            month: "2026-02".to_string(),
            month_name: "FEBRUARI".to_string(),
            year: 2026,
            days_in_month: 28,
            total_reservations: 0,
            total_guests: 0,
            domestic_guests: 0,
            foreign_guests: 0,
            total_room_nights: 0,
            total_bed_nights: 0,
            occupancy_rate_pct: 0.0,
            avg_stay_nights: 0.0,
            stay_category: "BELUM ADA DATA".to_string(),
            weekly_rows: vec![],
            weekly_total,
            foreign_origins: vec![],
            domestic_origins: vec![],
        };
        let svg_empty = render_tourism_report_svg(&report_empty, "   ");
        assert!(svg_empty.contains("( Pimpinan / Pengelola )"));
        let pdf_empty = render_tourism_report_pdf_bytes(&report_empty, "   ")
            .expect("Empty Tourism Form 1 PDF rendering should succeed");
        assert!(pdf_empty.starts_with(b"%PDF-"));
    }
}
