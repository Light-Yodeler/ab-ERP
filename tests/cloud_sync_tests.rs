use excel_subset_lib::db;
use excel_subset_lib::invoice::{
    InvoiceBankAccountInput, InvoiceCatalogItemInput, InvoiceHoldInput, InvoiceInput,
    InvoiceItemInput,
};
use excel_subset_lib::invoice_cloud_sync::{
    build_local_migration_payload, build_local_migration_summary, validate_cloud_image_file,
};
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::path::PathBuf;

// Minimal valid 1x1 transparent PNG (67 bytes)
const VALID_1X1_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
    0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
    0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
    0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
    0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn setup_isolated_env() -> (Connection, PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "anda_erp_cloud_sync_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let assets_dir = dir.join("cert_assets");
    std::fs::create_dir_all(&assets_dir).unwrap();
    let db_path = dir.join("test_cloud_sync.sqlite");
    let conn = db::init_db(&db_path).expect("init_db failed");
    (conn, dir, assets_dir)
}

#[test]
fn test_migration_summary_and_payload_isolation() {
    let (conn, root_dir, assets_dir) = setup_isolated_env();

    // Seed non-invoice ERP data that MUST NEVER be exported by migration
    conn.execute(
        "INSERT INTO transactions (unit, date, amount, notes) VALUES (?1, ?2, ?3, ?4)",
        params!["Bungalows", "2026-12-01", 1_500_000.0, "SECRET_TX_ROW"],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO room_reservations (unit, date, guest_name, check_in_date, check_out_date, total_payment)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params!["Bungalows", "2026-12-01", "SECRET_GUEST", "2026-12-01", "2026-12-03", 1_700_000.0],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO training_certificates (certificate_no, recipient_name, duration_text, start_date, end_date, issued_date)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params!["CERT/001/2026", "SECRET_TRAINEE", "3 Months", "2026-09-01", "2026-12-01", "2026-12-01"],
    )
    .unwrap();

    // Seed settings including sensitive npwpd + invoice/business settings + asset filenames
    let mut settings_updates = HashMap::new();
    settings_updates.insert("npwpd".to_string(), "NPWPD-123".to_string());
    settings_updates.insert("businessName".to_string(), "Anda Bungalows".to_string());
    settings_updates.insert("invBankName".to_string(), "Bank BRI".to_string());
    settings_updates.insert("certLogoFile".to_string(), "custom_logo.png".to_string());
    settings_updates.insert(
        "certSignatureFile".to_string(),
        "custom_signature.png".to_string(),
    );
    db::update_settings(&conn, &settings_updates).unwrap();

    // Seed valid logo (<= 512_000 B) and oversized signature (600_000 B)
    let logo_path = assets_dir.join("custom_logo.png");
    std::fs::write(&logo_path, VALID_1X1_PNG).unwrap();

    let sig_path = assets_dir.join("custom_signature.png");
    let mut oversized_sig = Vec::with_capacity(600_000);
    oversized_sig.extend_from_slice(VALID_1X1_PNG);
    oversized_sig.resize(600_000, 0x00);
    std::fs::write(&sig_path, &oversized_sig).unwrap();

    // Seed 2 invoices (1 room + 1 restaurant) with items
    db::create_invoice(
        &conn,
        &InvoiceInput {
            invoice_no: None,
            invoice_type: "room".to_string(),
            bill_to: "Guest One".to_string(),
            bill_to_contact: Some("+62 811-1111-111".to_string()),
            issue_date: "2026-12-01".to_string(),
            payment_due: "2026-12-02".to_string(),
            check_in_date: Some("2026-12-01".to_string()),
            check_out_date: Some("2026-12-03".to_string()),
            event_date: None,
            discount_type: "none".to_string(),
            discount_value: 0.0,
            tax_enabled: false,
            tax_rate: 10.0,
            down_payment: 0.0,
            notes: None,
            signature_mode: Some("digital".to_string()),
            signer_name: None,
            signer_title: None,
            issued_city: None,
            bank_name: None,
            bank_account_name: None,
            bank_account_number: None,
            items: vec![InvoiceItemInput {
                description: "Deluxe Bungalow".to_string(),
                qty: 1.0,
                duration: Some(2.0),
                unit_price: 850_000.0,
            }],
        },
        Some("admin"),
    )
    .unwrap();

    db::create_invoice(
        &conn,
        &InvoiceInput {
            invoice_no: None,
            invoice_type: "restaurant".to_string(),
            bill_to: "Guest Two".to_string(),
            bill_to_contact: None,
            issue_date: "2026-12-01".to_string(),
            payment_due: "2026-12-02".to_string(),
            check_in_date: None,
            check_out_date: None,
            event_date: Some("2026-12-01".to_string()),
            discount_type: "none".to_string(),
            discount_value: 0.0,
            tax_enabled: false,
            tax_rate: 10.0,
            down_payment: 0.0,
            notes: None,
            signature_mode: Some("wet".to_string()),
            signer_name: None,
            signer_title: None,
            issued_city: None,
            bank_name: None,
            bank_account_name: None,
            bank_account_number: None,
            items: vec![InvoiceItemInput {
                description: "Buffet Dinner".to_string(),
                qty: 10.0,
                duration: None,
                unit_price: 120_000.0,
            }],
        },
        Some("staff"),
    )
    .unwrap();

    // Seed 1 hold, 1 catalog item, and ensure exactly 1 bank account row
    db::save_invoice_hold(
        &conn,
        &InvoiceHoldInput {
            id: None,
            invoice_type: "room".to_string(),
            bill_to: "Hold Guest".to_string(),
            total_amount: 500_000.0,
            payload_json: "{\"bill_to\":\"Hold Guest\"}".to_string(),
        },
        Some("admin"),
    )
    .unwrap();

    db::save_invoice_catalog_item(
        &conn,
        &InvoiceCatalogItemInput {
            id: None,
            item_type: "room".to_string(),
            name: "Standard Fan".to_string(),
            unit_price: 450_000.0,
        },
    )
    .unwrap();

    conn.execute("DELETE FROM invoice_bank_accounts", []).unwrap();
    db::save_invoice_bank_account(
        &conn,
        &InvoiceBankAccountInput {
            id: None,
            bank_name: "Bank BRI".to_string(),
            account_name: "Anda Bungalows".to_string(),
            account_number: "0191-0109-2262-508".to_string(),
            is_default: true,
        },
    )
    .unwrap();

    // 1. Check summary counts and oversized signature warning
    let summary = build_local_migration_summary(&conn, &assets_dir).unwrap();
    assert_eq!(summary.invoices_count, 2);
    assert_eq!(summary.holds_count, 1);
    assert_eq!(summary.catalog_items_count, 1);
    assert_eq!(summary.bank_accounts_count, 1);
    assert_eq!(summary.sequences_count, 2);
    assert_eq!(summary.users_count, 2);
    assert_eq!(summary.asset_warnings.len(), 1);
    assert!(
        summary.asset_warnings[0].to_lowercase().contains("signature"),
        "expected warning mentioning signature, got: {:?}",
        summary.asset_warnings
    );
    assert!(
        summary.asset_warnings[0].contains("500 KB")
            || summary.asset_warnings[0].contains("512"),
        "expected warning mentioning 500 KB limit, got: {:?}",
        summary.asset_warnings
    );

    // 2. Check migration payload & strict scope isolation
    let (payload, warnings) =
        build_local_migration_payload(&conn, &assets_dir, false, false).unwrap();
    assert_eq!(payload.invoices.len(), 2);
    assert_eq!(payload.invoices[0].items.len(), 1);
    assert_eq!(payload.invoices[1].items.len(), 1);
    assert_eq!(payload.sequences.len(), 2);
    assert_eq!(payload.holds.len(), 1);
    assert_eq!(payload.catalog_items.len(), 1);
    assert_eq!(payload.bank_accounts.len(), 1);
    assert_eq!(payload.users.len(), 2);
    for u in &payload.users {
        assert!(!u.pin_hash.is_empty());
        assert!(!u.salt.is_empty());
    }

    assert_eq!(
        payload.settings.get("businessName").map(String::as_str),
        Some("Anda Bungalows")
    );
    assert_eq!(
        payload.settings.get("invBankName").map(String::as_str),
        Some("Bank BRI")
    );
    assert!(!payload.settings.contains_key("npwpd"));
    assert!(!payload.settings.contains_key("certLogoFile"));
    assert!(!payload.settings.contains_key("certSignatureFile"));

    assert_eq!(payload.assets.len(), 1);
    assert_eq!(payload.assets[0].asset_key, "logo");
    assert_eq!(payload.assets[0].mime_type, "image/png");
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].to_lowercase().contains("signature"));

    let json = serde_json::to_string(&payload).unwrap();
    assert!(!json.contains("NPWPD-123"));
    assert!(!json.contains("transactions"));
    assert!(!json.contains("room_reservations"));
    assert!(!json.contains("training_certificates"));
    assert!(!json.contains("SECRET_TX_ROW"));
    assert!(!json.contains("SECRET_GUEST"));
    assert!(!json.contains("SECRET_TRAINEE"));

    // 3. Check validate_cloud_image_file rules
    let (png_mime, png_b64) = validate_cloud_image_file(&logo_path).unwrap();
    assert_eq!(png_mime, "image/png");
    assert!(!png_b64.is_empty());

    let jpg_path = assets_dir.join("valid_test.jpg");
    std::fs::write(&jpg_path, &[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10]).unwrap();
    let (jpg_mime, jpg_b64) = validate_cloud_image_file(&jpg_path).unwrap();
    assert_eq!(jpg_mime, "image/jpeg");
    assert!(!jpg_b64.is_empty());

    let txt_path = assets_dir.join("not_an_image.png");
    std::fs::write(&txt_path, b"hello plain text").unwrap();
    assert!(validate_cloud_image_file(&txt_path).is_err());
    assert!(validate_cloud_image_file(&sig_path).is_err());

    let _ = std::fs::remove_dir_all(root_dir);
}
