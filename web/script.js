/*
 * Smart Soil IoT - Modul 3 dashboard.
 * Fungsi murni (format, level, tren) dipisahkan dari kode Vue agar mudah diuji.
 */
(function () {
  "use strict";

  const THEME_KEY = "soil-theme";
  const LIVE_KEY = "soil-live";
  const LIVE_INTERVAL_MS = 5000;
  let storedTheme = null;
  let storedLive = true;
  try {
    storedTheme = window.localStorage.getItem(THEME_KEY);
    const rawLive = window.localStorage.getItem(LIVE_KEY);
    if (rawLive === "false") storedLive = false;
  } catch (_) {
    /* localStorage bisa diblokir; tetap pakai tema terang & mode live aktif */
  }
  if (storedTheme !== "dark" && storedTheme !== "light") {
    storedTheme = window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches
      ? "dark" : "light";
  }
  document.documentElement.dataset.theme = storedTheme;

  const PARAM = Object.freeze({
    moisture: Object.freeze({
      label: "Kelembapan Tanah", short: "Kelembapan", unit: "%", dec: 1,
      field: "moisture_pct", color: "#16a34a",
      lowWarn: 55, lowBad: 40, highWarn: 80, highBad: 90,
    }),
    temperature: Object.freeze({
      label: "Suhu Tanah", short: "Suhu", unit: "\u00b0C", dec: 1,
      field: "temperature_c", color: "#e07b18",
      lowWarn: null, lowBad: null, highWarn: 31, highBad: 35,
    }),
    npk: Object.freeze({
      label: "NPK Tanah", short: "NPK", unit: "%", dec: 1,
      field: "npk_pct", color: "#0d9488",
      lowWarn: 33.3, lowBad: null, highWarn: 66.6, highBad: null,
    }),
    ph: Object.freeze({
      label: "pH Tanah", short: "pH", unit: "", dec: 2,
      field: "ph", color: "#7c5836",
      lowWarn: null, lowBad: null, highWarn: 5, highBad: 6,
    }),
    ec: Object.freeze({
      label: "EC Tanah", short: "EC", unit: "mS/cm", dec: 2,
      field: "ec_ms_cm", color: "#2563eb",
      lowWarn: null, lowBad: null, highWarn: 1.5, highBad: 3,
    }),
  });
  const PARAM_KEYS = Object.freeze(Object.keys(PARAM));

  const MAX_RANGE_DAYS = 366;
  const MAX_RANGE_MS = MAX_RANGE_DAYS * 24 * 3600 * 1000;
  const DEFAULT_RANGE_HOURS = 24;
  const ALERT_RANGE_DAYS = 365;

  /* Ambang indikator kualitas data pada halaman Status Perangkat (persen). */
  const SUSPECT_LIMIT = 10;
  const UNUSABLE_LIMIT = 20;

  const RANGE_PRESETS = Object.freeze([
    Object.freeze({ key: "6h", label: "6 Jam", hours: 6 }),
    Object.freeze({ key: "24h", label: "24 Jam", hours: 24 }),
    Object.freeze({ key: "7d", label: "7 Hari", hours: 7 * 24 }),
    Object.freeze({ key: "30d", label: "30 Hari", hours: 30 * 24 }),
    Object.freeze({ key: "custom", label: "Kustom", hours: null }),
  ]);

  const TAB_GROUPS = Object.freeze([
    Object.freeze({ key: "monitor", label: "Pemantauan" }),
    Object.freeze({ key: "analytics", label: "Analitik & Aksi" }),
    Object.freeze({ key: "manage", label: "Manajemen" }),
  ]);

  const GROWTH_STAGES = Object.freeze([
    Object.freeze({ key: "seedling", label: "Seedling (Bibit)" }),
    Object.freeze({ key: "vegetative", label: "Vegetative (Pertumbuhan)" }),
    Object.freeze({ key: "flowering", label: "Flowering (Berbunga)" }),
    Object.freeze({ key: "fruiting", label: "Fruiting (Berbuah)" }),
    Object.freeze({ key: "harvest", label: "Harvest (Panen)" }),
  ]);

  const EXPERT_SUB_TABS = Object.freeze([
    Object.freeze({ key: "overview", label: "Tanaman & Rekomendasi" }),
    Object.freeze({ key: "plants", label: "Katalog Tanaman" }),
    Object.freeze({ key: "rules", label: "Aturan Perlakuan" }),
    Object.freeze({ key: "plots", label: "Filter Petak" }),
  ]);

  const EXPERT_PRIORITY = Object.freeze({
    low: Object.freeze({ cls: "ok", text: "Rendah" }),
    normal: Object.freeze({ cls: "warn", text: "Normal" }),
    urgent: Object.freeze({ cls: "bad", text: "Mendesak" }),
  });

  const TABS = Object.freeze([
    Object.freeze({
      key: "ringkasan",
      group: "monitor",
      label: "Ringkasan",
      icon: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z",
    }),
    Object.freeze({
      key: "detail",
      group: "monitor",
      label: "Detail Perangkat",
      icon: "M12 3a9 9 0 1 0 9 9M12 8v5l3 2M21 3v6h-6",
    }),
    Object.freeze({
      key: "banding",
      group: "monitor",
      label: "Perbandingan",
      icon: "M4 20V10M10 20V4M16 20v-6M22 20H2",
    }),
    Object.freeze({
      key: "status",
      group: "monitor",
      label: "Status Sensor",
      icon: "M3 12h4l3-8 4 16 3-8h4",
    }),
    Object.freeze({
      key: "analisis",
      group: "analytics",
      label: "Analisis & Rekomendasi",
      icon: "M3 3v18h18M7 15l4-4 3 3 5-6",
    }),
    Object.freeze({
      key: "pakar",
      group: "analytics",
      label: "Sistem Pakar",
      icon: "M12 21v-8M12 13c0-4 3-6 7-6 0 4-3 7-7 7zM12 15c0-3-2-5-6-5 0 3 2 5 6 5z",
    }),
    Object.freeze({
      key: "peringatan",
      group: "analytics",
      label: "Peringatan",
      icon: "M18 8a6 6 0 0 0-12 0c0 7-3 7-3 9h18c0-2-3-2-3-9M13.7 21a2 2 0 0 1-3.4 0",
    }),
    Object.freeze({
      key: "perangkat_m2",
      group: "manage",
      label: "Kontrol Perangkat",
      roles: Object.freeze(["Admin", "Operator"]),
      icon: "M12 6V4m0 16v-2m8-6h2M2 12h2m13.66 5.66l1.41 1.41M4.93 4.93l1.41 1.41m11.32 0l1.41-1.41M4.93 19.07l1.41-1.41M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
    }),
    Object.freeze({
      key: "pengguna_m2",
      group: "manage",
      label: "Pengguna & Peran",
      roles: Object.freeze(["Admin"]),
      icon: "M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2M9 7a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM23 21v-2a4 4 0 0 0-3-3.87",
    }),
  ]);

  const DEV_COLORS = ["#2f7d4f", "#2563eb", "#0d9488", "#65a30d", "#7c3aed", "#b45309"];

  const STATUS = {
    online: { cls: "ok", text: "Online" },
    stale: { cls: "warn", text: "Tertunda" },
    offline: { cls: "bad", text: "Offline" },
    no_data: { cls: "none", text: "Belum ada data" },
  };

  const QUALITY_LABEL = {
    good: { cls: "ok", text: "Valid" },
    suspect: { cls: "warn", text: "Mencurigakan" },
    bad: { cls: "bad", text: "Rusak" },
    calibrating: { cls: "info", text: "Kalibrasi" },
  };

  const NPK_CAT = {
    too_little: { cls: "warn", text: "NPK Kurang" },
    ideal: { cls: "ok", text: "NPK Ideal" },
    too_much: { cls: "bad", text: "NPK Berlebih" },
  };

  const ALERT_LEVEL = {
    info: { cls: "info", text: "Info" },
    warning: { cls: "warn", text: "Waspada" },
    critical: { cls: "bad", text: "Bahaya" },
  };

  const TREND_TXT = {
    rising: { cls: "rising", text: "Naik", icon: "\u25b2" },
    falling: { cls: "falling", text: "Turun", icon: "\u25bc" },
    stable: { cls: "stable", text: "Stabil", icon: "\u2192" },
  };

  const EMPTY_HEALTH = {
    status: "no_data", last_seen: null, sample_count: 0,
    unusable_ratio: 0, suspect_ratio: 0, gap_count: 0, score: 0,
  };

  function isNum(value) {
    return typeof value === "number" && Number.isFinite(value);
  }

  function formatNumber(value, dec) {
    if (!isNum(value)) return "\u2014";
    const digits = isNum(dec) ? dec : 2;
    return value.toLocaleString("id-ID", {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    });
  }

  function formatSigned(value, dec) {
    if (!isNum(value)) return "\u2014";
    return (value > 0 ? "+" : "") + formatNumber(value, dec);
  }

  function formatValue(key, value) {
    const cfg = PARAM[key];
    if (!cfg) return "\u2014";
    const text = formatNumber(value, cfg.dec);
    if (text === "\u2014") return text;
    return cfg.unit ? text + " " + cfg.unit : text;
  }

  function formatArea(value) {
    return isNum(value) ? formatNumber(value, 2) + " ha" : "\u2014";
  }

  function formatCoord(lat, lng) {
    if (!isNum(lat) || !isNum(lng)) return "\u2014";
    return formatNumber(lat, 5) + ", " + formatNumber(lng, 5);
  }

  function formatDateTime(iso) {
    if (!iso) return "\u2014";
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return "\u2014";
    return d.toLocaleString("id-ID", {
      day: "2-digit", month: "short", year: "numeric",
      hour: "2-digit", minute: "2-digit",
    });
  }

  function toInputValue(date) {
    const d = new Date(date);
    if (Number.isNaN(d.getTime())) return "";
    const pad = function (value) { return String(value).padStart(2, "0"); };
    return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate()) +
      "T" + pad(d.getHours()) + ":" + pad(d.getMinutes());
  }

  function parseInputDate(value) {
    if (!value) return null;
    const d = new Date(value);
    return Number.isNaN(d.getTime()) ? null : d;
  }

  function timeAgo(iso) {
    if (!iso) return "Belum ada data";
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return "Belum ada data";
    const minutes = Math.max(0, Math.round((Date.now() - d.getTime()) / 60000));
    if (minutes < 1) return "Baru saja";
    if (minutes < 60) return minutes + " menit lalu";
    if (minutes < 48 * 60) return Math.round(minutes / 60) + " jam lalu";
    return Math.round(minutes / 1440) + " hari lalu";
  }

  function formatInterval(secs) {
    if (!isNum(secs) || secs <= 0) return "\u2014";
    if (secs % 604800 === 0) return secs / 604800 + " minggu";
    if (secs % 86400 === 0) return secs / 86400 + " hari";
    if (secs % 3600 === 0) return secs / 3600 + " jam";
    if (secs % 60 === 0) return secs / 60 + " menit";
    return secs + " detik";
  }

  function axisLabel(iso, spanHours, compact) {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return "";
    const hours = isNum(spanHours) ? spanHours : 24;
    if (hours <= 24) {
      return d.toLocaleTimeString("id-ID", { hour: "2-digit", minute: "2-digit" });
    }
    if (hours <= 7 * 24) {
      if (compact) {
        return d.toLocaleDateString("id-ID", { day: "2-digit", month: "2-digit" }) + " " +
          d.toLocaleTimeString("id-ID", { hour: "2-digit", minute: "2-digit" });
      }
      return d.toLocaleString("id-ID", {
        day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit",
      });
    }
    if (hours <= 90 * 24) {
      return d.toLocaleDateString("id-ID", { day: "2-digit", month: "short" });
    }
    return d.toLocaleDateString("id-ID", { day: "2-digit", month: "short", year: "2-digit" });
  }

  function computePresetWindow(presetKey, nowMs) {
    const found = RANGE_PRESETS.find(function (p) { return p.key === presetKey; });
    if (!found || !isNum(found.hours)) return null;
    const end = new Date(nowMs);
    const start = new Date(nowMs - found.hours * 3600000);
    return { from: start, to: end };
  }

  function formatPlantLabel(raw) {
    if (!raw) return "\u2014";
    return String(raw)
      .replace(/[-_]+/g, " ")
      .trim()
      .split(/\s+/)
      .map(function (w) { return w ? w.charAt(0).toUpperCase() + w.slice(1) : ""; })
      .join(" ");
  }

  function localizeText(text) {
    if (!text) return "";
    return String(text).replace(/(\d+)\.(\d+)/g, "$1,$2");
  }

  function localizeAlertMessage(msg) {
    if (!msg) return "";
    return localizeText(String(msg).replace(/waterlogging/gi, "genangan air"));
  }

  function friendlyErrorMessage(status, fallback) {
    if (status === 401) return "Sesi Anda telah berakhir. Silakan masuk kembali.";
    if (status === 403) return "Anda tidak memiliki izin untuk mengakses data ini.";
    if (status === 404) return "Data yang diminta tidak tersedia di server.";
    if (status >= 500) return "Server sedang mengalami gangguan sementara. Silakan coba lagi.";
    return fallback || "Tidak dapat memuat data dari server. Periksa koneksi lalu coba lagi.";
  }

  function healthReasonText(row) {
    if (!row || !row.status) return "";
    const status = row.status.key;
    const valid = isNum(row.validPct) ? row.validPct : 0;
    if (status === "no_data") return "Belum ada data masuk dalam 24 jam terakhir.";
    if (status === "offline") {
      const ago = row.health && row.health.last_seen ? timeAgo(row.health.last_seen) : "lama";
      return "Skor turun karena perangkat offline sejak " + ago + "; " + valid + "% sampel 24 jam terakhir valid.";
    }
    if (status === "stale") {
      return "Pengiriman data tertunda; " + valid + "% sampel 24 jam terakhir valid.";
    }
    if (row.dq && row.dq.cls === "bad") {
      return "Koneksi aktif, namun proporsi data tidak layak pakai tinggi (" + row.unusablePct + "%).";
    }
    if (row.dq && row.dq.cls === "warn") {
      return "Koneksi aktif, tetapi ada " + row.suspectPct + "% sampel mencurigakan yang perlu diperiksa.";
    }
    return "Koneksi stabil dengan " + valid + "% pembacaan valid dalam 24 jam terakhir.";
  }

  function shortId(id) {
    return id ? String(id).slice(0, 8) : "\u2014";
  }

  function classifyLevel(key, value, reading) {
    if (!isNum(value)) return { level: null, text: "\u2014", cls: "none" };
    if (key === "npk" && reading && reading.npk_category) {
      if (reading.npk_category === "ideal") return { level: 0, text: "Normal", cls: "ok" };
      if (reading.npk_category === "too_little") return { level: 1, text: "Waspada", cls: "warn" };
      return { level: 2, text: "Bahaya", cls: "bad" };
    }
    const cfg = PARAM[key];
    if (!cfg) return { level: null, text: "\u2014", cls: "none" };
    const bad = (cfg.highBad != null && value > cfg.highBad) ||
      (cfg.lowBad != null && value < cfg.lowBad);
    if (bad) return { level: 2, text: "Bahaya", cls: "bad" };
    const warn = (cfg.highWarn != null && value > cfg.highWarn) ||
      (cfg.lowWarn != null && value < cfg.lowWarn);
    if (warn) return { level: 1, text: "Waspada", cls: "warn" };
    return { level: 0, text: "Normal", cls: "ok" };
  }

  function thresholdText(key) {
    const cfg = PARAM[key];
    if (!cfg) return "";
    const unit = cfg.unit ? " " + cfg.unit : "";
    const warn = [];
    const bad = [];
    if (cfg.lowWarn != null) warn.push("< " + formatNumber(cfg.lowWarn, cfg.dec) + unit);
    if (cfg.highWarn != null) warn.push("> " + formatNumber(cfg.highWarn, cfg.dec) + unit);
    if (cfg.lowBad != null) bad.push("< " + formatNumber(cfg.lowBad, cfg.dec) + unit);
    if (cfg.highBad != null) bad.push("> " + formatNumber(cfg.highBad, cfg.dec) + unit);
    const parts = [];
    if (warn.length) parts.push("Waspada " + warn.join(" / "));
    if (bad.length) parts.push("Bahaya " + bad.join(" / "));
    return parts.length ? parts.join(" \u00b7 ") : "Tanpa ambang khusus";
  }

  function describeTrend(change, key) {
    if (!change || !isNum(change.delta)) return null;
    const cfg = PARAM[key];
    const meta = TREND_TXT[change.direction] || TREND_TXT.stable;
    const unit = cfg && cfg.unit ? " " + cfg.unit : "";
    const dec = cfg ? cfg.dec : 2;
    return {
      cls: meta.cls,
      text: meta.text,
      icon: meta.icon,
      label: meta.text,
      delta: formatSigned(change.delta, dec) + unit,
      percent: isNum(change.percent) ? formatSigned(change.percent, 1) + "%" : "tidak tersedia",
    };
  }

  function statusMeta(health) {
    const status = health && health.status && STATUS[health.status] ? health.status : "no_data";
    return { key: status, cls: STATUS[status].cls, text: STATUS[status].text };
  }

  function qualityMeta(reading) {
    if (!reading || !reading.quality) return { cls: "none", text: "Belum ada data" };
    const meta = QUALITY_LABEL[reading.quality];
    return meta ? { cls: meta.cls, text: meta.text } : { cls: "info", text: String(reading.quality) };
  }

  function alertLevelMeta(level) {
    return ALERT_LEVEL[level] || { cls: "info", text: String(level || "Info") };
  }

  function npkMeta(reading) {
    if (!reading || !reading.npk_category) return null;
    return NPK_CAT[reading.npk_category] || null;
  }

  function clampPct(value) {
    return Math.min(100, Math.max(0, Math.round(value)));
  }

  function healthBand(pct) {
    if (pct >= 70) return "good";
    if (pct >= 40) return "fair";
    return "poor";
  }

  function scoreColor(pct) {
    if (pct < 40) return "#dc2626";
    if (pct < 70) return "#d97706";
    return "#16a34a";
  }
  const SESSION_TOKEN_KEY = "m2_token";
  const SESSION_USER_KEY = "m2_user";

  function readStoredSession() {
    try {
      const token = window.sessionStorage.getItem(SESSION_TOKEN_KEY) || "";
      const rawUser = window.sessionStorage.getItem(SESSION_USER_KEY);
      const user = rawUser ? JSON.parse(rawUser) : null;
      if (token && user && user.username && user.role) return { token, user };
    } catch (_) {
      /* abaikan jika sessionStorage diblokir */
    }
    return { token: "", user: null };
  }

  function saveStoredSession(token, user) {
    try {
      if (token && user) {
        window.sessionStorage.setItem(SESSION_TOKEN_KEY, token);
        window.sessionStorage.setItem(SESSION_USER_KEY, JSON.stringify(user));
      } else {
        window.sessionStorage.removeItem(SESSION_TOKEN_KEY);
        window.sessionStorage.removeItem(SESSION_USER_KEY);
      }
    } catch (_) {
      /* abaikan jika sessionStorage diblokir */
    }
  }

  async function fetchJson(url, allow404, authToken) {
    const headers = { Accept: "application/json" };
    if (authToken) headers.Authorization = "Bearer " + authToken;
    const response = await fetch(url, { headers: headers });
    if (allow404 && response.status === 404) return null;
    if (!response.ok) {
      let detail = "";
      try {
        const body = await response.json();
        if (body && (body.error || body.message)) detail = String(body.error || body.message);
      } catch (_) {
        /* balasan bukan JSON */
      }
      const userMessage = friendlyErrorMessage(response.status, detail);
      const err = new Error(userMessage);
      err.status = response.status;
      err.userMessage = userMessage;
      err.technicalDetail = (detail ? detail + " \u2014 " : "") + url + " (HTTP " + response.status + ")";
      throw err;
    }
    return response.json();
  }

  async function postJson(url, payload, authToken) {
    const headers = { "Content-Type": "application/json", Accept: "application/json" };
    if (authToken) headers.Authorization = "Bearer " + authToken;
    const response = await fetch(url, {
      method: "POST",
      headers: headers,
      body: JSON.stringify(payload),
    });
    let body = {};
    try {
      body = await response.json();
    } catch (_) {
      /* balasan bukan JSON */
    }
    return { ok: response.ok, status: response.status, body: body };
  }

  if (!window.Vue) {
    const appRoot = document.getElementById("app");
    if (appRoot) appRoot.removeAttribute("v-cloak");
    const main = document.querySelector("main") || document.body;
    main.innerHTML = '<div class="empty-state"><h2>Vue gagal dimuat</h2><p>Periksa koneksi ke CDN cdnjs lalu muat ulang halaman.</p></div>';
    return;
  }

  Vue.createApp({
    data: function () {
      const now = new Date();
      const rangeStart = new Date(now.getTime() - DEFAULT_RANGE_HOURS * 3600000);
      const alertStart = new Date(now.getTime() - ALERT_RANGE_DAYS * 24 * 3600 * 1000);
      const saved = readStoredSession();
      return {
        authToken: saved.token,
        authUser: saved.user,
        demoAvailable: false,
        loginNotice: "",
        loginUsername: "",
        loginPassword: "",
        loginBusy: false,
        loginError: "",
        m2State: { network_online: true, devices: [], offline_buffer: [], users: [] },
        m2Busy: false,
        m2Msg: "",
        m2MsgType: "ok",
        confirmDialog: null,
        intervalDrafts: {},
        ownerDrafts: {},
        roleDrafts: {},
        regForm: {
          device_id: "",
          nama: "",
          tipe: "",
          initial_interval_sec: 20,
          owner_username: "",
          plot_id: "",
          plot_name: "",
          plant: "",
          area_ha: 1.0,
        },
        newUserForm: { username: "", password: "", role: "Operator" },
        devices: [],
        overview: null,
        alerts: [],
        latestByDevice: {},
        healthByDevice: {},
        selectedDeviceId: "",
        selectedParam: "moisture",
        rangePreset: "24h",
        customRangeOpen: false,
        fromInput: toInputValue(rangeStart),
        toInput: toInputValue(now),
        maxDateTime: toInputValue(now),
        rangeFrom: rangeStart.toISOString(),
        rangeTo: now.toISOString(),
        tab: "ringkasan",
        sidebarOpen: false,
        detailSeries: null,
        compareParam: "moisture",
        compareSeries: {},
        analysisData: null,
        forecastData: null,
        prescriptionData: null,
        selectedHorizon: "all",
        analysisError: "",
        analysisErrorDetail: "",
        forecastError: "",
        prescriptionError: "",
        analysisLoading: false,
        anomalyParamFilter: "all",
        anomalySeverityFilter: "all",
        alertLevelFilter: "all",
        alertDeviceFilter: "all",
        alertFromInput: toInputValue(alertStart),
        alertToInput: toInputValue(now),
        pending: 0,
        allPending: 0,
        loaded: false,
        statusFilter: "all",
        problemOnly: false,
        error: "",
        errorDetail: "",
        updatedAt: "",
        liveEnabled: storedLive,
        theme: storedTheme,
        expertSubTab: "overview",
        expertUnavailable: false,
        expertBusy: false,
        expertStage: "vegetative",
        expertHours: 24,
        expertPlants: [],
        expertRecommendations: [],
        expertRulesByPlant: {},
        expertOverviewError: "",
        expertPlantForm: { display_name: "", plant_id: "", applicable_stages: [], notes: "" },
        expertPlantStatus: "",
        expertPlantStatusType: "ok",
        expertRuleForm: {
          rule_id: "",
          plant_id: "",
          risk_kind: "waterlogging",
          min_level: "high",
          priority: "normal",
          action: "",
          stage: "",
          rationale: "",
        },
        expertRuleAdvOpen: false,
        expertRuleStatus: "",
        expertRuleStatusType: "ok",
        expertRulesFilter: "",
        expertAssignForm: { plant_id: "", plot_id: "" },
        expertAssignStatus: "",
        expertAssignStatusType: "ok",
        expertPlotsFilter: "",
        expertFilteredPlots: [],
        growthStages: GROWTH_STAGES,
        expertSubTabs: EXPERT_SUB_TABS,
        param: PARAM,
        metricKeys: PARAM_KEYS,
        tabs: TABS,
        rangePresets: RANGE_PRESETS,
        SUSPECT_LIMIT: SUSPECT_LIMIT,
        UNUSABLE_LIMIT: UNUSABLE_LIMIT,
      };
    },

    computed: {
      isLoading: function () {
        return this.pending > 0;
      },
      rangeInfo: function () {
        const from = new Date(this.rangeFrom);
        const to = new Date(this.rangeTo);
        const hours = Math.max(1, (to.getTime() - from.getTime()) / 3600000);
        return {
          from: from,
          to: to,
          hours: hours,
          label: formatDateTime(this.rangeFrom) + " \u2014 " + formatDateTime(this.rangeTo),
        };
      },
      rangeError: function () {
        const from = parseInputDate(this.fromInput);
        const to = parseInputDate(this.toInput);
        const max = parseInputDate(this.maxDateTime) || new Date();
        if (!from || !to) return "Isi tanggal dan jam mulai serta akhir.";
        if (from.getTime() > max.getTime()) return "Waktu mulai tidak boleh melewati waktu sekarang.";
        if (to.getTime() > max.getTime()) return "Waktu akhir tidak boleh melewati waktu sekarang.";
        if (from.getTime() >= to.getTime()) return "Waktu mulai harus lebih awal dari waktu akhir.";
        if (to.getTime() - from.getTime() > MAX_RANGE_MS) return "Rentang maksimal 1 tahun (366 hari).";
        return "";
      },
      alertRangeError: function () {
        const from = parseInputDate(this.alertFromInput);
        const to = parseInputDate(this.alertToInput);
        const max = parseInputDate(this.maxDateTime) || new Date();
        if (from && from.getTime() > max.getTime()) {
          return "Waktu awal peringatan tidak boleh melewati waktu sekarang.";
        }
        if (to && to.getTime() > max.getTime()) {
          return "Waktu akhir peringatan tidak boleh melewati waktu sekarang.";
        }
        if (from && to && from.getTime() >= to.getTime()) {
          return "Waktu awal peringatan harus lebih awal dari waktu akhir.";
        }
        if (from && to && to.getTime() - from.getTime() > MAX_RANGE_MS) {
          return "Rentang peringatan maksimal 1 tahun (366 hari).";
        }
        return "";
      },
      showGlobalRange: function () {
        return this.tab === "detail" || this.tab === "banding" || this.tab === "analisis";
      },
      viewState: function () {
        if (this.devices.length) return "ready";
        if (this.allPending > 0 || !this.loaded) return "loading";
        if (this.error) return "error";
        return "empty";
      },
      visibleTabs: function () {
        const role = this.authUser ? this.authUser.role : "";
        return this.tabs.filter(function (t) {
          return !t.roles || t.roles.indexOf(role) !== -1;
        });
      },
      groupedTabs: function () {
        const visible = this.visibleTabs;
        return TAB_GROUPS
          .map(function (group) {
            return {
              key: group.key,
              label: group.label,
              items: visible.filter(function (item) { return item.group === group.key; }),
            };
          })
          .filter(function (group) { return group.items.length > 0; });
      },
      activeTabLabel: function () {
        const key = this.tab;
        const found = this.visibleTabs.find(function (item) { return item.key === key; });
        return found ? found.label : "Ringkasan";
      },
      isDark: function () {
        return this.theme === "dark";
      },
      plotsById: function () {
        const map = {};
        const plots = this.overview && Array.isArray(this.overview.plots) ? this.overview.plots : [];
        plots.forEach(function (item) {
          if (item && item.plot && item.plot.plot_id) map[item.plot.plot_id] = item.plot;
        });
        return map;
      },
      conditionRows: function () {
        const self = this;
        return this.devices.map(function (device) {
          const latest = self.latestByDevice[device.device_id] || null;
          return {
            device: device,
            latest: latest,
            health: self.healthFor(device),
            status: statusMeta(self.healthFor(device)),
            quality: qualityMeta(latest),
            npk: npkMeta(latest),
            plot: device.plot_id ? self.plotsById[device.plot_id] || null : null,
            metrics: self.metricKeys.map(function (key) {
              const value = latest ? latest[PARAM[key].field] : null;
              return { key: key, value: value, level: classifyLevel(key, value, latest) };
            }),
          };
        });
      },
      selectedRow: function () {
        const id = this.selectedDeviceId;
        return this.conditionRows.find(function (row) { return row.device.device_id === id; }) ||
          this.conditionRows[0] || null;
      },
      selectedLatest: function () {
        return this.selectedRow ? this.selectedRow.latest : null;
      },
      selectedQuality: function () {
        return qualityMeta(this.selectedLatest);
      },
      selectedNpk: function () {
        return npkMeta(this.selectedLatest);
      },
      selectedPlot: function () {
        const device = this.selectedRow ? this.selectedRow.device : null;
        return device && device.plot_id ? this.plotsById[device.plot_id] || null : null;
      },
      selectedTrend: function () {
        return this.detailSeries ? describeTrend(this.detailSeries.change, this.selectedParam) : null;
      },
      historyHasData: function () {
        const buckets = this.detailSeries && this.detailSeries.buckets ? this.detailSeries.buckets : [];
        return buckets.some(function (bucket) { return isNum(bucket.mean); });
      },
      intervalText: function () {
        return this.detailSeries ? formatInterval(this.detailSeries.interval_secs) : "\u2014";
      },
      compareHasData: function () {
        const series = this.compareSeries;
        return Object.keys(series).some(function (deviceId) {
          const buckets = series[deviceId] && series[deviceId].buckets;
          return Array.isArray(buckets) && buckets.some(function (bucket) { return isNum(bucket.mean); });
        });
      },
      filteredAlerts: function () {
        const self = this;
        const from = parseInputDate(this.alertFromInput);
        const to = parseInputDate(this.alertToInput);
        const fromMs = from ? from.getTime() : -Infinity;
        const toMs = to ? to.getTime() : Infinity;
        const selected = this.alertDeviceFilter === "all" ? null :
          this.devices.find(function (d) { return d.device_id === self.alertDeviceFilter; }) || null;
        const rows = this.alerts.filter(function (alert) {
          if (self.alertLevelFilter !== "all" && alert.level !== self.alertLevelFilter) return false;
          if (selected) {
            if (!selected.plot_id || selected.plot_id !== alert.plot_id) return false;
          }
          const ts = Date.parse(alert.ts);
          return !Number.isFinite(ts) || (ts >= fromMs && ts <= toMs);
        });
        rows.sort(function (a, b) { return Date.parse(b.ts) - Date.parse(a.ts); });
        return rows;
      },
      statusRows: function () {
        const self = this;
        return this.devices.map(function (device) {
          const health = self.healthFor(device);
          const latest = self.latestFor(device);
          const pct = clampPct((health.score || 0) * 100);
          const suspectPct = clampPct((health.suspect_ratio || 0) * 100);
          const unusablePct = Math.min(clampPct((health.unusable_ratio || 0) * 100), 100 - suspectPct);
          const status = statusMeta(health);
          let dq = { cls: "ok", text: "Data bersih" };
          if (health.status === "no_data") dq = { cls: "none", text: "Belum ada data" };
          else if (unusablePct >= UNUSABLE_LIMIT) dq = { cls: "bad", text: "Tidak layak pakai \u2014 perlu kalibrasi" };
          else if (suspectPct >= SUSPECT_LIMIT) dq = { cls: "warn", text: "Mencurigakan \u2014 perlu dicek" };
          const problem = status.key === "offline" || status.key === "stale" ||
            dq.cls === "bad" || dq.cls === "warn" || (status.key !== "no_data" && pct < 40);
          return {
            device: device,
            health: health,
            status: status,
            scorePct: pct,
            scoreColor: scoreColor(pct),
            suspectPct: suspectPct,
            unusablePct: unusablePct,
            validPct: health.status === "no_data" ? 0 : Math.max(0, 100 - suspectPct - unusablePct),
            dq: dq,
            problem: problem,
            quality: qualityMeta(latest),
          };
        });
      },
      statusCounts: function () {
        const counts = { online: 0, stale: 0, offline: 0, no_data: 0 };
        this.statusRows.forEach(function (row) {
          if (counts[row.status.key] != null) counts[row.status.key] += 1;
        });
        return counts;
      },
      avgHealth: function () {
        if (!this.statusRows.length) return 0;
        const total = this.statusRows.reduce(function (sum, row) { return sum + row.scorePct; }, 0);
        return Math.round(total / this.statusRows.length);
      },
      avgHealthColor: function () {
        return scoreColor(this.avgHealth);
      },
      healthVerdict: function () {
        const band = healthBand(this.avgHealth);
        if (band === "good") return { cls: "ok", text: "Sehat" };
        if (band === "fair") return { cls: "warn", text: "Perlu perhatian" };
        return { cls: "bad", text: "Kritis" };
      },
      statusSummary: function () {
        const rows = this.statusRows;
        const bands = { good: 0, fair: 0, poor: 0 };
        let suspectDevices = 0;
        let unusableDevices = 0;
        let problemCount = 0;
        let suspectSum = 0;
        let unusableSum = 0;
        rows.forEach(function (row) {
          bands[healthBand(row.scorePct)] += 1;
          if (row.suspectPct >= SUSPECT_LIMIT) suspectDevices += 1;
          if (row.unusablePct >= UNUSABLE_LIMIT) unusableDevices += 1;
          if (row.problem) problemCount += 1;
          suspectSum += row.suspectPct;
          unusableSum += row.unusablePct;
        });
        const n = rows.length || 1;
        return {
          bands: bands,
          suspectDevices: suspectDevices,
          unusableDevices: unusableDevices,
          problemCount: problemCount,
          avgSuspect: Math.round(suspectSum / n),
          avgUnusable: Math.round(unusableSum / n),
        };
      },
      statusFilters: function () {
        const c = this.statusCounts;
        return [
          { key: "all", label: "Semua", count: this.statusRows.length },
          { key: "online", label: "Online", count: c.online },
          { key: "stale", label: "Tertunda", count: c.stale },
          { key: "offline", label: "Offline", count: c.offline },
          { key: "no_data", label: "Belum ada data", count: c.no_data },
        ];
      },
      filteredStatusRows: function () {
        const filter = this.statusFilter;
        const problemOnly = this.problemOnly;
        return this.statusRows.filter(function (row) {
          if (filter !== "all" && row.status.key !== filter) return false;
          return !problemOnly || row.problem;
        });
      },
      prescriptionHasAction: function () {
        return Boolean(
          this.prescriptionData &&
          (this.prescriptionData.irrigation || this.prescriptionData.amendment)
        );
      },
      analysisSummary: function () {
        const data = this.analysisData;
        const risks = data && Array.isArray(data.risks) ? data.risks : [];
        const peak = risks.reduce(function (best, item) {
          return !best || item.score > best.score ? item : best;
        }, null);
        const peakPct = peak ? this.pct(peak.score) : 0;
        const peakMeta = peak ? this.riskLevelMeta(peak.level) : this.riskLevelMeta("low");
        let peakLabel = "Semua indikator risiko ekstrem dalam batas aman.";
        if (peak && peakPct > 0) {
          peakLabel = "Risiko utama: " + this.riskLabel(peak.kind);
        } else if (this.prescriptionHasAction) {
          peakLabel = "Risiko ekstrem rendah, namun penyesuaian budidaya disarankan di bawah.";
        }
        const anomalyCount = data && Array.isArray(data.anomalies) ? data.anomalies.length : 0;
        const confidencePct = peak ? this.pct(peak.confidence) : 0;
        return {
          peakPct: peakPct,
          peakMeta: peakMeta,
          peakLabel: peakLabel,
          anomalyCount: anomalyCount,
          confidencePct: confidencePct,
        };
      },
      analysisExtras: function () {
        const inputs = this.analysisData && this.analysisData.provenance &&
          Array.isArray(this.analysisData.provenance.inputs)
          ? this.analysisData.provenance.inputs : [];
        const kv = {};
        inputs.forEach(function (entry) {
          const idx = String(entry).indexOf("=");
          if (idx > 0) {
            kv[entry.slice(0, idx).trim()] = entry.slice(idx + 1).trim();
          }
        });

        let sqi = null;
        if (kv.sqi_score != null) {
          const num = parseFloat(kv.sqi_score);
          if (Number.isFinite(num)) {
            sqi = {
              score: num,
              scorePct: clampPct(num),
              scoreText: formatNumber(num, 0),
              category: kv.sqi_category || "",
              meta: this.sqiMeta(kv.sqi_category),
            };
          }
        }

        let forecast12h = null;
        const m12 = kv.forecast_12h_moisture_pct != null ? parseFloat(kv.forecast_12h_moisture_pct) : NaN;
        const c12 = kv.forecast_12h_confidence != null ? parseFloat(kv.forecast_12h_confidence) : NaN;
        let sqi12 = null;
        if (kv.forecast_12h_sqi) {
          const match = /^([0-9.]+)\s*(?:\(([^)]+)\))?/.exec(kv.forecast_12h_sqi);
          if (match) {
            const val = parseFloat(match[1]);
            const cat = match[2] || "";
            if (Number.isFinite(val)) {
              sqi12 = { scoreText: formatNumber(val, 0), meta: this.sqiMeta(cat) };
            }
          }
        }
        if (Number.isFinite(m12) || sqi12) {
          forecast12h = {
            moisturePct: Number.isFinite(m12) ? m12 : null,
            sqi: sqi12,
            confidencePct: Number.isFinite(c12) ? this.pct(c12) : null,
          };
        }

        return { sqi: sqi, forecast12h: forecast12h };
      },
      activeForecastHorizon: function () {
        const list = this.forecastData && Array.isArray(this.forecastData.horizons)
          ? this.forecastData.horizons : [];
        if (this.selectedHorizon === "all") return null;
        return list.find((h) => h.horizon_hours === this.selectedHorizon) || list[0] || null;
      },
      trendRows: function () {
        const data = this.analysisData;
        const trends = data && Array.isArray(data.trends) ? data.trends : [];
        const latest = this.selectedLatest;
        return trends.map((t) => {
          const cfg = PARAM[t.parameter];
          const current = latest && cfg ? latest[cfg.field] : null;
          return {
            parameter: t.parameter,
            current: current,
            slope: t.slope_per_hour,
            confidence: t.confidence,
            dir: this.trendDirectionMeta(t.direction),
          };
        });
      },
      expertPlantSummary: function () {
        const rows = {};
        const order = [];
        const rulesMap = this.expertRulesByPlant || {};
        const items = this.expertRecommendations || [];
        (this.expertPlants || []).forEach(function (p) {
          rows[p.plant_id] = { key: p.plant_id, name: p.display_name, inCatalog: true };
          order.push(p.plant_id);
        });
        items.forEach(function (item) {
          if (item.plant_id && !rows[item.plant_id]) {
            rows[item.plant_id] = {
              key: item.plant_id,
              name: formatPlantLabel(item.plant_name || item.plant_id),
              inCatalog: false,
            };
            order.push(item.plant_id);
          }
        });
        return order.map(function (key) {
          const entry = rows[key];
          return {
            key: entry.key,
            name: entry.name,
            inCatalog: entry.inCatalog,
            plotCount: items.filter(function (it) { return it.plant_id === key; }).length,
            ruleCount: (rulesMap[key] || []).length,
          };
        });
      },
      expertCurrentRules: function () {
        if (!this.expertRulesFilter) return [];
        return (this.expertRulesByPlant && this.expertRulesByPlant[this.expertRulesFilter]) || [];
      },
      filteredAnomalies: function () {
        const list = this.analysisData && Array.isArray(this.analysisData.anomalies)
          ? this.analysisData.anomalies : [];
        const pFilter = this.anomalyParamFilter;
        const sFilter = this.anomalySeverityFilter;
        return list
          .filter(function (an) {
            if (pFilter !== "all" && an.parameter !== pFilter) return false;
            if (sFilter !== "all" && an.severity !== sFilter) return false;
            return true;
          })
          .slice()
          .sort(function (a, b) {
            return Date.parse(b.ts) - Date.parse(a.ts);
          });
      },
    },

    watch: {
      selectedDeviceId: function () {
        if (this.tab === "detail" && !this._openingDevice) {
          this.loadDetail();
          this.scheduleRender();
        }
        if (this.tab === "analisis") this.loadAnalysis();
      },
      selectedParam: function () {
        if (this.tab === "detail") this.loadDetail();
      },
      compareParam: function () {
        if (this.tab === "banding") this.loadCompare();
      },
      sidebarOpen: function (open) {
        document.body.classList.toggle("no-scroll", open);
      },
      tab: function (value) {
        if (value === "detail" && !this._openingDevice) this.loadDetail();
        if (value === "banding") this.loadCompare();
        if (value === "analisis") this.loadAnalysis();
        if (value === "pakar") this.loadExpertAll();
        this.$nextTick(() => this.renderActiveChart());
      },
      detailSeries: function () {
        this.scheduleRender();
      },
      compareSeries: function () {
        this.scheduleRender();
      },
    },

    created: function () {
      this._loadToken = 0;
      this._detailToken = 0;
      this._compareToken = 0;
      this._openingDevice = false;
      this._historyChart = null;
      this._compareChart = null;
    },

    mounted: function () {
      this._onKeydown = (event) => {
        if (event.key === "Escape") {
          if (this.confirmDialog) {
            this.cancelConfirm();
          } else if (this.sidebarOpen) {
            this.sidebarOpen = false;
          }
        }
      };
      this._resizeTimer = null;
      this._onResize = () => {
        if (this._resizeTimer) clearTimeout(this._resizeTimer);
        this._resizeTimer = setTimeout(() => {
          if (this.tab === "detail" || this.tab === "banding") {
            this.renderActiveChart();
          }
        }, 160);
      };
      this._liveTimer = null;
      this._onVisibilityChange = () => {
        if (!document.hidden && this.liveEnabled && this.authUser && this.authToken) {
          this.liveTick();
        }
      };
      document.addEventListener("keydown", this._onKeydown);
      document.addEventListener("visibilitychange", this._onVisibilityChange);
      window.addEventListener("resize", this._onResize);
      this.syncLiveTimer();
      if (this.authToken && this.authUser) {
        this.loadAll();
      } else {
        fetch("/api/state")
          .then((res) => {
            if (res.status === 404) {
              this.demoAvailable = true;
              this.enterDemoMode();
            }
          })
          .catch(() => {});
      }
    },

    beforeUnmount: function () {
      document.removeEventListener("keydown", this._onKeydown);
      document.removeEventListener("visibilitychange", this._onVisibilityChange);
      window.removeEventListener("resize", this._onResize);
      if (this._resizeTimer) clearTimeout(this._resizeTimer);
      if (this._m2ToastTimer) clearTimeout(this._m2ToastTimer);
      if (this._liveTimer) clearInterval(this._liveTimer);
      document.body.classList.remove("no-scroll");
      if (this._historyChart) this._historyChart.destroy();
      if (this._compareChart) this._compareChart.destroy();
    },
    methods: {
      startBusy: function () {
        this.pending += 1;
      },
      endBusy: function () {
        this.pending = Math.max(0, this.pending - 1);
      },
      refresh: function () {
        this.slidePresetWindowIfActive();
        this.loadAll();
      },
      toggleLive: function () {
        this.liveEnabled = !this.liveEnabled;
        try {
          window.localStorage.setItem(LIVE_KEY, String(this.liveEnabled));
        } catch (_) {
          /* abaikan jika localStorage diblokir */
        }
        this.syncLiveTimer();
        if (this.liveEnabled && this.authUser && this.authToken) {
          this.liveTick();
        }
      },
      syncLiveTimer: function () {
        if (this._liveTimer) {
          clearInterval(this._liveTimer);
          this._liveTimer = null;
        }
        if (this.liveEnabled) {
          this._liveTimer = setInterval(() => this.liveTick(), LIVE_INTERVAL_MS);
        }
      },
      slidePresetWindowIfActive: function () {
        if (this.rangePreset === "custom") return;
        const win = computePresetWindow(this.rangePreset, Date.now());
        if (!win) return;
        this.maxDateTime = toInputValue(win.to);
        this.fromInput = toInputValue(win.from);
        this.toInput = toInputValue(win.to);
        this.rangeFrom = win.from.toISOString();
        this.rangeTo = win.to.toISOString();
      },
      liveTick: function () {
        if (!this.liveEnabled || document.hidden) return;
        if (!this.authToken || !this.authUser) return;
        if (this.pending > 0 || this.allPending > 0 || this.confirmDialog) return;
        this.slidePresetWindowIfActive();
        this.loadAll({ silent: true });
      },
      enterDemoMode: function () {
        this.loginError = "";
        this.loginNotice = "";
        this.authToken = "demo";
        this.authUser = { username: "Mode Demo", role: "Viewer" };
        this.tab = "ringkasan";
        this.loadAll();
      },
      login: async function () {
        if (this.loginBusy) return;
        this.loginBusy = true;
        this.loginError = "";
        this.loginNotice = "";
        try {
          const res = await postJson("/api/auth/login", {
            username: this.loginUsername,
            password: this.loginPassword,
          });
          if (res.status === 404) {
            this.demoAvailable = true;
            this.loginError = "Layanan autentikasi akun tidak aktif pada server demo ini. Gunakan tombol Mode Demo di bawah untuk melanjutkan.";
            return;
          }
          if (res.status >= 500) {
            this.loginError = "Server autentikasi sedang mengalami gangguan. Coba lagi beberapa saat lagi.";
            return;
          }
          if (!res.ok || !res.body || !res.body.success || !res.body.token || !res.body.user) {
            this.loginError = (res.body && res.body.message) || "Username atau password salah.";
            return;
          }
          this.authToken = res.body.token;
          this.authUser = res.body.user;
          saveStoredSession(this.authToken, this.authUser);
          this.loginPassword = "";
          this.tab = "ringkasan";
          this.dismissM2Msg();
          await this.loadAll();
        } catch (_) {
          this.loginError = "Gagal terhubung ke server autentikasi. Periksa koneksi jaringan lalu coba lagi.";
        } finally {
          this.loginBusy = false;
        }
      },
      logout: async function (silent, notice) {
        const tok = this.authToken;
        if (tok && tok !== "demo" && !silent) {
          try {
            await postJson("/api/auth/logout", {}, tok);
          } catch (_) {
            /* abaikan error jaringan saat logout */
          }
        }
        if (tok === "demo") this.demoAvailable = true;
        this.authToken = "";
        this.authUser = null;
        this.confirmDialog = null;
        this.devices = [];
        this.overview = null;
        this.alerts = [];
        this.latestByDevice = {};
        this.healthByDevice = {};
        this.m2State = { network_online: true, devices: [], offline_buffer: [], users: [] };
        this.loaded = false;
        this.error = "";
        this.errorDetail = "";
        this.loginError = "";
        this.loginNotice = notice || "";
        this.dismissM2Msg();
        saveStoredSession("", null);
      },
      showM2Msg: function (msg, type) {
        if (this._m2ToastTimer) clearTimeout(this._m2ToastTimer);
        this.m2Msg = msg;
        this.m2MsgType = type || "ok";
        if (this.m2MsgType === "ok") {
          this._m2ToastTimer = setTimeout(() => {
            this.m2Msg = "";
          }, 5000);
        }
      },
      dismissM2Msg: function () {
        if (this._m2ToastTimer) clearTimeout(this._m2ToastTimer);
        this.m2Msg = "";
      },
      isSelfUser: function (u) {
        return Boolean(this.authUser && u && u.username === this.authUser.username);
      },
      cancelConfirm: function () {
        if (this.m2Busy) return;
        this.confirmDialog = null;
      },
      executeConfirm: async function () {
        if (!this.confirmDialog || typeof this.confirmDialog.onConfirm !== "function") return;
        const fn = this.confirmDialog.onConfirm;
        this.confirmDialog = null;
        await fn();
      },
      syncM2Drafts: function (st) {
        const iDrafts = {};
        const oDrafts = {};
        (st.devices || []).forEach((d) => {
          iDrafts[d.id] = d.sampling_interval_sec;
          oDrafts[d.id] = d.owner || "";
        });
        const rDrafts = {};
        (st.users || []).forEach((u) => {
          rDrafts[u.username] = u.role;
        });
        this.intervalDrafts = iDrafts;
        this.ownerDrafts = oDrafts;
        this.roleDrafts = rDrafts;
      },
      runM2Action: async function (url, payload) {
        this.m2Busy = true;
        this.dismissM2Msg();
        try {
          const res = await postJson(url, payload, this.authToken);
          if (res.status === 401) {
            await this.logout(true, "Sesi Anda telah berakhir. Silakan masuk kembali.");
            return false;
          }
          const msg = (res.body && res.body.message) || (res.ok ? "Perubahan berhasil disimpan." : "Permintaan gagal diproses.");
          this.showM2Msg(msg, res.ok ? "ok" : "error");
          if (res.ok) await this.loadAll();
          return res.ok;
        } catch (_) {
          this.showM2Msg("Gagal menghubungi server. Periksa koneksi jaringan lalu coba lagi.", "error");
          return false;
        } finally {
          this.m2Busy = false;
        }
      },
      saveInterval: function (dev) {
        const sec = Number(this.intervalDrafts[dev.id]);
        this.runM2Action("/api/devices/interval", { device_id: dev.id, interval_sec: sec });
      },
      changeOwner: function (dev) {
        const nextOwner = this.ownerDrafts[dev.id] || "";
        this.runM2Action("/api/devices/owner", {
          device_id: dev.id,
          new_owner_username: nextOwner,
        });
      },
      requestRemoveDevice: function (dev) {
        this.confirmDialog = {
          title: "Hapus Perangkat " + dev.nama + "?",
          message: "Token perangkat " + dev.id + " akan dicabut, pemetaan petak dilepas, dan tindakan ini tidak dapat dibatalkan.",
          confirmLabel: "Ya, Hapus Perangkat",
          onConfirm: () => this.runM2Action("/api/devices/delete", { device_id: dev.id }),
        };
      },
      registerDevice: function () {
        const f = this.regForm;
        if (!String(f.device_id || "").trim() || !String(f.nama || "").trim()) {
          this.showM2Msg("ID Perangkat dan Nama Perangkat wajib diisi.", "error");
          return;
        }
        this.runM2Action("/api/devices/register", {
          device_id: f.device_id.trim(),
          nama: f.nama.trim(),
          tipe: f.tipe.trim(),
          initial_interval_sec: Number(f.initial_interval_sec) || 20,
          owner_username: f.owner_username,
          plot_meta: {
            plot_id: f.plot_id.trim(),
            name: f.plot_name.trim(),
            latitude: -2.21,
            longitude: 113.92,
            area_ha: Number(f.area_ha) || 1.0,
            plant: f.plant.trim(),
          },
        });
      },
      addUser: async function () {
        const ok = await this.runM2Action("/api/users/add", {
          username: this.newUserForm.username,
          password: this.newUserForm.password,
          role: this.newUserForm.role,
        });
        if (ok) {
          this.newUserForm.username = "";
          this.newUserForm.password = "";
        }
      },
      changeUserRole: function (u) {
        if (this.isSelfUser(u)) {
          this.showM2Msg("Tidak dapat mengubah peran akun Anda sendiri yang sedang aktif.", "error");
          return;
        }
        this.runM2Action("/api/users/role", {
          username: u.username,
          new_role: this.roleDrafts[u.username] || u.role,
        });
      },
      requestRemoveUser: function (u) {
        if (this.isSelfUser(u)) {
          this.showM2Msg("Tidak dapat menghapus akun Anda sendiri yang sedang aktif.", "error");
          return;
        }
        this.confirmDialog = {
          title: "Hapus Pengguna " + u.username + "?",
          message: "Akun dengan peran " + u.role + " ini akan dihapus permanen dan sesi aktifnya dihentikan.",
          confirmLabel: "Ya, Hapus Pengguna",
          onConfirm: () => this.runM2Action("/api/users/delete", { username: u.username }),
        };
      },
      selectRangePreset: function (key) {
        this.rangePreset = key;
        if (key === "custom") {
          this.customRangeOpen = true;
          return;
        }
        this.customRangeOpen = false;
        const found = RANGE_PRESETS.find(function (p) { return p.key === key; });
        if (!found || !isNum(found.hours)) return;
        const now = new Date();
        const start = new Date(now.getTime() - found.hours * 3600000);
        this.maxDateTime = toInputValue(now);
        this.fromInput = toInputValue(start);
        this.toInput = toInputValue(now);
        this.rangeFrom = start.toISOString();
        this.rangeTo = now.toISOString();
        if (this.tab === "detail") this.loadDetail();
        if (this.tab === "banding") this.loadCompare();
        if (this.tab === "analisis") this.loadAnalysis();
      },
      applyRange: function () {
        if (this.rangeError) return;
        const from = parseInputDate(this.fromInput);
        const to = parseInputDate(this.toInput);
        if (!from || !to) return;
        this.rangePreset = "custom";
        this.rangeFrom = from.toISOString();
        this.rangeTo = to.toISOString();
        if (this.tab === "detail") this.loadDetail();
        if (this.tab === "banding") this.loadCompare();
        if (this.tab === "analisis") this.loadAnalysis();
      },
      openDevice: function (deviceId) {
        this._openingDevice = true;
        this.detailSeries = null;
        this.selectedDeviceId = deviceId;
        this.tab = "detail";
        this.sidebarOpen = false;
        this.dismissM2Msg();
        this.$nextTick(() => {
          this._openingDevice = false;
          this.loadDetail();
          this.renderActiveChart();
        });
      },
      setTab: function (key) {
        this.tab = key;
        this.sidebarOpen = false;
        this.dismissM2Msg();
      },
      toggleTheme: function () {
        this.theme = this.theme === "dark" ? "light" : "dark";
        document.documentElement.dataset.theme = this.theme;
        try {
          window.localStorage.setItem(THEME_KEY, this.theme);
        } catch (_) {
          /* abaikan jika localStorage tidak tersedia */
        }
        this.scheduleRender();
      },

      loadAll: async function (opts) {
        if (!this.authToken || !this.authUser) return;
        const silent = Boolean(opts && opts.silent);
        const token = ++this._loadToken;
        this.maxDateTime = toInputValue(new Date());
        if (!silent) {
          this.error = "";
          this.errorDetail = "";
          this.allPending += 1;
          this.startBusy();
        }
        try {
          const alertsFrom = new Date(Date.now() - MAX_RANGE_DAYS * 24 * 3600 * 1000).toISOString();
          const tok = this.authToken;
          const m2Promise = tok === "demo"
            ? Promise.resolve(null)
            : fetchJson("/api/state", true, tok);
          const results = await Promise.all([
            fetchJson("/api/v1/devices", false, tok),
            fetchJson("/api/v1/overview?hours=24", false, tok),
            fetchJson("/api/v1/alerts?from=" + encodeURIComponent(alertsFrom) + "&dedupe_secs=1800", false, tok),
            m2Promise,
          ]);
          if (token !== this._loadToken) return;

          const devices = Array.isArray(results[0]) ? results[0] : [];
          this.devices = devices;
          this.overview = results[1] || null;
          this.alerts = Array.isArray(results[2]) ? results[2] : [];
          if (results[3]) {
            this.m2State = results[3];
            if (results[3].current_user) {
              this.authUser = results[3].current_user;
              saveStoredSession(this.authToken, this.authUser);
            }
            if (!silent) this.syncM2Drafts(results[3]);
          }

          const stillThere = devices.some((d) => d.device_id === this.selectedDeviceId);
          if (!stillThere) this.selectedDeviceId = devices.length ? devices[0].device_id : "";
          this.updatedAt = (this.overview && this.overview.generated_at) || new Date().toISOString();
          if (silent) {
            this.error = "";
            this.errorDetail = "";
          }

          await this.loadDeviceStats(token);
          if (token !== this._loadToken) return;
          if (this.tab === "detail" && devices.length) await this.loadDetail({ silent: silent });
          if (this.tab === "banding" && devices.length) await this.loadCompare({ silent: silent });
          if (this.tab === "analisis" && devices.length) await this.loadAnalysis({ silent: silent });
          if (this.tab === "pakar" && this.expertSubTab === "overview") await this.loadExpertOverview(silent);
        } catch (error) {
          if (error && error.status === 401) {
            await this.logout(true, "Sesi Anda telah berakhir. Silakan masuk kembali.");
            return;
          }
          if (token === this._loadToken && !silent) {
            this.error = (error && (error.userMessage || error.message)) || "Terjadi kesalahan saat memuat data.";
            this.errorDetail = (error && error.technicalDetail) || "";
          }
        } finally {
          if (!silent) {
            this.allPending = Math.max(0, this.allPending - 1);
            this.endBusy();
          }
          if (token === this._loadToken) this.loaded = true;
        }
      },

      loadDeviceStats: async function (token) {
        const devices = this.devices.slice();
        const tok = this.authToken;
        const latestEntries = await Promise.all(devices.map(async (device) => {
          try {
            const latest = await fetchJson("/api/v1/devices/" + encodeURIComponent(device.device_id) + "/latest", true, tok);
            return [device.device_id, latest];
          } catch (_) {
            return [device.device_id, null];
          }
        }));
        const healthEntries = await Promise.all(devices.map(async (device) => {
          try {
            const health = await fetchJson("/api/v1/devices/" + encodeURIComponent(device.device_id) + "/health", true, tok);
            return [device.device_id, health];
          } catch (_) {
            return [device.device_id, null];
          }
        }));
        if (token !== this._loadToken) return;
        this.latestByDevice = Object.fromEntries(latestEntries);
        this.healthByDevice = Object.fromEntries(healthEntries);
      },

      loadDetail: async function (opts) {
        const silent = Boolean(opts && opts.silent);
        if (!this.selectedDeviceId || !this.authToken) {
          this.detailSeries = null;
          this.scheduleRender();
          return;
        }
        const token = ++this._detailToken;
        const deviceId = this.selectedDeviceId;
        const param = this.selectedParam;
        const from = this.rangeFrom;
        const to = this.rangeTo;

        if (!silent) {
          this.detailSeries = null;
          this.error = "";
          this.startBusy();
        }
        try {
          const series = await fetchJson(
            "/api/v1/devices/" + encodeURIComponent(deviceId) + "/series?param=" + param +
            "&from=" + encodeURIComponent(from) + "&to=" + encodeURIComponent(to),
            true,
            this.authToken
          );
          if (token !== this._detailToken) return;
          this.detailSeries = series;
        } catch (error) {
          if (token === this._detailToken && !silent) {
            this.detailSeries = null;
            this.error = (error && (error.userMessage || error.message)) || "Gagal memuat riwayat data.";
            this.errorDetail = (error && error.technicalDetail) || "";
          }
        } finally {
          if (!silent) this.endBusy();
          if (token === this._detailToken) this.scheduleRender();
        }
      },

      loadCompare: async function (opts) {
        const silent = Boolean(opts && opts.silent);
        if (!this.devices.length || !this.authToken) {
          this.compareSeries = {};
          return;
        }
        const token = ++this._compareToken;
        const param = this.compareParam;
        const from = this.rangeFrom;
        const to = this.rangeTo;
        const seriesQuery = "param=" + param + "&from=" + encodeURIComponent(from) +
          "&to=" + encodeURIComponent(to);

        if (!silent) {
          this.compareSeries = {};
          this.error = "";
          this.startBusy();
        }
        try {
          const tok = this.authToken;
          const results = await Promise.all(this.devices.map(async (device) => {
            try {
              const series = await fetchJson(
                "/api/v1/devices/" + encodeURIComponent(device.device_id) + "/series?" + seriesQuery,
                true,
                tok
              );
              return [device.device_id, series];
            } catch (_) {
              return [device.device_id, null];
            }
          }));
          if (token !== this._compareToken) return;
          this.compareSeries = Object.fromEntries(results);
        } catch (error) {
          if (token === this._compareToken && !silent) {
            this.error = (error && (error.userMessage || error.message)) || "Gagal memuat data perbandingan.";
            this.errorDetail = (error && error.technicalDetail) || "";
          }
        } finally {
          if (!silent) this.endBusy();
          if (token === this._compareToken) this.scheduleRender();
        }
      },

      loadAnalysis: async function (opts) {
        const silent = Boolean(opts && opts.silent);
        if (!this.selectedDeviceId || !this.authToken) {
          this.analysisData = null;
          this.forecastData = null;
          this.prescriptionData = null;
          return;
        }
        if (!silent) {
          this.analysisError = "";
          this.analysisErrorDetail = "";
          this.forecastError = "";
          this.prescriptionError = "";
          this.analysisLoading = true;
          this.startBusy();
        }
        const qs = "?from=" + encodeURIComponent(this.rangeFrom) +
          "&to=" + encodeURIComponent(this.rangeTo);
        const base = "/api/v1/devices/" + encodeURIComponent(this.selectedDeviceId);
        const tok = this.authToken;
        try {
          const settled = await Promise.allSettled([
            fetchJson(base + "/analysis" + qs, false, tok),
            fetchJson(base + "/forecast" + qs, true, tok),
            fetchJson(base + "/prescription" + qs, true, tok),
          ]);
          if (settled[0].status === "rejected") {
            throw settled[0].reason;
          }
          this.analysisData = settled[0].value;
          if (settled[1].status === "fulfilled") {
            this.forecastData = settled[1].value;
            this.forecastError = "";
          } else if (!silent) {
            this.forecastData = null;
            const fErr = settled[1].reason;
            this.forecastError = (fErr && (fErr.userMessage || fErr.message)) || "Prakiraan sementara tidak tersedia.";
          }
          if (settled[2].status === "fulfilled") {
            this.prescriptionData = settled[2].value;
            this.prescriptionError = "";
          } else if (!silent) {
            this.prescriptionData = null;
            const pErr = settled[2].reason;
            this.prescriptionError = (pErr && (pErr.userMessage || pErr.message)) || "Rekomendasi sementara tidak tersedia.";
          }
        } catch (error) {
          if (!silent) {
            this.analysisData = null;
            this.forecastData = null;
            this.prescriptionData = null;
            this.analysisError = (error && (error.userMessage || error.message)) || "Gagal memuat hasil analisis tanah.";
            this.analysisErrorDetail = (error && error.technicalDetail) || "";
          }
        } finally {
          if (!silent) {
            this.analysisLoading = false;
            this.endBusy();
          }
        }
      },
      setExpertSubTab: function (key) {
        this.expertSubTab = key;
        if (key === "overview") this.loadExpertOverview(true);
        if (key === "rules" && this.expertRulesFilter) this.loadExpertRules(this.expertRulesFilter);
        if (key === "plots" && this.expertPlotsFilter) this.loadExpertPlots(this.expertPlotsFilter);
      },
      growthStageLabel: function (key) {
        const found = GROWTH_STAGES.find(function (s) { return s.key === key; });
        return found ? found.label : String(key || "\u2014");
      },
      expertPriorityMeta: function (priority) {
        const key = String(priority || "normal").toLowerCase();
        return EXPERT_PRIORITY[key] || { cls: "info", text: String(priority || "Normal") };
      },
      formatFiredRules: function (fired) {
        if (!Array.isArray(fired) || !fired.length) return "aturan dasar";
        return fired.map(function (r) { return r.rule_id + " " + r.rule_version; }).join(", ");
      },
      rulesForPlant: function (plantId) {
        if (!plantId) return [];
        return (this.expertRulesByPlant && this.expertRulesByPlant[plantId]) || [];
      },
      expertRuleBadge: function (item, rule) {
        const fired = (item && item.recommendation && Array.isArray(item.recommendation.fired_rules))
          ? item.recommendation.fired_rules : [];
        if (fired.some(function (r) { return r.rule_id === rule.rule_id; })) {
          return { cls: "ok", text: "Menyala" };
        }
        if (rule.stage && rule.stage !== item.stage) {
          return { cls: "none", text: "Fase " + this.growthStageLabel(item.stage) + " tidak cocok" };
        }
        return { cls: "none", text: "Belum menyala" };
      },
      loadExpertPlants: async function () {
        const plants = await fetchJson("/expert/api/v1/plants", false, this.authToken);
        this.expertPlants = Array.isArray(plants) ? plants : [];
        if (this.expertPlants.length) {
          const firstId = this.expertPlants[0].plant_id;
          if (!this.expertRuleForm.plant_id) this.expertRuleForm.plant_id = firstId;
          if (!this.expertAssignForm.plant_id) this.expertAssignForm.plant_id = firstId;
          if (!this.expertRulesFilter) this.expertRulesFilter = firstId;
          if (!this.expertPlotsFilter) this.expertPlotsFilter = firstId;
        }
        return this.expertPlants;
      },
      loadExpertRules: async function (plantId) {
        if (!plantId) return [];
        const list = await fetchJson("/expert/api/v1/rules?plant_id=" + encodeURIComponent(plantId), false, this.authToken);
        this.expertRulesByPlant = Object.assign({}, this.expertRulesByPlant, {
          [plantId]: Array.isArray(list) ? list : [],
        });
        return this.expertRulesByPlant[plantId];
      },
      loadExpertPlots: async function (plantId) {
        if (!plantId) {
          this.expertFilteredPlots = [];
          return [];
        }
        const list = await fetchJson("/expert/api/v1/plots?plant_id=" + encodeURIComponent(plantId), false, this.authToken);
        this.expertFilteredPlots = Array.isArray(list) ? list : [];
        return this.expertFilteredPlots;
      },
      loadExpertOverview: async function (silent) {
        if (!silent) {
          this.expertBusy = true;
          this.expertOverviewError = "";
        }
        try {
          const qs = "?stage=" + encodeURIComponent(this.expertStage) + "&hours=" + encodeURIComponent(this.expertHours);
          const results = await Promise.all([
            fetchJson("/expert/api/v1/recommendations" + qs, false, this.authToken),
            this.loadExpertPlants(),
          ]);
          const items = Array.isArray(results[0]) ? results[0] : [];
          this.expertRecommendations = items;
          this.expertUnavailable = false;
          const keySet = new Set(this.expertPlants.map(function (p) { return p.plant_id; }));
          items.forEach(function (it) { if (it.plant_id) keySet.add(it.plant_id); });
          const keys = Array.from(keySet);
          const ruleLists = await Promise.all(
            keys.map((k) => fetchJson("/expert/api/v1/rules?plant_id=" + encodeURIComponent(k), true, this.authToken).catch(function () { return []; }))
          );
          const nextMap = {};
          keys.forEach(function (k, idx) { nextMap[k] = Array.isArray(ruleLists[idx]) ? ruleLists[idx] : []; });
          this.expertRulesByPlant = nextMap;
        } catch (err) {
          if (err && err.status === 404) {
            this.expertUnavailable = true;
          } else if (!silent) {
            this.expertOverviewError = (err && (err.userMessage || err.message)) || "Gagal memuat rekomendasi sistem pakar.";
          }
        } finally {
          if (!silent) this.expertBusy = false;
        }
      },
      loadExpertAll: async function () {
        this.expertUnavailable = false;
        await this.loadExpertOverview(false);
        if (!this.expertUnavailable && this.expertPlotsFilter) {
          this.loadExpertPlots(this.expertPlotsFilter).catch(function () {});
        }
      },
      submitExpertPlant: async function () {
        this.expertBusy = true;
        this.expertPlantStatus = "";
        try {
          const f = this.expertPlantForm;
          const res = await postJson("/expert/api/v1/plants", {
            plant_id: (f.plant_id || "").trim() || null,
            display_name: f.display_name,
            applicable_stages: f.applicable_stages.slice(),
            notes: (f.notes || "").trim() || null,
          }, this.authToken);
          if (!res.ok) {
            this.expertPlantStatus = (res.body && res.body.error) || "Gagal menambahkan tanaman.";
            this.expertPlantStatusType = "error";
            return;
          }
          this.expertPlantStatus = "Tanaman " + res.body.display_name + " (" + res.body.plant_id + ") berhasil ditambahkan.";
          this.expertPlantStatusType = "ok";
          this.expertPlantForm = { display_name: "", plant_id: "", applicable_stages: [], notes: "" };
          await this.loadExpertOverview(true);
        } catch (_) {
          this.expertPlantStatus = "Gagal terhubung ke layanan sistem pakar.";
          this.expertPlantStatusType = "error";
        } finally {
          this.expertBusy = false;
        }
      },
      editExpertRule: function (rule) {
        this.expertRuleForm = {
          rule_id: rule.rule_id,
          plant_id: rule.plant_id,
          risk_kind: rule.condition.risk_kind,
          min_level: rule.condition.min_level,
          priority: rule.priority,
          action: rule.action,
          stage: rule.stage || "",
          rationale: rule.rationale || "",
        };
        this.expertRuleAdvOpen = true;
        this.expertRuleStatus = "Mengubah " + rule.rule_id + " (" + rule.version + "); simpan untuk membuat versi baru.";
        this.expertRuleStatusType = "info";
      },
      resetExpertRuleForm: function () {
        const plantId = this.expertRuleForm.plant_id || (this.expertPlants[0] ? this.expertPlants[0].plant_id : "");
        this.expertRuleForm = {
          rule_id: "",
          plant_id: plantId,
          risk_kind: "waterlogging",
          min_level: "high",
          priority: "normal",
          action: "",
          stage: "",
          rationale: "",
        };
        this.expertRuleStatus = "";
      },
      submitExpertRule: async function () {
        this.expertBusy = true;
        this.expertRuleStatus = "";
        try {
          const f = this.expertRuleForm;
          const res = await postJson("/expert/api/v1/rules", {
            rule_id: (f.rule_id || "").trim() || null,
            plant_id: f.plant_id,
            stage: f.stage || null,
            risk_kind: f.risk_kind,
            min_level: f.min_level,
            action: f.action,
            priority: f.priority,
            rationale: (f.rationale || "").trim() || null,
          }, this.authToken);
          if (!res.ok) {
            this.expertRuleStatus = (res.body && res.body.error) || "Gagal menyimpan aturan.";
            this.expertRuleStatusType = "error";
            return;
          }
          const saved = res.body;
          this.expertRuleStatus = "Aturan " + saved.rule_id + " tersimpan sebagai " + saved.version + ".";
          this.expertRuleStatusType = "ok";
          this.expertRulesFilter = saved.plant_id;
          this.resetExpertRuleForm();
          this.expertRuleForm.plant_id = saved.plant_id;
          await this.loadExpertRules(saved.plant_id);
        } catch (_) {
          this.expertRuleStatus = "Gagal terhubung ke layanan sistem pakar.";
          this.expertRuleStatusType = "error";
        } finally {
          this.expertBusy = false;
        }
      },
      submitExpertAssign: async function () {
        this.expertBusy = true;
        this.expertAssignStatus = "";
        try {
          const f = this.expertAssignForm;
          const res = await postJson("/expert/api/v1/plots", {
            plot_id: (f.plot_id || "").trim() || null,
            plant_id: f.plant_id,
          }, this.authToken);
          if (!res.ok) {
            this.expertAssignStatus = (res.body && res.body.error) || "Gagal menandai petak.";
            this.expertAssignStatusType = "error";
            return;
          }
          const a = res.body;
          this.expertAssignStatus = "Petak " + a.plot_id + " ditandai menanam " + a.plant_id + ".";
          this.expertAssignStatusType = "ok";
          this.expertAssignForm.plot_id = "";
          this.expertPlotsFilter = a.plant_id;
          await this.loadExpertPlots(a.plant_id);
        } catch (_) {
          this.expertAssignStatus = "Gagal terhubung ke layanan sistem pakar.";
          this.expertAssignStatusType = "error";
        } finally {
          this.expertBusy = false;
        }
      },

      sqiMeta: function (category) {
        const key = String(category || "").toLowerCase();
        const map = {
          excellent: { cls: "ok", text: "Sangat Baik", color: "#16a34a" },
          good: { cls: "ok", text: "Baik", color: "#0d9488" },
          moderate: { cls: "warn", text: "Sedang", color: "#d97706" },
          critical: { cls: "bad", text: "Kritis", color: "#dc2626" },
        };
        return map[key] || { cls: "info", text: category || "Info", color: "#2563eb" };
      },
      isNum: function (v) {
        return isNum(v);
      },
      formatNumber: function (v, dec) {
        return formatNumber(v, dec);
      },
      riskLabel: function (kind) {
        const labels = {
          waterlogging: "Genangan",
          dryness: "Kekeringan",
          ph_shift: "Pergeseran pH",
          ec_anomaly: "Anomali EC",
        };
        return labels[kind] || String(kind || "-");
      },
      riskLevelMeta: function (level) {
        const map = {
          low: { cls: "ok", text: "Rendah", color: "#16a34a" },
          medium: { cls: "warn", text: "Sedang", color: "#d97706" },
          high: { cls: "high", text: "Tinggi", color: "#ea580c" },
          critical: { cls: "bad", text: "Kritis", color: "#dc2626" },
        };
        return map[level] || { cls: "info", text: String(level || "-"), color: "#2563eb" };
      },
      slopeUnit: function (key) {
        const units = {
          moisture: "%/jam",
          temperature: "\u00b0C/jam",
          npk: "%/jam",
          ph: "pH/jam",
          ec: "mS/cm/jam",
        };
        return units[key] || "/jam";
      },
      shortId: function (id) {
        return shortId(id);
      },
      trendDirectionMeta: function (dir) {
        return TREND_TXT[dir] || TREND_TXT.stable;
      },
      paramLabel: function (key) {
        return PARAM[key] ? PARAM[key].label : String(key || "-");
      },
      pct: function (v) {
        return isNum(v) ? clampPct(v * 100) : 0;
      },
      formatSigned: function (v, dec) {
        return formatSigned(v, dec);
      },

      healthFor: function (device) {
        if (!device) return EMPTY_HEALTH;
        return this.healthByDevice[device.device_id] || EMPTY_HEALTH;
      },
      latestFor: function (device) {
        return device ? this.latestByDevice[device.device_id] || null : null;
      },
      devicesForPlot: function (plotId) {
        if (!plotId) return [];
        return this.devices.filter(function (device) { return device.plot_id === plotId; });
      },
      plotNameFor: function (plotId) {
        if (!plotId) return "\u2014";
        const plot = this.plotsById[plotId];
        return plot ? plot.name : "Plot " + shortId(plotId);
      },
      externalId: function (device) {
        return device && device.external_id ? device.external_id : "\u2014";
      },
      coordinates: function (device) {
        if (!device) return "\u2014";
        const plot = device.plot_id ? this.plotsById[device.plot_id] : null;
        const lat = isNum(device.latitude) ? device.latitude : plot && isNum(plot.latitude) ? plot.latitude : null;
        const lng = isNum(device.longitude) ? device.longitude : plot && isNum(plot.longitude) ? plot.longitude : null;
        return formatCoord(lat, lng);
      },
      plantName: function (device) {
        if (!device) return "\u2014";
        const plot = device.plot_id ? this.plotsById[device.plot_id] : null;
        return formatPlantLabel(device.plant || (plot && plot.plant) || "");
      },
      formatPlantLabel: function (raw) {
        return formatPlantLabel(raw);
      },
      localizeText: function (text) {
        return localizeText(text);
      },
      localizeAlertMessage: function (msg) {
        return localizeAlertMessage(msg);
      },
      healthReason: function (row) {
        return healthReasonText(row);
      },
      formatDateTime: function (iso) {
        return formatDateTime(iso);
      },
      timeAgo: function (iso) {
        return timeAgo(iso);
      },
      formatValue: function (key, value) {
        return formatValue(key, value);
      },
      formatArea: function (value) {
        return formatArea(value);
      },
      thresholdText: function (key) {
        return thresholdText(key);
      },
      alertLevelMeta: function (level) {
        return alertLevelMeta(level);
      },
      alertFirstDeviceId: function (alert) {
        const list = this.devicesForPlot(alert && alert.plot_id);
        return list.length ? list[0].device_id : "";
      },
      alertDeviceLabel: function (alert) {
        const names = this.devicesForPlot(alert.plot_id).map(function (device) { return device.name; });
        return names.length ? names.join(", ") : "Perangkat belum tertaut";
      },
      axisLabel: function (iso, compact) {
        return axisLabel(iso, this.rangeInfo.hours, compact);
      },
      deviceColor: function (deviceId) {
        const index = this.devices.findIndex(function (d) { return d.device_id === deviceId; });
        return DEV_COLORS[(index >= 0 ? index : 0) % DEV_COLORS.length];
      },
      scheduleRender: function () {
        this.$nextTick(() => this.renderActiveChart());
      },

      renderActiveChart: function () {
        if (this.tab === "detail") this.renderHistoryChart();
        else if (this.tab === "banding") this.renderCompareChart();
      },

      chartTheme: function () {
        return {
          grid: this.isDark ? "rgba(255, 255, 255, 0.10)" : "rgba(24, 34, 27, 0.09)",
          text: this.isDark ? "#a3b2a7" : "#4c5b51",
        };
      },

      renderHistoryChart: function () {
        const canvas = this.$refs.historyChart;
        if (!canvas) return;
        if (this._historyChart) {
          this._historyChart.destroy();
          this._historyChart = null;
        }
        const buckets = this.detailSeries && Array.isArray(this.detailSeries.buckets)
          ? this.detailSeries.buckets : [];
        if (!buckets.some(function (bucket) { return isNum(bucket.mean); })) return;
        if (!window.Chart) {
          this.error = "Pustaka grafik gagal dimuat. Periksa koneksi jaringan lalu muat ulang halaman.";
          return;
        }

        const key = this.selectedParam;
        const cfg = PARAM[key];
        const theme = this.chartTheme();
        const isCompact = (canvas.parentElement ? canvas.parentElement.clientWidth : window.innerWidth) < 520;
        const labels = buckets.map((bucket) => this.axisLabel(bucket.start, isCompact));
        const values = buckets.map(function (bucket) { return isNum(bucket.mean) ? bucket.mean : null; });

        this._historyChart = new window.Chart(canvas.getContext("2d"), {
          type: "line",
          data: {
            labels: labels,
            datasets: [{
              label: cfg.label,
              data: values,
              borderColor: cfg.color,
              backgroundColor: cfg.color,
              borderWidth: 2.5,
              pointRadius: buckets.length > 60 ? 0 : 2.5,
              pointHoverRadius: 4,
              tension: 0.25,
              spanGaps: true,
              fill: false,
            }],
          },
          options: {
            responsive: true,
            maintainAspectRatio: false,
            animation: false,
            layout: { padding: { left: 4, right: 8, top: 4, bottom: 4 } },
            interaction: { mode: "index", intersect: false },
            plugins: {
              legend: { display: false },
              tooltip: {
                callbacks: {
                  title: function (items) {
                    const idx = items && items.length ? items[0].dataIndex : -1;
                    return idx >= 0 && buckets[idx] ? formatDateTime(buckets[idx].start) : "";
                  },
                  label: function (context) {
                    return cfg.label + ": " + formatValue(key, context.parsed.y);
                  },
                },
              },
            },
            scales: {
              x: {
                grid: { color: theme.grid, drawTicks: false },
                border: { display: false },
                ticks: {
                  color: theme.text,
                  maxTicksLimit: isCompact ? 4 : 6,
                  autoSkip: true,
                  autoSkipPadding: isCompact ? 18 : 14,
                  maxRotation: 0,
                  padding: 8,
                },
              },
              y: {
                beginAtZero: false,
                grid: { color: theme.grid, drawTicks: false },
                border: { display: false },
                ticks: {
                  color: theme.text,
                  padding: 8,
                  callback: function (value) { return formatNumber(Number(value), cfg.dec); },
                },
              },
            },
          },
        });
      },

      renderCompareChart: function () {
        const canvas = this.$refs.compareChart;
        if (!canvas) return;
        if (this._compareChart) {
          this._compareChart.destroy();
          this._compareChart = null;
        }
        const devices = this.devices.slice();
        if (!devices.length) return;

        const timeSet = new Set();
        devices.forEach((device) => {
          const series = this.compareSeries[device.device_id];
          if (series && Array.isArray(series.buckets)) {
            series.buckets.forEach(function (bucket) { timeSet.add(bucket.start); });
          }
        });
        const times = Array.from(timeSet).sort(function (a, b) { return Date.parse(a) - Date.parse(b); });
        if (!times.length) return;

        const key = this.compareParam;
        const cfg = PARAM[key];
        const theme = this.chartTheme();
        const isCompact = (canvas.parentElement ? canvas.parentElement.clientWidth : window.innerWidth) < 520;
        const labels = times.map((iso) => this.axisLabel(iso, isCompact));
        const datasets = devices.map((device) => {
          const series = this.compareSeries[device.device_id];
          const byStart = {};
          if (series && Array.isArray(series.buckets)) {
            series.buckets.forEach(function (bucket) { byStart[bucket.start] = bucket; });
          }
          const color = this.deviceColor(device.device_id);
          return {
            label: device.name,
            data: times.map(function (iso) {
              const bucket = byStart[iso];
              return bucket && isNum(bucket.mean) ? bucket.mean : null;
            }),
            borderColor: color,
            backgroundColor: color,
            borderWidth: 2,
            pointRadius: times.length > 60 ? 0 : 2.5,
            pointHoverRadius: 4,
            tension: 0.22,
            spanGaps: true,
            fill: false,
          };
        });
        if (!datasets.some(function (dataset) {
          return dataset.data.some(function (value) { return isNum(value); });
        })) return;
        if (!window.Chart) {
          this.error = "Pustaka grafik gagal dimuat. Periksa koneksi jaringan lalu muat ulang halaman.";
          return;
        }

        this._compareChart = new window.Chart(canvas.getContext("2d"), {
          type: "line",
          data: { labels: labels, datasets: datasets },
          options: {
            responsive: true,
            maintainAspectRatio: false,
            animation: false,
            layout: { padding: { left: 4, right: 8, top: 4, bottom: 4 } },
            interaction: { mode: "index", intersect: false },
            plugins: {
              legend: {
                display: true,
                position: "top",
                align: "start",
                labels: {
                  color: theme.text,
                  usePointStyle: true,
                  pointStyle: "line",
                  boxWidth: 18,
                  boxHeight: 8,
                  padding: 14,
                  font: { size: 12 },
                },
              },
              tooltip: {
                callbacks: {
                  title: function (items) {
                    const idx = items && items.length ? items[0].dataIndex : -1;
                    return idx >= 0 && times[idx] ? formatDateTime(times[idx]) : "";
                  },
                  label: function (context) {
                    return context.dataset.label + ": " + formatValue(key, context.parsed.y);
                  },
                },
              },
            },
            scales: {
              x: {
                grid: { color: theme.grid, drawTicks: false },
                border: { display: false },
                ticks: {
                  color: theme.text,
                  maxTicksLimit: isCompact ? 4 : 7,
                  autoSkip: true,
                  autoSkipPadding: isCompact ? 18 : 14,
                  maxRotation: 0,
                  padding: 8,
                },
              },
              y: {
                beginAtZero: false,
                grid: { color: theme.grid, drawTicks: false },
                border: { display: false },
                ticks: {
                  color: theme.text,
                  padding: 8,
                  callback: function (value) { return formatNumber(Number(value), cfg.dec); },
                },
              },
            },
          },
        });
      },

    },

  }).mount("#app");
})();
