use excel_subset_lib::db;
use excel_subset_lib::invoice::{
    self, InvoiceBankAccountInput, InvoiceCatalogItemInput, InvoiceHoldInput, InvoiceInput,
    InvoiceItemInput, InvoicePreviewInput, InvoiceRenderData,
};
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_INV_TEST_ID: AtomicU64 = AtomicU64::new(1);

fn setup_test_db() -> (Connection, PathBuf) {
    let seq = NEXT_INV_TEST_ID.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "anda_erp_inv_test_{}_{}_{}",
        std::process::id(),
        seq,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("test_invoice.sqlite");
    let conn = db::init_db(&db_path).expect("init_db failed");
    (conn, dir)
}

fn sample_room_input() -> InvoiceInput {
    InvoiceInput {
        invoice_no: None,
        invoice_type: "room".to_string(),
        bill_to: "Lombok Paradise".to_string(),
        bill_to_contact: Some("+62 812-3456-7890".to_string()),
        issue_date: "2026-12-01".to_string(),
        payment_due: "2026-12-02".to_string(),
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
        signature_mode: Some("digital".to_string()),
        signer_name: None,
        signer_title: None,
        issued_city: None,
        bank_name: None,
        bank_account_name: None,
        bank_account_number: None,
        items: vec![InvoiceItemInput {
            description: "Deluxe Double".to_string(),
            qty: 1.0,
            duration: Some(2.0),
            unit_price: 850_000.0,
        }],
    }
}

fn sample_resto_input() -> InvoiceInput {
    InvoiceInput {
        invoice_no: None,
        invoice_type: "restaurant".to_string(),
        bill_to: "Lombok Paradise".to_string(),
        bill_to_contact: None,
        issue_date: "2026-12-01".to_string(),
        payment_due: "2026-12-02".to_string(),
        check_in_date: None,
        check_out_date: None,
        event_date: Some("2026-12-02".to_string()),
        discount_type: "none".to_string(),
        discount_value: 0.0,
        tax_enabled: false,
        tax_rate: 10.0,
        down_payment: 0.0,
        settlement_amount: 0.0,
        notes: None,
        signature_mode: Some("wet".to_string()),
        signer_name: None,
        signer_title: None,
        issued_city: None,
        bank_name: None,
        bank_account_name: None,
        bank_account_number: None,
        items: vec![InvoiceItemInput {
            description: "Pax Lunch".to_string(),
            qty: 36.0,
            duration: None,
            unit_price: 75_000.0,
        }],
    }
}

fn row_to_preview(row: &invoice::InvoiceRow) -> InvoicePreviewInput {
    InvoicePreviewInput {
        invoice_no: Some(row.invoice_no.clone()),
        invoice_type: row.invoice_type.clone(),
        bill_to: row.bill_to.clone(),
        bill_to_contact: row.bill_to_contact.clone(),
        issue_date: row.issue_date.clone(),
        payment_due: row.payment_due.clone(),
        check_in_date: row.check_in_date.clone(),
        check_out_date: row.check_out_date.clone(),
        event_date: row.event_date.clone(),
        discount_type: row.discount_type.clone(),
        discount_value: row.discount_value,
        tax_enabled: row.tax_enabled,
        tax_rate: row.tax_rate,
        down_payment: row.down_payment,
        settlement_amount: row.settlement_amount,
        notes: row.notes.clone(),
        signature_mode: Some(row.signature_mode.clone()),
        signer_name: Some(row.signer_name.clone()),
        signer_title: Some(row.signer_title.clone()),
        issued_city: Some(row.issued_city.clone()),
        status: Some(row.status.clone()),
        bank_name: Some(row.bank_name.clone()),
        bank_account_name: Some(row.bank_account_name.clone()),
        bank_account_number: Some(row.bank_account_number.clone()),
        payment_note: Some(row.payment_note.clone()),
        items: row
            .items
            .iter()
            .map(|it| InvoiceItemInput {
                description: it.description.clone(),
                qty: it.qty,
                duration: it.duration,
                unit_price: it.unit_price,
            })
            .collect(),
    }
}

#[test]
fn test_invoice_sequence_per_type_and_non_reuse() {
    let (conn, dir) = setup_test_db();

    let next_room_1 = db::get_next_invoice_number(&conn, "room", 2026, 12).unwrap();
    assert_eq!(next_room_1, "INV/ABR-RM/XII/2026/001");
    let next_resto_1 = db::get_next_invoice_number(&conn, "restaurant", 2026, 12).unwrap();
    assert_eq!(next_resto_1, "INV/ABR-RST/XII/2026/001");

    let r1 = db::create_invoice(&conn, &sample_room_input(), Some("staff")).unwrap();
    assert_eq!(r1.invoice_no, "INV/ABR-RM/XII/2026/001");

    let r2 = db::create_invoice(&conn, &sample_room_input(), Some("admin")).unwrap();
    assert_eq!(r2.invoice_no, "INV/ABR-RM/XII/2026/002");

    // Delete 002 -> sequence must still advance to 003 (monotonic non-reuse)
    db::delete_invoice(&conn, r2.id).unwrap();
    let r3 = db::create_invoice(&conn, &sample_room_input(), Some("admin")).unwrap();
    assert_eq!(r3.invoice_no, "INV/ABR-RM/XII/2026/003");

    // Restaurant remains independent -> 001
    let res1 = db::create_invoice(&conn, &sample_resto_input(), Some("staff")).unwrap();
    assert_eq!(res1.invoice_no, "INV/ABR-RST/XII/2026/001");

    // Legacy INV/KMR/... row continuity (with and without invoice_sequences entry)
    let mut legacy_room = sample_room_input();
    legacy_room.invoice_no = Some("INV/KMR/XII/2026/005".to_string());
    let saved_legacy = db::create_invoice(&conn, &legacy_room, Some("admin")).unwrap();
    assert_eq!(saved_legacy.invoice_no, "INV/KMR/XII/2026/005");
    assert_eq!(
        db::get_next_invoice_number(&conn, "room", 2026, 12).unwrap(),
        "INV/ABR-RM/XII/2026/006"
    );
    conn.execute("DELETE FROM invoice_sequences WHERE invoice_type = 'room'", [])
        .unwrap();
    assert_eq!(
        db::get_next_invoice_number(&conn, "room", 2026, 12).unwrap(),
        "INV/ABR-RM/XII/2026/006"
    );

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn test_room_and_restaurant_calculations_discount_tax_dp_and_standalone() {
    let (conn, dir) = setup_test_db();
    let settings = db::get_settings(&conn).unwrap();

    // Room with 10% discount, Tax OFF, DP 500.000
    let mut room = sample_room_input();
    room.discount_type = "percent".to_string();
    room.discount_value = 10.0;
    room.tax_enabled = false;
    room.down_payment = 500_000.0;

    let saved_room = db::create_invoice(&conn, &room, Some("staff")).unwrap();
    assert_eq!(saved_room.subtotal, 1_700_000.0);
    assert_eq!(saved_room.discount_amount, 170_000.0);
    assert_eq!(saved_room.tax_amount, 0.0);
    assert_eq!(saved_room.total_amount, 1_530_000.0);
    assert_eq!(saved_room.balance_due, 1_030_000.0);
    assert_eq!(saved_room.status, "dp");

    let room_svg = invoice::render_invoice_svg(&InvoiceRenderData::from_preview_input(
        &row_to_preview(&saved_room),
        &dir,
        &settings,
    ));
    assert!(!room_svg.contains("Tax / PB1"));

    // Restaurant with item1 (Days=None -> 36 * 75k = 2.7M) & item2 (Days=2 -> 10 * 2 * 50k = 1M), Rp discount 200k, Tax ON 10%
    let mut resto = sample_resto_input();
    resto.items.push(InvoiceItemInput {
        description: "Coffee Break".to_string(),
        qty: 10.0,
        duration: Some(2.0),
        unit_price: 50_000.0,
    });
    resto.discount_type = "amount".to_string();
    resto.discount_value = 200_000.0;
    resto.tax_enabled = true;
    resto.tax_rate = 10.0;
    resto.down_payment = 3_850_000.0; // (3.7M - 200k) = 3.5M + 350k tax = 3.85M

    let saved_resto = db::create_invoice(&conn, &resto, Some("staff")).unwrap();
    assert_eq!(saved_resto.subtotal, 3_700_000.0);
    assert_eq!(saved_resto.discount_amount, 200_000.0);
    assert_eq!(saved_resto.tax_amount, 350_000.0);
    assert_eq!(saved_resto.total_amount, 3_850_000.0);
    assert_eq!(saved_resto.balance_due, 0.0);
    assert_eq!(saved_resto.status, "paid");

    let resto_svg = invoice::render_invoice_svg(&InvoiceRenderData::from_preview_input(
        &row_to_preview(&saved_resto),
        &dir,
        &settings,
    ));
    assert!(resto_svg.contains("Tax / PB1 (10%)"));
    assert!(resto_svg.contains(">-<")); // Days = None rendered as '-'

    // Verify standalone boundary: transactions and room_reservations remain untouched
    let trans_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM transactions", [], |r| r.get(0))
        .unwrap();
    let res_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM room_reservations", [], |r| r.get(0))
        .unwrap();
    assert_eq!(trans_count, 0);
    assert_eq!(res_count, 0);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn test_edit_saved_invoice_and_locked_number_and_void_guard() {
    let (conn, dir) = setup_test_db();

    let created = db::create_invoice(&conn, &sample_room_input(), Some("staff")).unwrap();
    assert_eq!(created.status, "unpaid");

    // Edit Qty, Nights, Discount, DP on existing invoice keeping same invoice_no & type
    let mut edit = sample_room_input();
    edit.invoice_no = Some(created.invoice_no.clone());
    edit.items[0].qty = 2.0;
    edit.items[0].duration = Some(3.0); // 2 * 3 * 850k = 5.1M
    edit.tax_enabled = true; // + 510k = 5.61M
    edit.down_payment = 2_000_000.0;

    let updated = db::update_invoice(&conn, created.id, &edit).unwrap();
    assert_eq!(updated.invoice_no, created.invoice_no);
    assert_eq!(updated.subtotal, 5_100_000.0);
    assert_eq!(updated.tax_amount, 510_000.0);
    assert_eq!(updated.total_amount, 5_610_000.0);
    assert_eq!(updated.balance_due, 3_610_000.0);
    assert_eq!(updated.status, "dp");

    // Reject changing invoice_no on update
    let mut bad_no = edit.clone();
    bad_no.invoice_no = Some("INV/ABR-RM/XII/2026/999".to_string());
    assert!(db::update_invoice(&conn, created.id, &bad_no).is_err());

    // Reject changing invoice_type on update
    let mut bad_type = edit.clone();
    bad_type.invoice_type = "restaurant".to_string();
    assert!(db::update_invoice(&conn, created.id, &bad_type).is_err());

    // Voiding blocks editing until reactivated
    let voided = db::set_invoice_status(&conn, created.id, "void").unwrap();
    assert_eq!(voided.status, "void");
    assert!(db::update_invoice(&conn, created.id, &edit).is_err());

    // Reactivating restores status from balance ('dp') and permits editing again
    let reactivated = db::set_invoice_status(&conn, created.id, "activate").unwrap();
    assert_eq!(reactivated.status, "dp");
    assert!(db::update_invoice(&conn, created.id, &edit).is_ok());

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn test_validation_boundaries() {
    // Negative DP
    let mut inv = sample_room_input();
    inv.down_payment = -1.0;
    assert!(invoice::compute_invoice_totals(&inv).is_err());

    // DP > Total
    let mut inv = sample_room_input();
    inv.down_payment = 2_000_000.0;
    assert!(invoice::compute_invoice_totals(&inv).is_err());

    // Discount % > 100
    let mut inv = sample_room_input();
    inv.discount_type = "percent".to_string();
    inv.discount_value = 105.0;
    assert!(invoice::compute_invoice_totals(&inv).is_err());

    // Discount Rp > Subtotal
    let mut inv = sample_room_input();
    inv.discount_type = "amount".to_string();
    inv.discount_value = 2_000_000.0;
    assert!(invoice::compute_invoice_totals(&inv).is_err());

    // Check-out before Check-in
    let mut inv = sample_room_input();
    inv.check_out_date = Some("2026-12-01".to_string());
    assert!(invoice::compute_invoice_totals(&inv).is_err());

    // Empty items
    let mut inv = sample_room_input();
    inv.items.clear();
    assert!(invoice::compute_invoice_totals(&inv).is_err());

    // > MAX_INVOICE_ITEMS (25)
    let mut inv = sample_room_input();
    inv.items = (0..26)
        .map(|i| InvoiceItemInput {
            description: format!("Item {}", i + 1),
            qty: 1.0,
            duration: Some(1.0),
            unit_price: 100_000.0,
        })
        .collect();
    assert!(invoice::compute_invoice_totals(&inv).is_err());

    // Room item without Nights
    let mut inv = sample_room_input();
    inv.items[0].duration = None;
    assert!(invoice::compute_invoice_totals(&inv).is_err());

    // Negative qty / unit price
    let mut inv = sample_room_input();
    inv.items[0].qty = 0.0;
    assert!(invoice::compute_invoice_totals(&inv).is_err());

    let mut inv = sample_room_input();
    inv.items[0].unit_price = -500.0;
    assert!(invoice::compute_invoice_totals(&inv).is_err());
}

#[test]
fn test_three_signature_modes_and_vector_pdf_a4_portrait() {
    let (conn, dir) = setup_test_db();
    let settings = db::get_settings(&conn).unwrap();

    // 1. Digital
    let saved = db::create_invoice(&conn, &sample_room_input(), Some("admin")).unwrap();
    let mut prev = row_to_preview(&saved);
    prev.signature_mode = Some("digital".to_string());
    let data_digital = InvoiceRenderData::from_preview_input(&prev, &dir, &settings);
    let svg_digital = invoice::render_invoice_svg(&data_digital);
    assert!(svg_digital.contains("Sincerely,"));

    // 2. Wet
    prev.signature_mode = Some("wet".to_string());
    let data_wet = InvoiceRenderData::from_preview_input(&prev, &dir, &settings);
    assert!(data_wet.signature_data_uri.is_none());
    let svg_wet = invoice::render_invoice_svg(&data_wet);
    assert!(svg_wet.contains("Sincerely,"));

    // 3. None (no Sincerely, no bottom notice, no UNPAID pill, natural plural nights, English bank labels)
    prev.signature_mode = Some("none".to_string());
    let data_none = InvoiceRenderData::from_preview_input(&prev, &dir, &settings);
    let svg_none = invoice::render_invoice_svg(&data_none);
    assert!(!svg_none.contains("Sincerely,"));
    assert!(!svg_none.contains("Issued electronically by"));
    assert!(!svg_none.contains("Valid without signature"));
    assert!(!svg_none.contains(">PAID<"));
    assert!(!svg_none.contains(">UNPAID<"));
    assert!(svg_none.contains("2 Nights"));
    assert!(!svg_none.contains("Night(s)"));
    assert!(svg_none.contains("Account Name :"));
    assert!(svg_none.contains("Account No. :"));
    assert!(svg_none.contains("Thank you for staying with us."));

    // Verify compact vertical spacing on short 1-item invoice (y1 of PAYMENT INFORMATION divider < 160mm)
    let div_idx = svg_none.find("PAYMENT INFORMATION").expect("PAYMENT INFORMATION missing");
    let line_start = svg_none[..div_idx].rfind("y1=\"").expect("Footer divider missing") + 4;
    let short_footer_line_y: f64 = svg_none[line_start..]
        .split('"')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        short_footer_line_y < 160.0,
        "Short invoice had too much vertical whitespace (footer divider at {}mm)",
        short_footer_line_y
    );

    // Verify restaurant thank-you phrasing
    let saved_resto = db::create_invoice(&conn, &sample_resto_input(), Some("staff")).unwrap();
    let resto_svg = invoice::render_invoice_svg(&InvoiceRenderData::from_preview_input(
        &row_to_preview(&saved_resto),
        &dir,
        &settings,
    ));
    assert!(resto_svg.contains("Thank you for dining with us."));

    // Vector PDF with A4 Portrait MediaBox (595.28 x 841.89 pt approx)
    let pdf_bytes = invoice::render_invoice_pdf_bytes(&data_none).expect("render PDF failed");
    assert!(pdf_bytes.starts_with(b"%PDF-"));
    let pdf_text = String::from_utf8_lossy(&pdf_bytes);
    assert!(
        pdf_text.contains("595") && pdf_text.contains("841") || pdf_text.contains("842"),
        "Expected A4 Portrait MediaBox dimensions in PDF"
    );

    // 4. Worst-case 25-item + Discount + Tax + DP layout: footer divider must stay strictly below TOTAL DUE text
    let mut max_items = sample_room_input();
    max_items.invoice_no = Some("INV/ABR-RM/XII/2026/999-LONG".to_string());
    max_items.discount_type = "percent".to_string();
    max_items.discount_value = 10.0;
    max_items.tax_enabled = true;
    max_items.tax_rate = 10.0;
    max_items.down_payment = 500_000.0;
    max_items.items = (0..25)
        .map(|i| InvoiceItemInput {
            description: format!("Deluxe Room Option #{}", i + 1),
            qty: 1.0,
            duration: Some(1.0),
            unit_price: 250_000.0,
        })
        .collect();
    let saved_25 = db::create_invoice(&conn, &max_items, Some("admin")).unwrap();
    let prev_25 = row_to_preview(&saved_25);
    let data_25 = InvoiceRenderData::from_preview_input(&prev_25, &dir, &settings);
    let svg_25 = invoice::render_invoice_svg(&data_25);

    assert!(!svg_25.contains("#ECFDF5") && !svg_25.contains("#FFFBEB"));
    let due_label_idx = svg_25.find(">TOTAL DUE<").expect("TOTAL DUE text missing");
    let due_tag_start = svg_25[..due_label_idx].rfind("<text ").expect("TOTAL DUE tag missing");
    let y_attr_start = svg_25[due_tag_start..]
        .find("y=\"")
        .map(|off| due_tag_start + off + 3)
        .expect("TOTAL DUE y attribute missing");
    let due_y: f64 = svg_25[y_attr_start..]
        .split('"')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let footer_marker = "y1=\"";
    let footer_search_from = due_label_idx;
    let f_start = svg_25[footer_search_from..]
        .find(footer_marker)
        .map(|off| footer_search_from + off + footer_marker.len())
        .expect("Footer divider missing");
    let footer_line_y: f64 = svg_25[f_start..]
        .split('"')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        footer_line_y > due_y + 2.0,
        "Footer divider ({}) overlapped TOTAL DUE text baseline ({})",
        footer_line_y,
        due_y
    );
    let pdf_25 = invoice::render_invoice_pdf_bytes(&data_25).expect("25-item PDF failed");
    assert!(pdf_25.starts_with(b"%PDF-"));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn test_zero_total_draft_stays_unpaid_singular_night_and_wrapping_footer() {
    let (conn, dir) = setup_test_db();
    let mut settings = db::get_settings(&conn).unwrap();
    settings.insert(
        "businessName".to_string(),
        "ANDA BUNGALOWS & RESTAURANT HOSPITALITY GROUP KUTA LOMBOK".to_string(),
    );

    let draft = InvoicePreviewInput {
        invoice_no: Some("INV/ABR-RM/XII/2026/001".to_string()),
        invoice_type: "room".to_string(),
        bill_to: "".to_string(),
        bill_to_contact: None,
        issue_date: "2026-12-01".to_string(),
        payment_due: "2026-12-01".to_string(),
        check_in_date: Some("2026-12-01".to_string()),
        check_out_date: Some("2026-12-02".to_string()),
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
        items: vec![],
    };

    let data = InvoiceRenderData::from_preview_input(&draft, &dir, &settings);
    assert_eq!(data.status, "unpaid");
    assert_eq!(data.total_amount, 0.0);

    let svg = invoice::render_invoice_svg(&data);
    assert!(!svg.contains(">PAID<"));
    assert!(!svg.contains(">UNPAID<"));
    assert!(!svg.contains("<rect x=\"112.00\""));
    assert!(!svg.contains("#ECFDF5"));
    assert!(!svg.contains("#FFFBEB"));
    assert!(svg.contains("font-weight=\"700\"") && svg.contains(">TOTAL DUE<"));
    assert!(svg.contains("[Guest / Agency Name]"));
    assert!(svg.contains("[Item Description]"));
    assert!(svg.contains("(1 Night)"));
    assert!(!svg.contains("Night(s)"));
    assert!(!svg.contains("Issued electronically by"));
    assert!(!svg.contains("Valid without signature"));
    assert!(svg.contains("Thank you for staying with us."));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn test_invoice_holds_catalog_items_and_bank_accounts_crud() {
    let (conn, dir) = setup_test_db();

    // 1. Default bank account seeded automatically from settings
    let initial_banks = db::get_invoice_bank_accounts(&conn).unwrap();
    assert_eq!(initial_banks.len(), 1);
    assert!(initial_banks[0].is_default);
    assert_eq!(initial_banks[0].bank_name, "Bank BRI");

    // 2. Add second bank account (non-default) & create invoice targeting it
    let bca = db::save_invoice_bank_account(
        &conn,
        &InvoiceBankAccountInput {
            id: None,
            bank_name: "Bank BCA".to_string(),
            account_name: "PT Anda Hospitality".to_string(),
            account_number: "123-456-7890".to_string(),
            is_default: false,
        },
    )
    .unwrap();
    assert!(!bca.is_default);

    let mut inv_with_bca = sample_room_input();
    inv_with_bca.bank_name = Some(bca.bank_name.clone());
    inv_with_bca.bank_account_name = Some(bca.account_name.clone());
    inv_with_bca.bank_account_number = Some(bca.account_number.clone());

    let saved = db::create_invoice(&conn, &inv_with_bca, Some("staff")).unwrap();
    assert_eq!(saved.bank_name, "Bank BCA");
    assert_eq!(saved.bank_account_name, "PT Anda Hospitality");
    assert_eq!(saved.bank_account_number, "123-456-7890");

    let settings = db::get_settings(&conn).unwrap();
    let svg = invoice::render_invoice_svg(&InvoiceRenderData::from_preview_input(
        &row_to_preview(&saved),
        &dir,
        &settings,
    ));
    assert!(svg.contains("Bank BCA"));
    assert!(svg.contains("PT Anda Hospitality"));
    assert!(svg.contains("123-456-7890"));

    // Promote BCA to default & delete old bank cleanly
    let bca_def = db::save_invoice_bank_account(
        &conn,
        &InvoiceBankAccountInput {
            id: Some(bca.id),
            bank_name: bca.bank_name,
            account_name: bca.account_name,
            account_number: bca.account_number,
            is_default: true,
        },
    )
    .unwrap();
    assert!(bca_def.is_default);
    db::delete_invoice_bank_account(&conn, initial_banks[0].id).unwrap();
    assert_eq!(db::get_invoice_bank_accounts(&conn).unwrap().len(), 1);

    // 3. Catalog Items CRUD (room + restaurant, duplicate guard)
    let room_cat = db::save_invoice_catalog_item(
        &conn,
        &InvoiceCatalogItemInput {
            id: None,
            item_type: "room".to_string(),
            name: "Garden View Bungalow".to_string(),
            unit_price: 900_000.0,
        },
    )
    .unwrap();
    let resto_cat = db::save_invoice_catalog_item(
        &conn,
        &InvoiceCatalogItemInput {
            id: None,
            item_type: "restaurant".to_string(),
            name: "Candlelight Dinner".to_string(),
            unit_price: 350_000.0,
        },
    )
    .unwrap();
    assert_eq!(db::get_invoice_catalog_items(&conn, Some("room")).unwrap().len(), 1);
    assert_eq!(db::get_invoice_catalog_items(&conn, Some("restaurant")).unwrap().len(), 1);
    assert!(db::save_invoice_catalog_item(
        &conn,
        &InvoiceCatalogItemInput {
            id: None,
            item_type: "room".to_string(),
            name: "garden view bungalow".to_string(),
            unit_price: 950_000.0,
        },
    )
    .is_err());
    db::delete_invoice_catalog_item(&conn, room_cat.id).unwrap();
    db::delete_invoice_catalog_item(&conn, resto_cat.id).unwrap();

    // 4. Invoice Holds CRUD
    let hold = db::save_invoice_hold(
        &conn,
        &InvoiceHoldInput {
            id: None,
            invoice_type: "room".to_string(),
            bill_to: "Traveloka ID".to_string(),
            total_amount: 1_700_000.0,
            payload_json: "{\"fields\":{\"bill_to\":\"Traveloka ID\"}}".to_string(),
        },
        Some("staff"),
    )
    .unwrap();
    assert_eq!(db::get_invoice_holds(&conn).unwrap().len(), 1);
    let updated_hold = db::save_invoice_hold(
        &conn,
        &InvoiceHoldInput {
            id: Some(hold.id),
            invoice_type: "room".to_string(),
            bill_to: "Traveloka VIP".to_string(),
            total_amount: 2_550_000.0,
            payload_json: "{\"fields\":{\"bill_to\":\"Traveloka VIP\"}}".to_string(),
        },
        Some("staff"),
    )
    .unwrap();
    assert_eq!(updated_hold.bill_to, "Traveloka VIP");
    db::delete_invoice_hold(&conn, hold.id).unwrap();
    assert!(db::get_invoice_holds(&conn).unwrap().is_empty());

    // 5. Transaction rollback on save_invoice_bank_account failure preserves existing default
    db::save_invoice_bank_account(
        &conn,
        &InvoiceBankAccountInput {
            id: None,
            bank_name: "Bank Mandiri".to_string(),
            account_name: "Anda Villa".to_string(),
            account_number: "999-000-111".to_string(),
            is_default: false,
        },
    )
    .unwrap();
    let dup_err = db::save_invoice_bank_account(
        &conn,
        &InvoiceBankAccountInput {
            id: None,
            bank_name: "bank mandiri".to_string(),
            account_name: "Dup".to_string(),
            account_number: "999-000-111".to_string(),
            is_default: true,
        },
    )
    .expect_err("duplicate bank with is_default=true must fail");
    assert!(dup_err.contains("sudah terdaftar"));

    let banks_after_err = db::get_invoice_bank_accounts(&conn).unwrap();
    assert!(
        banks_after_err.iter().any(|b| b.is_default),
        "transaction rollback must preserve the previous default bank"
    );

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn test_dp_and_settlement_separated_persistence_and_validation() {
    let (conn, dir) = setup_test_db();

    // 1. Create invoice with DP only (500.000 of 1.700.000) -> status 'dp'
    let mut partial = sample_room_input();
    partial.down_payment = 500_000.0;
    partial.settlement_amount = 0.0;
    let saved_dp = db::create_invoice(&conn, &partial, Some("staff")).unwrap();
    assert_eq!(saved_dp.down_payment, 500_000.0);
    assert_eq!(saved_dp.settlement_amount, 0.0);
    assert_eq!(saved_dp.balance_due, 1_200_000.0);
    assert_eq!(saved_dp.status, "dp");

    // 2. Settle remaining balance preserving DP
    let mut settled = partial.clone();
    settled.invoice_no = Some(saved_dp.invoice_no.clone());
    settled.settlement_amount = 1_200_000.0;
    let updated_paid = db::update_invoice(&conn, saved_dp.id, &settled).unwrap();
    assert_eq!(updated_paid.down_payment, 500_000.0);
    assert_eq!(updated_paid.settlement_amount, 1_200_000.0);
    assert_eq!(updated_paid.balance_due, 0.0);
    assert_eq!(updated_paid.status, "paid");

    // 3. Direct full payment via settlement_amount (DP stays 0)
    let mut direct = sample_resto_input();
    direct.down_payment = 0.0;
    direct.settlement_amount = 2_700_000.0;
    let saved_direct = db::create_invoice(&conn, &direct, Some("admin")).unwrap();
    assert_eq!(saved_direct.down_payment, 0.0);
    assert_eq!(saved_direct.settlement_amount, 2_700_000.0);
    assert_eq!(saved_direct.balance_due, 0.0);
    assert_eq!(saved_direct.status, "paid");

    // 4. Reject negative settlement or DP + settlement > total_amount
    let mut neg = sample_room_input();
    neg.settlement_amount = -1.0;
    assert!(db::create_invoice(&conn, &neg, Some("staff")).is_err());

    let mut over = sample_room_input();
    over.down_payment = 1_000_000.0;
    over.settlement_amount = 800_000.0;
    assert!(db::create_invoice(&conn, &over, Some("staff")).is_err());

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn test_bank_account_commands_enforce_admin_rbac() {
    use excel_subset_lib::commands::{
        auth_login_inner, delete_invoice_bank_account_inner, get_invoice_bank_accounts_inner,
        save_invoice_bank_account_inner, AppState,
    };
    use excel_subset_lib::invoice_cloud_sync::CloudSessionState;
    use std::sync::Mutex;

    let (conn, dir) = setup_test_db();
    let db_path = dir.join("test_invoice.sqlite");
    let archive_dir = dir.join("archive");
    let cert_assets_dir = dir.join("cert_assets");
    std::fs::create_dir_all(&archive_dir).unwrap();
    std::fs::create_dir_all(&cert_assets_dir).unwrap();

    let state = AppState {
        db: Mutex::new(conn),
        db_path,
        archive_dir,
        cert_assets_dir,
        current_user: Mutex::new(None),
        cloud_session: Mutex::new(CloudSessionState::default()),
    };

    auth_login_inner(&state, "staff", "1234").expect("staff login should succeed");

    let initial_banks = get_invoice_bank_accounts_inner(&state).expect("staff can list banks");
    assert_eq!(initial_banks.len(), 1);
    let default_id = initial_banks[0].id;

    let staff_save_err = save_invoice_bank_account_inner(
        &state,
        &InvoiceBankAccountInput {
            id: None,
            bank_name: "Bank Unauthorized".to_string(),
            account_name: "Staff Hijack".to_string(),
            account_number: "999-888-777".to_string(),
            is_default: true,
        },
    )
    .expect_err("staff must not save bank accounts");
    assert!(staff_save_err.contains("Akses ditolak"));

    let staff_del_err = delete_invoice_bank_account_inner(&state, default_id)
        .expect_err("staff must not delete bank accounts");
    assert!(staff_del_err.contains("Akses ditolak"));

    {
        let conn = state.db.lock().unwrap();
        let settings = db::get_settings(&conn).unwrap();
        assert_eq!(settings.get("invBankName").unwrap(), "Bank BRI");
    }

    auth_login_inner(&state, "admin", "123456").expect("admin login should succeed");
    let created = save_invoice_bank_account_inner(
        &state,
        &InvoiceBankAccountInput {
            id: None,
            bank_name: "Bank Mandiri".to_string(),
            account_name: "Anda Admin".to_string(),
            account_number: "161-00-2222".to_string(),
            is_default: true,
        },
    )
    .expect("admin can save bank account");
    assert!(created.is_default);

    delete_invoice_bank_account_inner(&state, default_id)
        .expect("admin can delete bank account");
    let remaining = get_invoice_bank_accounts_inner(&state).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].bank_name, "Bank Mandiri");

    let _ = std::fs::remove_dir_all(dir);
}
