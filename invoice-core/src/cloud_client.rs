use crate::models::{
    ChangePinInput, CloudBackupSnapshot, CloudHealthResponse, CloudSettingsResponse,
    CloudUserProfile, CreateUserInput, InvoiceBankAccountInput, InvoiceBankAccountRow,
    InvoiceCatalogItemInput, InvoiceCatalogItemRow, InvoiceHoldInput, InvoiceHoldRow, InvoiceInput,
    InvoiceRow, LoginResponse, MigrationPayload, MigrationReport, PaginatedInvoices,
    UpdateInvoiceSettingsInput,
};
use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::Method;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::Arc;
use std::time::Duration;

const DEFAULT_TIMEOUT_SECS: u64 = 20;

#[derive(Deserialize)]
struct ApiErrorBody {
    error: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum NextInvoiceNoResponse {
    Snake { invoice_no: String },
    Camel {
        #[serde(rename = "invoiceNo")]
        invoice_no: String,
    },
    Plain(String),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum InvoiceYearsResponse {
    List(Vec<String>),
    Wrapped { years: Vec<String> },
}

#[derive(Serialize)]
struct LoginRequest<'a> {
    username: &'a str,
    pin: &'a str,
}

#[derive(Serialize)]
struct SetStatusRequest<'a> {
    status: &'a str,
}

#[derive(Serialize)]
struct UploadAssetRequest<'a> {
    mime_type: &'a str,
    data_base64: &'a str,
}

/// Synchronous `rustls`-backed HTTP client for the `invoice-cloud` REST JSON API.
#[derive(Debug, Clone)]
pub struct InvoiceCloudClient {
    client: Client,
    base_url: String,
    token: Option<String>,
    last_status: Arc<AtomicU16>,
}

impl InvoiceCloudClient {
    /// Creates a new cloud API client, normalizing trailing slashes and enforcing HTTPS for non-local URLs.
    pub fn new(base_url: impl Into<String>, token: Option<String>) -> Result<Self, String> {
        let normalized_url = validate_and_normalize_base_url(&base_url.into())?;
        let client = Client::builder()
            .timeout(Duration::from_secs(DEFAULT_TIMEOUT_SECS))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| format!("Gagal menginisialisasi klien HTTP Cloud: {}", e))?;

        Ok(Self {
            client,
            base_url: normalized_url,
            token: normalize_token(token),
            last_status: Arc::new(AtomicU16::new(0)),
        })
    }

    /// Returns the HTTP status code of the most recent server response, or `None` if no response was received.
    pub fn last_http_status(&self) -> Option<u16> {
        let code = self.last_status.load(Ordering::SeqCst);
        if code == 0 {
            None
        } else {
            Some(code)
        }
    }

    /// Updates or clears the Bearer session token used for authenticated requests.
    pub fn set_token(&mut self, token: Option<String>) {
        self.token = normalize_token(token);
    }

    /// Returns the currently stored Bearer session token, if any.
    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    /// Returns the normalized base URL of the cloud server.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Checks worker and D1 database health (`GET /api/health`).
    pub fn health(&self) -> Result<CloudHealthResponse, String> {
        let req = self.request(Method::GET, "/api/health");
        self.send_json(req)
    }

    /// Authenticates against `POST /api/auth/login` and stores the returned Bearer token.
    pub fn login(&mut self, username: &str, pin: &str) -> Result<LoginResponse, String> {
        let body = LoginRequest { username, pin };
        let req = self.request(Method::POST, "/api/auth/login").json(&body);
        let resp: LoginResponse = self.send_json(req)?;
        self.token = normalize_token(Some(resp.token.clone()));
        Ok(resp)
    }

    /// Revokes the active session server-side (`POST /api/auth/logout`) and clears the local token.
    pub fn logout(&mut self) -> Result<(), String> {
        let req = self
            .request(Method::POST, "/api/auth/logout")
            .timeout(Duration::from_secs(3));
        let res = self.send_empty(req);
        self.token = None;
        res
    }

    /// Fetches the active authenticated user's profile (`GET /api/auth/me`).
    pub fn me(&self) -> Result<CloudUserProfile, String> {
        let req = self.request(Method::GET, "/api/auth/me");
        self.send_json(req)
    }

    /// Changes the current user's PIN or, as admin, another user's PIN (`PUT /api/auth/change-pin`).
    pub fn change_pin(
        &self,
        target_user_id: Option<i64>,
        current_pin: Option<&str>,
        new_pin: &str,
    ) -> Result<(), String> {
        let payload = ChangePinInput {
            target_user_id,
            current_pin: current_pin.map(str::to_string),
            new_pin: new_pin.to_string(),
        };
        let req = self
            .request(Method::PUT, "/api/auth/change-pin")
            .json(&payload);
        self.send_empty(req)
    }

    /// Lists all cloud user accounts (`GET /api/auth/users`, admin only).
    pub fn list_users(&self) -> Result<Vec<CloudUserProfile>, String> {
        let req = self.request(Method::GET, "/api/auth/users");
        self.send_json(req)
    }

    /// Creates a new cloud user account (`POST /api/auth/users`, admin only).
    pub fn create_user(&self, input: &CreateUserInput) -> Result<CloudUserProfile, String> {
        let req = self.request(Method::POST, "/api/auth/users").json(input);
        self.send_json(req)
    }

    /// Deletes a cloud user account (`DELETE /api/auth/users/:id`, admin only).
    pub fn delete_user(&self, id: i64) -> Result<(), String> {
        let req = self.request(Method::DELETE, &format!("/api/auth/users/{}", id));
        self.send_empty(req)
    }

    /// Lists paginated invoices with optional filters (`GET /api/invoices`).
    pub fn get_invoices(
        &self,
        invoice_type: Option<&str>,
        status: Option<&str>,
        year: Option<&str>,
        search: Option<&str>,
        page: usize,
        page_size: usize,
    ) -> Result<PaginatedInvoices, String> {
        let mut query: Vec<(&str, String)> = vec![
            ("page", page.to_string()),
            ("pageSize", page_size.to_string()),
        ];
        if let Some(val) = non_empty(invoice_type) {
            query.push(("invoiceType", val.to_string()));
        }
        if let Some(val) = non_empty(status) {
            query.push(("status", val.to_string()));
        }
        if let Some(val) = non_empty(year) {
            query.push(("year", val.to_string()));
        }
        if let Some(val) = non_empty(search) {
            query.push(("search", val.to_string()));
        }
        let req = self.request(Method::GET, "/api/invoices").query(&query);
        self.send_json(req)
    }

    /// Fetches a single invoice and its line items (`GET /api/invoices/:id`).
    pub fn get_invoice_detail(&self, id: i64) -> Result<InvoiceRow, String> {
        let req = self.request(Method::GET, &format!("/api/invoices/{}", id));
        self.send_json(req)
    }

    /// Lists unique invoice issue years in descending order (`GET /api/invoices/years`).
    pub fn get_invoice_years(&self) -> Result<Vec<String>, String> {
        let req = self.request(Method::GET, "/api/invoices/years");
        let parsed: InvoiceYearsResponse = self.send_json(req)?;
        Ok(match parsed {
            InvoiceYearsResponse::List(years) => years,
            InvoiceYearsResponse::Wrapped { years } => years,
        })
    }

    /// Previews the next sequential invoice number (`GET /api/invoices/next-no`).
    pub fn get_next_invoice_no(
        &self,
        invoice_type: &str,
        year: i32,
        month: u32,
    ) -> Result<String, String> {
        let query = [
            ("invoiceType", invoice_type.to_string()),
            ("year", year.to_string()),
            ("month", month.to_string()),
        ];
        let req = self
            .request(Method::GET, "/api/invoices/next-no")
            .query(&query);
        let parsed: NextInvoiceNoResponse = self.send_json(req)?;
        Ok(match parsed {
            NextInvoiceNoResponse::Snake { invoice_no } => invoice_no,
            NextInvoiceNoResponse::Camel { invoice_no } => invoice_no,
            NextInvoiceNoResponse::Plain(invoice_no) => invoice_no,
        })
    }

    /// Creates a new invoice in the cloud (`POST /api/invoices`).
    pub fn create_invoice(&self, payload: &InvoiceInput) -> Result<InvoiceRow, String> {
        let req = self.request(Method::POST, "/api/invoices").json(payload);
        self.send_json(req)
    }

    /// Updates an existing non-void invoice (`PUT /api/invoices/:id`).
    pub fn update_invoice(&self, id: i64, payload: &InvoiceInput) -> Result<InvoiceRow, String> {
        let req = self
            .request(Method::PUT, &format!("/api/invoices/{}", id))
            .json(payload);
        self.send_json(req)
    }

    /// Sets invoice status (`void` or `activate`) via `PATCH /api/invoices/:id/status` (admin only).
    pub fn set_invoice_status(&self, id: i64, status: &str) -> Result<InvoiceRow, String> {
        let req = self
            .request(Method::PATCH, &format!("/api/invoices/{}/status", id))
            .json(&SetStatusRequest { status });
        self.send_json(req)
    }

    /// Permanently deletes an invoice (`DELETE /api/invoices/:id`, admin only).
    pub fn delete_invoice(&self, id: i64) -> Result<(), String> {
        let req = self.request(Method::DELETE, &format!("/api/invoices/{}", id));
        self.send_empty(req)
    }

    /// Lists all held invoice drafts (`GET /api/holds`).
    pub fn get_holds(&self) -> Result<Vec<InvoiceHoldRow>, String> {
        let req = self.request(Method::GET, "/api/holds");
        self.send_json(req)
    }

    /// Creates (`POST /api/holds`) or updates (`PUT /api/holds/:id`) a held invoice draft.
    pub fn save_hold(&self, payload: &InvoiceHoldInput) -> Result<InvoiceHoldRow, String> {
        let req = match payload.id {
            Some(id) => self
                .request(Method::PUT, &format!("/api/holds/{}", id))
                .json(payload),
            None => self.request(Method::POST, "/api/holds").json(payload),
        };
        self.send_json(req)
    }

    /// Deletes a held invoice draft (`DELETE /api/holds/:id`).
    pub fn delete_hold(&self, id: i64) -> Result<(), String> {
        let req = self.request(Method::DELETE, &format!("/api/holds/{}", id));
        self.send_empty(req)
    }

    /// Lists invoice catalog items (`GET /api/catalog`).
    pub fn get_catalog(
        &self,
        item_type: Option<&str>,
    ) -> Result<Vec<InvoiceCatalogItemRow>, String> {
        let mut req = self.request(Method::GET, "/api/catalog");
        if let Some(val) = non_empty(item_type) {
            req = req.query(&[("itemType", val)]);
        }
        self.send_json(req)
    }

    /// Creates or updates a catalog item (`POST /api/catalog`).
    pub fn save_catalog_item(
        &self,
        payload: &InvoiceCatalogItemInput,
    ) -> Result<InvoiceCatalogItemRow, String> {
        let req = self.request(Method::POST, "/api/catalog").json(payload);
        self.send_json(req)
    }

    /// Deletes a catalog item (`DELETE /api/catalog/:id`).
    pub fn delete_catalog_item(&self, id: i64) -> Result<(), String> {
        let req = self.request(Method::DELETE, &format!("/api/catalog/{}", id));
        self.send_empty(req)
    }

    /// Lists saved invoice bank accounts (`GET /api/banks`).
    pub fn get_banks(&self) -> Result<Vec<InvoiceBankAccountRow>, String> {
        let req = self.request(Method::GET, "/api/banks");
        self.send_json(req)
    }

    /// Creates or updates a bank account (`POST /api/banks`).
    pub fn save_bank(
        &self,
        payload: &InvoiceBankAccountInput,
    ) -> Result<InvoiceBankAccountRow, String> {
        let req = self.request(Method::POST, "/api/banks").json(payload);
        self.send_json(req)
    }

    /// Deletes a bank account (`DELETE /api/banks/:id`).
    pub fn delete_bank(&self, id: i64) -> Result<(), String> {
        let req = self.request(Method::DELETE, &format!("/api/banks/{}", id));
        self.send_empty(req)
    }

    /// Fetches cloud invoice settings, business profile, and asset data URIs (`GET /api/settings`).
    pub fn get_settings(&self) -> Result<CloudSettingsResponse, String> {
        let req = self.request(Method::GET, "/api/settings");
        self.send_json(req)
    }

    /// Updates cloud invoice settings and business profile (`PUT /api/settings`, admin only).
    pub fn update_settings(
        &self,
        payload: &UpdateInvoiceSettingsInput,
    ) -> Result<CloudSettingsResponse, String> {
        let req = self.request(Method::PUT, "/api/settings").json(payload);
        self.send_json(req)
    }

    /// Uploads a custom `logo` or `signature` PNG/JPEG asset (`PUT /api/settings/assets/:kind`, admin only).
    pub fn upload_asset(
        &self,
        kind: &str,
        mime_type: &str,
        data_base64: &str,
    ) -> Result<CloudSettingsResponse, String> {
        let clean_kind = validate_asset_kind(kind)?;
        let req = self
            .request(Method::PUT, &format!("/api/settings/assets/{}", clean_kind))
            .json(&UploadAssetRequest {
                mime_type,
                data_base64,
            });
        self.send_json(req)
    }

    /// Removes a custom `logo` or `signature` asset (`DELETE /api/settings/assets/:kind`, admin only).
    pub fn delete_asset(&self, kind: &str) -> Result<CloudSettingsResponse, String> {
        let clean_kind = validate_asset_kind(kind)?;
        let req = self.request(
            Method::DELETE,
            &format!("/api/settings/assets/{}", clean_kind),
        );
        self.send_json(req)
    }

    /// Imports an idempotent local desktop snapshot into D1 (`POST /api/migration/import`, admin only).
    pub fn import_migration(&self, payload: &MigrationPayload) -> Result<MigrationReport, String> {
        let req = self
            .request(Method::POST, "/api/migration/import")
            .json(payload);
        self.send_json(req)
    }

    /// Exports a full Cloud backup snapshot without user credentials (`GET /api/migration/export`, admin only).
    pub fn export_cloud_backup(&self) -> Result<CloudBackupSnapshot, String> {
        let req = self.request(Method::GET, "/api/migration/export");
        self.send_json(req)
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let url = format!("{}{}", self.base_url, path);
        let mut builder = self.client.request(method, url);
        if let Some(tok) = &self.token {
            builder = builder.bearer_auth(tok);
        }
        builder
    }

    fn execute(&self, req: RequestBuilder) -> Result<Response, String> {
        self.last_status.store(0, Ordering::SeqCst);
        let resp = req.send().map_err(translate_transport_error)?;
        let status = resp.status();
        self.last_status.store(status.as_u16(), Ordering::SeqCst);
        if status.is_success() {
            return Ok(resp);
        }

        let body = resp.text().unwrap_or_default();
        if let Ok(parsed) = serde_json::from_str::<ApiErrorBody>(&body) {
            if let Some(msg) = parsed.error.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                return Err(msg);
            }
        }

        let fallback = match status.as_u16() {
            401 => "Sesi Cloud tidak valid atau sudah kedaluwarsa. Silakan login ulang.".to_string(),
            403 => "Anda tidak memiliki izin untuk melakukan tindakan ini.".to_string(),
            404 => "Data atau endpoint Cloud tidak ditemukan.".to_string(),
            413 => "Ukuran berkas melebihi batas maksimum server (500 KB).".to_string(),
            code => format!("Server Cloud mengembalikan galat HTTP {}.", code),
        };
        Err(fallback)
    }

    fn send_json<T: DeserializeOwned>(&self, req: RequestBuilder) -> Result<T, String> {
        let resp = self.execute(req)?;
        let text = resp
            .text()
            .map_err(|e| format!("Gagal membaca respons server Cloud: {}", e))?;
        serde_json::from_str::<T>(&text)
            .map_err(|e| format!("Format respons server Cloud tidak valid: {}", e))
    }

    fn send_empty(&self, req: RequestBuilder) -> Result<(), String> {
        let _ = self.execute(req)?;
        Ok(())
    }
}

fn normalize_token(token: Option<String>) -> Option<String> {
    token
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

fn non_empty(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|s| !s.is_empty())
}

fn validate_asset_kind(kind: &str) -> Result<&'static str, String> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "logo" => Ok("logo"),
        "signature" => Ok("signature"),
        _ => Err("Jenis aset harus 'logo' atau 'signature'.".to_string()),
    }
}

fn validate_and_normalize_base_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("URL server Cloud tidak boleh kosong.".to_string());
    }

    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|_| "Format URL server Cloud tidak valid.".to_string())?;

    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URL server Cloud tidak boleh memuat kredensial.".to_string());
    }

    let host = parsed
        .host_str()
        .ok_or_else(|| "URL server Cloud harus memiliki nama host.".to_string())?;

    let is_allowed = match parsed.scheme() {
        "https" => true,
        "http" => matches!(host, "localhost" | "127.0.0.1" | "[::1]" | "::1"),
        _ => false,
    };

    if !is_allowed {
        return Err(
            "URL server Cloud harus menggunakan HTTPS (kecuali localhost/127.0.0.1 untuk pengujian lokal)."
                .to_string(),
        );
    }

    Ok(trimmed.to_string())
}

fn translate_transport_error(err: reqwest::Error) -> String {
    if err.is_timeout() {
        "Koneksi ke server Cloud habis waktu (timeout). Periksa koneksi internet Anda.".to_string()
    } else if err.is_connect() {
        "Tidak dapat terhubung ke server Cloud. Pastikan koneksi internet aktif dan URL server benar."
            .to_string()
    } else {
        format!("Gagal menghubungi server Cloud: {}", err)
    }
}
