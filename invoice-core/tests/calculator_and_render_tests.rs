use invoice_core::calculator::{
    compute_invoice_totals, format_invoice_no, parse_seq_and_year_from_invoice_no,
};
use invoice_core::models::{
    InvoiceInput, InvoiceItemInput, InvoicePreviewInput, InvoiceRenderData,
};
use invoice_core::renderer::{default_logo_data_uri, render_invoice_pdf_bytes, render_invoice_svg};
use std::collections::HashMap;

#[test]
fn test_invoice_numbering_and_legacy_parsing() {
    assert_eq!(
        format_invoice_no("room", 12, 2026, 7),
        "INV/ABR-RM/XII/2026/007"
    );
    assert_eq!(
        format_invoice_no("restaurant", 1, 2026, 12),
        "INV/ABR-RST/I/2026/012"
    );
    assert_eq!(
        parse_seq_and_year_from_invoice_no("INV/KMR/XII/2026/005", "room"),
        Some((5, 2026))
    );
    assert_eq!(
        parse_seq_and_year_from_invoice_no("INV/ABR-RST/V/2026/011", "restaurant"),
        Some((11, 2026))
    );
}

#[test]
fn test_compute_invoice_totals_room_and_restaurant() {
    let room_input = InvoiceInput {
        invoice_no: None,
        invoice_type: "room".to_string(),
        bill_to: "Lombok Paradise".to_string(),
        bill_to_contact: Some("+62 812-3456-7890".to_string()),
        issue_date: "2026-12-01".to_string(),
        payment_due: "2026-12-02".to_string(),
        check_in_date: Some("2026-12-02".to_string()),
        check_out_date: Some("2026-12-04".to_string()),
        event_date: None,
        discount_type: "percent".to_string(),
        discount_value: 10.0,
        tax_enabled: false,
        tax_rate: 10.0,
        down_payment: 500_000.0,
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
            description: "Deluxe Double".to_string(),
            qty: 1.0,
            duration: Some(2.0),
            unit_price: 850_000.0,
        }],
    };
    let room_computed = compute_invoice_totals(&room_input).expect("room compute failed");
    assert_eq!(room_computed.subtotal, 1_700_000.0);
    assert_eq!(room_computed.discount_amount, 170_000.0);
    assert_eq!(room_computed.tax_amount, 0.0);
    assert_eq!(room_computed.total_amount, 1_530_000.0);
    assert_eq!(room_computed.balance_due, 1_030_000.0);
    assert_eq!(room_computed.status, "dp");

    let resto_input = InvoiceInput {
        invoice_no: None,
        invoice_type: "restaurant".to_string(),
        bill_to: "Lombok Paradise".to_string(),
        bill_to_contact: None,
        issue_date: "2026-12-01".to_string(),
        payment_due: "2026-12-02".to_string(),
        check_in_date: None,
        check_out_date: None,
        event_date: Some("2026-12-02".to_string()),
        discount_type: "amount".to_string(),
        discount_value: 200_000.0,
        tax_enabled: true,
        tax_rate: 10.0,
        down_payment: 0.0,
        settlement_amount: 3_850_000.0,
        notes: None,
        signature_mode: Some("wet".to_string()),
        signer_name: None,
        signer_title: None,
        issued_city: None,
        bank_name: None,
        bank_account_name: None,
        bank_account_number: None,
        items: vec![
            InvoiceItemInput {
                description: "Pax Lunch".to_string(),
                qty: 36.0,
                duration: None,
                unit_price: 75_000.0,
            },
            InvoiceItemInput {
                description: "Coffee Break".to_string(),
                qty: 10.0,
                duration: Some(2.0),
                unit_price: 50_000.0,
            },
        ],
    };
    let resto_computed = compute_invoice_totals(&resto_input).expect("resto compute failed");
    assert_eq!(resto_computed.subtotal, 3_700_000.0);
    assert_eq!(resto_computed.discount_amount, 200_000.0);
    assert_eq!(resto_computed.tax_amount, 350_000.0);
    assert_eq!(resto_computed.total_amount, 3_850_000.0);
    assert_eq!(resto_computed.balance_due, 0.0);
    assert_eq!(resto_computed.status, "paid");
}

#[test]
fn test_render_invoice_svg_and_pdf_with_bundled_assets() {
    let logo_uri = default_logo_data_uri();
    assert!(logo_uri.starts_with("data:image/png;base64,"));

    let preview = InvoicePreviewInput {
        invoice_no: Some("INV/ABR-RM/XII/2026/007".to_string()),
        invoice_type: "room".to_string(),
        bill_to: "PT Traveloka Indonesia".to_string(),
        bill_to_contact: Some("reservations@traveloka.com".to_string()),
        issue_date: "2026-12-01".to_string(),
        payment_due: "2026-12-05".to_string(),
        check_in_date: Some("2026-12-02".to_string()),
        check_out_date: Some("2026-12-04".to_string()),
        event_date: None,
        discount_type: "none".to_string(),
        discount_value: 0.0,
        tax_enabled: true,
        tax_rate: 10.0,
        down_payment: 0.0,
        settlement_amount: 0.0,
        notes: Some("Check-in after 14:00 WITA.".to_string()),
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
            qty: 2.0,
            duration: Some(2.0),
            unit_price: 850_000.0,
        }],
    };

    let render_data = InvoiceRenderData::from_preview_input_with_assets(
        &preview,
        &HashMap::new(),
        logo_uri,
        None,
    );
    let svg = render_invoice_svg(&render_data);
    assert!(svg.contains("INV/ABR-RM/XII/2026/007"));
    assert!(svg.contains("PT Traveloka Indonesia"));

    let pdf_bytes = render_invoice_pdf_bytes(&render_data).expect("PDF render failed");
    assert!(pdf_bytes.starts_with(b"%PDF-"));

    // Unsafe asset URIs (SVG+XML, remote HTTP, javascript:) must never be emitted into SVG href attributes
    let unsafe_logo_data = InvoiceRenderData::from_preview_input_with_assets(
        &preview,
        &HashMap::new(),
        "data:image/svg+xml;base64,PHN2Zy8+".to_string(),
        Some("https://evil.example/track.png".to_string()),
    );
    let safe_svg = render_invoice_svg(&unsafe_logo_data);
    assert!(!safe_svg.contains("image/svg+xml"));
    assert!(!safe_svg.contains("https://evil.example/track.png"));
    assert!(safe_svg.contains("data:image/png;base64,"));

    let mut unsafe_js_data = InvoiceRenderData::from_preview_input_with_assets(
        &preview,
        &HashMap::new(),
        "javascript:alert(1)".to_string(),
        Some("data:image/png;base64,iVBOR\" onload=\"alert(1)".to_string()),
    );
    unsafe_js_data.signature_mode = "digital".to_string();
    let safe_js_svg = render_invoice_svg(&unsafe_js_data);
    assert!(!safe_js_svg.contains("javascript:alert"));
    assert!(!safe_js_svg.contains("onload="));
}

#[test]
fn test_settlement_vs_dp_calculation_and_svg_labels() {
    let base_item = InvoiceItemInput {
        description: "Deluxe Bungalow".to_string(),
        qty: 1.0,
        duration: Some(2.0),
        unit_price: 500_000.0,
    };

    // 1. Direct full payment via settlement_amount (no DP)
    let direct_paid = InvoiceInput {
        invoice_no: None,
        invoice_type: "room".to_string(),
        bill_to: "Direct Guest".to_string(),
        bill_to_contact: None,
        issue_date: "2026-12-01".to_string(),
        payment_due: "2026-12-02".to_string(),
        check_in_date: Some("2026-12-02".to_string()),
        check_out_date: Some("2026-12-04".to_string()),
        event_date: None,
        discount_type: "none".to_string(),
        discount_value: 0.0,
        tax_enabled: false,
        tax_rate: 10.0,
        down_payment: 0.0,
        settlement_amount: 1_000_000.0,
        notes: None,
        signature_mode: Some("none".to_string()),
        signer_name: None,
        signer_title: None,
        issued_city: None,
        bank_name: None,
        bank_account_name: None,
        bank_account_number: None,
        items: vec![base_item.clone()],
    };
    let c_direct = compute_invoice_totals(&direct_paid).expect("direct paid failed");
    assert_eq!(c_direct.down_payment, 0.0);
    assert_eq!(c_direct.settlement_amount, 1_000_000.0);
    assert_eq!(c_direct.balance_due, 0.0);
    assert_eq!(c_direct.status, "paid");

    let p_direct = InvoicePreviewInput {
        invoice_no: Some("INV/ABR-RM/XII/2026/010".to_string()),
        invoice_type: "room".to_string(),
        bill_to: "Direct Guest".to_string(),
        bill_to_contact: None,
        issue_date: "2026-12-01".to_string(),
        payment_due: "2026-12-02".to_string(),
        check_in_date: Some("2026-12-02".to_string()),
        check_out_date: Some("2026-12-04".to_string()),
        event_date: None,
        discount_type: "none".to_string(),
        discount_value: 0.0,
        tax_enabled: false,
        tax_rate: 10.0,
        down_payment: 0.0,
        settlement_amount: 1_000_000.0,
        notes: None,
        signature_mode: Some("none".to_string()),
        signer_name: None,
        signer_title: None,
        issued_city: None,
        status: Some("paid".to_string()),
        bank_name: None,
        bank_account_name: None,
        bank_account_number: None,
        payment_note: None,
        items: vec![base_item.clone()],
    };
    let svg_direct = render_invoice_svg(&InvoiceRenderData::from_preview_input_with_assets(
        &p_direct,
        &HashMap::new(),
        default_logo_data_uri(),
        None,
    ));
    assert!(svg_direct.contains("Amount Paid"));
    assert!(!svg_direct.contains("Down Payment"));

    // 2. Split DP + Settlement
    let mut split_paid = direct_paid.clone();
    split_paid.down_payment = 400_000.0;
    split_paid.settlement_amount = 600_000.0;
    let c_split = compute_invoice_totals(&split_paid).expect("split paid failed");
    assert_eq!(c_split.balance_due, 0.0);
    assert_eq!(c_split.status, "paid");

    let mut p_split = p_direct;
    p_split.down_payment = 400_000.0;
    p_split.settlement_amount = 600_000.0;
    let svg_split = render_invoice_svg(&InvoiceRenderData::from_preview_input_with_assets(
        &p_split,
        &HashMap::new(),
        default_logo_data_uri(),
        None,
    ));
    assert!(svg_split.contains("Down Payment"));
    assert!(svg_split.contains("Settlement"));

    // 2b. DP badge & Down Payment amount use uniform neutral typography colors (no blue accent)
    let mut p_dp = p_split;
    p_dp.settlement_amount = 0.0;
    p_dp.status = Some("dp".to_string());
    let svg_dp = render_invoice_svg(&InvoiceRenderData::from_preview_input_with_assets(
        &p_dp,
        &HashMap::new(),
        default_logo_data_uri(),
        None,
    ));
    assert!(!svg_dp.contains("#1E40AF"));
    assert!(!svg_dp.contains("#2563EB"));
    assert!(!svg_dp.contains("#DBEAFE"));
    assert!(svg_dp.contains("fill=\"#111827\">DP</text>"));
    assert!(svg_dp.contains("fill=\"#374151\">-Rp 400.000</text>"));

    // 3. Reject negative settlement or DP + settlement > total
    let mut neg_settlement = direct_paid.clone();
    neg_settlement.settlement_amount = -1.0;
    assert!(compute_invoice_totals(&neg_settlement).is_err());

    let mut over_total = direct_paid;
    over_total.down_payment = 600_000.0;
    over_total.settlement_amount = 500_000.0;
    assert!(compute_invoice_totals(&over_total).is_err());
}
