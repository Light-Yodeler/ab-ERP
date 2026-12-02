use serde::{Deserialize, Serialize};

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
