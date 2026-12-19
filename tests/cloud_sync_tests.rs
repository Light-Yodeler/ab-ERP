use excel_subset_lib::commands::{
    auth_login_inner, auth_logout_inner, backup_invoice_cloud_to_path_inner,
    clear_invoice_cloud_asset_inner, configure_invoice_cloud_inner, create_invoice_inner,
    get_invoice_cloud_settings_inner, get_invoice_cloud_status_inner, get_invoices_inner,
    invoice_cloud_change_pin_inner, invoice_cloud_create_user_inner,
    invoice_cloud_delete_user_inner, invoice_cloud_list_users_inner,
    migrate_local_invoices_to_cloud_inner, preview_invoice_svg_inner,
    restore_database_from_path_inner, restore_invoice_cloud_from_path_inner,
    update_invoice_cloud_settings_inner, upload_invoice_cloud_asset_file_inner, AppState,
};
use excel_subset_lib::db;
use excel_subset_lib::invoice::{
    InvoiceBankAccountInput, InvoiceCatalogItemInput, InvoiceHoldInput, InvoiceInput,
    InvoiceItemInput, InvoicePreviewInput,
};
use excel_subset_lib::invoice_cloud_sync::{
    build_local_migration_payload, build_local_migration_summary, validate_cloud_image_file,
    CloudSessionState,
};
use invoice_core::models::{
    CloudSettingsResponse, CloudUserProfile, CreateUserInput, UpdateInvoiceSettingsInput,
};
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::thread;

static NEXT_TEST_ID: AtomicU64 = AtomicU64::new(1);

// Minimal valid 1x1 transparent PNG (67 bytes)
const VALID_1X1_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
    0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
    0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
    0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
    0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn setup_isolated_env() -> (Connection, PathBuf, PathBuf) {
    let seq = NEXT_TEST_ID.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "anda_erp_cloud_sync_test_{}_{}_{}",
        std::process::id(),
        seq,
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

#[derive(Debug)]
struct CapturedRequest {
    method_and_path: String,
    headers: Vec<(String, String)>,
    body: String,
}

fn spawn_mock_server(
    responses: Vec<(&'static str, String)>,
) -> (String, mpsc::Receiver<CapturedRequest>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    let addr = listener.local_addr().expect("local_addr");
    let (tx, rx) = mpsc::channel();

    let handle = thread::spawn(move || {
        for (status_line, json_body) in responses {
            let (mut stream, _) = listener.accept().expect("accept connection");
            let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));

            let mut request_line = String::new();
            reader.read_line(&mut request_line).expect("read request line");

            let mut headers = Vec::new();
            let mut content_length = 0usize;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).expect("read header");
                let trimmed = line.trim_end_matches(['\r', '\n']);
                if trimmed.is_empty() {
                    break;
                }
                if let Some((k, v)) = trimmed.split_once(':') {
                    let key_lower = k.trim().to_ascii_lowercase();
                    let val = v.trim().to_string();
                    if key_lower == "content-length" {
                        content_length = val.parse().unwrap_or(0);
                    }
                    headers.push((key_lower, val));
                }
            }

            let mut body_buf = vec![0u8; content_length];
            if content_length > 0 {
                reader.read_exact(&mut body_buf).expect("read body");
            }
            let body = String::from_utf8_lossy(&body_buf).to_string();

            tx.send(CapturedRequest {
                method_and_path: request_line.trim().to_string(),
                headers,
                body,
            })
            .expect("send captured request");

            let reply = format!(
                "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                status_line,
                json_body.len(),
                json_body
            );
            stream.write_all(reply.as_bytes()).expect("write response");
            stream.flush().expect("flush response");
        }
    });

    (format!("http://{}", addr), rx, handle)
}

fn closed_local_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let addr = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{}", addr)
}

fn setup_app_state() -> (AppState, PathBuf) {
    let (conn, root_dir, assets_dir) = setup_isolated_env();
    let db_path = root_dir.join("test_cloud_sync.sqlite");
    let archive_dir = root_dir.join("archive");
    std::fs::create_dir_all(&archive_dir).unwrap();
    let state = AppState {
        db: Mutex::new(conn),
        db_path,
        archive_dir,
        cert_assets_dir: assets_dir,
        current_user: Mutex::new(None),
        cloud_session: Mutex::new(CloudSessionState::default()),
    };
    (state, root_dir)
}

fn sample_invoice_input(bill_to: &str) -> InvoiceInput {
    InvoiceInput {
        invoice_no: None,
        invoice_type: "room".to_string(),
        bill_to: bill_to.to_string(),
        bill_to_contact: Some("+62 812-3456-789".to_string()),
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
    }
}

fn sample_cloud_login_json(token: &str) -> String {
    format!(
        r#"{{"token":"{}","user":{{"id":10,"username":"admin","full_name":"Cloud Admin","role":"admin","created_at":"2026-12-01 10:00:00","last_login":"2026-12-02 09:00:00"}}}}"#,
        token
    )
}

fn sample_cloud_settings_json(business_name: &str, logo_data_uri: &str, has_custom_logo: bool) -> String {
    serde_json::to_string(&CloudSettingsResponse {
        business_name: business_name.to_string(),
        business_address: "Jl. Cloud Pantai Kuta".to_string(),
        contact_number: "+62 819-0000-111".to_string(),
        bank_name: "Bank Mandiri".to_string(),
        bank_account_name: "PT Anda Cloud".to_string(),
        bank_account_number: "111-222-333".to_string(),
        payment_note: "Transfer Cloud".to_string(),
        default_tax_rate: 11.0,
        issued_city: "Kuta Mandalika".to_string(),
        signer_name: "Cloud Manager".to_string(),
        signer_title: "General Manager".to_string(),
        signature_mode: "digital".to_string(),
        has_custom_logo,
        has_custom_signature: false,
        logo_data_uri: logo_data_uri.to_string(),
        signature_data_uri: None,
    })
    .unwrap()
}

#[test]
fn test_mode_cloud_offline_refusal_never_writes_local_sqlite() {
    let (state, root_dir) = setup_app_state();
    auth_login_inner(&state, "admin", "123456").unwrap();

    let dead_url = closed_local_url();
    configure_invoice_cloud_inner(&state, true, &dead_url).unwrap();

    // Populate an active in-memory cloud token so create_invoice_inner attempts the HTTP call
    {
        let mut sess = state.cloud_session.lock().unwrap();
        sess.token = Some("valid-in-memory-token".to_string());
    }

    let err = create_invoice_inner(&state, &sample_invoice_input("Offline Guest"))
        .expect_err("Mode Cloud must fail on unreachable server");
    assert!(
        err.to_lowercase().contains("terhubung") || err.to_lowercase().contains("cloud"),
        "expected Indonesian cloud network error, got: {}",
        err
    );

    let local_count: i64 = {
        let conn = state.db.lock().unwrap();
        conn.query_row("SELECT COUNT(*) FROM invoices", [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(local_count, 0, "local SQLite invoices must stay at 0 rows");

    let _ = std::fs::remove_dir_all(root_dir);
}

#[test]
fn test_resilient_desktop_login_parallel_cloud_auth_and_memory_only_token() {
    let (state, root_dir) = setup_app_state();

    // Case A: Cloud returns 401 -> Desktop login STILL succeeds with cloud_connected == false
    let (url_401, rx_401, handle_401) = spawn_mock_server(vec![(
        "401 Unauthorized",
        r#"{"error":"PIN Cloud salah"}"#.to_string(),
    )]);
    {
        let conn = state.db.lock().unwrap();
        let mut updates = HashMap::new();
        updates.insert("invCloudEnabled".to_string(), "1".to_string());
        updates.insert("invCloudUrl".to_string(), url_401);
        db::update_settings(&conn, &updates).unwrap();
    }

    let profile = auth_login_inner(&state, "admin", "123456")
        .expect("Desktop login must succeed even if Cloud rejects with 401");
    assert_eq!(profile.username, "admin");
    let status = get_invoice_cloud_status_inner(&state).unwrap();
    assert!(status.cloud_enabled);
    assert!(!status.cloud_connected);
    assert!(status.cloud_user.is_none());
    let req = rx_401.recv().unwrap();
    assert!(req.method_and_path.starts_with("POST /api/auth/login"));
    handle_401.join().unwrap();

    // Case B: Cloud is completely offline -> Desktop login STILL succeeds with cloud_connected == false
    let dead_url = closed_local_url();
    {
        let conn = state.db.lock().unwrap();
        let mut updates = HashMap::new();
        updates.insert("invCloudUrl".to_string(), dead_url);
        db::update_settings(&conn, &updates).unwrap();
    }
    let profile_offline = auth_login_inner(&state, "admin", "123456")
        .expect("Desktop login must succeed even when Cloud is unreachable");
    assert_eq!(profile_offline.username, "admin");
    assert!(!get_invoice_cloud_status_inner(&state).unwrap().cloud_connected);

    // Case C: Cloud returns 200 -> cloud_connected == true AND token NEVER written to SQLite settings
    let secret_token = "cloud-ephemeral-token-xyz";
    let (url_200, rx_200, handle_200) =
        spawn_mock_server(vec![("200 OK", sample_cloud_login_json(secret_token))]);
    {
        let conn = state.db.lock().unwrap();
        let mut updates = HashMap::new();
        updates.insert("invCloudUrl".to_string(), url_200);
        db::update_settings(&conn, &updates).unwrap();
    }
    auth_login_inner(&state, "admin", "123456").unwrap();
    let status_ok = get_invoice_cloud_status_inner(&state).unwrap();
    assert!(status_ok.cloud_connected);
    assert_eq!(
        status_ok.cloud_user.as_ref().map(|u| u.username.as_str()),
        Some("admin")
    );
    let _ = rx_200.recv().unwrap();
    handle_200.join().unwrap();

    {
        let conn = state.db.lock().unwrap();
        let all_settings = db::get_settings(&conn).unwrap();
        for (k, v) in &all_settings {
            assert!(
                !v.contains(secret_token),
                "Cloud token leaked into SQLite settings key {}",
                k
            );
        }
    }

    // auth_logout clears both local user and in-memory cloud_session
    auth_logout_inner(&state).unwrap();
    assert!(state.current_user.lock().unwrap().is_none());
    assert!(!get_invoice_cloud_status_inner(&state).unwrap().cloud_connected);

    let _ = std::fs::remove_dir_all(root_dir);
}

#[test]
fn test_decision_2a_cloud_settings_and_asset_isolation() {
    let (state, root_dir) = setup_app_state();

    // Seed distinct local profile & local cert_assets/logo
    {
        let conn = state.db.lock().unwrap();
        let mut local_updates = HashMap::new();
        local_updates.insert("businessName".to_string(), "Local Tax Profile".to_string());
        local_updates.insert("npwpd".to_string(), "NPWPD-LOCAL-999".to_string());
        local_updates.insert("certLogoFile".to_string(), "custom_logo.png".to_string());
        db::update_settings(&conn, &local_updates).unwrap();
    }
    let local_logo_path = state.cert_assets_dir.join("custom_logo.png");
    std::fs::write(&local_logo_path, VALID_1X1_PNG).unwrap();

    let updated_settings_resp = sample_cloud_settings_json("Cloud Only Resort", "", false);
    let uploaded_asset_resp = sample_cloud_settings_json(
        "Cloud Only Resort",
        "data:image/png;base64,iVBORw0KGgo=",
        true,
    );
    let cleared_asset_resp = sample_cloud_settings_json("Cloud Only Resort", "", false);

    let (url, rx, handle) = spawn_mock_server(vec![
        ("200 OK", sample_cloud_login_json("tok-2a")),
        ("200 OK", updated_settings_resp),
        ("200 OK", uploaded_asset_resp),
        ("200 OK", cleared_asset_resp),
    ]);

    {
        let conn = state.db.lock().unwrap();
        let mut cfg = HashMap::new();
        cfg.insert("invCloudEnabled".to_string(), "1".to_string());
        cfg.insert("invCloudUrl".to_string(), url);
        db::update_settings(&conn, &cfg).unwrap();
    }
    auth_login_inner(&state, "admin", "123456").unwrap();

    // Update Cloud business profile + invoice settings
    let cloud_cfg = update_invoice_cloud_settings_inner(
        &state,
        &UpdateInvoiceSettingsInput {
            business_name: "Cloud Only Resort".to_string(),
            business_address: "Jl. Cloud Pantai Kuta".to_string(),
            contact_number: "+62 819-0000-111".to_string(),
            bank_name: "Bank Mandiri".to_string(),
            bank_account_name: "PT Anda Cloud".to_string(),
            bank_account_number: "111-222-333".to_string(),
            payment_note: "Transfer Cloud".to_string(),
            default_tax_rate: 11.0,
            issued_city: "Kuta Mandalika".to_string(),
            signer_name: "Cloud Manager".to_string(),
            signer_title: "General Manager".to_string(),
            signature_mode: "digital".to_string(),
        },
    )
    .unwrap();
    assert_eq!(cloud_cfg.business_name, "Cloud Only Resort");

    // Local invalid/oversized uploads MUST fail locally with ZERO HTTP requests sent
    let bad_txt = root_dir.join("bad_logo.png");
    std::fs::write(&bad_txt, b"not a png").unwrap();
    assert!(upload_invoice_cloud_asset_file_inner(&state, "logo", &bad_txt).is_err());

    let oversized_png = root_dir.join("oversized.png");
    let mut big = Vec::with_capacity(600_000);
    big.extend_from_slice(VALID_1X1_PNG);
    big.resize(600_000, 0x00);
    std::fs::write(&oversized_png, &big).unwrap();
    assert!(upload_invoice_cloud_asset_file_inner(&state, "logo", &oversized_png).is_err());

    // Valid PNG upload succeeds against /api/settings/assets/logo
    let valid_upload_png = root_dir.join("cloud_upload.png");
    std::fs::write(&valid_upload_png, VALID_1X1_PNG).unwrap();
    let after_upload =
        upload_invoice_cloud_asset_file_inner(&state, "logo", &valid_upload_png).unwrap();
    assert!(after_upload.has_custom_logo);

    // Clear Cloud logo
    let after_clear = clear_invoice_cloud_asset_inner(&state, "logo").unwrap();
    assert!(!after_clear.has_custom_logo);

    handle.join().unwrap();

    // Verify exact HTTP calls (login, PUT /api/settings, PUT /api/settings/assets/logo, DELETE /api/settings/assets/logo)
    let captured: Vec<CapturedRequest> = rx.try_iter().collect();
    assert_eq!(captured.len(), 4);
    assert!(captured[0].method_and_path.starts_with("POST /api/auth/login"));
    assert!(captured[1].method_and_path.starts_with("PUT /api/settings"));
    assert!(captured[2]
        .method_and_path
        .starts_with("PUT /api/settings/assets/logo"));
    assert!(captured[3]
        .method_and_path
        .starts_with("DELETE /api/settings/assets/logo"));

    // Verify local SQLite settings and local cert_assets/ remained 100% untouched
    {
        let conn = state.db.lock().unwrap();
        let local_settings = db::get_settings(&conn).unwrap();
        assert_eq!(
            local_settings.get("businessName").map(String::as_str),
            Some("Local Tax Profile")
        );
        assert_eq!(
            local_settings.get("npwpd").map(String::as_str),
            Some("NPWPD-LOCAL-999")
        );
        assert_eq!(
            local_settings.get("certLogoFile").map(String::as_str),
            Some("custom_logo.png")
        );
    }
    assert_eq!(std::fs::read(&local_logo_path).unwrap(), VALID_1X1_PNG);

    let _ = std::fs::remove_dir_all(root_dir);
}

#[test]
fn test_auto_401_clears_cloud_session_while_keeping_desktop_login() {
    let (state, root_dir) = setup_app_state();

    let (url, _rx, handle) = spawn_mock_server(vec![
        ("200 OK", sample_cloud_login_json("tok-expire")),
        (
            "401 Unauthorized",
            r#"{"error":"Token kedaluwarsa"}"#.to_string(),
        ),
    ]);
    {
        let conn = state.db.lock().unwrap();
        let mut cfg = HashMap::new();
        cfg.insert("invCloudEnabled".to_string(), "1".to_string());
        cfg.insert("invCloudUrl".to_string(), url);
        db::update_settings(&conn, &cfg).unwrap();
    }

    auth_login_inner(&state, "admin", "123456").unwrap();
    assert!(get_invoice_cloud_status_inner(&state).unwrap().cloud_connected);

    let err = get_invoices_inner(&state, None, None, None, None, Some(1), Some(25))
        .expect_err("401 should fail get_invoices_inner");
    assert!(err.contains("kedaluwarsa") || err.contains("401"));

    // Cloud session MUST be cleared immediately, while Desktop current_user remains logged in!
    let status = get_invoice_cloud_status_inner(&state).unwrap();
    assert!(!status.cloud_connected);
    assert!(status.cloud_user.is_none());
    assert!(
        state.current_user.lock().unwrap().is_some(),
        "Desktop local current_user must stay logged in"
    );

    handle.join().unwrap();
    let _ = std::fs::remove_dir_all(root_dir);
}

#[test]
fn test_local_mode_fallback_and_one_click_migration() {
    let (state, root_dir) = setup_app_state();
    auth_login_inner(&state, "admin", "123456").unwrap();

    // Local Mode (invCloudEnabled == "0"): create_invoice_inner writes to local SQLite
    let created = create_invoice_inner(&state, &sample_invoice_input("Local Guest")).unwrap();
    assert!(created.id > 0);
    assert_eq!(created.bill_to, "Local Guest");

    let local_list = get_invoices_inner(&state, None, None, None, None, Some(1), Some(25)).unwrap();
    assert_eq!(local_list.total_count, 1);

    // 1-Click Migration logs into cloud_url, sends MigrationPayload, returns MigrationReport, and saves in-memory session
    let report_json = r#"{"inserted":{"users":2,"settings":1,"assets":0,"catalog_items":0,"bank_accounts":1,"sequences":1,"invoices":1,"holds":0},"skipped":{"users":0,"settings":0,"assets":0,"catalog_items":0,"bank_accounts":0,"sequences":0,"invoices":0,"holds":0},"warnings":[]}"#.to_string();
    let (url, rx, handle) = spawn_mock_server(vec![
        ("200 OK", sample_cloud_login_json("tok-migrate-99")),
        ("200 OK", report_json),
    ]);

    let report =
        migrate_local_invoices_to_cloud_inner(&state, &url, "admin", "123456", true, true).unwrap();
    assert_eq!(report.inserted.invoices, 1);
    assert_eq!(report.inserted.users, 2);

    let status = get_invoice_cloud_status_inner(&state).unwrap();
    assert!(status.cloud_connected);
    assert_eq!(
        status.cloud_user.as_ref().map(|u| u.username.as_str()),
        Some("admin")
    );

    handle.join().unwrap();
    let reqs: Vec<CapturedRequest> = rx.try_iter().collect();
    assert_eq!(reqs.len(), 2);
    assert!(reqs[0].method_and_path.starts_with("POST /api/auth/login"));
    assert!(reqs[1]
        .method_and_path
        .starts_with("POST /api/migration/import"));
    assert!(reqs[1].body.contains("Local Guest"));
    assert!(reqs[1]
        .headers
        .iter()
        .any(|(k, v)| k == "authorization" && v == "Bearer tok-migrate-99"));

    let _ = std::fs::remove_dir_all(root_dir);
}

#[test]
fn test_mode_cloud_svg_preview_uses_cached_settings_and_cloud_users_crud() {
    let (state, root_dir) = setup_app_state();

    // Empty logo_data_uri in CloudSettingsResponse -> build_render_data_with_cloud falls back to default_logo_data_uri()
    let settings_json = sample_cloud_settings_json("Anda Cloud Villa", "", false);
    let list_users_json = r#"[{"id":1,"username":"admin","full_name":"Admin","role":"admin","created_at":"2026-12-01","last_login":null}]"#.to_string();
    let created_user_json = r#"{"id":2,"username":"kasir1","full_name":"Kasir Satu","role":"staff","created_at":"2026-12-02","last_login":null}"#.to_string();

    let (url, rx, handle) = spawn_mock_server(vec![
        ("200 OK", sample_cloud_login_json("tok-users-svg")),
        ("200 OK", settings_json),
        ("200 OK", list_users_json),
        ("201 Created", created_user_json),
        ("200 OK", r#"{"ok":true}"#.to_string()),
        ("200 OK", r#"{"ok":true}"#.to_string()),
    ]);
    {
        let conn = state.db.lock().unwrap();
        let mut cfg = HashMap::new();
        cfg.insert("invCloudEnabled".to_string(), "1".to_string());
        cfg.insert("invCloudUrl".to_string(), url);
        db::update_settings(&conn, &cfg).unwrap();
    }

    auth_login_inner(&state, "admin", "123456").unwrap();

    // Fetch & cache CloudSettingsResponse, then render SVG without another HTTP call
    let fetched = get_invoice_cloud_settings_inner(&state).unwrap();
    assert_eq!(fetched.business_name, "Anda Cloud Villa");

    let svg = preview_invoice_svg_inner(
        &state,
        &InvoicePreviewInput {
            invoice_no: Some("INV-001/ROOM/XII/2026".to_string()),
            invoice_type: "room".to_string(),
            bill_to: "Preview Cloud Guest".to_string(),
            bill_to_contact: None,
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
            signature_mode: Some("wet".to_string()),
            signer_name: None,
            signer_title: None,
            issued_city: None,
            status: Some("unpaid".to_string()),
            bank_name: None,
            bank_account_name: None,
            bank_account_number: None,
            payment_note: None,
            items: vec![InvoiceItemInput {
                description: "Garden Suite".to_string(),
                qty: 1.0,
                duration: Some(2.0),
                unit_price: 900_000.0,
            }],
        },
    )
    .unwrap();
    assert!(svg.contains("<svg"));
    assert!(svg.contains("Anda Cloud Villa"));
    assert!(svg.contains("data:image/png;base64,"));

    // Cloud Users CRUD (1A) — strictly hits Cloud endpoints, local SQLite users untouched
    let users = invoice_cloud_list_users_inner(&state).unwrap();
    assert_eq!(users.len(), 1);

    let created = invoice_cloud_create_user_inner(
        &state,
        &CreateUserInput {
            username: "kasir1".to_string(),
            pin: "5678".to_string(),
            full_name: "Kasir Satu".to_string(),
            role: "staff".to_string(),
        },
    )
    .unwrap();
    assert_eq!(created.username, "kasir1");

    invoice_cloud_change_pin_inner(&state, Some(2), None, "9999").unwrap();
    invoice_cloud_delete_user_inner(&state, 2).unwrap();

    // Self-PIN change refreshes in-memory token so subsequent calls don't hit 401
    let (url_self, rx_self, handle_self) = spawn_mock_server(vec![
        ("200 OK", "{}".to_string()),
        (
            "200 OK",
            serde_json::json!({
                "token": "fresh-self-token",
                "user": {
                    "id": 1,
                    "username": "admin",
                    "full_name": "Administrator",
                    "role": "admin",
                    "created_at": null,
                    "last_login": null
                }
            })
            .to_string(),
        ),
        (
            "200 OK",
            serde_json::to_string(&vec![CloudUserProfile {
                id: 1,
                username: "admin".to_string(),
                full_name: "Administrator".to_string(),
                role: "admin".to_string(),
                created_at: None,
                last_login: None,
            }])
            .unwrap(),
        ),
    ]);
    configure_invoice_cloud_inner(&state, true, &url_self).unwrap();
    {
        let mut guard = state.cloud_session.lock().unwrap();
        guard.token = Some("old-self-token".to_string());
        guard.user = Some(CloudUserProfile {
            id: 1,
            username: "admin".to_string(),
            full_name: "Administrator".to_string(),
            role: "admin".to_string(),
            created_at: None,
            last_login: None,
        });
    }
    invoice_cloud_change_pin_inner(&state, None, Some("123456"), "654321").unwrap();
    let refreshed_token = state.cloud_session.lock().unwrap().token.clone();
    assert_eq!(refreshed_token.as_deref(), Some("fresh-self-token"));
    let _ = invoice_cloud_list_users_inner(&state).unwrap();
    handle_self.join().unwrap();
    let self_reqs: Vec<CapturedRequest> = rx_self.try_iter().collect();
    assert_eq!(self_reqs.len(), 3);
    assert!(self_reqs[1].method_and_path.starts_with("POST /api/auth/login"));
    assert!(self_reqs[2]
        .headers
        .iter()
        .any(|(k, v)| k == "authorization" && v == "Bearer fresh-self-token"));

    handle.join().unwrap();
    let reqs: Vec<CapturedRequest> = rx.try_iter().collect();
    assert_eq!(reqs.len(), 6);
    assert!(reqs[1].method_and_path.starts_with("GET /api/settings"));
    assert!(reqs[2].method_and_path.starts_with("GET /api/auth/users"));
    assert!(reqs[3].method_and_path.starts_with("POST /api/auth/users"));
    assert!(reqs[4].method_and_path.starts_with("PUT /api/auth/change-pin"));
    assert!(reqs[5]
        .method_and_path
        .starts_with("DELETE /api/auth/users/2"));

    // Local SQLite users still only has default admin & staff (2 rows)
    let local_users_count: i64 = {
        let conn = state.db.lock().unwrap();
        conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(local_users_count, 2);

    let _ = std::fs::remove_dir_all(root_dir);
}

#[test]
fn test_stale_401_does_not_wipe_newer_cloud_session_token() {
    let (state, root_dir) = setup_app_state();

    // Server holds first request until we swap session token to "fresh-new-token", then returns 401
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let url = format!("http://{}", addr);

    let (arrived_tx, arrived_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();

    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line.trim().is_empty() {
                break;
            }
        }
        let _ = arrived_tx.send(());
        let _ = release_rx.recv();
        let body = r#"{"error":"Old token expired"}"#;
        let resp = format!(
            "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(resp.as_bytes()).unwrap();
        stream.flush().unwrap();
    });

    {
        let conn = state.db.lock().unwrap();
        let profile = excel_subset_lib::auth::authenticate(&conn, "admin", "123456").unwrap();
        *state.current_user.lock().unwrap() = Some(profile);
    }
    configure_invoice_cloud_inner(&state, true, &url).unwrap();
    {
        let mut sess = state.cloud_session.lock().unwrap();
        sess.token = Some("stale-old-token".to_string());
        sess.user = Some(CloudUserProfile {
            id: 1,
            username: "admin".to_string(),
            full_name: "Admin".to_string(),
            role: "admin".to_string(),
            created_at: None,
            last_login: None,
        });
    }

    let state_arc = std::sync::Arc::new(state);
    let worker_state = std::sync::Arc::clone(&state_arc);
    let req_thread = thread::spawn(move || {
        get_invoices_inner(&worker_state, None, None, None, None, Some(1), Some(25))
    });

    arrived_rx.recv().unwrap();
    {
        let mut sess = state_arc.cloud_session.lock().unwrap();
        sess.token = Some("fresh-new-token".to_string());
    }
    release_tx.send(()).unwrap();

    let err = req_thread.join().unwrap().expect_err("stale 401 must fail request");
    assert!(err.contains("expired") || err.contains("401"));

    // Newer session token MUST survive intact!
    let live_token = state_arc.cloud_session.lock().unwrap().token.clone();
    assert_eq!(live_token.as_deref(), Some("fresh-new-token"));

    handle.join().unwrap();
    let _ = std::fs::remove_dir_all(root_dir);
}

#[test]
fn test_restore_database_clears_local_and_cloud_sessions() {
    let (conn, root_dir, assets_dir) = setup_isolated_env();
    let db_path = root_dir.join("test_cloud_sync.sqlite");
    let backup_path = root_dir.join("backup_snapshot.sqlite");
    let archive_dir = root_dir.join("archive");
    std::fs::create_dir_all(&archive_dir).unwrap();

    db::backup_database(&conn, &backup_path).expect("backup should succeed");

    let state = AppState {
        db: Mutex::new(conn),
        db_path,
        archive_dir,
        cert_assets_dir: assets_dir,
        current_user: Mutex::new(None),
        cloud_session: Mutex::new(CloudSessionState::default()),
    };

    auth_login_inner(&state, "admin", "123456").expect("admin login should succeed");
    {
        let mut sess = state.cloud_session.lock().unwrap();
        sess.token = Some("pre-restore-jwt-token".to_string());
        sess.user = Some(CloudUserProfile {
            id: 1,
            username: "admin".to_string(),
            full_name: "Administrator".to_string(),
            role: "admin".to_string(),
            created_at: None,
            last_login: None,
        });
        sess.cached_settings = Some(CloudSettingsResponse {
            business_name: "Pre-Restore".to_string(),
            business_address: "Addr".to_string(),
            contact_number: "081".to_string(),
            bank_name: "BRI".to_string(),
            bank_account_name: "Anda".to_string(),
            bank_account_number: "001".to_string(),
            payment_note: "Note".to_string(),
            default_tax_rate: 10.0,
            issued_city: "Kuta".to_string(),
            signer_name: "Admin".to_string(),
            signer_title: "Owner".to_string(),
            signature_mode: "digital".to_string(),
            has_custom_logo: false,
            has_custom_signature: false,
            logo_data_uri: String::new(),
            signature_data_uri: None,
        });
    }

    restore_database_from_path_inner(&state, &backup_path)
        .expect("restore_database_from_path_inner should succeed");

    assert!(
        state.current_user.lock().unwrap().is_none(),
        "local current_user must be cleared after DB restore"
    );
    {
        let sess = state.cloud_session.lock().unwrap();
        assert!(sess.token.is_none(), "cloud token must be cleared");
        assert!(sess.user.is_none(), "cloud user must be cleared");
        assert!(
            sess.cached_settings.is_none(),
            "cloud cached_settings must be cleared"
        );
    }

    let err = get_invoice_cloud_settings_inner(&state)
        .expect_err("commands requiring auth must fail after restore invalidates session");
    assert!(err.contains("Sesi belum masuk"));

    let _ = std::fs::remove_dir_all(root_dir);
}

#[test]
fn test_cloud_backup_and_restore_roundtrip_and_guards() {
    let (conn, root_dir, assets_dir) = setup_isolated_env();
    let db_path = root_dir.join("test_cloud_sync.sqlite");
    let archive_dir = root_dir.join("archive");
    std::fs::create_dir_all(&archive_dir).unwrap();

    let state = AppState {
        db: Mutex::new(conn),
        db_path,
        archive_dir,
        cert_assets_dir: assets_dir,
        current_user: Mutex::new(None),
        cloud_session: Mutex::new(CloudSessionState::default()),
    };

    let backup_path = root_dir.join("cloud_backup.json");
    let bad_format_path = root_dir.join("bad_format.json");
    let empty_path = root_dir.join("empty.json");
    std::fs::write(&empty_path, "").unwrap();
    std::fs::write(
        &bad_format_path,
        r#"{"format":"other","version":1,"exported_at":"2026-12-20","exported_by":"admin","data":{}}"#,
    )
    .unwrap();

    // Non-admin (staff) must be rejected before any HTTP call
    auth_login_inner(&state, "staff", "1234").expect("staff login");
    assert!(backup_invoice_cloud_to_path_inner(&state, &backup_path).is_err());
    assert!(restore_invoice_cloud_from_path_inner(&state, &backup_path, false, false).is_err());
    auth_logout_inner(&state).unwrap();

    let export_json = r#"{
        "format": "anda-invoice-cloud-backup",
        "version": 1,
        "exported_at": "2026-12-20 00:20:00",
        "exported_by": "admin",
        "counts": {
            "settings": 1,
            "assets": 0,
            "catalog_items": 1,
            "bank_accounts": 1,
            "sequences": 1,
            "invoices": 1,
            "holds": 0
        },
        "data": {
            "settings": { "businessName": "Backup Resort" },
            "assets": [],
            "catalog_items": [{ "item_type": "room", "name": "Villa", "unit_price": 600000.0 }],
            "bank_accounts": [{ "bank_name": "BRI", "account_name": "Anda", "account_number": "123", "is_default": true }],
            "sequences": [{ "invoice_type": "room", "year": 2026, "last_seq": 3 }],
            "invoices": [{
                "invoice_no": "INV/ABR-RM/XII/2026/003",
                "invoice_type": "room",
                "bill_to": "Mr. Backup",
                "issue_date": "2026-12-10",
                "payment_due": "2026-12-12",
                "discount_type": "none",
                "discount_value": 0.0,
                "discount_amount": 0.0,
                "tax_enabled": false,
                "tax_rate": 10.0,
                "tax_amount": 0.0,
                "subtotal": 600000.0,
                "total_amount": 600000.0,
                "down_payment": 100000.0,
                "settlement_amount": 500000.0,
                "balance_due": 0.0,
                "status": "paid",
                "bank_name": "BRI",
                "bank_account_name": "Anda",
                "bank_account_number": "123",
                "payment_note": "",
                "issued_city": "Kuta",
                "signer_name": "Admin",
                "signer_title": "Manager",
                "signature_mode": "digital",
                "items": [{ "description": "Villa", "qty": 1.0, "duration": 1.0, "unit_price": 600000.0 }]
            }],
            "holds": []
        }
    }"#;
    let import_resp_json = r#"{"inserted":{"users":0,"settings":1,"assets":0,"catalog_items":1,"bank_accounts":1,"sequences":1,"invoices":1,"holds":0},"skipped":{"users":0,"settings":0,"assets":0,"catalog_items":0,"bank_accounts":0,"sequences":0,"invoices":0,"holds":0},"warnings":[]}"#;

    let (url, rx, handle) = spawn_mock_server(vec![
        ("200 OK", sample_cloud_login_json("tok-bak")),
        ("200 OK", export_json.to_string()),
        ("200 OK", import_resp_json.to_string()),
    ]);

    {
        let conn = state.db.lock().unwrap();
        let mut cfg = HashMap::new();
        cfg.insert("invCloudEnabled".to_string(), "1".to_string());
        cfg.insert("invCloudUrl".to_string(), url);
        db::update_settings(&conn, &cfg).unwrap();
    }
    auth_login_inner(&state, "admin", "123456").expect("admin login");

    // 1. Export backup writes valid JSON file
    let counts = backup_invoice_cloud_to_path_inner(&state, &backup_path)
        .expect("backup_invoice_cloud_to_path_inner should succeed");
    assert_eq!(counts.invoices, 1);
    assert!(backup_path.exists());

    // 2. Empty and wrong-format files fail locally without hitting server
    assert!(restore_invoice_cloud_from_path_inner(&state, &empty_path, false, false).is_err());
    assert!(restore_invoice_cloud_from_path_inner(&state, &bad_format_path, false, false).is_err());

    // 3. Inject a rogue user entry into the backup file and verify restore strips `users` and clears cached_settings
    let mut parsed: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&backup_path).unwrap()).unwrap();
    parsed["data"]["users"] = serde_json::json!([{
        "username": "evil_admin",
        "pin_hash": "a".repeat(128),
        "salt": "salt",
        "full_name": "Evil",
        "role": "admin"
    }]);
    std::fs::write(&backup_path, serde_json::to_string(&parsed).unwrap()).unwrap();

    {
        let mut sess = state.cloud_session.lock().unwrap();
        sess.cached_settings = Some(CloudSettingsResponse {
            business_name: "Stale Cache".to_string(),
            business_address: "".to_string(),
            contact_number: "".to_string(),
            bank_name: "BRI".to_string(),
            bank_account_name: "Anda".to_string(),
            bank_account_number: "123".to_string(),
            payment_note: "".to_string(),
            default_tax_rate: 10.0,
            issued_city: "Kuta".to_string(),
            signer_name: "Admin".to_string(),
            signer_title: "Manager".to_string(),
            signature_mode: "digital".to_string(),
            has_custom_logo: false,
            has_custom_signature: false,
            logo_data_uri: String::new(),
            signature_data_uri: None,
        });
    }

    let report = restore_invoice_cloud_from_path_inner(&state, &backup_path, true, false)
        .expect("restore_invoice_cloud_from_path_inner should succeed");
    assert_eq!(report.inserted.invoices, 1);
    assert!(
        state.cloud_session.lock().unwrap().cached_settings.is_none(),
        "cached_settings must be cleared after restore"
    );

    let _login_req = rx.recv().unwrap();
    let export_req = rx.recv().unwrap();
    assert!(export_req.method_and_path.starts_with("GET /api/migration/export "));
    let import_req = rx.recv().unwrap();
    assert!(import_req.method_and_path.starts_with("POST /api/migration/import "));
    let sent_body: serde_json::Value = serde_json::from_str(&import_req.body).unwrap();
    assert_eq!(sent_body["users"].as_array().unwrap().len(), 0);
    assert_eq!(sent_body["overwrite_settings"], true);
    assert_eq!(sent_body["overwrite_assets"], false);

    handle.join().unwrap();
    let _ = std::fs::remove_dir_all(root_dir);
}
