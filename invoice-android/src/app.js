(function () {
  'use strict';

  const tauriInvoke = window.__TAURI__?.core?.invoke;
  const isTauri = typeof tauriInvoke === 'function';

  const MAX_ITEMS = 25;
  const MAX_ASSET_BYTES = 512_000;
  const THEME_STORAGE_KEY = 'anda_invoice_theme';
  const DEFAULT_WORKERS_URL = 'https://anda-invoice-cloud.workers.dev';

  const state = {
    serverUrl: '',
    user: null,
    settings: null,
    activeTab: 'create',
    initialized: false,

    // Create / Edit Invoice form state
    editingId: null,
    editingStatus: 'unpaid',
    manualNo: false,
    activeHoldId: null,
    lastAutoNights: 1,
    items: [],
    cleanSnapshot: '',
    saveInFlight: false,

    // Cached cloud lists
    holds: [],
    catalogItems: [],
    banks: [],
    users: [],

    // Archive pagination & filters
    archiveRows: [],
    archivePage: 1,
    archivePageSize: 20,
    archiveTotalPages: 1,
    archiveSearch: '',
    archiveType: 'all',
    archiveStatus: 'all',
    archiveYear: 'all',
    archiveYears: [],
    archiveSearchTimer: null,
    archiveReqSeq: 0,
    selectedDetailRow: null,

    // Catalog tab state
    catalogSubTab: 'items',
    catalogFilterType: 'all',

    // SVG Preview modal state
    previewPayload: null,
    previewZoom: 100,
    toastTimer: null,
  };

  // =========================================================================
  // Utilities & Formatting
  // =========================================================================

  function $(id) {
    return document.getElementById(id);
  }

  function escapeHtml(raw) {
    return String(raw ?? '')
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  function formatRupiah(amount) {
    const rounded = Math.round(Number(amount) || 0);
    const neg = rounded < 0;
    const absStr = String(Math.abs(rounded)).replace(/\B(?=(\d{3})+(?!\d))/g, '.');
    return `${neg ? '-' : ''}Rp ${absStr}`;
  }

  function formatDateIndo(iso) {
    const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(iso || '').trim());
    return m ? `${m[3]}/${m[2]}/${m[1]}` : (iso || '-');
  }

  function getLocalDateStr(offsetDays = 0) {
    const d = new Date();
    d.setDate(d.getDate() + offsetDays);
    const y = d.getFullYear();
    const m = String(d.getMonth() + 1).padStart(2, '0');
    const day = String(d.getDate()).padStart(2, '0');
    return `${y}-${m}-${day}`;
  }

  function computeDiffDays(startIso, endIso) {
    const s = String(startIso || '').trim();
    const e = String(endIso || '').trim();
    if (!s || !e) return 1;
    const msS = Date.parse(`${s}T00:00:00Z`);
    const msE = Date.parse(`${e}T00:00:00Z`);
    if (Number.isNaN(msS) || Number.isNaN(msE)) return 1;
    const diff = Math.round((msE - msS) / 86_400_000);
    return diff > 0 ? diff : 1;
  }

  function extractErrorMessage(err) {
    if (!err) return 'Terjadi kesalahan tidak dikenal.';
    if (typeof err === 'string') return err;
    if (err.message) return String(err.message);
    return String(err);
  }

  function setCloudOnlinePill(isOnline, label = null) {
    const pill = $('cloud-status-pill');
    const textEl = $('cloud-status-text');
    if (!pill || !textEl) return;
    pill.classList.toggle('is-online', isOnline);
    pill.classList.toggle('is-offline', !isOnline);
    textEl.textContent = label || (isOnline ? 'Cloud Online' : 'Koneksi Terganggu');
  }

  function showToast(message, type = 'info') {
    const el = $('app-toast');
    const textEl = $('app-toast-text');
    if (!el || !textEl) return;
    clearTimeout(state.toastTimer);
    textEl.textContent = message;
    el.className = 'app-toast';
    if (type === 'error') el.classList.add('is-error');
    if (type === 'success') el.classList.add('is-success');
    el.classList.remove('hidden');
    state.toastTimer = setTimeout(() => {
      el.classList.add('hidden');
    }, 4500);
  }

  function setStatusBanner(el, message, type = 'info') {
    if (!el) return;
    if (!message) {
      el.classList.add('hidden');
      el.textContent = '';
      return;
    }
    el.className = 'status-banner';
    if (type === 'error') el.classList.add('is-error');
    else if (type === 'success') el.classList.add('is-success');
    else el.classList.add('is-info');
    el.textContent = message;
    el.classList.remove('hidden');
  }

  // =========================================================================
  // Theme Persistence (Light / Dark)
  // =========================================================================

  function applyTheme(theme) {
    const mode = theme === 'dark' ? 'dark' : 'light';
    document.documentElement.setAttribute('data-theme', mode);
    try {
      localStorage.setItem(THEME_STORAGE_KEY, mode);
    } catch (_) {
      // Ignore storage quota errors
    }
    const desc = $('theme-mode-desc');
    const btn = $('btn-toggle-theme');
    if (desc) desc.textContent = mode === 'dark' ? 'Mode Gelap aktif' : 'Mode Terang aktif';
    if (btn) btn.textContent = mode === 'dark' ? 'Ubah ke Terang' : 'Ubah ke Gelap';
  }

  function initTheme() {
    let saved = 'light';
    try {
      const stored = localStorage.getItem(THEME_STORAGE_KEY);
      if (stored === 'dark' || stored === 'light') saved = stored;
    } catch (_) {
      saved = 'light';
    }
    applyTheme(saved);
  }

  // =========================================================================
  // Confirm Modal (Replaces browser alert/confirm/prompt)
  // =========================================================================

  let confirmResolver = null;

  function appConfirm(message, title = 'Konfirmasi', confirmLabel = 'Lanjutkan', danger = false) {
    const dialog = $('confirm-modal');
    const titleEl = $('confirm-title');
    const msgEl = $('confirm-message');
    const okBtn = $('btn-confirm-ok');
    if (!dialog || !msgEl || !okBtn) {
      return Promise.resolve(false);
    }

    if (titleEl) titleEl.textContent = title;
    msgEl.textContent = message;
    okBtn.textContent = confirmLabel;
    okBtn.className = danger ? 'btn btn-danger' : 'btn btn-primary';

    return new Promise((resolve) => {
      confirmResolver = resolve;
      if (typeof dialog.showModal === 'function') {
        if (!dialog.open) dialog.showModal();
      } else {
        dialog.setAttribute('open', '');
      }
      okBtn.focus();
    });
  }

  function settleConfirm(result) {
    const dialog = $('confirm-modal');
    if (dialog) {
      if (typeof dialog.close === 'function' && dialog.open) dialog.close();
      else dialog.removeAttribute('open');
    }
    if (confirmResolver) {
      const fn = confirmResolver;
      confirmResolver = null;
      fn(Boolean(result));
    }
  }

  function openDialog(dialog) {
    if (!dialog) return;
    if (typeof dialog.showModal === 'function') {
      if (!dialog.open) dialog.showModal();
    } else {
      dialog.setAttribute('open', '');
    }
  }

  function closeDialog(dialog) {
    if (!dialog) return;
    if (typeof dialog.close === 'function' && dialog.open) {
      dialog.close();
    } else {
      dialog.removeAttribute('open');
    }
  }

  // =========================================================================
  // Browser Preview Mock Fallback (!window.__TAURI__)
  // =========================================================================

  const mockStore = {
    config: { server_url: DEFAULT_WORKERS_URL, token: null },
    user: null,
    seq: { room: 1, restaurant: 1 },
    settings: {
      business_name: 'ANDA BUNGALOWS & RESTAURANT',
      business_address: 'Jalan Pariwisata Pantai Kuta, Kecamatan Pujut, Lombok Tengah, NTB',
      contact_number: 'HP/WhatsApp: +62818-0578-3810',
      bank_name: 'Bank BRI',
      bank_account_name: 'Muhammad Syahid Rama',
      bank_account_number: '0191-0109-2262-508',
      payment_note: 'Payment can be made on-site or via bank transfer to:',
      default_tax_rate: 10,
      issued_city: 'Kuta',
      signer_name: 'Agus Sumardi Wijaya',
      signer_title: 'Manager',
      signature_mode: 'digital',
      has_custom_logo: false,
      has_custom_signature: false,
      logo_data_uri: '',
      signature_data_uri: null,
    },
    users: [
      { id: 1, username: 'admin', full_name: 'Pemilik / Admin', role: 'admin', created_at: '2026-12-01 08:00:00', last_login: null },
      { id: 2, username: 'staff', full_name: 'Staf Front Office', role: 'staff', created_at: '2026-12-01 08:00:00', last_login: null },
    ],
    catalog: [
      { id: 1, item_type: 'room', name: 'Deluxe Bungalow AC', unit_price: 850000, updated_at: '2026-12-01' },
      { id: 2, item_type: 'room', name: 'Standard Fan Bungalow', unit_price: 550000, updated_at: '2026-12-01' },
      { id: 3, item_type: 'restaurant', name: 'Dinner Buffet Package', unit_price: 175000, updated_at: '2026-12-01' },
    ],
    banks: [
      { id: 1, bank_name: 'Bank BRI', account_name: 'Muhammad Syahid Rama', account_number: '0191-0109-2262-508', is_default: true, updated_at: '2026-12-01' },
    ],
    holds: [],
    invoices: [],
    nextId: 10,
  };

  function mockInvoke(cmd, args = {}) {
    switch (cmd) {
      case 'get_cloud_config':
        return { ...mockStore.config };
      case 'set_cloud_server_url': {
        const clean = String(args.url || '').trim().replace(/\/+$/, '');
        if (!clean) throw new Error('URL server Cloud tidak boleh kosong.');
        if (mockStore.config.server_url !== clean) mockStore.config.token = null;
        mockStore.config.server_url = clean;
        return clean;
      }
      case 'test_cloud_connection':
        return { ok: true, service: 'anda-invoice-cloud (mock)', version: '2.0.0-mock' };
      case 'restore_cloud_session':
        if (!mockStore.config.token || !mockStore.user) {
          mockStore.config.token = null;
          throw new Error('Sesi Cloud tidak valid atau sudah kedaluwarsa.');
        }
        return { ...mockStore.user };
      case 'cloud_login': {
        const u = mockStore.users.find((x) => x.username.toLowerCase() === String(args.username || '').trim().toLowerCase());
        if (!u || (args.pin !== '123456' && args.pin !== '1234')) {
          throw new Error('Username atau PIN salah (mode mock: admin/123456 atau staff/1234).');
        }
        mockStore.config.token = `mock-token-${u.username}`;
        mockStore.user = { ...u };
        return { ...u };
      }
      case 'cloud_logout':
        mockStore.config.token = null;
        mockStore.user = null;
        return null;
      case 'cloud_change_pin':
        return null;
      case 'cloud_list_users':
        return [...mockStore.users];
      case 'cloud_create_user': {
        const created = { id: ++mockStore.nextId, ...args.payload, created_at: getLocalDateStr(), last_login: null };
        mockStore.users.push(created);
        return created;
      }
      case 'cloud_delete_user':
        mockStore.users = mockStore.users.filter((u) => u.id !== args.id);
        return null;
      case 'get_invoice_settings':
        return { ...mockStore.settings };
      case 'update_invoice_settings':
        mockStore.settings = { ...mockStore.settings, ...args.payload };
        return { ...mockStore.settings };
      case 'upload_invoice_asset':
        if (args.kind === 'logo') {
          mockStore.settings.has_custom_logo = true;
          mockStore.settings.logo_data_uri = `data:image/png;base64,${args.dataBase64}`;
        } else {
          mockStore.settings.has_custom_signature = true;
          mockStore.settings.signature_data_uri = `data:image/png;base64,${args.dataBase64}`;
        }
        return { ...mockStore.settings };
      case 'clear_invoice_asset':
        if (args.kind === 'logo') {
          mockStore.settings.has_custom_logo = false;
          mockStore.settings.logo_data_uri = '';
        } else {
          mockStore.settings.has_custom_signature = false;
          mockStore.settings.signature_data_uri = null;
        }
        return { ...mockStore.settings };
      case 'get_invoice_catalog_items':
        return args.itemType
          ? mockStore.catalog.filter((c) => c.item_type === args.itemType)
          : [...mockStore.catalog];
      case 'save_invoice_catalog_item': {
        const p = args.payload;
        if (p.id) {
          const idx = mockStore.catalog.findIndex((c) => c.id === p.id);
          if (idx >= 0) {
            mockStore.catalog[idx] = { ...mockStore.catalog[idx], ...p };
            return mockStore.catalog[idx];
          }
        }
        const row = { id: ++mockStore.nextId, ...p, updated_at: getLocalDateStr() };
        mockStore.catalog.push(row);
        return row;
      }
      case 'delete_invoice_catalog_item':
        mockStore.catalog = mockStore.catalog.filter((c) => c.id !== args.id);
        return null;
      case 'get_invoice_bank_accounts':
        return [...mockStore.banks];
      case 'save_invoice_bank_account': {
        const p = args.payload;
        if (p.is_default) mockStore.banks.forEach((b) => { b.is_default = false; });
        if (p.id) {
          const idx = mockStore.banks.findIndex((b) => b.id === p.id);
          if (idx >= 0) {
            mockStore.banks[idx] = { ...mockStore.banks[idx], ...p };
            return mockStore.banks[idx];
          }
        }
        const row = { id: ++mockStore.nextId, ...p, updated_at: getLocalDateStr() };
        mockStore.banks.push(row);
        return row;
      }
      case 'delete_invoice_bank_account':
        mockStore.banks = mockStore.banks.filter((b) => b.id !== args.id);
        return null;
      case 'get_invoice_holds':
        return [...mockStore.holds];
      case 'save_invoice_hold': {
        const p = args.payload;
        if (p.id) {
          const idx = mockStore.holds.findIndex((h) => h.id === p.id);
          if (idx >= 0) {
            mockStore.holds[idx] = { ...mockStore.holds[idx], ...p, updated_at: getLocalDateStr() };
            return mockStore.holds[idx];
          }
        }
        const row = { id: ++mockStore.nextId, ...p, created_by: mockStore.user?.username || 'admin', updated_at: getLocalDateStr() };
        mockStore.holds.unshift(row);
        return row;
      }
      case 'delete_invoice_hold':
        mockStore.holds = mockStore.holds.filter((h) => h.id !== args.id);
        return null;
      case 'get_next_invoice_no': {
        const t = args.invoiceType === 'restaurant' ? 'restaurant' : 'room';
        const code = t === 'room' ? 'ABR-RM' : 'ABR-RST';
        const romans = ['I', 'II', 'III', 'IV', 'V', 'VI', 'VII', 'VIII', 'IX', 'X', 'XI', 'XII'];
        const m = romans[(Number(args.month) || 12) - 1] || 'XII';
        const y = args.year || 2026;
        const n = String(mockStore.seq[t] || 1).padStart(3, '0');
        return `INV/${code}/${m}/${y}/${n}`;
      }
      case 'create_invoice':
      case 'update_invoice': {
        const p = args.payload;
        const isRoom = p.invoice_type === 'room';
        const items = (p.items || []).map((it, i) => {
          const mult = isRoom ? Math.max(1, Number(it.duration) || 1) : (Number(it.duration) > 0 ? Number(it.duration) : 1);
          const line_total = Math.round((Number(it.qty) || 1) * mult * (Number(it.unit_price) || 0));
          return { id: i + 1, invoice_id: 1, sort_order: i, ...it, line_total };
        });
        const subtotal = items.reduce((s, it) => s + it.line_total, 0);
        const discount_amount = p.discount_type === 'percent'
          ? Math.round(subtotal * (Number(p.discount_value) || 0) / 100)
          : (p.discount_type === 'amount' ? Math.min(subtotal, Math.round(Number(p.discount_value) || 0)) : 0);
        const base = Math.max(0, subtotal - discount_amount);
        const tax_amount = p.tax_enabled ? Math.round(base * (Number(p.tax_rate) || 0) / 100) : 0;
        const total_amount = base + tax_amount;
        const down_payment = Math.min(total_amount, Math.round(Number(p.down_payment) || 0));
        const settlement_amount = Math.min(Math.max(0, total_amount - down_payment), Math.round(Number(p.settlement_amount) || 0));
        const balance_due = Math.max(0, total_amount - down_payment - settlement_amount);
        const status = total_amount > 0 && balance_due === 0 ? 'paid' : (down_payment > 0 || settlement_amount > 0 ? 'dp' : 'unpaid');
        if (cmd === 'update_invoice') {
          const idx = mockStore.invoices.findIndex((inv) => inv.id === args.id);
          if (idx >= 0) {
            mockStore.invoices[idx] = {
              ...mockStore.invoices[idx],
              ...p,
              subtotal,
              discount_amount,
              tax_amount,
              total_amount,
              down_payment,
              settlement_amount,
              balance_due,
              status,
              items,
            };
            return mockStore.invoices[idx];
          }
        }
        const no = p.invoice_no || mockInvoke('get_next_invoice_no', { invoiceType: p.invoice_type, year: 2026, month: 12 });
        if (!p.invoice_no) mockStore.seq[isRoom ? 'room' : 'restaurant'] += 1;
        const row = {
          id: ++mockStore.nextId,
          ...p,
          invoice_no: no,
          subtotal,
          discount_amount,
          tax_amount,
          total_amount,
          down_payment,
          settlement_amount,
          balance_due,
          status,
          bank_name: p.bank_name || mockStore.settings.bank_name,
          bank_account_name: p.bank_account_name || mockStore.settings.bank_account_name,
          bank_account_number: p.bank_account_number || mockStore.settings.bank_account_number,
          payment_note: mockStore.settings.payment_note,
          issued_city: mockStore.settings.issued_city,
          signer_name: mockStore.settings.signer_name,
          signer_title: mockStore.settings.signer_title,
          signature_mode: p.signature_mode || 'digital',
          items,
        };
        mockStore.invoices.unshift(row);
        return row;
      }
      case 'get_invoices': {
        const filtered = mockStore.invoices.filter((r) => {
          if (args.invoiceType && args.invoiceType !== 'all' && r.invoice_type !== args.invoiceType) return false;
          if (args.status && args.status !== 'all' && r.status !== args.status) return false;
          if (args.year && args.year !== 'all' && !String(r.issue_date || '').startsWith(args.year)) return false;
          if (args.search) {
            const q = args.search.toLowerCase();
            if (!r.invoice_no.toLowerCase().includes(q) && !r.bill_to.toLowerCase().includes(q)) return false;
          }
          return true;
        });
        return {
          items: filtered,
          total_count: filtered.length,
          unpaid_count: mockStore.invoices.filter((r) => r.status === 'unpaid').length,
          dp_count: mockStore.invoices.filter((r) => r.status === 'dp').length,
          paid_count: mockStore.invoices.filter((r) => r.status === 'paid').length,
          void_count: mockStore.invoices.filter((r) => r.status === 'void').length,
          page: args.page || 1,
          page_size: args.pageSize || 20,
          total_pages: 1,
        };
      }
      case 'get_invoice_detail':
        return mockStore.invoices.find((r) => r.id === args.id);
      case 'get_invoice_years':
        return ['2026'];
      case 'set_invoice_status': {
        const row = mockStore.invoices.find((r) => r.id === args.id);
        if (row) {
          row.status = args.status === 'void' ? 'void' : (row.balance_due === 0 && row.total_amount > 0 ? 'paid' : (row.down_payment > 0 || (row.settlement_amount || 0) > 0 ? 'dp' : 'unpaid'));
        }
        return row;
      }
      case 'delete_invoice':
        mockStore.invoices = mockStore.invoices.filter((r) => r.id !== args.id);
        return null;
      case 'preview_invoice_svg': {
        const p = args.payload || {};
        return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 595 842">
          <rect width="595" height="842" fill="#ffffff"/>
          <rect x="36" y="36" width="523" height="6" fill="#C67D24"/>
          <text x="36" y="72" font-family="sans-serif" font-size="18" font-weight="700" fill="#0F172A">${escapeHtml(mockStore.settings.business_name)}</text>
          <text x="36" y="96" font-family="sans-serif" font-size="12" fill="#475569">Pratinjau Mock Browser (A4 Portrait)</text>
          <text x="36" y="138" font-family="monospace" font-size="14" font-weight="700" fill="#0F172A">${escapeHtml(p.invoice_no || 'INV/ABR-RM/XII/2026/001')}</text>
          <text x="36" y="164" font-family="sans-serif" font-size="13" fill="#0F172A">Bill To: ${escapeHtml(p.bill_to || '[Nama Tamu]')}</text>
        </svg>`;
      }
      case 'save_invoice_pdf':
        return `Downloads/Invoice_${String(args.payload?.invoice_no || 'DRAFT').replace(/\//g, '_')}.pdf`;
      case 'share_invoice_pdf':
        return '/cache/shared_invoices/mock.pdf';
      default:
        throw new Error(`Perintah mock tidak dikenal: ${cmd}`);
    }
  }

  async function rawInvoke(cmd, args = {}) {
    if (isTauri) {
      return await tauriInvoke(cmd, args);
    }
    return mockInvoke(cmd, args);
  }

  // =========================================================================
  // Central Cloud IPC Wrapper + 401 Expiry Guard
  // =========================================================================

  const UNAUTH_COMMANDS = new Set([
    'get_cloud_config',
    'set_cloud_server_url',
    'test_cloud_connection',
    'cloud_login',
    'cloud_logout',
  ]);

  function looksUnauthorizedMessage(msg) {
    const lower = msg.toLowerCase();
    return (
      lower.includes('401') ||
      lower.includes('sesi cloud tidak valid') ||
      lower.includes('sesi cloud belum masuk') ||
      lower.includes('kedaluwarsa') ||
      lower.includes('tidak berlaku') ||
      lower.includes('token tidak')
    );
  }

  function looksTransportFailure(msg) {
    const lower = msg.toLowerCase();
    return (
      lower.includes('tidak dapat terhubung') ||
      lower.includes('habis waktu') ||
      lower.includes('gagal menghubungi')
    );
  }

  async function invokeCloud(cmd, args = {}) {
    try {
      const res = await rawInvoke(cmd, args);
      if (!UNAUTH_COMMANDS.has(cmd)) {
        setCloudOnlinePill(true);
      }
      return res;
    } catch (err) {
      const msg = extractErrorMessage(err);

      if (!UNAUTH_COMMANDS.has(cmd)) {
        if (looksTransportFailure(msg)) {
          setCloudOnlinePill(false, 'Koneksi Terganggu');
        }

        let tokenMissing = looksUnauthorizedMessage(msg);
        if (!tokenMissing) {
          try {
            const cfg = await rawInvoke('get_cloud_config');
            if (!cfg?.token) tokenMissing = true;
          } catch (_) {
            // Ignore config check error
          }
        }

        if (tokenMissing && state.user) {
          handleSessionExpired('Sesi Cloud Anda telah berakhir atau dicabut. Draf formulir tetap aman. Silakan login kembali.');
        }
      }

      throw new Error(msg);
    }
  }

  // =========================================================================
  // Draft Persistence per (server_url, username)
  // =========================================================================

  function getDraftStorageKey() {
    const srv = encodeURIComponent(state.serverUrl || 'default');
    const usr = encodeURIComponent(state.user?.username || 'default');
    return `anda_invoice_draft_${srv}_${usr}`;
  }

  function getSelectedInvType() {
    return $('inv-type')?.value === 'restaurant' ? 'restaurant' : 'room';
  }

  function getSelectedBankDetails() {
    const sel = $('inv-bank-select');
    const val = sel?.value || '';
    if (val.startsWith('bank:')) {
      const id = parseInt(val.slice(5), 10);
      const found = state.banks.find((b) => b.id === id);
      if (found) {
        return {
          bank_name: found.bank_name,
          bank_account_name: found.account_name,
          bank_account_number: found.account_number,
        };
      }
    }
    if (val === 'manual' || val === 'custom') {
      return {
        bank_name: ($('inv-bank-name')?.value || '').trim() || null,
        bank_account_name: ($('inv-bank-account-name')?.value || '').trim() || null,
        bank_account_number: ($('inv-bank-account-number')?.value || '').trim() || null,
      };
    }
    const def = state.banks.find((b) => b.is_default) || state.banks[0];
    if (def) {
      return {
        bank_name: def.bank_name,
        bank_account_name: def.account_name,
        bank_account_number: def.account_number,
      };
    }
    return {
      bank_name: state.settings?.bank_name || null,
      bank_account_name: state.settings?.bank_account_name || null,
      bank_account_number: state.settings?.bank_account_number || null,
    };
  }

  function serializeFormSnapshot() {
    const raw = (id) => ($(id)?.value || '').trim();
    const isRoom = getSelectedInvType() === 'room';
    const bank = getSelectedBankDetails();
    return JSON.stringify({
      invoice_type: isRoom ? 'room' : 'restaurant',
      bill_to: raw('inv-bill-to'),
      bill_to_contact: raw('inv-contact'),
      issue_date: raw('inv-issue-date'),
      payment_due: raw('inv-payment-due'),
      check_in_date: isRoom ? raw('inv-checkin') : '',
      check_out_date: isRoom ? raw('inv-checkout') : '',
      event_date: !isRoom ? raw('inv-event-date') : '',
      discount_type: raw('inv-discount-type') || 'none',
      discount_value: Number($('inv-discount-value')?.value) || 0,
      tax_enabled: Boolean($('inv-tax-enabled')?.checked),
      tax_rate: Number($('inv-tax-rate')?.value) || 0,
      down_payment: Number($('inv-down-payment')?.value) || 0,
      settlement_amount: Number($('inv-settlement')?.value) || 0,
      signature_mode: raw('inv-signature-mode') || 'digital',
      bank_sel: raw('inv-bank-select'),
      bank_name: bank.bank_name || '',
      bank_account_name: bank.bank_account_name || '',
      bank_account_number: bank.bank_account_number || '',
      notes: raw('inv-notes'),
      items: state.items.map((it) => ({
        description: String(it.description || '').trim(),
        qty: Number(it.qty) || 1,
        duration: it.duration ?? null,
        unit_price: Number(it.unit_price) || 0,
      })),
    });
  }

  function isFormDirty() {
    return Boolean(
      state.initialized &&
        state.cleanSnapshot &&
        serializeFormSnapshot() !== state.cleanSnapshot
    );
  }

  function collectDraftBlob() {
    const payload = collectFormPayload({ forCreate: !state.editingId });
    return {
      version: 1,
      savedAt: new Date().toISOString(),
      editingId: state.editingId,
      editingStatus: state.editingStatus,
      editingNo: ($('inv-no')?.value || '').trim(),
      manualNo: state.manualNo,
      activeHoldId: state.activeHoldId,
      bankSelectVal: $('inv-bank-select')?.value || '',
      fields: payload,
    };
  }

  function saveDraftToStorage() {
    if (!state.initialized || !state.user || !isFormDirty()) return;
    try {
      localStorage.setItem(getDraftStorageKey(), JSON.stringify(collectDraftBlob()));
    } catch (_) {
      // Ignore storage quota errors
    }
  }

  function clearDraftFromStorage() {
    if (!state.user) return;
    try {
      localStorage.removeItem(getDraftStorageKey());
    } catch (_) {
      // Ignore storage errors
    }
  }

  function loadDraftFromStorage() {
    if (!state.user) return null;
    try {
      const raw = localStorage.getItem(getDraftStorageKey());
      if (!raw) return null;
      const parsed = JSON.parse(raw);
      if (parsed?.version === 1 && parsed?.fields && typeof parsed.fields === 'object') {
        return parsed;
      }
    } catch (_) {
      return null;
    }
    return null;
  }

  function syncDirtyUI() {
    const dirty = isFormDirty();
    const badge = $('draft-dirty-badge');
    if (badge) badge.classList.toggle('hidden', !dirty);
    if (!state.initialized) return;
    if (dirty) {
      saveDraftToStorage();
    } else {
      clearDraftFromStorage();
    }
  }

  function markFormClean() {
    state.cleanSnapshot = serializeFormSnapshot();
    const badge = $('draft-dirty-badge');
    if (badge) badge.classList.add('hidden');
    clearDraftFromStorage();
  }

  async function confirmDiscardIfDirty(actionLabel = 'melanjutkan') {
    if (!isFormDirty()) return true;
    return await appConfirm(
      `Formulir saat ini memiliki draf yang belum disimpan. Yakin ingin ${actionLabel} dan mengganti isi formulir?`,
      'Draf Belum Disimpan',
      'Ganti Formulir',
      true
    );
  }

  // =========================================================================
  // Auth & Navigation
  // =========================================================================

  function showAuthScreen(noticeMessage = '', noticeType = 'info') {
    $('auth-screen')?.classList.remove('hidden');
    $('app-shell')?.classList.add('hidden');
    const previewEl = $('auth-server-preview');
    if (previewEl) previewEl.textContent = state.serverUrl || 'Belum diatur';
    const urlInput = $('server-url-input');
    if (urlInput && state.serverUrl) urlInput.value = state.serverUrl;
    if (!state.serverUrl) {
      $('auth-server-panel')?.classList.remove('hidden');
      $('btn-toggle-server-panel')?.setAttribute('aria-expanded', 'true');
    }
    setStatusBanner($('login-status'), noticeMessage, noticeType);
  }

  function showAppShell() {
    $('auth-screen')?.classList.add('hidden');
    $('app-shell')?.classList.remove('hidden');

    const isAdmin = state.user?.role === 'admin';
    $('header-business-name').textContent = state.settings?.business_name || 'ANDA BUNGALOWS & RESTAURANT';
    $('header-user-info').textContent = `${state.user?.full_name || state.user?.username || '-'} (${state.user?.role || 'staff'})`;

    $('settings-user-fullname').textContent = state.user?.full_name || '-';
    $('settings-user-meta').textContent = `@${state.user?.username || '-'}`;
    const roleBadge = $('settings-role-badge');
    if (roleBadge) {
      roleBadge.textContent = state.user?.role || 'staff';
      roleBadge.className = `status-pill ${isAdmin ? 'is-paid' : 'is-unpaid'}`;
    }
    $('settings-server-url').textContent = state.serverUrl || '-';
    $('admin-settings-section')?.classList.toggle('hidden', !isAdmin);
    $('bank-account-form')?.classList.toggle('hidden', !isAdmin);
  }

  function clearSessionAndDomState() {
    closeDialog($('archive-detail-modal'));
    closeDialog($('svg-preview-modal'));
    closeDialog($('server-url-modal'));
    state.user = null;
    state.initialized = false;
    state.settings = null;
    state.editingId = null;
    state.activeHoldId = null;
    state.holds = [];
    state.catalogItems = [];
    state.banks = [];
    state.users = [];
    state.archiveRows = [];
    state.archivePage = 1;
    state.archiveTotalPages = 1;
    state.archiveSearch = '';
    state.archiveType = 'all';
    state.archiveStatus = 'all';
    state.archiveYear = 'all';
    state.archiveYears = [];
    state.archiveReqSeq += 1;
    state.selectedDetailRow = null;
    state.previewPayload = null;

    if ($('header-business-name')) $('header-business-name').textContent = 'ANDA BUNGALOWS & RESTAURANT';
    if ($('header-user-info')) $('header-user-info').textContent = '-';
    if ($('holds-list')) $('holds-list').innerHTML = '';
    if ($('archive-list')) $('archive-list').innerHTML = '';
    if ($('catalog-items-list')) $('catalog-items-list').innerHTML = '';
    if ($('bank-accounts-list')) $('bank-accounts-list').innerHTML = '';
    if ($('cloud-users-list')) $('cloud-users-list').innerHTML = '';
    if ($('archive-search')) $('archive-search').value = '';
    if ($('archive-filter-type')) $('archive-filter-type').value = 'all';
    if ($('archive-filter-status')) $('archive-filter-status').value = 'all';
    if ($('archive-filter-year')) $('archive-filter-year').value = 'all';
    if ($('cnt-unpaid')) $('cnt-unpaid').textContent = '0';
    if ($('cnt-dp')) $('cnt-dp').textContent = '0';
    if ($('cnt-paid')) $('cnt-paid').textContent = '0';
    if ($('cnt-void')) $('cnt-void').textContent = '0';
    $('archive-pagination')?.classList.add('hidden');
  }

  function handleSessionExpired(message) {
    clearSessionAndDomState();
    showAuthScreen(message, 'error');
  }

  function switchTab(tabName) {
    state.activeTab = tabName;
    document.querySelectorAll('.tab-panel').forEach((panel) => {
      panel.classList.toggle('hidden', panel.id !== `tab-${tabName}`);
    });
    document.querySelectorAll('.bottom-nav-btn').forEach((btn) => {
      const active = btn.dataset.tab === tabName;
      btn.classList.toggle('is-active', active);
      if (active) btn.setAttribute('aria-current', 'page');
      else btn.removeAttribute('aria-current');
    });

    if (tabName === 'holds') loadHolds();
    else if (tabName === 'archive') {
      loadArchiveYears();
      loadArchive();
    } else if (tabName === 'catalog') loadCatalogAndBanks();
    else if (tabName === 'settings' && state.user?.role === 'admin') {
      loadCloudUsers();
    }
  }

  async function bootstrapWorkspace() {
    showAppShell();
    try {
      const cfg = await invokeCloud('get_invoice_settings');
      if (!state.user) return;
      applySettingsToUI(cfg);
    } catch (err) {
      if (!state.user) return;
      showToast(`Gagal memuat pengaturan Cloud: ${extractErrorMessage(err)}`, 'error');
    }

    await Promise.allSettled([loadCatalogAndBanks(), loadHolds()]);
    if (!state.user) return;

    resetInvoiceForm({ keepType: false, markClean: false });
    state.cleanSnapshot = serializeFormSnapshot();
    state.initialized = true;

    const savedDraft = loadDraftFromStorage();
    if (savedDraft) {
      applyDraftToForm(savedDraft, { markClean: false });
      showToast('Draf belum disimpan berhasil dipulihkan.', 'info');
    } else {
      markFormClean();
    }

    switchTab('create');
  }

  async function startup() {
    initTheme();
    try {
      const cfg = await rawInvoke('get_cloud_config');
      state.serverUrl = cfg?.server_url || '';
      if (!state.serverUrl) {
        const savedUrl = await rawInvoke('set_cloud_server_url', { url: DEFAULT_WORKERS_URL });
        state.serverUrl = savedUrl;
      }
      if (cfg?.token) {
        try {
          const user = await rawInvoke('restore_cloud_session');
          state.user = user;
          await bootstrapWorkspace();
          return;
        } catch (err) {
          const msg = extractErrorMessage(err);
          showAuthScreen(
            looksUnauthorizedMessage(msg)
              ? 'Sesi sebelumnya telah berakhir. Silakan masuk kembali.'
              : `Tidak dapat memulihkan sesi: ${msg}`,
            'error'
          );
          return;
        }
      }
    } catch (err) {
      showAuthScreen(`Gagal membaca konfigurasi awal: ${extractErrorMessage(err)}`, 'error');
      return;
    }

    showAuthScreen();
  }

  // =========================================================================
  // Tab 1: Create / Edit Invoice
  // =========================================================================

  function computeClientTotals() {
    const isRoom = getSelectedInvType() === 'room';
    let subtotal = 0;
    state.items.forEach((it) => {
      const qty = Math.max(0, Number(it.qty) || 0);
      const dur = it.duration !== null && it.duration !== undefined ? Number(it.duration) : 0;
      const mult = isRoom ? Math.max(1, dur || 1) : (dur > 0 ? dur : 1);
      const price = Math.max(0, Math.round(Number(it.unit_price) || 0));
      subtotal += Math.round(qty * mult * price);
    });

    const discType = $('inv-discount-type')?.value || 'none';
    const discRaw = Math.max(0, Number($('inv-discount-value')?.value) || 0);
    let discountAmount = 0;
    if (discType === 'percent') {
      discountAmount = Math.round((subtotal * Math.min(100, discRaw)) / 100);
    } else if (discType === 'amount') {
      discountAmount = Math.min(subtotal, Math.round(discRaw));
    }

    const taxEnabled = Boolean($('inv-tax-enabled')?.checked);
    const taxRate = Math.max(0, Math.min(100, Number($('inv-tax-rate')?.value) || 0));
    const taxBase = Math.max(0, subtotal - discountAmount);
    const taxAmount = taxEnabled ? Math.round((taxBase * taxRate) / 100) : 0;
    const totalAmount = taxBase + taxAmount;

    const dpRaw = Math.max(0, Math.round(Number($('inv-down-payment')?.value) || 0));
    const downPayment = Math.min(totalAmount, dpRaw);
    const settlementRaw = Math.max(0, Math.round(Number($('inv-settlement')?.value) || 0));
    const settlementAmount = Math.min(Math.max(0, totalAmount - downPayment), settlementRaw);
    const balanceDue = Math.max(0, totalAmount - downPayment - settlementAmount);

    return {
      subtotal,
      discType,
      discRaw,
      discountAmount,
      taxEnabled,
      taxRate,
      taxAmount,
      totalAmount,
      downPayment,
      settlementAmount,
      settlementRaw,
      balanceDue,
    };
  }

  function recalcSummaryUI() {
    const t = computeClientTotals();
    const discValEl = $('inv-discount-value');
    const taxRateEl = $('inv-tax-rate');
    if (discValEl) discValEl.disabled = t.discType === 'none';
    if (taxRateEl) taxRateEl.disabled = !t.taxEnabled;

    $('sum-subtotal').textContent = formatRupiah(t.subtotal);
    $('sum-discount-label').textContent = t.discType === 'percent' ? `Diskon (${t.discRaw}%)` : 'Diskon';
    $('sum-discount').textContent = `-${formatRupiah(t.discountAmount)}`;
    $('sum-tax-label').textContent = `Pajak / PB1 (${t.taxRate}%)`;
    $('sum-tax').textContent = formatRupiah(t.taxAmount);
    $('sum-total').textContent = formatRupiah(t.totalAmount);
    $('sum-dp').textContent = `-${formatRupiah(t.downPayment)}`;
    if ($('sum-settlement-label')) $('sum-settlement-label').textContent = t.downPayment > 0 ? 'Pelunasan' : 'Pembayaran';
    if ($('sum-settlement')) $('sum-settlement').textContent = `-${formatRupiah(t.settlementAmount)}`;
    $('sum-balance').textContent = formatRupiah(t.balanceDue);

    $('sum-discount-row')?.classList.toggle('hidden', t.discountAmount <= 0);
    $('sum-tax-row')?.classList.toggle('hidden', !t.taxEnabled);
    $('sum-dp-row')?.classList.toggle('hidden', t.downPayment <= 0);
    $('sum-settlement-row')?.classList.toggle('hidden', t.settlementAmount <= 0);
    $('sum-due-box')?.classList.toggle('is-paid', t.totalAmount > 0 && t.balanceDue <= 0);

    const markPaidBtn = $('btn-mark-paid');
    if (markPaidBtn) markPaidBtn.disabled = t.totalAmount <= 0;
    return t;
  }

  function populateCatalogPickers() {
    const type = getSelectedInvType();
    const filtered = state.catalogItems.filter((it) => it.item_type === type);

    const picker = $('inv-catalog-picker');
    if (picker) {
      picker.innerHTML = '';
      const defOpt = document.createElement('option');
      defOpt.value = '';
      defOpt.textContent = filtered.length
        ? `+ Pilih Item ${type === 'room' ? 'Kamar' : 'Resto'} (${filtered.length})`
        : '+ Katalog masih kosong (kelola di tab Katalog)';
      picker.appendChild(defOpt);
      filtered.forEach((it) => {
        const opt = document.createElement('option');
        opt.value = String(it.id);
        opt.textContent = `${it.name} (${formatRupiah(it.unit_price)})`;
        picker.appendChild(opt);
      });
    }

    const datalist = $('inv-catalog-datalist');
    if (datalist) {
      datalist.innerHTML = '';
      filtered.forEach((it) => {
        const opt = document.createElement('option');
        opt.value = it.name;
        opt.label = formatRupiah(it.unit_price);
        datalist.appendChild(opt);
      });
    }
  }

  function syncBankManualVisibility() {
    const val = $('inv-bank-select')?.value || '';
    const manualGroup = $('inv-bank-manual-group');
    if (!manualGroup) return;
    const isManual = val === 'manual' || val === 'custom';
    manualGroup.classList.toggle('hidden', !isManual);
  }

  function populateBankSelect(preferred = null) {
    const sel = $('inv-bank-select');
    if (!sel) return;
    sel.innerHTML = '';

    state.banks.forEach((b) => {
      const opt = document.createElement('option');
      opt.value = `bank:${b.id}`;
      opt.textContent = `${b.bank_name} - ${b.account_number}${b.is_default ? ' (Utama)' : ''}`;
      sel.appendChild(opt);
    });

    const manualOpt = document.createElement('option');
    manualOpt.value = 'manual';
    manualOpt.textContent = 'Input Manual / Ubah Rekening';
    sel.appendChild(manualOpt);

    if (preferred?.bank_name && preferred?.bank_account_number) {
      const match = state.banks.find(
        (b) =>
          b.bank_name.trim().toLowerCase() === String(preferred.bank_name).trim().toLowerCase() &&
          b.account_number.trim().toLowerCase() === String(preferred.bank_account_number).trim().toLowerCase()
      );
      if (match) {
        sel.value = `bank:${match.id}`;
        $('inv-bank-name').value = match.bank_name;
        $('inv-bank-account-name').value = match.account_name;
        $('inv-bank-account-number').value = match.account_number;
      } else {
        sel.value = 'manual';
        $('inv-bank-name').value = preferred.bank_name || '';
        $('inv-bank-account-name').value = preferred.bank_account_name || '';
        $('inv-bank-account-number').value = preferred.bank_account_number || '';
      }
      syncBankManualVisibility();
      return;
    }

    const def = state.banks.find((b) => b.is_default) || state.banks[0];
    if (def) {
      sel.value = `bank:${def.id}`;
      $('inv-bank-name').value = def.bank_name;
      $('inv-bank-account-name').value = def.account_name;
      $('inv-bank-account-number').value = def.account_number;
    } else {
      sel.value = 'manual';
      $('inv-bank-name').value = state.settings?.bank_name || '';
      $('inv-bank-account-name').value = state.settings?.bank_account_name || '';
      $('inv-bank-account-number').value = state.settings?.bank_account_number || '';
    }
    syncBankManualVisibility();
  }

  function renderItemCards() {
    const listEl = $('inv-items-list');
    const addBtn = $('btn-add-item');
    const countBadge = $('items-count-badge');
    if (!listEl) return;

    const isRoom = getSelectedInvType() === 'room';
    const durLabel = isRoom ? 'Malam' : 'Hari (Opsional)';
    if (!state.items.length) {
      state.items = [{
        description: '',
        qty: 1,
        duration: isRoom ? state.lastAutoNights || 1 : null,
        unit_price: 0,
        durationManual: false,
      }];
    }

    if (countBadge) countBadge.textContent = String(state.items.length);
    if (addBtn) addBtn.disabled = state.items.length >= MAX_ITEMS;

    listEl.innerHTML = state.items
      .map((it, idx) => {
        const rowNum = idx + 1;
        const qtyVal = Number(it.qty) > 0 ? Number(it.qty) : 1;
        const durVal =
          it.duration !== null && it.duration !== undefined && Number(it.duration) > 0
            ? Number(it.duration)
            : isRoom
              ? 1
              : '';
        const priceVal = Number(it.unit_price) >= 0 ? Number(it.unit_price) : 0;
        const mult = isRoom ? Number(durVal) || 1 : durVal ? Number(durVal) : 1;
        const lineTotal = Math.round(qtyVal * mult * priceVal);

        return `
          <div class="item-card" data-item-idx="${idx}">
            <div class="item-card-top">
              <span class="item-index font-mono">#${rowNum}</span>
              <input type="text" class="field-control inv-item-desc"
                list="inv-catalog-datalist"
                aria-label="Deskripsi item baris #${rowNum}"
                placeholder="${isRoom ? 'Nama kamar / layanan' : 'Nama menu / paket resto'}"
                value="${escapeHtml(it.description || '')}" />
              <button type="button" class="btn btn-secondary btn-sm"
                data-action="remove-item" data-idx="${idx}"
                aria-label="Hapus baris #${rowNum}"
                ${state.items.length <= 1 ? 'disabled' : ''}>Hapus</button>
            </div>
            <div class="item-metrics-grid">
              <div class="field-group">
                <label class="field-label-sm" for="item-qty-${idx}">Qty</label>
                <input id="item-qty-${idx}" type="number" class="field-control font-mono inv-item-qty"
                  min="0.5" step="any" value="${escapeHtml(qtyVal)}" />
              </div>
              <div class="field-group">
                <label class="field-label-sm" for="item-dur-${idx}">${durLabel}</label>
                <input id="item-dur-${idx}" type="number" class="field-control font-mono inv-item-dur"
                  min="${isRoom ? '1' : '0'}" step="any" placeholder="${isRoom ? '1' : '-'}"
                  value="${escapeHtml(durVal)}" />
              </div>
              <div class="field-group" style="grid-column: 1 / -1;">
                <label class="field-label-sm" for="item-price-${idx}">Harga Satuan (Rp)</label>
                <input id="item-price-${idx}" type="number" class="field-control font-mono inv-item-price"
                  min="0" step="1000" value="${escapeHtml(priceVal)}" />
              </div>
            </div>
            <div class="item-line-footer">
              <span class="field-label-sm">Subtotal Baris</span>
              <strong class="font-mono inv-item-line-total">${escapeHtml(formatRupiah(lineTotal))}</strong>
            </div>
          </div>
        `;
      })
      .join('');
  }

  async function refreshNextInvoiceNo() {
    if (state.editingId || state.manualNo) return;
    const issueVal = ($('inv-issue-date')?.value || '').trim();
    const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(issueVal);
    const now = new Date();
    const year = parts ? parseInt(parts[1], 10) : now.getFullYear();
    const month = parts ? parseInt(parts[2], 10) : now.getMonth() + 1;
    const invoiceType = getSelectedInvType();
    try {
      const nextNo = await invokeCloud('get_next_invoice_no', { invoiceType, year, month });
      const noInput = $('inv-no');
      if (noInput && !state.editingId && !state.manualNo) {
        noInput.value = nextNo;
      }
    } catch (_) {
      // Non-fatal preview error; server still assigns sequence atomically
    }
  }

  function setSelectedInvType(nextType, { refreshNo = true } = {}) {
    const type = nextType === 'restaurant' ? 'restaurant' : 'room';
    const hidden = $('inv-type');
    if (hidden) hidden.value = type;

    document.querySelectorAll('[data-inv-type]').forEach((btn) => {
      const active = btn.dataset.invType === type;
      btn.classList.toggle('is-active', active);
      btn.setAttribute('aria-pressed', active ? 'true' : 'false');
    });

    $('room-dates-group')?.classList.toggle('hidden', type !== 'room');
    $('resto-date-group')?.classList.toggle('hidden', type === 'room');

    const noInput = $('inv-no');
    if (noInput && !state.editingId) {
      noInput.placeholder = type === 'room' ? 'INV/ABR-RM/XII/2026/001' : 'INV/ABR-RST/XII/2026/001';
    }

    if (type === 'room') {
      const nights = computeDiffDays($('inv-checkin')?.value, $('inv-checkout')?.value);
      state.lastAutoNights = nights;
      state.items.forEach((it) => {
        if (!it.duration || Number(it.duration) <= 0) it.duration = nights;
      });
    } else {
      state.items.forEach((it) => {
        if (!it.durationManual) it.duration = null;
      });
    }

    renderItemCards();
    populateCatalogPickers();
    recalcSummaryUI();
    if (refreshNo && !state.editingId && !state.manualNo) {
      refreshNextInvoiceNo();
    }
  }

  function setEditLockUI(locked, row = null) {
    const noInput = $('inv-no');
    const autoBtn = $('btn-inv-auto-no');
    const banner = $('edit-mode-banner');
    const label = $('edit-mode-label');
    const heading = $('create-heading');
    const saveBtn = $('btn-save-invoice');
    const holdBtn = $('btn-hold-invoice');

    document.querySelectorAll('[data-inv-type]').forEach((btn) => {
      btn.disabled = locked;
    });
    if (noInput) noInput.readOnly = locked;
    if (autoBtn) autoBtn.disabled = locked;

    if (locked && row) {
      banner?.classList.remove('hidden');
      if (label) label.textContent = `Mode Edit: ${row.invoice_no} (Nomor & Tipe terkunci)`;
      if (heading) heading.textContent = `Edit ${row.invoice_no}`;
      if (saveBtn) saveBtn.textContent = 'Simpan Perubahan';
      holdBtn?.classList.add('hidden');
    } else {
      banner?.classList.add('hidden');
      if (heading) heading.textContent = 'Buat Invoice Baru';
      if (saveBtn) saveBtn.textContent = 'Simpan Invoice';
      holdBtn?.classList.remove('hidden');
    }
  }

  function syncActiveHoldBanner() {
    const banner = $('active-hold-banner');
    const label = $('active-hold-label');
    if (!banner || !label) return;
    if (state.activeHoldId) {
      const found = state.holds.find((h) => h.id === state.activeHoldId);
      label.textContent = `Melanjutkan Hold: ${found?.bill_to || 'Tanpa Nama'} (akan dihapus otomatis saat disimpan)`;
      banner.classList.remove('hidden');
    } else {
      banner.classList.add('hidden');
    }
  }

  function clearFormErrors() {
    setStatusBanner($('inv-form-error'), '');
    document.querySelectorAll('#invoice-form .is-invalid').forEach((el) => {
      el.classList.remove('is-invalid');
      el.removeAttribute('aria-invalid');
    });
  }

  function showFormError(message, fieldEl = null) {
    clearFormErrors();
    setStatusBanner($('inv-form-error'), message, 'error');
    if (fieldEl && typeof fieldEl.focus === 'function') {
      fieldEl.classList.add('is-invalid');
      fieldEl.setAttribute('aria-invalid', 'true');
      fieldEl.focus();
      fieldEl.scrollIntoView({ behavior: 'smooth', block: 'center' });
    } else {
      $('inv-form-error')?.focus();
    }
  }

  function resetInvoiceForm({ keepType = true, markClean = true } = {}) {
    const prevType = keepType ? getSelectedInvType() : 'room';
    state.editingId = null;
    state.editingStatus = 'unpaid';
    state.manualNo = false;
    state.activeHoldId = null;
    setEditLockUI(false);
    syncActiveHoldBanner();

    const today = getLocalDateStr(0);
    const tomorrow = getLocalDateStr(1);

    $('inv-no').value = '';
    $('inv-bill-to').value = '';
    $('inv-contact').value = '';
    $('inv-issue-date').value = today;
    $('inv-payment-due').value = today;
    $('inv-checkin').value = today;
    $('inv-checkout').value = tomorrow;
    $('inv-event-date').value = today;
    $('inv-discount-type').value = 'none';
    $('inv-discount-value').value = '0';
    $('inv-tax-enabled').checked = false;
    $('inv-tax-rate').value = String(state.settings?.default_tax_rate ?? 10);
    $('inv-down-payment').value = '0';
    if ($('inv-settlement')) $('inv-settlement').value = '0';
    $('inv-signature-mode').value = state.settings?.signature_mode || 'digital';
    $('inv-notes').value = '';
    populateBankSelect();

    state.lastAutoNights = 1;
    state.items = [{
      description: '',
      qty: 1,
      duration: prevType === 'room' ? 1 : null,
      unit_price: 0,
      durationManual: false,
    }];

    setSelectedInvType(prevType, { refreshNo: true });
    clearFormErrors();
    if (markClean) markFormClean();
  }

  function collectFormPayload({ forCreate = false, previewStatus = null, includePreviewFields = false } = {}) {
    const isRoom = getSelectedInvType() === 'room';
    const rawNo = ($('inv-no')?.value || '').trim();
    const bank = getSelectedBankDetails();
    const items = state.items.map((it) => ({
      description: String(it.description || '').trim(),
      qty: Number(it.qty) || 1,
      duration: isRoom
        ? Math.max(1, Number(it.duration) || 1)
        : (it.duration !== null && it.duration !== undefined && Number(it.duration) > 0
          ? Number(it.duration)
          : null),
      unit_price: Math.max(0, Number(it.unit_price) || 0),
    }));

    const payload = {
      invoice_no: forCreate && !state.manualNo ? null : (rawNo || null),
      invoice_type: isRoom ? 'room' : 'restaurant',
      bill_to: ($('inv-bill-to')?.value || '').trim(),
      bill_to_contact: ($('inv-contact')?.value || '').trim() || null,
      issue_date: ($('inv-issue-date')?.value || '').trim(),
      payment_due: ($('inv-payment-due')?.value || '').trim(),
      check_in_date: isRoom ? (($('inv-checkin')?.value || '').trim() || null) : null,
      check_out_date: isRoom ? (($('inv-checkout')?.value || '').trim() || null) : null,
      event_date: !isRoom ? (($('inv-event-date')?.value || '').trim() || null) : null,
      discount_type: $('inv-discount-type')?.value || 'none',
      discount_value: Math.max(0, Number($('inv-discount-value')?.value) || 0),
      tax_enabled: Boolean($('inv-tax-enabled')?.checked),
      tax_rate: Math.max(0, Number($('inv-tax-rate')?.value) || 0),
      down_payment: Math.max(0, Number($('inv-down-payment')?.value) || 0),
      settlement_amount: Math.max(0, Number($('inv-settlement')?.value) || 0),
      notes: ($('inv-notes')?.value || '').trim() || null,
      signature_mode: $('inv-signature-mode')?.value || state.settings?.signature_mode || 'digital',
      signer_name: null,
      signer_title: null,
      issued_city: null,
      bank_name: bank.bank_name,
      bank_account_name: bank.bank_account_name,
      bank_account_number: bank.bank_account_number,
      items,
    };

    if (includePreviewFields) {
      payload.status = previewStatus;
      payload.payment_note = state.settings?.payment_note || null;
    }

    return payload;
  }

  function rowToPreviewPayload(row) {
    return {
      invoice_no: row.invoice_no,
      invoice_type: row.invoice_type,
      bill_to: row.bill_to,
      bill_to_contact: row.bill_to_contact || null,
      issue_date: row.issue_date,
      payment_due: row.payment_due,
      check_in_date: row.check_in_date || null,
      check_out_date: row.check_out_date || null,
      event_date: row.event_date || null,
      discount_type: row.discount_type || 'none',
      discount_value: Number(row.discount_value) || 0,
      tax_enabled: Boolean(row.tax_enabled),
      tax_rate: Number(row.tax_rate) || 0,
      down_payment: Number(row.down_payment) || 0,
      settlement_amount: Number(row.settlement_amount) || 0,
      notes: row.notes || null,
      signature_mode: row.signature_mode || 'digital',
      signer_name: row.signer_name || null,
      signer_title: row.signer_title || null,
      issued_city: row.issued_city || null,
      status: row.status || 'unpaid',
      bank_name: row.bank_name || null,
      bank_account_name: row.bank_account_name || null,
      bank_account_number: row.bank_account_number || null,
      payment_note: row.payment_note || null,
      items: (row.items || []).map((it) => ({
        description: it.description,
        qty: Number(it.qty) || 1,
        duration: it.duration ?? null,
        unit_price: Number(it.unit_price) || 0,
      })),
    };
  }

  function applyDraftToForm(draft, { markClean = false } = {}) {
    const f = draft?.fields || draft || {};
    const isEdit = Boolean(draft?.editingId);
    state.editingId = isEdit ? draft.editingId : null;
    state.editingStatus = draft?.editingStatus || 'unpaid';
    state.manualNo = Boolean(draft?.manualNo || isEdit);
    state.activeHoldId = draft?.activeHoldId || null;

    if (isEdit) {
      setEditLockUI(true, { invoice_no: draft.editingNo || f.invoice_no || '' });
    } else {
      setEditLockUI(false);
    }
    syncActiveHoldBanner();

    const type = f.invoice_type === 'restaurant' ? 'restaurant' : 'room';
    $('inv-type').value = type;
    $('inv-no').value = (draft?.manualNo || isEdit) ? (f.invoice_no || draft.editingNo || '') : '';
    $('inv-bill-to').value = f.bill_to || '';
    $('inv-contact').value = f.bill_to_contact || '';
    $('inv-issue-date').value = f.issue_date || getLocalDateStr(0);
    $('inv-payment-due').value = f.payment_due || getLocalDateStr(0);
    $('inv-checkin').value = f.check_in_date || getLocalDateStr(0);
    $('inv-checkout').value = f.check_out_date || getLocalDateStr(1);
    $('inv-event-date').value = f.event_date || getLocalDateStr(0);
    $('inv-discount-type').value = f.discount_type || 'none';
    $('inv-discount-value').value = String(f.discount_value || 0);
    $('inv-tax-enabled').checked = Boolean(f.tax_enabled);
    $('inv-tax-rate').value = String(f.tax_rate ?? state.settings?.default_tax_rate ?? 10);
    $('inv-down-payment').value = String(f.down_payment || 0);
    if ($('inv-settlement')) $('inv-settlement').value = String(f.settlement_amount || 0);
    $('inv-signature-mode').value = f.signature_mode || state.settings?.signature_mode || 'digital';
    $('inv-notes').value = f.notes || '';

    populateBankSelect(
      f.bank_name && f.bank_account_number
        ? {
            bank_name: f.bank_name,
            bank_account_name: f.bank_account_name,
            bank_account_number: f.bank_account_number,
          }
        : null
    );

    state.lastAutoNights = computeDiffDays(f.check_in_date, f.check_out_date);
    state.items = Array.isArray(f.items) && f.items.length
      ? f.items.map((it) => ({
          description: it.description || '',
          qty: Number(it.qty) || 1,
          duration: it.duration ?? null,
          unit_price: Number(it.unit_price) || 0,
          durationManual: true,
        }))
      : [{
          description: '',
          qty: 1,
          duration: type === 'room' ? 1 : null,
          unit_price: 0,
          durationManual: false,
        }];

    setSelectedInvType(type, { refreshNo: !isEdit && !state.manualNo });
    clearFormErrors();
    if (markClean) markFormClean();
    else syncDirtyUI();
  }

  function populateFormFromRow(row, asEdit = true) {
    state.activeHoldId = null;
    if (asEdit) {
      state.editingId = row.id;
      state.editingStatus = row.status || 'unpaid';
      state.manualNo = true;
      setEditLockUI(true, row);
    } else {
      state.editingId = null;
      state.editingStatus = 'unpaid';
      state.manualNo = false;
      setEditLockUI(false);
    }
    syncActiveHoldBanner();

    const type = row.invoice_type === 'restaurant' ? 'restaurant' : 'room';
    $('inv-type').value = type;
    $('inv-no').value = asEdit ? row.invoice_no : '';
    $('inv-bill-to').value = row.bill_to || '';
    $('inv-contact').value = row.bill_to_contact || '';
    $('inv-issue-date').value = asEdit ? row.issue_date : getLocalDateStr(0);
    $('inv-payment-due').value = asEdit ? row.payment_due : getLocalDateStr(0);
    $('inv-checkin').value = row.check_in_date || row.issue_date || getLocalDateStr(0);
    $('inv-checkout').value = row.check_out_date || row.payment_due || getLocalDateStr(1);
    $('inv-event-date').value = row.event_date || row.issue_date || getLocalDateStr(0);
    $('inv-discount-type').value = row.discount_type || 'none';
    $('inv-discount-value').value = String(row.discount_value || 0);
    $('inv-tax-enabled').checked = Boolean(row.tax_enabled);
    $('inv-tax-rate').value = String(row.tax_rate ?? state.settings?.default_tax_rate ?? 10);
    $('inv-down-payment').value = asEdit ? String(row.down_payment || 0) : '0';
    if ($('inv-settlement')) $('inv-settlement').value = asEdit ? String(row.settlement_amount || 0) : '0';
    $('inv-signature-mode').value = row.signature_mode || 'digital';
    $('inv-notes').value = row.notes || '';

    populateBankSelect({
      bank_name: row.bank_name,
      bank_account_name: row.bank_account_name,
      bank_account_number: row.bank_account_number,
    });

    state.lastAutoNights = computeDiffDays(row.check_in_date, row.check_out_date);
    state.items = (row.items || []).map((it) => ({
      description: it.description || '',
      qty: Number(it.qty) || 1,
      duration: it.duration ?? null,
      unit_price: Number(it.unit_price) || 0,
      durationManual: true,
    }));

    setSelectedInvType(type, { refreshNo: !asEdit });
    clearFormErrors();
    markFormClean();
  }

  function validateFormClient() {
    const isRoom = getSelectedInvType() === 'room';
    const invNo = ($('inv-no')?.value || '').trim();
    const billTo = ($('inv-bill-to')?.value || '').trim();
    const issueDate = ($('inv-issue-date')?.value || '').trim();
    const dueDate = ($('inv-payment-due')?.value || '').trim();

    if (state.manualNo && !invNo) {
      return { message: 'Nomor invoice wajib diisi saat mode manual.', field: $('inv-no') };
    }
    if (!billTo) {
      return { message: 'Nama tamu / agen (Bill to) wajib diisi.', field: $('inv-bill-to') };
    }
    if (!issueDate) {
      return { message: 'Tanggal terbit wajib diisi.', field: $('inv-issue-date') };
    }
    if (!dueDate) {
      return { message: 'Tanggal jatuh tempo wajib diisi.', field: $('inv-payment-due') };
    }
    if (isRoom) {
      const ci = ($('inv-checkin')?.value || '').trim();
      const co = ($('inv-checkout')?.value || '').trim();
      if (!ci) return { message: 'Tanggal Check-in wajib diisi untuk Invoice Kamar.', field: $('inv-checkin') };
      if (!co) return { message: 'Tanggal Check-out wajib diisi untuk Invoice Kamar.', field: $('inv-checkout') };
      if (co < ci) return { message: 'Tanggal Check-out tidak boleh lebih awal dari Check-in.', field: $('inv-checkout') };
    }

    if (!state.items.length) {
      return { message: 'Minimal harus ada 1 baris item.', field: null };
    }
    const cards = document.querySelectorAll('#inv-items-list .item-card');
    for (let i = 0; i < state.items.length; i += 1) {
      const it = state.items[i];
      const card = cards[i];
      if (!String(it.description || '').trim()) {
        return { message: `Deskripsi item baris #${i + 1} wajib diisi.`, field: card?.querySelector('.inv-item-desc') };
      }
      if (!(Number(it.qty) > 0)) {
        return { message: `Qty item baris #${i + 1} harus lebih dari 0.`, field: card?.querySelector('.inv-item-qty') };
      }
      if (Number(it.unit_price) < 0 || Number.isNaN(Number(it.unit_price))) {
        return { message: `Harga item baris #${i + 1} tidak boleh negatif.`, field: card?.querySelector('.inv-item-price') };
      }
      if (isRoom && !(Number(it.duration) > 0)) {
        return { message: `Jumlah malam baris #${i + 1} wajib minimal 1.`, field: card?.querySelector('.inv-item-dur') };
      }
    }

    const t = computeClientTotals();
    if (t.discType === 'percent' && t.discRaw > 100) {
      return { message: 'Persentase diskon tidak boleh melebihi 100%.', field: $('inv-discount-value') };
    }
    if (t.discType === 'amount' && Math.round(t.discRaw) > t.subtotal) {
      return { message: 'Nominal diskon tidak boleh melebihi Subtotal.', field: $('inv-discount-value') };
    }
    const rawDp = Number($('inv-down-payment')?.value) || 0;
    if (rawDp < 0) return { message: 'Uang Muka (DP) tidak boleh negatif.', field: $('inv-down-payment') };
    if (Math.round(rawDp) > t.totalAmount) {
      return { message: 'Uang Muka (DP) tidak boleh melebihi Total tagihan.', field: $('inv-down-payment') };
    }
    const rawSettlement = Number($('inv-settlement')?.value) || 0;
    if (rawSettlement < 0) return { message: 'Pelunasan tidak boleh negatif.', field: $('inv-settlement') };
    if (Math.round(rawDp) + Math.round(rawSettlement) > t.totalAmount) {
      return { message: 'Total DP dan Pelunasan tidak boleh melebihi Total tagihan.', field: $('inv-settlement') };
    }
    return null;
  }

  // =========================================================================
  // Full-Screen A4 SVG Preview & PDF Share/Save
  // =========================================================================

  function applyPreviewZoom() {
    const stage = $('svg-preview-stage');
    const resetBtn = $('btn-zoom-reset');
    if (resetBtn) resetBtn.textContent = `${state.previewZoom}%`;
    if (stage) {
      stage.style.width = `${state.previewZoom}%`;
    }
  }

  async function openSvgPreview(payload) {
    state.previewPayload = payload;
    state.previewZoom = 100;
    applyPreviewZoom();

    const modal = $('svg-preview-modal');
    const titleEl = $('preview-modal-title');
    const stage = $('svg-preview-stage');
    setStatusBanner($('preview-action-status'), '');

    if (titleEl) titleEl.textContent = payload.invoice_no || 'Pratinjau Draft';
    if (stage) {
      stage.innerHTML = '<div class="state-box">Merender pratinjau A4...</div>';
    }
    openDialog(modal);

    try {
      const svg = await invokeCloud('preview_invoice_svg', { payload });
      if (stage) stage.innerHTML = svg;
    } catch (err) {
      if (stage) {
        stage.innerHTML = `<div class="state-box is-error">Gagal merender pratinjau SVG: ${escapeHtml(extractErrorMessage(err))}</div>`;
      }
    }
  }

  async function savePdfFromPayload(payload, statusEl = null) {
    if (!payload) return;
    if (statusEl) setStatusBanner(statusEl, 'Menyimpan PDF ke folder Downloads...', 'info');
    else showToast('Menyimpan PDF ke Downloads...', 'info');

    try {
      const location = await invokeCloud('save_invoice_pdf', { payload });
      const msg = `PDF tersimpan: ${location}`;
      if (statusEl) setStatusBanner(statusEl, msg, 'success');
      showToast(msg, 'success');
    } catch (err) {
      const msg = `Gagal menyimpan PDF: ${extractErrorMessage(err)}`;
      if (statusEl) setStatusBanner(statusEl, msg, 'error');
      showToast(msg, 'error');
    }
  }

  async function sharePdfFromPayload(payload, statusEl = null) {
    if (!payload) return;
    if (statusEl) setStatusBanner(statusEl, 'Menyiapkan berkas PDF untuk dibagikan...', 'info');
    try {
      await invokeCloud('share_invoice_pdf', { payload });
      const msg = 'Dialog berbagi PDF dibuka.';
      if (statusEl) setStatusBanner(statusEl, msg, 'success');
      if (!isTauri) {
        showToast('Mode mock browser: Share Sheet PDF hanya aktif di aplikasi Android.', 'info');
      }
    } catch (err) {
      const msg = `Gagal membagikan PDF: ${extractErrorMessage(err)}`;
      if (statusEl) setStatusBanner(statusEl, msg, 'error');
      showToast(msg, 'error');
    }
  }

  // =========================================================================
  // Tab 2: Hold Queue
  // =========================================================================

  function renderHoldsList() {
    const stateBox = $('holds-state');
    const listEl = $('holds-list');
    if (!stateBox || !listEl) return;

    if (!state.holds.length) {
      listEl.innerHTML = '';
      stateBox.className = 'state-box';
      stateBox.innerHTML = '<p>Belum ada invoice yang ditahan (Hold).</p><button type="button" id="btn-holds-goto-create" class="btn btn-secondary btn-sm">Buat Invoice Baru</button>';
      stateBox.classList.remove('hidden');
      $('btn-holds-goto-create')?.addEventListener('click', () => switchTab('create'));
      return;
    }

    stateBox.classList.add('hidden');
    listEl.innerHTML = state.holds
      .map((h) => {
        const isRoom = h.invoice_type === 'room';
        const isActive = state.activeHoldId === h.id;
        return `
          <article class="list-card">
            <div class="list-card-top">
              <span class="type-pill ${isRoom ? 'is-room' : 'is-restaurant'}">${isRoom ? 'Kamar' : 'Resto'}</span>
              ${isActive ? '<span class="status-pill is-dp">Sedang Dibuka</span>' : ''}
              <span class="list-card-sub font-mono">${escapeHtml(h.updated_at || '')}</span>
            </div>
            <div class="list-card-main">
              <strong class="list-card-title">${escapeHtml((h.bill_to || '').trim() || '(Tanpa Nama Tamu)')}</strong>
              <strong class="font-mono">${escapeHtml(formatRupiah(h.total_amount))}</strong>
            </div>
            <div class="btn-row">
              <button type="button" class="btn btn-primary btn-sm" data-hold-action="resume" data-id="${escapeHtml(h.id)}">Lanjutkan</button>
              <button type="button" class="btn btn-danger btn-sm" data-hold-action="delete" data-id="${escapeHtml(h.id)}">Hapus</button>
            </div>
          </article>
        `;
      })
      .join('');
  }

  async function loadHolds() {
    const stateBox = $('holds-state');
    const listEl = $('holds-list');
    if (stateBox && !state.holds.length) {
      stateBox.className = 'state-box';
      stateBox.textContent = 'Memuat antrean Hold dari Cloud...';
      stateBox.classList.remove('hidden');
    }

    try {
      state.holds = (await invokeCloud('get_invoice_holds')) || [];
      syncActiveHoldBanner();
      renderHoldsList();
    } catch (err) {
      if (listEl) listEl.innerHTML = '';
      if (stateBox) {
        stateBox.className = 'state-box is-error';
        stateBox.textContent = `Gagal memuat antrean Hold: ${extractErrorMessage(err)}`;
        stateBox.classList.remove('hidden');
      }
    }
  }

  // =========================================================================
  // Tab 3: Archive
  // =========================================================================

  function statusMeta(status) {
    switch (status) {
      case 'paid':
        return { cls: 'is-paid', label: 'Lunas' };
      case 'dp':
        return { cls: 'is-dp', label: 'DP' };
      case 'void':
        return { cls: 'is-void', label: 'Void' };
      default:
        return { cls: 'is-unpaid', label: 'Belum Lunas' };
    }
  }

  function renderArchiveList() {
    const stateBox = $('archive-state');
    const listEl = $('archive-list');
    const pagBar = $('archive-pagination');
    if (!stateBox || !listEl) return;

    if (!state.archiveRows.length) {
      listEl.innerHTML = '';
      pagBar?.classList.add('hidden');
      const hasFilter = Boolean(state.archiveSearch) || state.archiveType !== 'all' || state.archiveStatus !== 'all' || state.archiveYear !== 'all';
      stateBox.className = 'state-box';
      stateBox.innerHTML = hasFilter
        ? '<p>Tidak ada invoice yang cocok dengan filter atau pencarian ini.</p>'
        : '<p>Belum ada arsip invoice di Cloud.</p><button type="button" id="btn-arch-goto-create" class="btn btn-secondary btn-sm">Buat Invoice Pertama</button>';
      stateBox.classList.remove('hidden');
      $('btn-arch-goto-create')?.addEventListener('click', () => switchTab('create'));
      return;
    }

    stateBox.classList.add('hidden');
    listEl.innerHTML = state.archiveRows
      .map((row) => {
        const isRoom = row.invoice_type === 'room';
        const st = statusMeta(row.status);
        return `
          <button type="button" class="list-card-btn" data-archive-id="${escapeHtml(row.id)}">
            <div class="list-card-top">
              <strong class="font-mono">${escapeHtml(row.invoice_no)}</strong>
              <div style="display:flex;gap:6px;">
                <span class="type-pill ${isRoom ? 'is-room' : 'is-restaurant'}">${isRoom ? 'Kamar' : 'Resto'}</span>
                <span class="status-pill ${st.cls}">${st.label}</span>
              </div>
            </div>
            <div class="list-card-main">
              <span class="list-card-title">${escapeHtml(row.bill_to)}</span>
              <strong class="font-mono">${escapeHtml(formatRupiah(row.total_amount))}</strong>
            </div>
            <div class="list-card-top list-card-sub">
              <span>Terbit: ${escapeHtml(formatDateIndo(row.issue_date))}</span>
              <span class="font-mono">Sisa: ${escapeHtml(formatRupiah(row.balance_due))}</span>
            </div>
          </button>
        `;
      })
      .join('');

    if (pagBar) {
      pagBar.classList.toggle('hidden', state.archiveTotalPages <= 1 && state.archivePage <= 1);
      $('archive-page-info').textContent = `Hal ${state.archivePage} / ${state.archiveTotalPages}`;
      $('btn-archive-prev').disabled = state.archivePage <= 1;
      $('btn-archive-next').disabled = state.archivePage >= state.archiveTotalPages;
    }
  }

  async function loadArchiveYears() {
    const sel = $('archive-filter-year');
    if (!sel) return;
    try {
      const years = (await invokeCloud('get_invoice_years')) || [];
      state.archiveYears = years;
      const prev = state.archiveYear || 'all';
      sel.innerHTML = '<option value="all">Semua</option>';
      years.forEach((y) => {
        const opt = document.createElement('option');
        opt.value = y;
        opt.textContent = y;
        sel.appendChild(opt);
      });
      if (prev !== 'all' && years.includes(prev)) {
        sel.value = prev;
      } else {
        sel.value = 'all';
        state.archiveYear = 'all';
      }
    } catch (_) {
      // Non-fatal
    }
  }

  async function loadArchive() {
    const stateBox = $('archive-state');
    const listEl = $('archive-list');
    if (stateBox) {
      stateBox.className = 'state-box';
      stateBox.textContent = 'Memuat arsip invoice...';
      stateBox.classList.remove('hidden');
    }

    const reqSeq = ++state.archiveReqSeq;
    try {
      const res = await invokeCloud('get_invoices', {
        invoiceType: state.archiveType === 'all' ? null : state.archiveType,
        status: state.archiveStatus === 'all' ? null : state.archiveStatus,
        year: state.archiveYear === 'all' ? null : state.archiveYear,
        search: state.archiveSearch || null,
        page: state.archivePage,
        pageSize: state.archivePageSize,
      });
      if (reqSeq !== state.archiveReqSeq) return;
      state.archiveRows = res.items || [];
      state.archivePage = res.page || 1;
      state.archiveTotalPages = res.total_pages || 1;

      $('cnt-unpaid').textContent = String(res.unpaid_count || 0);
      $('cnt-dp').textContent = String(res.dp_count || 0);
      $('cnt-paid').textContent = String(res.paid_count || 0);
      $('cnt-void').textContent = String(res.void_count || 0);

      renderArchiveList();
    } catch (err) {
      if (reqSeq !== state.archiveReqSeq) return;
      if (listEl) listEl.innerHTML = '';
      $('archive-pagination')?.classList.add('hidden');
      if (stateBox) {
        stateBox.className = 'state-box is-error';
        stateBox.textContent = `Gagal memuat arsip: ${extractErrorMessage(err)}`;
        stateBox.classList.remove('hidden');
      }
    }
  }

  function openArchiveDetail(row) {
    state.selectedDetailRow = row;
    const isAdmin = state.user?.role === 'admin';
    const isVoid = row.status === 'void';
    const isRoom = row.invoice_type === 'room';
    const st = statusMeta(row.status);

    const typePill = $('detail-type-pill');
    if (typePill) {
      typePill.className = `type-pill ${isRoom ? 'is-room' : 'is-restaurant'}`;
      typePill.textContent = `${isRoom ? 'Kamar' : 'Resto'} · ${st.label}`;
    }
    $('detail-invoice-no').textContent = row.invoice_no;

    const periodLine = isRoom
      ? `${formatDateIndo(row.check_in_date)} - ${formatDateIndo(row.check_out_date)}`
      : formatDateIndo(row.event_date || row.issue_date);

    const itemsHtml = (row.items || [])
      .map(
        (it) => `
          <div class="detail-item-line">
            <span>${escapeHtml(it.description)} (${escapeHtml(it.qty)}x${it.duration ? ` ${escapeHtml(it.duration)} ${isRoom ? 'mlm' : 'hr'}` : ''})</span>
            <strong class="font-mono">${escapeHtml(formatRupiah(it.line_total))}</strong>
          </div>
        `
      )
      .join('');

    $('detail-body').innerHTML = `
      <div class="detail-row"><span>Tamu / Agen</span><strong>${escapeHtml(row.bill_to)}</strong></div>
      ${row.bill_to_contact ? `<div class="detail-row"><span>Kontak</span><span>${escapeHtml(row.bill_to_contact)}</span></div>` : ''}
      <div class="detail-row"><span>Terbit / Tempo</span><span class="font-mono">${escapeHtml(formatDateIndo(row.issue_date))} / ${escapeHtml(formatDateIndo(row.payment_due))}</span></div>
      <div class="detail-row"><span>${isRoom ? 'Menginap' : 'Tanggal Acara'}</span><span class="font-mono">${escapeHtml(periodLine)}</span></div>
      <div class="detail-items-box">${itemsHtml}</div>
      <div class="detail-row"><span>Total Tagihan</span><strong class="font-mono">${escapeHtml(formatRupiah(row.total_amount))}</strong></div>
      <div class="detail-row"><span>Uang Muka (DP)</span><span class="font-mono">${escapeHtml(formatRupiah(row.down_payment))}</span></div>
      <div class="detail-row"><span>Pelunasan</span><span class="font-mono">${escapeHtml(formatRupiah(row.settlement_amount || 0))}</span></div>
      <div class="detail-row"><span>Sisa Tagihan</span><strong class="font-mono">${escapeHtml(formatRupiah(row.balance_due))}</strong></div>
      ${row.notes ? `<div class="detail-row"><span>Catatan</span><span>${escapeHtml(row.notes)}</span></div>` : ''}
    `;

    $('btn-detail-edit')?.classList.toggle('hidden', isVoid);
    const adminActions = $('detail-admin-actions');
    if (adminActions) adminActions.classList.toggle('hidden', !isAdmin);
    const toggleBtn = $('btn-detail-toggle-status');
    if (toggleBtn) toggleBtn.textContent = isVoid ? 'Aktifkan Kembali' : 'Batalkan (Void)';

    openDialog($('archive-detail-modal'));
  }

  // =========================================================================
  // Tab 4: Catalog & Bank Accounts
  // =========================================================================

  function renderCatalogItemsList() {
    const stateBox = $('catalog-items-state');
    const listEl = $('catalog-items-list');
    if (!stateBox || !listEl) return;

    const filter = state.catalogFilterType;
    const rows = filter === 'all'
      ? state.catalogItems
      : state.catalogItems.filter((it) => it.item_type === filter);

    if (!rows.length) {
      listEl.innerHTML = '';
      stateBox.className = 'state-box';
      stateBox.textContent = 'Belum ada item katalog pada kategori ini. Tambahkan item melalui formulir di atas.';
      stateBox.classList.remove('hidden');
      return;
    }

    stateBox.classList.add('hidden');
    listEl.innerHTML = rows
      .map((it) => {
        const isRoom = it.item_type === 'room';
        return `
          <article class="list-card">
            <div class="list-card-top">
              <span class="type-pill ${isRoom ? 'is-room' : 'is-restaurant'}">${isRoom ? 'Kamar' : 'Resto'}</span>
              <strong class="font-mono">${escapeHtml(formatRupiah(it.unit_price))}</strong>
            </div>
            <div class="list-card-main">
              <strong class="list-card-title">${escapeHtml(it.name)}</strong>
            </div>
            <div class="btn-row">
              <button type="button" class="btn btn-secondary btn-sm" data-cat-action="edit" data-id="${escapeHtml(it.id)}">Edit</button>
              <button type="button" class="btn btn-danger btn-sm" data-cat-action="delete" data-id="${escapeHtml(it.id)}">Hapus</button>
            </div>
          </article>
        `;
      })
      .join('');
  }

  function renderBankAccountsList() {
    const stateBox = $('bank-accounts-state');
    const listEl = $('bank-accounts-list');
    if (!stateBox || !listEl) return;

    const isAdmin = state.user?.role === 'admin';
    $('bank-account-form')?.classList.toggle('hidden', !isAdmin);

    if (!state.banks.length) {
      listEl.innerHTML = '';
      stateBox.className = 'state-box';
      stateBox.textContent = isAdmin
        ? 'Belum ada rekening bank tersimpan. Tambahkan rekening melalui formulir di atas.'
        : 'Belum ada rekening bank tersimpan.';
      stateBox.classList.remove('hidden');
      return;
    }

    stateBox.classList.add('hidden');
    listEl.innerHTML = state.banks
      .map((b) => `
        <article class="list-card">
          <div class="list-card-top">
            <strong>${escapeHtml(b.bank_name)}</strong>
            ${b.is_default ? '<span class="status-pill is-paid">Utama</span>' : ''}
          </div>
          <div class="list-card-sub">${escapeHtml(b.account_name)}</div>
          <div class="font-mono"><strong>${escapeHtml(b.account_number)}</strong></div>
          ${isAdmin ? `
          <div class="btn-row">
            ${!b.is_default ? `<button type="button" class="btn btn-secondary btn-sm" data-bank-action="default" data-id="${escapeHtml(b.id)}">Jadikan Utama</button>` : ''}
            <button type="button" class="btn btn-secondary btn-sm" data-bank-action="edit" data-id="${escapeHtml(b.id)}">Edit</button>
            <button type="button" class="btn btn-danger btn-sm" data-bank-action="delete" data-id="${escapeHtml(b.id)}">Hapus</button>
          </div>` : ''}
        </article>
      `)
      .join('');
  }

  async function loadCatalogAndBanks() {
    try {
      const preferredBank = state.initialized ? getSelectedBankDetails() : null;
      const [items, banks] = await Promise.all([
        invokeCloud('get_invoice_catalog_items', { itemType: null }),
        invokeCloud('get_invoice_bank_accounts'),
      ]);
      state.catalogItems = items || [];
      state.banks = banks || [];
      populateCatalogPickers();
      populateBankSelect(preferredBank);
      renderCatalogItemsList();
      renderBankAccountsList();
    } catch (err) {
      const msg = extractErrorMessage(err);
      const catState = $('catalog-items-state');
      if (catState) {
        catState.className = 'state-box is-error';
        catState.textContent = `Gagal memuat katalog: ${msg}`;
        catState.classList.remove('hidden');
      }
      const bankState = $('bank-accounts-state');
      if (bankState) {
        bankState.className = 'state-box is-error';
        bankState.textContent = `Gagal memuat rekening: ${msg}`;
        bankState.classList.remove('hidden');
      }
    }
  }

  // =========================================================================
  // Tab 5: Settings, Assets & Cloud Users
  // =========================================================================

  function applySettingsToUI(cfg) {
    state.settings = cfg;
    if (!cfg) return;

    const bizHeader = $('header-business-name');
    if (bizHeader) bizHeader.textContent = cfg.business_name || 'ANDA BUNGALOWS & RESTAURANT';

    $('cfg-biz-name').value = cfg.business_name || '';
    $('cfg-biz-address').value = cfg.business_address || '';
    $('cfg-biz-contact').value = cfg.contact_number || '';
    $('cfg-bank-name').value = cfg.bank_name || '';
    $('cfg-bank-no').value = cfg.bank_account_number || '';
    $('cfg-bank-an').value = cfg.bank_account_name || '';
    $('cfg-payment-note').value = cfg.payment_note || '';
    $('cfg-tax-rate').value = String(cfg.default_tax_rate ?? 10);
    $('cfg-issued-city').value = cfg.issued_city || '';
    $('cfg-signer-name').value = cfg.signer_name || '';
    $('cfg-signer-title').value = cfg.signer_title || '';
    $('cfg-signature-mode').value = cfg.signature_mode || 'digital';

    const isSafeRasterDataUri = (uri) =>
      typeof uri === 'string' &&
      /^data:image\/(png|jpeg);base64,[A-Za-z0-9+/=\s]+$/i.test(uri.trim());

    const logoImg = $('settings-logo-preview');
    const logoBadge = $('settings-logo-badge');
    if (logoImg) {
      if (isSafeRasterDataUri(cfg.logo_data_uri)) {
        logoImg.src = cfg.logo_data_uri.trim();
        logoImg.classList.remove('hidden');
      } else {
        logoImg.removeAttribute('src');
        logoImg.classList.add('hidden');
      }
    }
    if (logoBadge) {
      logoBadge.textContent = cfg.has_custom_logo ? 'Logo kustom Cloud aktif' : 'Menggunakan logo bawaan Anda ERP';
    }

    const sigImg = $('settings-sig-preview');
    const sigEmpty = $('settings-sig-empty');
    if (isSafeRasterDataUri(cfg.signature_data_uri)) {
      if (sigImg) {
        sigImg.src = cfg.signature_data_uri.trim();
        sigImg.classList.remove('hidden');
      }
      sigEmpty?.classList.add('hidden');
    } else {
      if (sigImg) {
        sigImg.removeAttribute('src');
        sigImg.classList.add('hidden');
      }
      sigEmpty?.classList.remove('hidden');
    }
  }

  function renderCloudUsersList() {
    const stateBox = $('cloud-users-state');
    const listEl = $('cloud-users-list');
    if (!stateBox || !listEl) return;

    if (!state.users.length) {
      listEl.innerHTML = '';
      stateBox.className = 'state-box';
      stateBox.textContent = 'Belum ada akun pengguna Cloud.';
      stateBox.classList.remove('hidden');
      return;
    }

    stateBox.classList.add('hidden');
    listEl.innerHTML = state.users
      .map((u) => {
        const isSelf = state.user?.id === u.id;
        return `
          <article class="list-card">
            <div class="list-card-top">
              <strong>${escapeHtml(u.full_name)}</strong>
              <span class="status-pill ${u.role === 'admin' ? 'is-paid' : 'is-unpaid'}">${escapeHtml(u.role)}</span>
            </div>
            <div class="list-card-main">
              <span class="font-mono list-card-sub">@${escapeHtml(u.username)}</span>
              ${isSelf ? '<span class="field-hint">(Akun aktif)</span>' : `<button type="button" class="btn btn-danger btn-sm" data-user-delete="${escapeHtml(u.id)}">Hapus</button>`}
            </div>
          </article>
        `;
      })
      .join('');
  }

  async function loadCloudUsers() {
    if (state.user?.role !== 'admin') return;
    const stateBox = $('cloud-users-state');
    if (stateBox) {
      stateBox.className = 'state-box';
      stateBox.textContent = 'Memuat daftar akun pengguna...';
      stateBox.classList.remove('hidden');
    }
    try {
      state.users = (await invokeCloud('cloud_list_users')) || [];
      renderCloudUsersList();
    } catch (err) {
      if (stateBox) {
        stateBox.className = 'state-box is-error';
        stateBox.textContent = `Gagal memuat akun: ${extractErrorMessage(err)}`;
        stateBox.classList.remove('hidden');
      }
    }
  }

  async function handleAssetUpload(kind, fileInput) {
    const file = fileInput?.files?.[0];
    if (!file) return;
    try {
      if (file.size > MAX_ASSET_BYTES) {
        throw new Error(`Ukuran gambar (${Math.ceil(file.size / 1024)} KB) melebihi batas maksimum 500 KB (512.000 byte).`);
      }
      const buffer = await file.arrayBuffer();
      const bytes = new Uint8Array(buffer);
      if (bytes.length > MAX_ASSET_BYTES) {
        throw new Error('Ukuran gambar melebihi batas maksimum 500 KB (512.000 byte).');
      }
      const isPng =
        bytes.length >= 8 &&
        bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47 &&
        bytes[4] === 0x0d && bytes[5] === 0x0a && bytes[6] === 0x1a && bytes[7] === 0x0a;
      const isJpeg = bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff;
      if (!isPng && !isJpeg) {
        throw new Error('Format berkas harus PNG atau JPEG yang valid.');
      }

      let binary = '';
      const chunk = 0x8000;
      for (let i = 0; i < bytes.length; i += chunk) {
        binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
      }
      const dataBase64 = btoa(binary);
      const updated = await invokeCloud('upload_invoice_asset', { kind, dataBase64 });
      applySettingsToUI(updated);
      showToast(`${kind === 'logo' ? 'Logo' : 'Tanda tangan'} Cloud berhasil diperbarui.`, 'success');
    } catch (err) {
      showToast(extractErrorMessage(err), 'error');
    } finally {
      fileInput.value = '';
    }
  }

  // =========================================================================
  // Event Wiring
  // =========================================================================

  function initEvents() {
    // Toast close
    $('btn-toast-close')?.addEventListener('click', () => {
      $('app-toast')?.classList.add('hidden');
    });

    // Confirm modal
    $('btn-confirm-cancel')?.addEventListener('click', () => settleConfirm(false));
    $('btn-confirm-ok')?.addEventListener('click', () => settleConfirm(true));
    $('confirm-modal')?.addEventListener('cancel', (e) => {
      e.preventDefault();
      settleConfirm(false);
    });

    // Ensure mobile virtual keyboard never hides focused input
    document.addEventListener('focusin', (e) => {
      const target = e.target;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT')) {
        setTimeout(() => {
          target.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
        }, 120);
      }
    });

    // Auth Server Panel Toggle
    $('btn-toggle-server-panel')?.addEventListener('click', () => {
      const panel = $('auth-server-panel');
      const btn = $('btn-toggle-server-panel');
      if (!panel || !btn) return;
      const willShow = panel.classList.contains('hidden');
      panel.classList.toggle('hidden', !willShow);
      btn.setAttribute('aria-expanded', willShow ? 'true' : 'false');
    });

    $('btn-test-connection')?.addEventListener('click', async () => {
      const rawUrl = ($('server-url-input')?.value || state.serverUrl || '').trim();
      const statusEl = $('server-conn-status');
      setStatusBanner(statusEl, 'Menguji koneksi ke server...', 'info');
      try {
        const res = await rawInvoke('test_cloud_connection', { url: rawUrl || null });
        setStatusBanner(statusEl, `Terhubung: ${res.service} (v${res.version})`, 'success');
      } catch (err) {
        setStatusBanner(statusEl, extractErrorMessage(err), 'error');
      }
    });

    $('btn-save-server')?.addEventListener('click', async () => {
      const rawUrl = ($('server-url-input')?.value || '').trim();
      const statusEl = $('server-conn-status');
      try {
        const saved = await rawInvoke('set_cloud_server_url', { url: rawUrl });
        state.serverUrl = saved;
        $('auth-server-preview').textContent = saved;
        setStatusBanner(statusEl, `URL server disimpan: ${saved}`, 'success');
      } catch (err) {
        setStatusBanner(statusEl, extractErrorMessage(err), 'error');
      }
    });

    // Login Form
    $('login-form')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const username = ($('login-username')?.value || '').trim();
      const pin = $('login-pin')?.value || '';
      const loginStatus = $('login-status');
      const loginBtn = $('btn-login');

      if (!username || !pin) {
        setStatusBanner(loginStatus, 'Username dan PIN wajib diisi.', 'error');
        return;
      }

      if (loginBtn) loginBtn.disabled = true;
      setStatusBanner(loginStatus, 'Memverifikasi akun ke Cloud...', 'info');
      try {
        const user = await rawInvoke('cloud_login', { username, pin });
        state.user = user;
        $('login-pin').value = '';
        setStatusBanner(loginStatus, '');
        await bootstrapWorkspace();
      } catch (err) {
        setStatusBanner(loginStatus, extractErrorMessage(err), 'error');
      } finally {
        if (loginBtn) loginBtn.disabled = false;
      }
    });

    // Logout
    $('btn-logout')?.addEventListener('click', async () => {
      if (!(await appConfirm('Keluar dari sesi Cloud Anda Invoice?', 'Keluar Akun', 'Keluar'))) return;
      saveDraftToStorage();
      await rawInvoke('cloud_logout').catch(() => {});
      clearSessionAndDomState();
      showAuthScreen('Anda telah keluar dari akun.', 'info');
    });

    // Bottom Navigation
    document.querySelectorAll('.bottom-nav-btn').forEach((btn) => {
      btn.addEventListener('click', () => switchTab(btn.dataset.tab));
    });

    // Invoice Type Toggle
    document.querySelectorAll('[data-inv-type]').forEach((btn) => {
      btn.addEventListener('click', () => {
        if (state.editingId) return;
        setSelectedInvType(btn.dataset.invType, { refreshNo: true });
        syncDirtyUI();
      });
    });

    $('inv-no')?.addEventListener('input', () => {
      if ($('inv-no')?.readOnly) return;
      state.manualNo = Boolean(($('inv-no')?.value || '').trim());
    });

    $('btn-inv-auto-no')?.addEventListener('click', async () => {
      if (state.editingId) return;
      state.manualNo = false;
      await refreshNextInvoiceNo();
    });

    const syncCheckInOutNights = () => {
      if (getSelectedInvType() !== 'room') return;
      const nights = computeDiffDays($('inv-checkin')?.value, $('inv-checkout')?.value);
      const prevAuto = state.lastAutoNights || 1;
      state.lastAutoNights = nights;
      let changed = false;
      state.items.forEach((it) => {
        if (!it.durationManual || Number(it.duration) === prevAuto) {
          it.duration = nights;
          changed = true;
        }
      });
      if (changed) renderItemCards();
      recalcSummaryUI();
      syncDirtyUI();
    };

    $('inv-checkin')?.addEventListener('change', syncCheckInOutNights);
    $('inv-checkout')?.addEventListener('change', syncCheckInOutNights);
    $('inv-issue-date')?.addEventListener('change', () => {
      if (!state.editingId && !state.manualNo) refreshNextInvoiceNo();
    });

    // Dynamic Items Delegation
    const itemsList = $('inv-items-list');
    itemsList?.addEventListener('input', (e) => {
      const card = e.target.closest('.item-card[data-item-idx]');
      if (!card) return;
      const idx = parseInt(card.dataset.itemIdx, 10);
      const item = state.items[idx];
      if (!item) return;

      if (e.target.classList.contains('inv-item-desc')) {
        item.description = e.target.value;
        const typed = item.description.trim().toLowerCase();
        if (typed && !(Number(item.unit_price) > 0)) {
          const type = getSelectedInvType();
          const match = state.catalogItems.find(
            (c) => c.item_type === type && c.name.trim().toLowerCase() === typed
          );
          if (match) {
            item.unit_price = Number(match.unit_price) || 0;
            const priceEl = card.querySelector('.inv-item-price');
            if (priceEl) priceEl.value = String(item.unit_price);
          }
        }
      } else if (e.target.classList.contains('inv-item-qty')) {
        item.qty = parseFloat(e.target.value) || 0;
      } else if (e.target.classList.contains('inv-item-dur')) {
        const raw = e.target.value.trim();
        item.durationManual = true;
        item.duration = raw === '' ? null : (parseFloat(raw) || 0);
      } else if (e.target.classList.contains('inv-item-price')) {
        item.unit_price = parseFloat(e.target.value) || 0;
      }

      const isRoom = getSelectedInvType() === 'room';
      const qtyVal = Math.max(0, Number(item.qty) || 0);
      const durNum = item.duration !== null && item.duration !== undefined ? Number(item.duration) : 0;
      const mult = isRoom ? Math.max(1, durNum || 1) : (durNum > 0 ? durNum : 1);
      const price = Math.max(0, Math.round(Number(item.unit_price) || 0));
      const lineCell = card.querySelector('.inv-item-line-total');
      if (lineCell) lineCell.textContent = formatRupiah(Math.round(qtyVal * mult * price));

      recalcSummaryUI();
      syncDirtyUI();
    });

    itemsList?.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-action="remove-item"]');
      if (!btn || state.items.length <= 1) return;
      const idx = parseInt(btn.dataset.idx, 10);
      if (Number.isNaN(idx)) return;
      state.items.splice(idx, 1);
      renderItemCards();
      recalcSummaryUI();
      syncDirtyUI();
    });

    $('btn-add-item')?.addEventListener('click', () => {
      if (state.items.length >= MAX_ITEMS) return;
      const isRoom = getSelectedInvType() === 'room';
      state.items.push({
        description: '',
        qty: 1,
        duration: isRoom ? state.lastAutoNights || 1 : null,
        unit_price: 0,
        durationManual: false,
      });
      renderItemCards();
      recalcSummaryUI();
      syncDirtyUI();
      const lastDesc = document.querySelector('#inv-items-list .item-card:last-child .inv-item-desc');
      lastDesc?.focus();
    });

    $('inv-catalog-picker')?.addEventListener('change', (e) => {
      const rawId = e.target.value;
      if (!rawId) return;
      const catId = parseInt(rawId, 10);
      const cat = state.catalogItems.find((c) => c.id === catId);
      e.target.value = '';
      if (!cat) return;

      const isRoom = getSelectedInvType() === 'room';
      const defaultDur = isRoom ? state.lastAutoNights || 1 : null;
      const first = state.items[0];
      if (
        state.items.length === 1 &&
        first &&
        !String(first.description || '').trim() &&
        !(Number(first.unit_price) > 0)
      ) {
        first.description = cat.name;
        first.unit_price = Number(cat.unit_price) || 0;
        first.duration = isRoom ? (first.duration || defaultDur) : null;
      } else {
        if (state.items.length >= MAX_ITEMS) {
          showToast(`Maksimal ${MAX_ITEMS} item per invoice.`, 'error');
          return;
        }
        state.items.push({
          description: cat.name,
          qty: 1,
          duration: defaultDur,
          unit_price: Number(cat.unit_price) || 0,
          durationManual: false,
        });
      }
      renderItemCards();
      recalcSummaryUI();
      syncDirtyUI();
    });

    $('btn-mark-paid')?.addEventListener('click', () => {
      const totals = recalcSummaryUI();
      if (totals.totalAmount <= 0) return;
      const dp = Math.min(totals.totalAmount, Math.max(0, Math.round(Number($('inv-down-payment')?.value) || 0)));
      const remaining = Math.max(0, totals.totalAmount - dp);
      if ($('inv-settlement')) $('inv-settlement').value = String(remaining);
      recalcSummaryUI();
      syncDirtyUI();
      showToast('Pelunasan diisi sebesar sisa tagihan (Lunas). Tekan Simpan Invoice untuk menyimpan.', 'info');
    });

    $('inv-bank-select')?.addEventListener('change', () => {
      const val = $('inv-bank-select')?.value || '';
      if (val.startsWith('bank:')) {
        const id = parseInt(val.slice(5), 10);
        const found = state.banks.find((b) => b.id === id);
        if (found) {
          $('inv-bank-name').value = found.bank_name;
          $('inv-bank-account-name').value = found.account_name;
          $('inv-bank-account-number').value = found.account_number;
        }
      }
      syncBankManualVisibility();
      syncDirtyUI();
    });

    $('invoice-form')?.addEventListener('input', (e) => {
      if (e.target.classList?.contains('is-invalid')) {
        e.target.classList.remove('is-invalid');
        e.target.removeAttribute('aria-invalid');
      }
      if (e.target.closest('#inv-items-list')) return;
      recalcSummaryUI();
      syncDirtyUI();
    });

    $('invoice-form')?.addEventListener('change', (e) => {
      if (e.target.closest('#inv-items-list')) return;
      recalcSummaryUI();
      syncDirtyUI();
    });

    const handleReset = async () => {
      if (!(await confirmDiscardIfDirty('mereset formulir'))) return;
      resetInvoiceForm({ keepType: true, markClean: true });
      showToast('Formulir direset.', 'info');
    };
    $('btn-reset-form')?.addEventListener('click', handleReset);
    $('btn-cancel-edit')?.addEventListener('click', handleReset);

    $('btn-duplicate-editing')?.addEventListener('click', async () => {
      state.editingId = null;
      state.editingStatus = 'unpaid';
      state.manualNo = false;
      state.activeHoldId = null;
      setEditLockUI(false);
      syncActiveHoldBanner();
      $('inv-no').value = '';
      $('inv-down-payment').value = '0';
      if ($('inv-settlement')) $('inv-settlement').value = '0';
      $('inv-issue-date').value = getLocalDateStr(0);
      recalcSummaryUI();
      await refreshNextInvoiceNo();
      syncDirtyUI();
      showToast('Salinan siap sebagai invoice baru.', 'info');
    });

    // Preview & PDF from Form
    $('btn-preview-form')?.addEventListener('click', () => {
      const payload = collectFormPayload({
        forCreate: false,
        previewStatus: state.editingId ? state.editingStatus : null,
        includePreviewFields: true,
      });
      openSvgPreview(payload);
    });

    // Hold Invoice
    $('btn-hold-invoice')?.addEventListener('click', async () => {
      if (state.editingId) return;
      const holdBtn = $('btn-hold-invoice');
      if (holdBtn?.disabled) return;
      if (holdBtn) holdBtn.disabled = true;
      const payload = collectFormPayload({ forCreate: true });
      const totals = computeClientTotals();
      const draftBlob = collectDraftBlob();
      try {
        const savedHold = await invokeCloud('save_invoice_hold', {
          payload: {
            id: state.activeHoldId || null,
            invoice_type: payload.invoice_type,
            bill_to: payload.bill_to || '(Tanpa Nama Tamu)',
            total_amount: totals.totalAmount,
            payload_json: JSON.stringify(draftBlob),
          },
        });
        resetInvoiceForm({ keepType: true, markClean: true });
        await loadHolds();
        showToast(`Invoice "${savedHold.bill_to}" disimpan ke antrean Hold.`, 'success');
      } catch (err) {
        showToast(`Gagal menahan invoice: ${extractErrorMessage(err)}`, 'error');
      } finally {
        if (holdBtn) holdBtn.disabled = false;
      }
    });

    // Save / Update Invoice
    $('invoice-form')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      if (state.saveInFlight) return;

      const validation = validateFormClient();
      if (validation) {
        showFormError(validation.message, validation.field);
        return;
      }
      clearFormErrors();

      state.saveInFlight = true;
      const saveBtn = $('btn-save-invoice');
      if (saveBtn) saveBtn.disabled = true;

      try {
        const isEdit = Boolean(state.editingId);
        const holdIdToRemove = state.activeHoldId;
        const payload = collectFormPayload({ forCreate: !isEdit });
        let saved;
        if (isEdit) {
          saved = await invokeCloud('update_invoice', { id: state.editingId, payload });
          showToast(`Perubahan ${saved.invoice_no} disimpan.`, 'success');
        } else {
          saved = await invokeCloud('create_invoice', { payload });
          if (holdIdToRemove) {
            await invokeCloud('delete_invoice_hold', { id: holdIdToRemove }).catch(() => {});
          }
          showToast(`Invoice ${saved.invoice_no} berhasil disimpan.`, 'success');
        }
        populateFormFromRow(saved, true);
        await Promise.allSettled([loadHolds(), loadArchiveYears()]);
      } catch (err) {
        showFormError(`Gagal menyimpan invoice: ${extractErrorMessage(err)}`);
      } finally {
        state.saveInFlight = false;
        if (saveBtn) saveBtn.disabled = false;
      }
    });

    // Auto-save draft on page exit
    const persistOnExit = () => {
      if (isFormDirty()) saveDraftToStorage();
    };
    window.addEventListener('pagehide', persistOnExit);
    window.addEventListener('beforeunload', persistOnExit);
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'hidden') persistOnExit();
    });

    // Hold Queue Actions
    $('btn-refresh-holds')?.addEventListener('click', loadHolds);
    $('holds-list')?.addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-hold-action]');
      if (!btn) return;
      const action = btn.dataset.holdAction;
      const id = parseInt(btn.dataset.id, 10);
      const hold = state.holds.find((h) => h.id === id);
      if (!hold) return;

      if (action === 'resume') {
        if (!(await confirmDiscardIfDirty('membuka invoice Hold ini'))) return;
        try {
          const parsed = JSON.parse(hold.payload_json);
          parsed.activeHoldId = hold.id;
          parsed.editingId = null;
          applyDraftToForm(parsed, { markClean: true });
          switchTab('create');
          showToast(`Melanjutkan Hold: ${hold.bill_to || 'Tanpa Nama'}.`, 'info');
        } catch (err) {
          showToast(`Gagal membaca data Hold: ${extractErrorMessage(err)}`, 'error');
        }
      } else if (action === 'delete') {
        if (btn.disabled) return;
        const ok = await appConfirm(
          `Hapus Hold "${hold.bill_to || 'Tanpa Nama'}" (${formatRupiah(hold.total_amount)})?`,
          'Hapus Hold',
          'Hapus',
          true
        );
        if (!ok) return;
        btn.disabled = true;
        try {
          await invokeCloud('delete_invoice_hold', { id: hold.id });
          if (state.activeHoldId === hold.id) {
            state.activeHoldId = null;
            syncActiveHoldBanner();
          }
          await loadHolds();
          showToast('Hold dihapus.', 'info');
        } catch (err) {
          showToast(`Gagal menghapus Hold: ${extractErrorMessage(err)}`, 'error');
        } finally {
          btn.disabled = false;
        }
      }
    });

    // Archive Search, Filters & Detail Sheet
    $('btn-refresh-archive')?.addEventListener('click', () => {
      loadArchiveYears();
      loadArchive();
    });

    $('archive-search')?.addEventListener('input', (e) => {
      clearTimeout(state.archiveSearchTimer);
      state.archiveSearchTimer = setTimeout(() => {
        state.archiveSearch = e.target.value.trim();
        state.archivePage = 1;
        loadArchive();
      }, 280);
    });

    $('archive-filter-type')?.addEventListener('change', (e) => {
      state.archiveType = e.target.value;
      state.archivePage = 1;
      loadArchive();
    });

    $('archive-filter-status')?.addEventListener('change', (e) => {
      state.archiveStatus = e.target.value;
      state.archivePage = 1;
      loadArchive();
    });

    $('archive-filter-year')?.addEventListener('change', (e) => {
      state.archiveYear = e.target.value;
      state.archivePage = 1;
      loadArchive();
    });

    $('btn-archive-prev')?.addEventListener('click', () => {
      if (state.archivePage > 1) {
        state.archivePage -= 1;
        loadArchive();
      }
    });

    $('btn-archive-next')?.addEventListener('click', () => {
      if (state.archivePage < state.archiveTotalPages) {
        state.archivePage += 1;
        loadArchive();
      }
    });

    $('archive-list')?.addEventListener('click', async (e) => {
      const btn = e.target.closest('[data-archive-id]');
      if (!btn) return;
      const id = parseInt(btn.dataset.archiveId, 10);
      let row = state.archiveRows.find((r) => r.id === id);
      if (!row) return;
      try {
        row = await invokeCloud('get_invoice_detail', { id });
      } catch (_) {
        // Fallback to cached list row if items are already present
      }
      openArchiveDetail(row);
    });

    $('btn-close-detail')?.addEventListener('click', () => closeDialog($('archive-detail-modal')));

    $('btn-detail-preview')?.addEventListener('click', () => {
      const row = state.selectedDetailRow;
      if (!row) return;
      closeDialog($('archive-detail-modal'));
      openSvgPreview(rowToPreviewPayload(row));
    });

    $('btn-detail-save-pdf')?.addEventListener('click', async () => {
      const row = state.selectedDetailRow;
      if (!row) return;
      await savePdfFromPayload(rowToPreviewPayload(row));
    });

    $('btn-detail-edit')?.addEventListener('click', async () => {
      const row = state.selectedDetailRow;
      if (!row) return;
      closeDialog($('archive-detail-modal'));
      if (!(await confirmDiscardIfDirty(`mengedit ${row.invoice_no}`))) return;
      populateFormFromRow(row, true);
      switchTab('create');
      showToast(`Mengedit ${row.invoice_no}.`, 'info');
    });

    $('btn-detail-duplicate')?.addEventListener('click', async () => {
      const row = state.selectedDetailRow;
      if (!row) return;
      closeDialog($('archive-detail-modal'));
      if (!(await confirmDiscardIfDirty(`menduplikasi ${row.invoice_no}`))) return;
      populateFormFromRow(row, false);
      switchTab('create');
      showToast(`Isi ${row.invoice_no} disalin ke invoice baru.`, 'info');
    });

    $('btn-detail-toggle-status')?.addEventListener('click', async () => {
      const btn = $('btn-detail-toggle-status');
      const row = state.selectedDetailRow;
      if (!row || btn?.disabled) return;
      const nextAction = row.status === 'void' ? 'activate' : 'void';
      const promptMsg = nextAction === 'void'
        ? `Batalkan (VOID) invoice ${row.invoice_no} untuk ${row.bill_to}?`
        : `Aktifkan kembali invoice ${row.invoice_no}?`;
      if (!(await appConfirm(promptMsg, 'Konfirmasi Status Invoice', nextAction === 'void' ? 'Batalkan' : 'Aktifkan', nextAction === 'void'))) {
        return;
      }
      if (btn) btn.disabled = true;
      try {
        const updated = await invokeCloud('set_invoice_status', { id: row.id, status: nextAction });
        state.selectedDetailRow = updated;
        openArchiveDetail(updated);
        await loadArchive();
        showToast(`Status ${updated.invoice_no} diperbarui.`, 'success');
      } catch (err) {
        showToast(extractErrorMessage(err), 'error');
      } finally {
        if (btn) btn.disabled = false;
      }
    });

    $('btn-detail-delete')?.addEventListener('click', async () => {
      const btn = $('btn-detail-delete');
      const row = state.selectedDetailRow;
      if (!row || btn?.disabled) return;
      if (!(await appConfirm(`Hapus permanen invoice ${row.invoice_no}? Tindakan ini tidak dapat dibatalkan.`, 'Hapus Permanen', 'Hapus', true))) {
        return;
      }
      if (btn) btn.disabled = true;
      try {
        await invokeCloud('delete_invoice', { id: row.id });
        closeDialog($('archive-detail-modal'));
        await Promise.allSettled([loadArchive(), loadArchiveYears()]);
        showToast(`Invoice ${row.invoice_no} dihapus.`, 'info');
      } catch (err) {
        showToast(extractErrorMessage(err), 'error');
      } finally {
        if (btn) btn.disabled = false;
      }
    });

    // Full-screen SVG Preview controls
    $('btn-close-preview')?.addEventListener('click', () => closeDialog($('svg-preview-modal')));
    $('btn-zoom-in')?.addEventListener('click', () => {
      state.previewZoom = Math.min(200, state.previewZoom + 25);
      applyPreviewZoom();
    });
    $('btn-zoom-out')?.addEventListener('click', () => {
      state.previewZoom = Math.max(75, state.previewZoom - 25);
      applyPreviewZoom();
    });
    $('btn-zoom-reset')?.addEventListener('click', () => {
      state.previewZoom = 100;
      applyPreviewZoom();
    });
    $('btn-preview-save-pdf')?.addEventListener('click', () => {
      savePdfFromPayload(state.previewPayload, $('preview-action-status'));
    });
    $('btn-preview-share-pdf')?.addEventListener('click', () => {
      sharePdfFromPayload(state.previewPayload, $('preview-action-status'));
    });

    // Tab 4: Catalog & Bank Accounts
    $('btn-refresh-catalog')?.addEventListener('click', loadCatalogAndBanks);

    const switchCatalogSubTab = (sub) => {
      state.catalogSubTab = sub;
      const isItems = sub === 'items';
      $('seg-catalog-items')?.classList.toggle('is-active', isItems);
      $('seg-catalog-items')?.setAttribute('aria-selected', isItems ? 'true' : 'false');
      $('seg-catalog-banks')?.classList.toggle('is-active', !isItems);
      $('seg-catalog-banks')?.setAttribute('aria-selected', !isItems ? 'true' : 'false');
      $('catalog-items-panel')?.classList.toggle('hidden', !isItems);
      $('catalog-banks-panel')?.classList.toggle('hidden', isItems);
    };
    $('seg-catalog-items')?.addEventListener('click', () => switchCatalogSubTab('items'));
    $('seg-catalog-banks')?.addEventListener('click', () => switchCatalogSubTab('banks'));

    $('catalog-filter-type')?.addEventListener('change', (e) => {
      state.catalogFilterType = e.target.value;
      renderCatalogItemsList();
    });

    const resetCatalogForm = () => {
      $('cat-item-id').value = '';
      $('cat-item-name').value = '';
      $('cat-item-price').value = '';
      $('cat-form-title').textContent = 'Tambah Item Katalog';
      $('btn-cancel-cat-item')?.classList.add('hidden');
    };

    $('btn-cancel-cat-item')?.addEventListener('click', resetCatalogForm);

    $('catalog-item-form')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const submitBtn = e.currentTarget.querySelector('button[type="submit"]');
      if (submitBtn?.disabled) return;
      const rawId = $('cat-item-id').value;
      const name = ($('cat-item-name').value || '').trim();
      const price = Number($('cat-item-price').value);
      if (!name || Number.isNaN(price) || price < 0) {
        showToast('Nama item dan harga yang valid wajib diisi.', 'error');
        return;
      }
      if (submitBtn) submitBtn.disabled = true;
      try {
        await invokeCloud('save_invoice_catalog_item', {
          payload: {
            id: rawId ? parseInt(rawId, 10) : null,
            item_type: $('cat-item-type').value,
            name,
            unit_price: Math.round(price),
          },
        });
        resetCatalogForm();
        await loadCatalogAndBanks();
        showToast('Item katalog disimpan.', 'success');
      } catch (err) {
        showToast(extractErrorMessage(err), 'error');
      } finally {
        if (submitBtn) submitBtn.disabled = false;
      }
    });

    $('catalog-items-list')?.addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-cat-action]');
      if (!btn) return;
      const id = parseInt(btn.dataset.id, 10);
      const item = state.catalogItems.find((c) => c.id === id);
      if (!item) return;
      if (btn.dataset.catAction === 'edit') {
        $('cat-item-id').value = String(item.id);
        $('cat-item-type').value = item.item_type;
        $('cat-item-name').value = item.name;
        $('cat-item-price').value = String(item.unit_price);
        $('cat-form-title').textContent = `Edit Item: ${item.name}`;
        $('btn-cancel-cat-item')?.classList.remove('hidden');
        $('cat-item-name')?.focus();
      } else if (btn.dataset.catAction === 'delete') {
        if (btn.disabled) return;
        if (!(await appConfirm(`Hapus item katalog "${item.name}"?`, 'Hapus Item', 'Hapus', true))) return;
        btn.disabled = true;
        try {
          await invokeCloud('delete_invoice_catalog_item', { id: item.id });
          await loadCatalogAndBanks();
          showToast('Item katalog dihapus.', 'info');
        } catch (err) {
          showToast(extractErrorMessage(err), 'error');
        } finally {
          btn.disabled = false;
        }
      }
    });

    const resetBankForm = () => {
      $('bank-edit-id').value = '';
      $('bank-name-input').value = '';
      $('bank-account-name-input').value = '';
      $('bank-account-number-input').value = '';
      $('bank-is-default-input').checked = false;
      $('bank-form-title').textContent = 'Tambah Rekening Bank';
      $('btn-cancel-bank')?.classList.add('hidden');
    };

    $('btn-cancel-bank')?.addEventListener('click', resetBankForm);

    $('bank-account-form')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const submitBtn = e.currentTarget.querySelector('button[type="submit"]');
      if (submitBtn?.disabled) return;
      const rawId = $('bank-edit-id').value;
      const bank_name = ($('bank-name-input').value || '').trim();
      const account_name = ($('bank-account-name-input').value || '').trim();
      const account_number = ($('bank-account-number-input').value || '').trim();
      const is_default = Boolean($('bank-is-default-input').checked);
      if (!bank_name || !account_name || !account_number) {
        showToast('Nama bank, atas nama, dan nomor rekening wajib diisi.', 'error');
        return;
      }
      if (submitBtn) submitBtn.disabled = true;
      try {
        await invokeCloud('save_invoice_bank_account', {
          payload: {
            id: rawId ? parseInt(rawId, 10) : null,
            bank_name,
            account_name,
            account_number,
            is_default,
          },
        });
        resetBankForm();
        await loadCatalogAndBanks();
        showToast('Rekening bank disimpan.', 'success');
      } catch (err) {
        showToast(extractErrorMessage(err), 'error');
      } finally {
        if (submitBtn) submitBtn.disabled = false;
      }
    });

    $('bank-accounts-list')?.addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-bank-action]');
      if (!btn) return;
      const id = parseInt(btn.dataset.id, 10);
      const bank = state.banks.find((b) => b.id === id);
      if (!bank) return;
      const action = btn.dataset.bankAction;

      if (action === 'edit') {
        $('bank-edit-id').value = String(bank.id);
        $('bank-name-input').value = bank.bank_name;
        $('bank-account-name-input').value = bank.account_name;
        $('bank-account-number-input').value = bank.account_number;
        $('bank-is-default-input').checked = Boolean(bank.is_default);
        $('bank-form-title').textContent = `Edit Rekening: ${bank.bank_name}`;
        $('btn-cancel-bank')?.classList.remove('hidden');
        $('bank-name-input')?.focus();
      } else if (action === 'default') {
        if (btn.disabled) return;
        btn.disabled = true;
        try {
          await invokeCloud('save_invoice_bank_account', {
            payload: {
              id: bank.id,
              bank_name: bank.bank_name,
              account_name: bank.account_name,
              account_number: bank.account_number,
              is_default: true,
            },
          });
          await loadCatalogAndBanks();
          showToast(`${bank.bank_name} dijadikan rekening utama.`, 'success');
        } catch (err) {
          showToast(extractErrorMessage(err), 'error');
        } finally {
          btn.disabled = false;
        }
      } else if (action === 'delete') {
        if (btn.disabled) return;
        if (!(await appConfirm(`Hapus rekening "${bank.bank_name} - ${bank.account_number}"?`, 'Hapus Rekening', 'Hapus', true))) return;
        btn.disabled = true;
        try {
          await invokeCloud('delete_invoice_bank_account', { id: bank.id });
          await loadCatalogAndBanks();
          showToast('Rekening bank dihapus.', 'info');
        } catch (err) {
          showToast(extractErrorMessage(err), 'error');
        } finally {
          btn.disabled = false;
        }
      }
    });

    // Tab 5: Settings, Theme, Server Modal, PIN, Admin Profile, Assets, Users
    $('btn-toggle-theme')?.addEventListener('click', () => {
      const current = document.documentElement.getAttribute('data-theme');
      applyTheme(current === 'dark' ? 'light' : 'dark');
    });

    $('btn-open-server-modal')?.addEventListener('click', () => {
      $('modal-server-url-input').value = state.serverUrl || '';
      setStatusBanner($('modal-server-status'), '');
      openDialog($('server-url-modal'));
    });

    $('btn-close-server-modal')?.addEventListener('click', () => closeDialog($('server-url-modal')));

    $('btn-modal-test-server')?.addEventListener('click', async () => {
      const url = ($('modal-server-url-input')?.value || '').trim();
      const st = $('modal-server-status');
      setStatusBanner(st, 'Menguji koneksi...', 'info');
      try {
        const res = await rawInvoke('test_cloud_connection', { url: url || null });
        setStatusBanner(st, `Terhubung: ${res.service} (v${res.version})`, 'success');
      } catch (err) {
        setStatusBanner(st, extractErrorMessage(err), 'error');
      }
    });

    $('btn-modal-save-server')?.addEventListener('click', async () => {
      const url = ($('modal-server-url-input')?.value || '').trim();
      const st = $('modal-server-status');
      try {
        const prev = state.serverUrl;
        const saved = await rawInvoke('set_cloud_server_url', { url });
        state.serverUrl = saved;
        $('settings-server-url').textContent = saved;
        closeDialog($('server-url-modal'));
        if (prev !== saved) {
          handleSessionExpired('URL server diubah. Silakan login kembali ke server baru.');
        } else {
          showToast('URL server tetap sama.', 'info');
        }
      } catch (err) {
        setStatusBanner(st, extractErrorMessage(err), 'error');
      }
    });

    $('change-pin-form')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const submitBtn = e.currentTarget.querySelector('button[type="submit"]');
      if (submitBtn?.disabled) return;
      const currentPin = $('pin-current').value;
      const newPin = $('pin-new').value;
      const confirmPin = $('pin-confirm').value;
      if (!currentPin || !newPin) {
        showToast('PIN saat ini dan PIN baru wajib diisi.', 'error');
        return;
      }
      if (newPin !== confirmPin) {
        showToast('Konfirmasi PIN baru tidak cocok.', 'error');
        return;
      }
      if (submitBtn) submitBtn.disabled = true;
      try {
        await invokeCloud('cloud_change_pin', {
          targetUserId: null,
          currentPin,
          newPin,
        });
        $('pin-current').value = '';
        $('pin-new').value = '';
        $('pin-confirm').value = '';
        showToast('PIN berhasil diubah. Silakan login ulang dengan PIN baru jika diminta.', 'success');
      } catch (err) {
        showToast(extractErrorMessage(err), 'error');
      } finally {
        if (submitBtn) submitBtn.disabled = false;
      }
    });

    $('cloud-settings-form')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const submitBtn = e.currentTarget.querySelector('button[type="submit"]');
      if (submitBtn?.disabled) return;
      const payload = {
        business_name: ($('cfg-biz-name').value || '').trim(),
        business_address: ($('cfg-biz-address').value || '').trim(),
        contact_number: ($('cfg-biz-contact').value || '').trim(),
        bank_name: ($('cfg-bank-name').value || '').trim(),
        bank_account_name: ($('cfg-bank-an').value || '').trim(),
        bank_account_number: ($('cfg-bank-no').value || '').trim(),
        payment_note: ($('cfg-payment-note').value || '').trim(),
        default_tax_rate: Math.max(0, Math.min(100, Number($('cfg-tax-rate').value) || 0)),
        issued_city: ($('cfg-issued-city').value || '').trim(),
        signer_name: ($('cfg-signer-name').value || '').trim(),
        signer_title: ($('cfg-signer-title').value || '').trim(),
        signature_mode: $('cfg-signature-mode').value || 'digital',
      };
      if (submitBtn) submitBtn.disabled = true;
      try {
        const updated = await invokeCloud('update_invoice_settings', { payload });
        applySettingsToUI(updated);
        showToast('Pengaturan & profil usaha Cloud disimpan.', 'success');
      } catch (err) {
        showToast(extractErrorMessage(err), 'error');
      } finally {
        if (submitBtn) submitBtn.disabled = false;
      }
    });

    $('upload-logo-input')?.addEventListener('change', (e) => handleAssetUpload('logo', e.target));
    $('upload-sig-input')?.addEventListener('change', (e) => handleAssetUpload('signature', e.target));

    $('btn-clear-logo')?.addEventListener('click', async () => {
      if (!(await appConfirm('Hapus logo kustom dari Cloud dan kembali ke logo bawaan?', 'Hapus Logo', 'Hapus', true))) return;
      try {
        const updated = await invokeCloud('clear_invoice_asset', { kind: 'logo' });
        applySettingsToUI(updated);
        showToast('Logo kustom dihapus.', 'info');
      } catch (err) {
        showToast(extractErrorMessage(err), 'error');
      }
    });

    $('btn-clear-sig')?.addEventListener('click', async () => {
      if (!(await appConfirm('Hapus tanda tangan digital kustom dari Cloud?', 'Hapus TTD', 'Hapus', true))) return;
      try {
        const updated = await invokeCloud('clear_invoice_asset', { kind: 'signature' });
        applySettingsToUI(updated);
        showToast('Tanda tangan digital dihapus.', 'info');
      } catch (err) {
        showToast(extractErrorMessage(err), 'error');
      }
    });

    $('btn-refresh-users')?.addEventListener('click', loadCloudUsers);

    $('create-user-form')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const submitBtn = e.currentTarget.querySelector('button[type="submit"]');
      if (submitBtn?.disabled) return;
      const payload = {
        username: ($('new-user-username').value || '').trim(),
        full_name: ($('new-user-fullname').value || '').trim(),
        pin: $('new-user-pin').value || '',
        role: $('new-user-role').value || 'staff',
      };
      if (!payload.username || !payload.full_name || !payload.pin) {
        showToast('Username, nama lengkap, dan PIN wajib diisi.', 'error');
        return;
      }
      if (submitBtn) submitBtn.disabled = true;
      try {
        await invokeCloud('cloud_create_user', { payload });
        $('new-user-username').value = '';
        $('new-user-fullname').value = '';
        $('new-user-pin').value = '';
        await loadCloudUsers();
        showToast(`Pengguna @${payload.username} ditambahkan.`, 'success');
      } catch (err) {
        showToast(extractErrorMessage(err), 'error');
      } finally {
        if (submitBtn) submitBtn.disabled = false;
      }
    });

    $('cloud-users-list')?.addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-user-delete]');
      if (!btn) return;
      const id = parseInt(btn.dataset.userDelete, 10);
      const user = state.users.find((u) => u.id === id);
      if (!user) return;
      if (!(await appConfirm(`Hapus akun pengguna @${user.username}?`, 'Hapus Pengguna', 'Hapus', true))) return;
      try {
        await invokeCloud('cloud_delete_user', { id });
        await loadCloudUsers();
        showToast(`Akun @${user.username} dihapus.`, 'info');
      } catch (err) {
        showToast(extractErrorMessage(err), 'error');
      }
    });
  }

  document.addEventListener('DOMContentLoaded', () => {
    initEvents();
    startup();
  });
})();
