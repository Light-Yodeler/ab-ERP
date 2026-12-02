CREATE TABLE IF NOT EXISTS users (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL UNIQUE COLLATE NOCASE,
    pin_hash TEXT NOT NULL,
    salt TEXT NOT NULL,
    full_name TEXT NOT NULL,
    role TEXT NOT NULL CHECK(role IN ('admin', 'staff')),
    token_version INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (datetime('now', '+8 hours')),
    last_login TEXT
);

CREATE TABLE IF NOT EXISTS invoice_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS invoice_assets (
    asset_key TEXT PRIMARY KEY CHECK(asset_key IN ('logo', 'signature')),
    mime_type TEXT NOT NULL,
    data_base64 TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now', '+8 hours'))
);

CREATE TABLE IF NOT EXISTS invoices (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    invoice_no TEXT NOT NULL UNIQUE COLLATE NOCASE,
    invoice_type TEXT NOT NULL CHECK(invoice_type IN ('room', 'restaurant')),
    bill_to TEXT NOT NULL,
    bill_to_contact TEXT,
    issue_date TEXT NOT NULL,
    payment_due TEXT NOT NULL,
    check_in_date TEXT,
    check_out_date TEXT,
    event_date TEXT,
    discount_type TEXT NOT NULL DEFAULT 'none' CHECK(discount_type IN ('none', 'percent', 'amount')),
    discount_value REAL NOT NULL DEFAULT 0,
    discount_amount REAL NOT NULL DEFAULT 0,
    tax_enabled INTEGER NOT NULL DEFAULT 0,
    tax_rate REAL NOT NULL DEFAULT 10.0,
    tax_amount REAL NOT NULL DEFAULT 0,
    subtotal REAL NOT NULL DEFAULT 0,
    total_amount REAL NOT NULL DEFAULT 0,
    down_payment REAL NOT NULL DEFAULT 0,
    balance_due REAL NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'unpaid' CHECK(status IN ('unpaid', 'dp', 'paid', 'void')),
    notes TEXT,
    bank_name TEXT NOT NULL DEFAULT 'Bank BRI',
    bank_account_name TEXT NOT NULL DEFAULT 'Muhammad Syahid Rama',
    bank_account_number TEXT NOT NULL DEFAULT '0191-0109-2262-508',
    payment_note TEXT NOT NULL DEFAULT '',
    issued_city TEXT NOT NULL DEFAULT 'Kuta',
    signer_name TEXT NOT NULL DEFAULT 'Agus Sumardi Wijaya',
    signer_title TEXT NOT NULL DEFAULT 'Manager',
    signature_mode TEXT NOT NULL DEFAULT 'digital' CHECK(signature_mode IN ('digital', 'wet', 'none')),
    created_by TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now', '+8 hours')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now', '+8 hours'))
);

CREATE INDEX IF NOT EXISTS idx_inv_issue_date ON invoices(issue_date);
CREATE INDEX IF NOT EXISTS idx_inv_type ON invoices(invoice_type);
CREATE INDEX IF NOT EXISTS idx_inv_status ON invoices(status);
CREATE INDEX IF NOT EXISTS idx_inv_bill_to ON invoices(bill_to);

CREATE TABLE IF NOT EXISTS invoice_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    invoice_id INTEGER NOT NULL REFERENCES invoices(id) ON DELETE CASCADE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    description TEXT NOT NULL,
    qty REAL NOT NULL DEFAULT 1,
    duration REAL,
    unit_price REAL NOT NULL DEFAULT 0,
    line_total REAL NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_inv_items_invoice ON invoice_items(invoice_id, sort_order);

CREATE TABLE IF NOT EXISTS invoice_sequences (
    invoice_type TEXT NOT NULL,
    year INTEGER NOT NULL,
    last_seq INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (invoice_type, year)
);

CREATE TABLE IF NOT EXISTS invoice_holds (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    invoice_type TEXT NOT NULL CHECK(invoice_type IN ('room', 'restaurant')),
    bill_to TEXT NOT NULL DEFAULT '',
    total_amount REAL NOT NULL DEFAULT 0,
    payload_json TEXT NOT NULL,
    created_by TEXT,
    updated_at TEXT NOT NULL DEFAULT (datetime('now', '+8 hours'))
);

CREATE TABLE IF NOT EXISTS invoice_catalog_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    item_type TEXT NOT NULL CHECK(item_type IN ('room', 'restaurant')),
    name TEXT NOT NULL,
    unit_price REAL NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now', '+8 hours')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now', '+8 hours')),
    UNIQUE(item_type, name COLLATE NOCASE)
);

CREATE TABLE IF NOT EXISTS invoice_bank_accounts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    bank_name TEXT NOT NULL,
    account_name TEXT NOT NULL,
    account_number TEXT NOT NULL,
    is_default INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now', '+8 hours')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now', '+8 hours')),
    UNIQUE(bank_name COLLATE NOCASE, account_number COLLATE NOCASE)
);
