use std::fs;
use std::path::Path;

pub use invoice_core::calculator::*;
pub use invoice_core::models::*;
pub use invoice_core::renderer::*;

/// Writes a vector PDF invoice file to `dest_path`.
pub fn export_invoice_pdf(data: &InvoiceRenderData, dest_path: &Path) -> Result<(), String> {
    let bytes = render_invoice_pdf_bytes(data)?;
    fs::write(dest_path, bytes)
        .map_err(|e| format!("Gagal menyimpan berkas PDF invoice: {}", e))
}
