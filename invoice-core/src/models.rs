use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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
    #[serde(default)]
    pub settlement_amount: f64,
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
    #[serde(default)]
    pub settlement_amount: f64,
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
    #[serde(default)]
    pub settlement_amount: f64,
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
    pub settlement_amount: f64,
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
    pub settlement_amount: f64,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudHealthResponse {
    pub ok: bool,
    pub service: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CloudUserProfile {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub role: String,
    pub created_at: Option<String>,
    pub last_login: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginResponse {
    pub token: String,
    pub user: CloudUserProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateUserInput {
    pub username: String,
    pub pin: String,
    pub full_name: String,
    pub role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangePinInput {
    pub target_user_id: Option<i64>,
    pub current_pin: Option<String>,
    pub new_pin: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudSettingsResponse {
    pub business_name: String,
    pub business_address: String,
    pub contact_number: String,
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

impl CloudSettingsResponse {
    /// Converts cloud settings into the desktop/renderer `InvoiceSettingsPayload`.
    pub fn into_invoice_settings_payload(&self) -> InvoiceSettingsPayload {
        InvoiceSettingsPayload {
            bank_name: self.bank_name.clone(),
            bank_account_name: self.bank_account_name.clone(),
            bank_account_number: self.bank_account_number.clone(),
            payment_note: self.payment_note.clone(),
            default_tax_rate: self.default_tax_rate,
            issued_city: self.issued_city.clone(),
            signer_name: self.signer_name.clone(),
            signer_title: self.signer_title.clone(),
            signature_mode: self.signature_mode.clone(),
            has_custom_logo: self.has_custom_logo,
            has_custom_signature: self.has_custom_signature,
            logo_data_uri: self.logo_data_uri.clone(),
            signature_data_uri: self.signature_data_uri.clone(),
        }
    }

    /// Exports cloud business and invoice settings as a key-value map for `InvoiceRenderData`.
    pub fn to_settings_map(&self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        map.insert("businessName".to_string(), self.business_name.clone());
        map.insert("businessAddress".to_string(), self.business_address.clone());
        map.insert("contactNumber".to_string(), self.contact_number.clone());
        map.insert("invBankName".to_string(), self.bank_name.clone());
        map.insert(
            "invBankAccountName".to_string(),
            self.bank_account_name.clone(),
        );
        map.insert(
            "invBankAccountNumber".to_string(),
            self.bank_account_number.clone(),
        );
        map.insert("invPaymentNote".to_string(), self.payment_note.clone());
        map.insert(
            "invDefaultTaxRate".to_string(),
            format!("{}", self.default_tax_rate),
        );
        map.insert("invIssuedCity".to_string(), self.issued_city.clone());
        map.insert("invSignerName".to_string(), self.signer_name.clone());
        map.insert("invSignerTitle".to_string(), self.signer_title.clone());
        map.insert("invSignatureMode".to_string(), self.signature_mode.clone());
        map
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInvoiceSettingsInput {
    pub business_name: String,
    pub business_address: String,
    pub contact_number: String,
    pub bank_name: String,
    pub bank_account_name: String,
    pub bank_account_number: String,
    pub payment_note: String,
    pub default_tax_rate: f64,
    pub issued_city: String,
    pub signer_name: String,
    pub signer_title: String,
    pub signature_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationUserRow {
    pub username: String,
    pub pin_hash: String,
    pub salt: String,
    pub full_name: String,
    pub role: String,
    pub created_at: Option<String>,
    pub last_login: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationSequenceRow {
    pub invoice_type: String,
    pub year: i32,
    pub last_seq: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationAssetRow {
    pub asset_key: String,
    pub mime_type: String,
    pub data_base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationInvoiceRow {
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
    #[serde(default)]
    pub settlement_amount: f64,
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
    pub items: Vec<InvoiceItemInput>,
}

impl From<InvoiceRow> for MigrationInvoiceRow {
    fn from(row: InvoiceRow) -> Self {
        Self {
            invoice_no: row.invoice_no,
            invoice_type: row.invoice_type,
            bill_to: row.bill_to,
            bill_to_contact: row.bill_to_contact,
            issue_date: row.issue_date,
            payment_due: row.payment_due,
            check_in_date: row.check_in_date,
            check_out_date: row.check_out_date,
            event_date: row.event_date,
            discount_type: row.discount_type,
            discount_value: row.discount_value,
            discount_amount: row.discount_amount,
            tax_enabled: row.tax_enabled,
            tax_rate: row.tax_rate,
            tax_amount: row.tax_amount,
            subtotal: row.subtotal,
            total_amount: row.total_amount,
            down_payment: row.down_payment,
            settlement_amount: row.settlement_amount,
            balance_due: row.balance_due,
            status: row.status,
            notes: row.notes,
            bank_name: row.bank_name,
            bank_account_name: row.bank_account_name,
            bank_account_number: row.bank_account_number,
            payment_note: row.payment_note,
            issued_city: row.issued_city,
            signer_name: row.signer_name,
            signer_title: row.signer_title,
            signature_mode: row.signature_mode,
            created_by: row.created_by,
            created_at: row.created_at,
            updated_at: row.updated_at,
            items: row
                .items
                .into_iter()
                .map(|it| InvoiceItemInput {
                    description: it.description,
                    qty: it.qty,
                    duration: it.duration,
                    unit_price: it.unit_price,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationHoldRow {
    pub invoice_type: String,
    pub bill_to: String,
    pub total_amount: f64,
    pub payload_json: String,
    pub created_by: Option<String>,
    pub updated_at: Option<String>,
}

impl From<InvoiceHoldRow> for MigrationHoldRow {
    fn from(row: InvoiceHoldRow) -> Self {
        Self {
            invoice_type: row.invoice_type,
            bill_to: row.bill_to,
            total_amount: row.total_amount,
            payload_json: row.payload_json,
            created_by: row.created_by,
            updated_at: row.updated_at,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MigrationPayload {
    #[serde(default)]
    pub users: Vec<MigrationUserRow>,
    #[serde(default)]
    pub settings: HashMap<String, String>,
    #[serde(default)]
    pub assets: Vec<MigrationAssetRow>,
    #[serde(default)]
    pub catalog_items: Vec<InvoiceCatalogItemInput>,
    #[serde(default)]
    pub bank_accounts: Vec<InvoiceBankAccountInput>,
    #[serde(default)]
    pub sequences: Vec<MigrationSequenceRow>,
    #[serde(default)]
    pub invoices: Vec<MigrationInvoiceRow>,
    #[serde(default)]
    pub holds: Vec<MigrationHoldRow>,
    #[serde(default)]
    pub overwrite_settings: bool,
    #[serde(default)]
    pub overwrite_assets: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MigrationCounts {
    #[serde(default)]
    pub users: usize,
    #[serde(default)]
    pub settings: usize,
    #[serde(default)]
    pub assets: usize,
    #[serde(default)]
    pub catalog_items: usize,
    #[serde(default)]
    pub bank_accounts: usize,
    #[serde(default)]
    pub sequences: usize,
    #[serde(default)]
    pub invoices: usize,
    #[serde(default)]
    pub holds: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MigrationReport {
    pub inserted: MigrationCounts,
    pub skipped: MigrationCounts,
    #[serde(default)]
    pub warnings: Vec<String>,
}

pub const CLOUD_BACKUP_FORMAT: &str = "anda-invoice-cloud-backup";
pub const CLOUD_BACKUP_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CloudBackupCounts {
    #[serde(default)]
    pub settings: usize,
    #[serde(default)]
    pub assets: usize,
    #[serde(default)]
    pub catalog_items: usize,
    #[serde(default)]
    pub bank_accounts: usize,
    #[serde(default)]
    pub sequences: usize,
    #[serde(default)]
    pub invoices: usize,
    #[serde(default)]
    pub holds: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudBackupSnapshot {
    pub format: String,
    pub version: u32,
    pub exported_at: String,
    pub exported_by: String,
    #[serde(default)]
    pub counts: CloudBackupCounts,
    pub data: MigrationPayload,
}
