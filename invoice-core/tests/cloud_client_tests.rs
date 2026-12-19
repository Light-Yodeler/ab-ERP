use invoice_core::cloud_client::InvoiceCloudClient;
use invoice_core::models::{
    CloudSettingsResponse, InvoiceHoldInput, InvoiceInput, InvoiceItemInput, InvoicePreviewInput,
    InvoiceRenderData, MigrationPayload,
};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::thread;

#[derive(Debug)]
struct CapturedRequest {
    method_and_path: String,
    headers: Vec<(String, String)>,
    body: String,
}

fn spawn_mock_server(
    responses: Vec<(&'static str, &'static str)>,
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

#[test]
fn test_client_url_validation() {
    assert!(InvoiceCloudClient::new("http://example.com", None).is_err());
    assert!(InvoiceCloudClient::new("http://localhost.evil.com", None).is_err());
    assert!(InvoiceCloudClient::new("", None).is_err());

    let local = InvoiceCloudClient::new("http://127.0.0.1:8787/", None)
        .expect("localhost IPv4 should be allowed");
    assert_eq!(local.base_url(), "http://127.0.0.1:8787");

    let localhost = InvoiceCloudClient::new("http://localhost:8787/", None)
        .expect("localhost hostname should be allowed");
    assert_eq!(localhost.base_url(), "http://localhost:8787");

    let https = InvoiceCloudClient::new("https://invoice-api.example.com/", None)
        .expect("https URL should be allowed");
    assert_eq!(https.base_url(), "https://invoice-api.example.com");
}

#[test]
fn test_login_stores_token_and_attaches_bearer_on_next_no() {
    let login_json = r#"{"token":"jwt-secret-token-123","user":{"id":1,"username":"admin","full_name":"Administrator","role":"admin","created_at":"2026-12-01 10:00:00","last_login":"2026-12-02 09:00:00"}}"#;
    let next_no_json = r#"{"invoice_no":"INV/ABR-RM/XII/2026/007"}"#;

    let (base_url, rx, handle) = spawn_mock_server(vec![
        ("200 OK", login_json),
        ("200 OK", next_no_json),
    ]);

    let mut client = InvoiceCloudClient::new(base_url, None).expect("init client");
    let login_resp = client.login("admin", "123456").expect("login succeeds");
    assert_eq!(login_resp.token, "jwt-secret-token-123");
    assert_eq!(login_resp.user.username, "admin");
    assert_eq!(login_resp.user.role, "admin");

    let next_no = client
        .get_next_invoice_no("room", 2026, 12)
        .expect("next_no succeeds");
    assert_eq!(next_no, "INV/ABR-RM/XII/2026/007");

    let req1 = rx.recv().expect("req1");
    assert!(req1.method_and_path.starts_with("POST /api/auth/login "));
    let login_body: serde_json::Value = serde_json::from_str(&req1.body).expect("valid login JSON");
    assert_eq!(login_body["username"], "admin");
    assert_eq!(login_body["pin"], "123456");

    let req2 = rx.recv().expect("req2");
    assert!(
        req2.method_and_path
            .starts_with("GET /api/invoices/next-no?invoiceType=room&year=2026&month=12 "),
        "unexpected request line: {}",
        req2.method_and_path
    );
    let auth_header = req2
        .headers
        .iter()
        .find(|(k, _)| k == "authorization")
        .map(|(_, v)| v.as_str());
    assert_eq!(auth_header, Some("Bearer jwt-secret-token-123"));

    handle.join().expect("server thread finished");
}

#[test]
fn test_http_409_error_and_unreachable_network_error() {
    let conflict_json = r#"{"error":"Nomor invoice sudah digunakan."}"#;
    let (base_url, _rx, handle) = spawn_mock_server(vec![("409 Conflict", conflict_json)]);

    let client = InvoiceCloudClient::new(base_url, Some("tok-1".to_string())).expect("init client");
    let payload = InvoiceInput {
        invoice_no: Some("INV/ABR-RM/XII/2026/001".to_string()),
        invoice_type: "room".to_string(),
        bill_to: "Tamu Uji".to_string(),
        bill_to_contact: None,
        issue_date: "2026-12-02".to_string(),
        payment_due: "2026-12-03".to_string(),
        check_in_date: Some("2026-12-02".to_string()),
        check_out_date: Some("2026-12-03".to_string()),
        event_date: None,
        discount_type: "none".to_string(),
        discount_value: 0.0,
        tax_enabled: false,
        tax_rate: 10.0,
        down_payment: 0.0,
        settlement_amount: 0.0,
        notes: None,
        signature_mode: None,
        signer_name: None,
        signer_title: None,
        issued_city: None,
        bank_name: None,
        bank_account_name: None,
        bank_account_number: None,
        items: vec![InvoiceItemInput {
            description: "Standard Room".to_string(),
            qty: 1.0,
            duration: Some(1.0),
            unit_price: 500_000.0,
        }],
    };

    let err = client
        .create_invoice(&payload)
        .expect_err("409 should return Err");
    assert_eq!(err, "Nomor invoice sudah digunakan.");
    assert_eq!(client.last_http_status(), Some(409));
    handle.join().expect("server thread finished");

    // Pick an ephemeral port and immediately drop the listener so connection is refused
    let unused_listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    let closed_port = unused_listener.local_addr().expect("addr").port();
    drop(unused_listener);

    let offline_client =
        InvoiceCloudClient::new(format!("http://127.0.0.1:{}", closed_port), None)
            .expect("init offline client");
    let net_err = offline_client
        .health()
        .expect_err("unreachable server should fail");
    let lower = net_err.to_ascii_lowercase();
    assert!(
        lower.contains("terhubung") || lower.contains("koneksi") || lower.contains("menghubungi"),
        "expected Indonesian network error message, got: {}",
        net_err
    );
}

#[test]
fn test_cloud_settings_response_helpers() {
    let settings = CloudSettingsResponse {
        business_name: "ANDA BUNGALOWS".to_string(),
        business_address: "Kuta Lombok".to_string(),
        contact_number: "+62818".to_string(),
        bank_name: "Bank BRI".to_string(),
        bank_account_name: "Owner".to_string(),
        bank_account_number: "12345".to_string(),
        payment_note: "Transfer".to_string(),
        default_tax_rate: 10.0,
        issued_city: "Kuta".to_string(),
        signer_name: "Agus".to_string(),
        signer_title: "Manager".to_string(),
        signature_mode: "digital".to_string(),
        has_custom_logo: true,
        has_custom_signature: false,
        logo_data_uri: "data:image/png;base64,AAAA".to_string(),
        signature_data_uri: None,
    };

    let payload = settings.into_invoice_settings_payload();
    assert_eq!(payload.bank_name, "Bank BRI");
    assert!(payload.has_custom_logo);

    let map = settings.to_settings_map();
    let preview = InvoicePreviewInput {
        invoice_no: Some("INV/ABR-RM/XII/2026/001".to_string()),
        invoice_type: "room".to_string(),
        bill_to: "Guest".to_string(),
        bill_to_contact: None,
        issue_date: "2026-12-02".to_string(),
        payment_due: "2026-12-03".to_string(),
        check_in_date: Some("2026-12-02".to_string()),
        check_out_date: Some("2026-12-03".to_string()),
        event_date: None,
        discount_type: "none".to_string(),
        discount_value: 0.0,
        tax_enabled: false,
        tax_rate: 10.0,
        down_payment: 0.0,
        settlement_amount: 0.0,
        notes: None,
        signature_mode: None,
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
    let render_data = InvoiceRenderData::from_preview_input_with_assets(
        &preview,
        &map,
        settings.logo_data_uri.clone(),
        settings.signature_data_uri.clone(),
    );
    assert_eq!(render_data.business_name, "ANDA BUNGALOWS");
    assert_eq!(render_data.bank_name, "Bank BRI");
}

#[test]
fn test_invoices_holds_assets_and_migration_endpoints() {
    let paginated_json = r#"{"items":[],"total_count":0,"unpaid_count":0,"dp_count":0,"paid_count":0,"void_count":0,"page":2,"page_size":15,"total_pages":0}"#;
    let hold_json = r#"{"id":10,"invoice_type":"room","bill_to":"Tamu Hold","total_amount":100000,"payload_json":"{}","created_by":"admin","updated_at":"2026-12-02 10:00:00"}"#;
    let migration_json = r#"{"inserted":{"users":1,"settings":12,"assets":1,"catalog_items":2,"bank_accounts":1,"sequences":1,"invoices":3,"holds":1},"skipped":{"users":0,"settings":0,"assets":0,"catalog_items":0,"bank_accounts":0,"sequences":0,"invoices":0,"holds":0},"warnings":[]}"#;

    let (base_url, rx, handle) = spawn_mock_server(vec![
        ("200 OK", paginated_json),
        ("200 OK", hold_json),
        ("200 OK", hold_json),
        ("200 OK", migration_json),
    ]);

    let client = InvoiceCloudClient::new(base_url, Some("tok-abc".to_string())).expect("init");

    let page = client
        .get_invoices(Some("room"), Some("unpaid"), Some("2026"), Some("John Doe"), 2, 15)
        .expect("get_invoices");
    assert_eq!(page.page, 2);
    assert_eq!(page.page_size, 15);

    let created_hold = client
        .save_hold(&InvoiceHoldInput {
            id: None,
            invoice_type: "room".to_string(),
            bill_to: "Tamu Hold".to_string(),
            total_amount: 100_000.0,
            payload_json: "{}".to_string(),
        })
        .expect("create hold");
    assert_eq!(created_hold.id, 10);

    let updated_hold = client
        .save_hold(&InvoiceHoldInput {
            id: Some(10),
            invoice_type: "room".to_string(),
            bill_to: "Tamu Hold".to_string(),
            total_amount: 100_000.0,
            payload_json: "{}".to_string(),
        })
        .expect("update hold");
    assert_eq!(updated_hold.id, 10);

    assert!(client
        .upload_asset("invalid_kind", "image/png", "AAAA")
        .is_err());

    let report = client
        .import_migration(&MigrationPayload::default())
        .expect("import_migration");
    assert_eq!(report.inserted.invoices, 3);
    assert!(report.warnings.is_empty());

    let r1 = rx.recv().expect("r1");
    assert!(
        r1.method_and_path.starts_with(
            "GET /api/invoices?page=2&pageSize=15&invoiceType=room&status=unpaid&year=2026&search=John+Doe "
        ),
        "unexpected r1: {}",
        r1.method_and_path
    );
    let r2 = rx.recv().expect("r2");
    assert!(r2.method_and_path.starts_with("POST /api/holds "));
    let r3 = rx.recv().expect("r3");
    assert!(r3.method_and_path.starts_with("PUT /api/holds/10 "));
    let r4 = rx.recv().expect("r4");
    assert!(r4.method_and_path.starts_with("POST /api/migration/import "));

    handle.join().expect("server thread finished");
}

#[test]
fn test_client_refuses_http_redirects() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind redirect server");
    let addr = listener.local_addr().expect("local_addr");
    let server_url = format!("http://{}", addr);

    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept connection");
        let mut reader = BufReader::new(stream.try_clone().expect("clone"));
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).expect("read");
            if line.trim().is_empty() {
                break;
            }
        }
        let body = r#"{"error":"Redirect blocked"}"#;
        let reply = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/steal-token\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(reply.as_bytes()).expect("write");
        stream.flush().expect("flush");
    });

    let client = InvoiceCloudClient::new(server_url, Some("secret-bearer".to_string()))
        .expect("init client");
    let err = client.me().expect_err("302 redirect must not be followed");
    assert!(!err.is_empty());
    assert_eq!(client.last_http_status(), Some(302));

    handle.join().expect("server finished");
}

#[test]
fn test_logout_revokes_token_and_clears_memory() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("addr");
    let server_url = format!("http://{}", addr);

    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut reader = BufReader::new(stream.try_clone().expect("clone"));
        let mut request_line = String::new();
        reader.read_line(&mut request_line).expect("read req line");
        let mut auth_header = String::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).expect("read header");
            if line.to_ascii_lowercase().starts_with("authorization:") {
                auth_header = line.trim().to_string();
            }
            if line.trim().is_empty() {
                break;
            }
        }
        assert!(request_line.starts_with("POST /api/auth/logout "));
        assert_eq!(
            auth_header.to_ascii_lowercase(),
            "authorization: bearer live-token-123"
        );

        let body = r#"{"ok":true}"#;
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(reply.as_bytes()).expect("write");
        stream.flush().expect("flush");
    });

    let mut client = InvoiceCloudClient::new(server_url, Some("live-token-123".to_string()))
        .expect("init client");
    client.logout().expect("logout should succeed");
    assert!(client.token().is_none(), "client token must be cleared on logout");

    handle.join().expect("server finished");
}

#[test]
fn test_export_cloud_backup_sends_bearer_and_deserializes_snapshot() {
    let snapshot_json = r#"{
        "format": "anda-invoice-cloud-backup",
        "version": 1,
        "exported_at": "2026-12-20 00:15:00",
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
            "settings": { "businessName": "Anda Bungalows" },
            "assets": [],
            "catalog_items": [{ "item_type": "room", "name": "Deluxe", "unit_price": 500000.0 }],
            "bank_accounts": [{ "bank_name": "BRI", "account_name": "Anda", "account_number": "001", "is_default": true }],
            "sequences": [{ "invoice_type": "room", "year": 2026, "last_seq": 1 }],
            "invoices": [{
                "invoice_no": "INV/ABR-RM/XII/2026/001",
                "invoice_type": "room",
                "bill_to": "Guest",
                "issue_date": "2026-12-01",
                "payment_due": "2026-12-02",
                "discount_type": "none",
                "discount_value": 0.0,
                "discount_amount": 0.0,
                "tax_enabled": true,
                "tax_rate": 10.0,
                "tax_amount": 50000.0,
                "subtotal": 500000.0,
                "total_amount": 550000.0,
                "down_payment": 100000.0,
                "settlement_amount": 450000.0,
                "balance_due": 0.0,
                "status": "paid",
                "bank_name": "BRI",
                "bank_account_name": "Anda",
                "bank_account_number": "001",
                "payment_note": "",
                "issued_city": "Kuta",
                "signer_name": "Admin",
                "signer_title": "Manager",
                "signature_mode": "digital",
                "items": [{ "description": "Deluxe", "qty": 1.0, "duration": 1.0, "unit_price": 500000.0 }]
            }],
            "holds": []
        }
    }"#;

    let (server_url, rx, handle) = spawn_mock_server(vec![("200 OK", snapshot_json)]);
    let client = InvoiceCloudClient::new(server_url, Some("backup-tok".to_string()))
        .expect("init client");
    let snap = client
        .export_cloud_backup()
        .expect("export_cloud_backup should succeed");

    let req = rx.recv().expect("captured request");
    assert!(req.method_and_path.starts_with("GET /api/migration/export "));
    assert!(req
        .headers
        .iter()
        .any(|(k, v)| k == "authorization" && v == "Bearer backup-tok"));

    assert_eq!(snap.format, "anda-invoice-cloud-backup");
    assert_eq!(snap.version, 1);
    assert_eq!(snap.counts.invoices, 1);
    assert_eq!(snap.data.invoices.len(), 1);
    assert_eq!(snap.data.invoices[0].settlement_amount, 450_000.0);
    assert!(snap.data.users.is_empty());

    handle.join().expect("server finished");
}
