ALTER TABLE invoices ADD COLUMN settlement_amount REAL NOT NULL DEFAULT 0;

UPDATE invoices
SET settlement_amount = down_payment, down_payment = 0
WHERE status = 'paid' AND total_amount > 0 AND down_payment >= total_amount AND settlement_amount = 0;
