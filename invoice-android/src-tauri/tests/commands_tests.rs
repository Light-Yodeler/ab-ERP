use anda_invoice_lib::commands;
use anda_invoice_lib::state::AndroidAppState;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use invoice_core::models::{
    CloudSettingsResponse, CloudUserProfile, CreateUserInput, InvoiceBankAccountInput,
    InvoiceCatalogItemInput, InvoiceHoldInput, InvoiceInput, InvoiceItemInput,
    InvoicePreviewInput, UpdateInvoiceSettingsInput,
};
use invoice_core::renderer::default_logo_data_uri;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TestTempDir {
    path: PathBuf,
}

impl TestTempDir {
    fn new(prefix: &str) -> Self {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "anda_invoice_cmd_test_{}_{}_{}",
            prefix,
            std::process::id(),
            id
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }
}

impl Drop for TestTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[derive(Debug)]
struct CapturedRequest {
    method_and_path: String,
    headers: Vec<(String, String)>,
    body: String,
}

fn spawn_mock_server(
    responses: Vec<(&'static str, String)>,
) -> (
    String,
    mpsc::Receiver<CapturedRequest>,
    Arc<AtomicUsize>,
    thread::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    let addr = listener.local_addr().expect("local addr");
    let (tx, rx) = mpsc::channel();
    let count = Arc::new(AtomicUsize::new(0));
    let count_clone = Arc::clone(&count);

    let handle = thread::spawn(move || {
        for (status_line, json_body) in responses {
            let (mut stream, _) = listener.accept().expect("accept connection");
            count_clone.fetch_add(1, Ordering::SeqCst);
            let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));

            let mut request_line = String::new();
            reader
                .read_line(&mut request_line)
                .expect("read request line");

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

    (format!("http://{}", addr), rx, count, handle)
}

fn header_value<'a>(req: &'a CapturedRequest, key: &str) -> Option<&'a str> {
    let target = key.to_ascii_lowercase();
    req.headers
        .iter()
        .find(|(k, _)| k == &target)
        .map(|(_, v)| v.as_str())
}

fn sample_settings_json(logo_data_uri: &str, has_custom_logo: bool) -> String {
    serde_json::to_string(&CloudSettingsResponse {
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
        has_custom_logo,
        has_custom_signature: false,
        logo_data_uri: logo_data_uri.to_string(),
        signature_data_uri: None,
    })
    .expect("serialize settings")
}

fn sample_preview_input() -> InvoicePreviewInput {
    InvoicePreviewInput {
        invoice_no: Some("INV/ABR-RM/XII/2026/001".to_string()),
        invoice_type: "room".to_string(),
        bill_to: "PT Bali / Tour".to_string(),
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
        notes: Some("VIP guest".to_string()),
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

fn sample_invoice_input() -> InvoiceInput {
    InvoiceInput {
        invoice_no: None,
        invoice_type: "room".to_string(),
        bill_to: "Tamu Lombok".to_string(),
        bill_to_contact: Some("081900011122".to_string()),
        issue_date: "2026-12-02".to_string(),
        payment_due: "2026-12-03".to_string(),
        check_in_date: Some("2026-12-02".to_string()),
        check_out_date: Some("2026-12-04".to_string()),
        event_date: None,
        discount_type: "none".to_string(),
        discount_value: 0.0,
        tax_enabled: false,
        tax_rate: 10.0,
        down_payment: 500_000.0,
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

fn sample_invoice_row_json(id: i64, invoice_no: &str, status: &str) -> String {
    format!(
        r#"{{
            "id": {id},
            "invoice_no": "{invoice_no}",
            "invoice_type": "room",
            "bill_to": "Tamu Lombok",
            "bill_to_contact": "081900011122",
            "issue_date": "2026-12-02",
            "payment_due": "2026-12-03",
            "check_in_date": "2026-12-02",
            "check_out_date": "2026-12-04",
            "event_date": null,
            "discount_type": "none",
            "discount_value": 0.0,
            "discount_amount": 0.0,
            "tax_enabled": false,
            "tax_rate": 10.0,
            "tax_amount": 0.0,
            "subtotal": 1700000.0,
            "total_amount": 1700000.0,
            "down_payment": 500000.0,
            "balance_due": 1200000.0,
            "status": "{status}",
            "notes": null,
            "bank_name": "Bank BRI",
            "bank_account_name": "Muhammad Syahid Rama",
            "bank_account_number": "0191-0109-2262-508",
            "payment_note": "Transfer",
            "issued_city": "Kuta",
            "signer_name": "Agus Sumardi Wijaya",
            "signer_title": "Manager",
            "signature_mode": "digital",
            "created_by": "admin",
            "created_at": "2026-12-02 10:00:00",
            "updated_at": "2026-12-02 10:00:00",
            "items": [
                {{
                    "id": 10,
                    "invoice_id": {id},
                    "sort_order": 0,
                    "description": "Deluxe Bungalow",
                    "qty": 1.0,
                    "duration": 2.0,
                    "unit_price": 850000.0,
                    "line_total": 1700000.0
                }}
            ]
        }}"#
    )
}

#[test]
fn test_restore_cloud_session_clears_persisted_token_on_401() {
    let temp = TestTempDir::new("restore_401");
    let config_dir = temp.path.join("config");
    let cache_dir = temp.path.join("cache");

    let (base_url, rx, _count, handle) = spawn_mock_server(vec![(
        "401 Unauthorized",
        r#"{"error":"Token kedaluwarsa"}"#.to_string(),
    )]);

    {
        let state =
            AndroidAppState::new(config_dir.clone(), cache_dir.clone()).expect("init state");
        state.save_server_url(&base_url).expect("save server url");
        state
            .save_session_token(Some("stale-token-abc".to_string()))
            .expect("save token");
    }

    // Re-open state from disk as if app restarted.
    let restarted =
        AndroidAppState::new(config_dir.clone(), cache_dir.clone()).expect("restart state");
    assert_eq!(
        commands::get_cloud_config_inner(&restarted).token.as_deref(),
        Some("stale-token-abc")
    );

    let err = commands::restore_cloud_session_inner(&restarted)
        .expect_err("401 restore should fail");
    assert!(err.contains("Token kedaluwarsa"));

    let req = rx.recv().expect("captured /api/auth/me request");
    assert!(req.method_and_path.starts_with("GET /api/auth/me "));
    assert_eq!(
        header_value(&req, "authorization"),
        Some("Bearer stale-token-abc")
    );

    assert_eq!(commands::get_cloud_config_inner(&restarted).token, None);

    // Confirm cloud_config.json on disk also has token cleared.
    let reloaded = AndroidAppState::new(config_dir, cache_dir).expect("reload from disk");
    assert_eq!(reloaded.config().token, None);
    assert_eq!(reloaded.config().server_url, base_url);

    handle.join().expect("mock server thread");
}

#[test]
fn test_cloud_login_caches_settings_and_preview_svg_uses_default_logo_fallback() {
    let temp = TestTempDir::new("login_preview");
    let state =
        AndroidAppState::new(temp.path.join("config"), temp.path.join("cache")).expect("state");

    let health_json = r#"{"ok":true,"service":"anda-invoice-cloud","version":"1.0.0"}"#.to_string();
    let login_json = r#"{"token":"tok-fresh-789","user":{"id":1,"username":"admin","full_name":"Admin Anda","role":"admin","created_at":"2026-12-01 09:00:00","last_login":"2026-12-02 09:00:00"}}"#.to_string();
    let settings_json = sample_settings_json("", false);

    let (base_url, rx, count, handle) = spawn_mock_server(vec![
        ("200 OK", health_json),
        ("200 OK", login_json),
        ("200 OK", settings_json),
    ]);

    let normalized =
        commands::set_cloud_server_url_inner(&state, &format!("{}/", base_url)).expect("set url");
    assert_eq!(normalized, base_url);

    let health = commands::test_cloud_connection_inner(&state, None).expect("health check");
    assert!(health.ok);

    let profile = commands::cloud_login_inner(&state, "admin", "123456").expect("login");
    assert_eq!(
        profile,
        CloudUserProfile {
            id: 1,
            username: "admin".to_string(),
            full_name: "Admin Anda".to_string(),
            role: "admin".to_string(),
            created_at: Some("2026-12-01 09:00:00".to_string()),
            last_login: Some("2026-12-02 09:00:00".to_string()),
        }
    );
    assert_eq!(
        commands::get_cloud_config_inner(&state).token.as_deref(),
        Some("tok-fresh-789")
    );

    let settings = commands::get_invoice_settings_inner(&state).expect("get settings");
    assert!(settings.logo_data_uri.is_empty());
    assert!(state.cached_settings().is_some());

    // Render SVG locally using cached settings (must NOT hit the mock server a 4th time).
    let svg =
        commands::preview_invoice_svg_inner(&state, &sample_preview_input()).expect("preview svg");
    assert!(svg.contains("<svg"));
    assert!(svg.contains("width=\"210mm\" height=\"297mm\""));
    assert!(svg.contains("viewBox=\"0 0 210.00 297.00\""));
    assert!(svg.contains("ANDA BUNGALOWS"));
    assert!(svg.contains("INV/ABR-RM/XII/2026/001"));
    assert!(
        svg.contains(&default_logo_data_uri()),
        "SVG must embed default Anda logo when cloud logo_data_uri is empty"
    );

    assert_eq!(count.load(Ordering::SeqCst), 3);
    let _ = rx.recv().expect("health req");
    let login_req = rx.recv().expect("login req");
    assert!(login_req.method_and_path.starts_with("POST /api/auth/login "));
    let settings_req = rx.recv().expect("settings req");
    assert!(settings_req.method_and_path.starts_with("GET /api/settings "));
    assert_eq!(
        header_value(&settings_req, "authorization"),
        Some("Bearer tok-fresh-789")
    );

    handle.join().expect("mock server thread");
}

#[test]
fn test_upload_invoice_asset_rejects_oversized_and_non_image_locally_without_http() {
    let temp = TestTempDir::new("asset_validation");
    let state =
        AndroidAppState::new(temp.path.join("config"), temp.path.join("cache")).expect("state");

    // Start a listener that must receive ZERO requests during local validation failures.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind listener");
    let addr = listener.local_addr().expect("addr");
    listener
        .set_nonblocking(true)
        .expect("set_nonblocking on listener");

    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop);
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = Arc::clone(&hits);

    let watcher = thread::spawn(move || {
        while !stop_clone.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    hits_clone.fetch_add(1, Ordering::SeqCst);
                    let _ = stream.write_all(
                        b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });

    state
        .save_server_url(&format!("http://{}", addr))
        .expect("save url");
    state
        .save_session_token(Some("tok-admin".to_string()))
        .expect("save token");

    // 1. > 512_000 decoded bytes with valid PNG header -> rejected locally
    let mut oversized = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    oversized.resize(512_001, 0x42);
    let oversized_b64 = BASE64.encode(&oversized);
    let err_size = commands::upload_invoice_asset_inner(&state, "logo", &oversized_b64)
        .expect_err("oversized upload must fail locally");
    assert!(
        err_size.contains("500 KB") || err_size.contains("512.000"),
        "unexpected error: {}",
        err_size
    );

    // 2. Plain text claiming PNG data URI -> rejected locally
    let fake_png_uri = format!(
        "data:image/png;base64,{}",
        BASE64.encode(b"plain text masquerading as PNG")
    );
    let err_magic = commands::upload_invoice_asset_inner(&state, "logo", &fake_png_uri)
        .expect_err("plain text claiming PNG must fail locally");
    assert!(
        err_magic.contains("PNG atau JPEG"),
        "unexpected error: {}",
        err_magic
    );

    stop.store(true, Ordering::SeqCst);
    watcher.join().expect("watcher thread");
    assert_eq!(
        hits.load(Ordering::SeqCst),
        0,
        "local validation errors must send 0 HTTP requests"
    );

    // 3. Valid small PNG DOES call PUT /api/settings/assets/logo and caches updated settings.
    let valid_png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x01, 0x02];
    let valid_b64 = BASE64.encode(&valid_png);
    let updated_uri = format!("data:image/png;base64,{}", valid_b64);
    let (mock_url, rx, _count, handle) = spawn_mock_server(vec![(
        "200 OK",
        sample_settings_json(&updated_uri, true),
    )]);
    state.save_server_url(&mock_url).expect("update url");
    state
        .save_session_token(Some("tok-admin".to_string()))
        .expect("re-save token");

    let updated =
        commands::upload_invoice_asset_inner(&state, "logo", &valid_b64).expect("valid png upload");
    assert!(updated.has_custom_logo);
    assert_eq!(
        state.cached_settings().map(|s| s.has_custom_logo),
        Some(true)
    );

    let req = rx.recv().expect("upload request");
    assert!(req
        .method_and_path
        .starts_with("PUT /api/settings/assets/logo "));
    assert!(req.body.contains("\"mime_type\":\"image/png\""));

    handle.join().expect("mock thread");
}

#[test]
fn test_create_invoice_forwards_payload_and_refuses_offline_without_local_files() {
    let temp = TestTempDir::new("create_invoice");
    let config_dir = temp.path.join("config");
    let cache_dir = temp.path.join("cache");
    let state = AndroidAppState::new(config_dir.clone(), cache_dir.clone()).expect("state");

    let (base_url, rx, _count, handle) = spawn_mock_server(vec![(
        "201 Created",
        sample_invoice_row_json(42, "INV/ABR-RM/XII/2026/001", "dp"),
    )]);

    state.save_server_url(&base_url).expect("save url");
    state
        .save_session_token(Some("tok-staff".to_string()))
        .expect("save token");

    let payload = sample_invoice_input();
    let created = commands::create_invoice_inner(&state, &payload).expect("create invoice");
    assert_eq!(created.id, 42);
    assert_eq!(created.invoice_no, "INV/ABR-RM/XII/2026/001");
    assert_eq!(created.status, "dp");
    assert_eq!(created.total_amount, 1_700_000.0);

    let req = rx.recv().expect("create request");
    assert!(req.method_and_path.starts_with("POST /api/invoices "));
    assert_eq!(header_value(&req, "authorization"), Some("Bearer tok-staff"));
    assert!(req.body.contains("Tamu Lombok"));
    assert!(req.body.contains("Deluxe Bungalow"));

    handle.join().expect("mock thread");

    // Offline refusal: bind & immediately drop a TcpListener to obtain an unreachable local port.
    let closed_listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
    let closed_addr = closed_listener.local_addr().expect("addr");
    drop(closed_listener);

    state
        .save_server_url(&format!("http://{}", closed_addr))
        .expect("save unreachable url");
    state
        .save_session_token(Some("tok-staff".to_string()))
        .expect("save token");

    let offline_err = commands::create_invoice_inner(&state, &payload)
        .expect_err("unreachable server must fail");
    assert!(
        offline_err.contains("Tidak dapat terhubung ke server Cloud")
            || offline_err.contains("Gagal menghubungi server Cloud"),
        "expected Indonesian offline error, got: {}",
        offline_err
    );
    // Token must NOT be cleared on transport error, and no local invoice/PDF files may exist.
    assert_eq!(state.config().token.as_deref(), Some("tok-staff"));
    assert_eq!(
        fs::read_dir(&cache_dir).expect("read cache dir").count(),
        0,
        "offline create_invoice must not write any files into cache_dir"
    );
    let config_entries: Vec<_> = fs::read_dir(&config_dir)
        .expect("read config dir")
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(config_entries, vec!["cloud_config.json".to_string()]);
}

#[test]
fn test_save_and_share_invoice_pdf_fetch_settings_once_and_write_valid_pdf() {
    let temp = TestTempDir::new("pdf_commands");
    let config_dir = temp.path.join("config");
    let cache_dir = temp.path.join("cache");
    let downloads_dir = temp.path.join("downloads");
    let state = AndroidAppState::new(config_dir, cache_dir.clone()).expect("state");

    let (base_url, _rx, count, handle) =
        spawn_mock_server(vec![("200 OK", sample_settings_json("", false))]);
    state.save_server_url(&base_url).expect("save url");
    state
        .save_session_token(Some("tok-pdf".to_string()))
        .expect("save token");

    let preview = sample_preview_input();
    assert!(state.cached_settings().is_none());

    // share_invoice_pdf_inner fetches settings on cache miss and generates temp PDF.
    let (temp_pdf_path, file_name) =
        commands::share_invoice_pdf_inner(&state, &preview).expect("share pdf inner");
    assert_eq!(file_name, "Invoice_INV_ABR-RM_XII_2026_001_PT_Bali_Tour.pdf");
    assert!(temp_pdf_path.starts_with(cache_dir.join("shared_invoices")));
    let share_bytes = fs::read(&temp_pdf_path).expect("read shared temp pdf");
    assert!(share_bytes.starts_with(b"%PDF-"));

    // save_invoice_pdf_to_dir_inner reuses cached settings (still only 1 HTTP request total).
    let saved_path =
        commands::save_invoice_pdf_to_dir_inner(&state, &preview, &downloads_dir)
            .expect("save pdf inner");
    assert_eq!(
        saved_path,
        downloads_dir.join("Invoice_INV_ABR-RM_XII_2026_001_PT_Bali_Tour.pdf")
    );
    let saved_bytes = fs::read(&saved_path).expect("read saved pdf");
    assert!(saved_bytes.starts_with(b"%PDF-"));

    assert_eq!(count.load(Ordering::SeqCst), 1);
    handle.join().expect("mock thread");
}

#[test]
fn test_cloud_crud_commands_and_401_cleanup() {
    let temp = TestTempDir::new("crud_all");
    let state =
        AndroidAppState::new(temp.path.join("config"), temp.path.join("cache")).expect("state");

    let paginated_json = format!(
        r#"{{"items":[{}],"total_count":1,"unpaid_count":0,"dp_count":1,"paid_count":0,"void_count":0,"page":1,"page_size":25,"total_pages":1}}"#,
        sample_invoice_row_json(1, "INV/ABR-RM/XII/2026/001", "dp")
    );
    let detail_json = sample_invoice_row_json(1, "INV/ABR-RM/XII/2026/001", "dp");
    let years_json = r#"{"years":["2026","2025"]}"#.to_string();
    let next_no_json = r#"{"invoice_no":"INV/ABR-RM/XII/2026/002"}"#.to_string();
    let updated_json = sample_invoice_row_json(1, "INV/ABR-RM/XII/2026/001", "dp");
    let void_json = sample_invoice_row_json(1, "INV/ABR-RM/XII/2026/001", "void");
    let hold_row_json = r#"{"id":5,"invoice_type":"room","bill_to":"Tamu Hold","total_amount":500000.0,"payload_json":"{}","created_by":"admin","updated_at":"2026-12-02 11:00:00"}"#.to_string();
    let cat_row_json = r#"{"id":7,"item_type":"room","name":"Deluxe Bungalow","unit_price":850000.0,"updated_at":"2026-12-02 11:00:00"}"#.to_string();
    let bank_row_json = r#"{"id":3,"bank_name":"Bank BRI","account_name":"Anda","account_number":"123456","is_default":true,"updated_at":"2026-12-02 11:00:00"}"#.to_string();
    let user_row_json = r#"{"id":2,"username":"staff2","full_name":"Staff Dua","role":"staff","created_at":"2026-12-02 11:00:00","last_login":null}"#.to_string();

    let (base_url, _rx, _count, handle) = spawn_mock_server(vec![
        ("200 OK", paginated_json),
        ("200 OK", detail_json),
        ("200 OK", years_json),
        ("200 OK", next_no_json),
        ("200 OK", updated_json),
        ("200 OK", void_json),
        ("200 OK", "{}".to_string()),
        ("200 OK", format!("[{}]", hold_row_json)),
        ("201 Created", hold_row_json),
        ("200 OK", "{}".to_string()),
        ("200 OK", format!("[{}]", cat_row_json)),
        ("200 OK", cat_row_json),
        ("200 OK", "{}".to_string()),
        ("200 OK", format!("[{}]", bank_row_json)),
        ("200 OK", bank_row_json),
        ("200 OK", "{}".to_string()),
        ("200 OK", sample_settings_json("", false)),
        ("200 OK", sample_settings_json("", false)),
        ("200 OK", "{}".to_string()),
        ("200 OK", format!("[{}]", user_row_json)),
        ("201 Created", user_row_json),
        ("200 OK", "{}".to_string()),
        ("401 Unauthorized", r#"{"error":"Token dicabut"}"#.to_string()),
    ]);

    state.save_server_url(&base_url).expect("save url");
    state
        .save_session_token(Some("tok-admin".to_string()))
        .expect("save token");

    let list = commands::get_invoices_inner(&state, Some("room"), None, None, None, 1, 25)
        .expect("get_invoices");
    assert_eq!(list.total_count, 1);

    let detail = commands::get_invoice_detail_inner(&state, 1).expect("get_invoice_detail");
    assert_eq!(detail.id, 1);

    let years = commands::get_invoice_years_inner(&state).expect("get_invoice_years");
    assert_eq!(years, vec!["2026".to_string(), "2025".to_string()]);

    let next_no =
        commands::get_next_invoice_no_inner(&state, "room", Some(2026), Some(12)).expect("next no");
    assert_eq!(next_no, "INV/ABR-RM/XII/2026/002");

    let inv_input = sample_invoice_input();
    let updated = commands::update_invoice_inner(&state, 1, &inv_input).expect("update_invoice");
    assert_eq!(updated.id, 1);

    let voided =
        commands::set_invoice_status_inner(&state, 1, "void").expect("set_invoice_status");
    assert_eq!(voided.status, "void");

    commands::delete_invoice_inner(&state, 1).expect("delete_invoice");

    let holds = commands::get_invoice_holds_inner(&state).expect("get_holds");
    assert_eq!(holds.len(), 1);
    let saved_hold = commands::save_invoice_hold_inner(
        &state,
        &InvoiceHoldInput {
            id: None,
            invoice_type: "room".to_string(),
            bill_to: "Tamu Hold".to_string(),
            total_amount: 500_000.0,
            payload_json: "{}".to_string(),
        },
    )
    .expect("save_hold");
    assert_eq!(saved_hold.id, 5);
    commands::delete_invoice_hold_inner(&state, 5).expect("delete_hold");

    let cats = commands::get_invoice_catalog_items_inner(&state, Some("room")).expect("get_cat");
    assert_eq!(cats.len(), 1);
    let saved_cat = commands::save_invoice_catalog_item_inner(
        &state,
        &InvoiceCatalogItemInput {
            id: None,
            item_type: "room".to_string(),
            name: "Deluxe Bungalow".to_string(),
            unit_price: 850_000.0,
        },
    )
    .expect("save_cat");
    assert_eq!(saved_cat.id, 7);
    commands::delete_invoice_catalog_item_inner(&state, 7).expect("delete_cat");

    let banks = commands::get_invoice_bank_accounts_inner(&state).expect("get_banks");
    assert_eq!(banks.len(), 1);
    let saved_bank = commands::save_invoice_bank_account_inner(
        &state,
        &InvoiceBankAccountInput {
            id: None,
            bank_name: "Bank BRI".to_string(),
            account_name: "Anda".to_string(),
            account_number: "123456".to_string(),
            is_default: true,
        },
    )
    .expect("save_bank");
    assert_eq!(saved_bank.id, 3);
    commands::delete_invoice_bank_account_inner(&state, 3).expect("delete_bank");

    let updated_settings = commands::update_invoice_settings_inner(
        &state,
        &UpdateInvoiceSettingsInput {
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
        },
    )
    .expect("update_settings");
    assert_eq!(updated_settings.business_name, "ANDA BUNGALOWS");

    let cleared = commands::clear_invoice_asset_inner(&state, "logo").expect("clear_asset");
    assert!(!cleared.has_custom_logo);

    commands::cloud_change_pin_inner(&state, None, Some("123456"), "654321")
        .expect("change_pin");

    let users = commands::cloud_list_users_inner(&state).expect("list_users");
    assert_eq!(users.len(), 1);
    let new_user = commands::cloud_create_user_inner(
        &state,
        &CreateUserInput {
            username: "staff2".to_string(),
            pin: "1234".to_string(),
            full_name: "Staff Dua".to_string(),
            role: "staff".to_string(),
        },
    )
    .expect("create_user");
    assert_eq!(new_user.username, "staff2");
    commands::cloud_delete_user_inner(&state, 2).expect("delete_user");

    // Final call hits 401 -> token must be wiped immediately.
    let err_401 = commands::get_invoices_inner(&state, None, None, None, None, 1, 25)
        .expect_err("401 must fail");
    assert!(err_401.contains("Token dicabut"));
    assert_eq!(state.config().token, None);

    // Explicit logout works cleanly even when token already cleared.
    commands::cloud_logout_inner(&state).expect("logout");
    assert_eq!(state.config().token, None);
    assert!(state.cached_settings().is_none());

    handle.join().expect("mock thread");
}
