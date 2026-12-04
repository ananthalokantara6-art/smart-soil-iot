const API_BASE = "";
const SLOTS = 24;

const PARAM = {
  moisture:    { label: "Kelembapan Tanah", unit: "%",     dec: 1, field: "moisture_pct",  color: "#16a34a", lowWarn: 55,   lowBad: 40,   highWarn: 80, highBad: 90 },
  temperature: { label: "Suhu Tanah",       unit: "°C",    dec: 1, field: "temperature_c", color: "#e07b18", lowWarn: null, lowBad: null, highWarn: 31, highBad: 35 },
  npk:         { label: "NPK Tanah",        unit: "%",     dec: 1, field: "npk_pct",       color: "#0d9488", lowWarn: 35,   lowBad: null, highWarn: 75, highBad: null },
  ph:          { label: "pH Tanah",         unit: "",      dec: 2, field: "ph",            color: "#7c5836", lowWarn: null, lowBad: null, highWarn: 5,  highBad: 6 },
  ec:          { label: "EC Tanah",         unit: "mS/cm", dec: 2, field: "ec_ms_cm",      color: "#2563eb", lowWarn: null, lowBad: null, highWarn: 1.5, highBad: 3 },
};
const PARAM_KEYS = Object.keys(PARAM);

const LEVEL_TXT = ["Aman", "Waspada", "Bahaya"];
const LEVEL_CLS = ["ok", "warn", "bad"];
const LEVEL_COL = ["#16a34a", "#d97706", "#dc2626"];
const DEV_COLORS = ["#e07b18", "#2563eb", "#16a34a", "#7c5836", "#9333ea", "#0d9488"];

const STATUS = {
  online:  { cls: "ok",   text: "Online" },
  stale:   { cls: "warn", text: "Tertunda" },
  offline: { cls: "bad",  text: "Offline" },
  no_data: { cls: "none", text: "Belum ada data" },
};

const QUALITY_LABEL = {
  good:        { cls: "ok",   text: "Valid (Good)" },
  suspect:     { cls: "warn", text: "Mencurigakan (Suspect)" },
  bad:         { cls: "bad",  text: "Rusak (Bad)" },
  calibrating: { cls: "info", text: "Kalibrasi" },
};

const NPK_CAT = {
  too_little: { cls: "warn", text: "NPK Kurang" },
  ideal:      { cls: "ok",   text: "NPK Ideal" },
  too_much:   { cls: "bad",  text: "NPK Berlebih" },
};

const ALERT_NAME = ["Info", "Waspada", "Bahaya"];
const ALERT_LEVEL = { info: 0, warning: 1, critical: 2 };
const TREND_TXT = { rising: "Naik", falling: "Turun", stable: "Stabil" };

const $ = (id) => document.getElementById(id);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const has = (v) => v !== null && v !== undefined && !Number.isNaN(v);
const tag = (cls, text) => `<span class="tag ${cls}">${esc(text)}</span>`;
const fmt = (k, v) => (has(v) ? Number(v).toFixed(PARAM[k].dec).replace(".", ",") + (PARAM[k].unit ? " " + PARAM[k].unit : "") : "-");
const shortId = (id) => String(id || "").slice(0, 8);

function levelOf(k, v, reading) {
  if (k === "npk" && reading && reading.npk_category) {
    if (reading.npk_category === "ideal") return 0;
    if (reading.npk_category === "too_little") return 1;
    return 2;
  }
  const c = PARAM[k];
  if ((c.highBad != null && v > c.highBad) || (c.lowBad != null && v < c.lowBad)) return 2;
  if ((c.highWarn != null && v > c.highWarn) || (c.lowWarn != null && v < c.lowWarn)) return 1;
  return 0;
}

const lalu = (iso) => {
  if (!iso) return "belum pernah";
  const m = Math.max(0, Math.round((Date.now() - new Date(iso)) / 60000));
  if (m < 1) return "baru saja";
  if (m < 60) return m + " menit lalu";
  if (m < 48 * 60) return Math.round(m / 60) + " jam lalu";
  return Math.round(m / 1440) + " hari lalu";
};
const waktu = (iso) => new Date(iso).toLocaleString("id-ID", { day: "2-digit", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
const kunciAlert = (a) => a.ts + "|" + a.plot_id + "|" + a.message;

function toLocalInput(d) {
  const p = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
}

const nowMs = Date.now();
const state = {
  view: "devices",
  pill: "all",
  alertMinLevel: 0,
  selectedDevice: null,
  detailParam: "moisture",
  fromMs: nowMs - 24 * 3600 * 1000,
  toMs: nowMs,
  cmpMode: "device",
  cmpParam: "moisture",
  cmpFromMs: nowMs - 24 * 3600 * 1000,
  cmpToMs: nowMs,
  cmpHours: 24,
  overview: null,
  devices: [],
  deviceLatest: {},
  deviceHealth: {},
  detailSeries: null,
  compareSeries: {},
  compareStats: {},
  done: new Set(),
};

async function fetchJson(url, allow404 = false) {
  const r = await fetch(`${API_BASE}${url}`);
  if (allow404 && r.status === 404) return null;
  if (!r.ok) {
    let msg = `Gagal memuat data (kode ${r.status})`;
    try {
      const err = await r.json();
      if (err && err.error) msg = err.error;
    } catch (_) {}
    throw new Error(msg);
  }
  return r.json();
}

function tampilkanBanner(teks, galat) {
  const b = $("banner");
  b.hidden = !teks;
  b.className = "banner" + (galat ? " err" : "");
  b.textContent = teks || "";
}

function plotMap() {
  const m = {};
  (state.overview ? state.overview.plots : []).forEach((p) => (m[p.plot.plot_id] = p.plot));
  return m;
}

function devicesByPlot() {
  const m = {};
  state.devices.forEach((d) => {
    if (!d.plot_id) return;
    if (!m[d.plot_id]) m[d.plot_id] = [];
    m[d.plot_id].push(d);
  });
  return m;
}

function deviceColor(id) {
  const idx = state.devices.findIndex((d) => d.device_id === id);
  return DEV_COLORS[(idx >= 0 ? idx : 0) % DEV_COLORS.length];
}

function isiInputTanggal(fromEl, toEl, fMs, tMs) {
  fromEl.value = toLocalInput(new Date(fMs));
  toEl.value = toLocalInput(new Date(tMs));
}

function bacaInputTanggal(fromEl, toEl) {
  const fMs = new Date(fromEl.value).getTime();
  const tMs = new Date(toEl.value).getTime();
  if (!Number.isFinite(fMs) || !Number.isFinite(tMs) || fMs >= tMs) {
    throw new Error("Rentang tanggal & jam tidak valid: 'Dari' harus lebih awal dari 'Sampai'.");
  }
  if (tMs - fMs > 366 * 24 * 3600 * 1000) {
    throw new Error("Rentang tanggal maksimal 366 hari.");
  }
  return [fMs, tMs];
}

async function muatSemua(diam) {
  try {
    const [overview, devices] = await Promise.all([
      fetchJson(`/api/v1/overview?hours=${state.cmpHours}&slots=${SLOTS}`),
      fetchJson(`/api/v1/devices`),
    ]);
    state.overview = overview;
    state.devices = devices;

    const latestEntries = await Promise.all(
      devices.map(async (d) => [d.device_id, await fetchJson(`/api/v1/devices/${d.device_id}/latest`, true)])
    );
    const healthEntries = await Promise.all(
      devices.map(async (d) => [d.device_id, await fetchJson(`/api/v1/devices/${d.device_id}/health`)])
    );
    state.deviceLatest = Object.fromEntries(latestEntries);
    state.deviceHealth = Object.fromEntries(healthEntries);

    if (state.selectedDevice && !devices.some((d) => d.device_id === state.selectedDevice)) {
      state.selectedDevice = null;
    }

    $("updTxt").textContent = new Date(overview.generated_at).toLocaleTimeString("id-ID", { hour: "2-digit", minute: "2-digit" });

    if (!devices.length) {
      tampilkanBanner("Belum ada perangkat terdaftar. Jalankan demo_server atau daftarkan perangkat.", false);
    } else {
      tampilkanBanner("", false);
    }

    if (state.selectedDevice) await muatDetailSeries();
    if (state.view === "compare") await muatPerbandingan();
    renderAll();
  } catch (e) {
    if (!diam) tampilkanBanner(e.message, true);
  }
}

async function muatDetailSeries() {
  if (!state.selectedDevice) return;
  const qs = `param=${state.detailParam}&from=${encodeURIComponent(new Date(state.fromMs).toISOString())}&to=${encodeURIComponent(new Date(state.toMs).toISOString())}`;
  state.detailSeries = await fetchJson(`/api/v1/devices/${state.selectedDevice}/series?${qs}`);
  $("periodTxt").textContent = `${waktu(new Date(state.fromMs).toISOString())} — ${waktu(new Date(state.toMs).toISOString())}`;
}

async function muatPerbandingan(forceReload = false) {
  if (forceReload) {
    state.compareSeries = {};
    state.compareStats = {};
  }
  const paramsNeeded = state.cmpParam === "all" ? PARAM_KEYS : [state.cmpParam];
  const hours = Math.max(1, Math.min(24 * 366, Math.ceil((state.cmpToMs - state.cmpFromMs) / 3600000)));
  state.cmpHours = hours;
  const qs = `from=${encodeURIComponent(new Date(state.cmpFromMs).toISOString())}&to=${encodeURIComponent(new Date(state.cmpToMs).toISOString())}`;

  const tasks = [];
  if (state.cmpMode === "plot" || forceReload) {
    tasks.push(fetchJson(`/api/v1/overview?hours=${hours}&slots=${SLOTS}`).then((ov) => (state.overview = ov)));
  }

  paramsNeeded.forEach((p) => {
    if (!state.compareStats[p]) {
      tasks.push(
        fetchJson(`/api/v1/compare/devices?param=${p}&hours=${hours}`).then((res) => {
          state.compareStats[p] = res;
        })
      );
    }
    if (!state.compareSeries[p]) {
      tasks.push(
        Promise.all(
          state.devices.map(async (d) => [
            d.device_id,
            await fetchJson(`/api/v1/devices/${d.device_id}/series?param=${p}&${qs}`),
          ])
        ).then((entries) => {
          state.compareSeries[p] = Object.fromEntries(entries);
        })
      );
    }
  });

  await Promise.all(tasks);
}

/* RENDER NAVIGASI */
function setView(viewName) {
  state.view = viewName;
  ["devices", "compare", "alerts"].forEach((v) => {
    $(`view-${v}`).hidden = v !== viewName;
  });
  document.querySelectorAll("#nav .nav-btn").forEach((b) => {
    b.classList.toggle("on", b.dataset.view === viewName);
  });

  if (viewName === "devices") {
    const dev = state.selectedDevice && state.devices.find((d) => d.device_id === state.selectedDevice);
    $("devices-grid-view").hidden = Boolean(dev);
    $("device-detail-view").hidden = !dev;
    $("crumb").innerHTML = dev
      ? `My Device <span>›</span> <b>${esc(dev.name)} (${shortId(dev.device_id)})</b>`
      : `My Device <span>›</span> <b>Device Dashboard</b>`;
    if (dev) renderDetail();
    else renderDeviceGrid();
  } else if (viewName === "compare") {
    $("crumb").innerHTML = `Smart Soil IoT <span>›</span> <b>Perbandingan Antar-Device</b>`;
    muatPerbandingan(false).then(renderCompare).catch((e) => tampilkanBanner(e.message, true));
  } else if (viewName === "alerts") {
    $("crumb").innerHTML = `Smart Soil IoT <span>›</span> <b>Riwayat Peringatan</b>`;
    renderAlerts();
  }
}

/* RENDER 1A: DAFTAR DEVICE (FOKUS NAMA & ID DEVICE) */
function renderDeviceGrid() {
  const plots = plotMap();
  const onlineCnt = state.devices.filter((d) => (state.deviceHealth[d.device_id] || {}).status === "online").length;
  const issueCnt = state.devices.length - onlineCnt;
  const alerts = state.overview ? state.overview.alerts : [];
  const activeAlertCnt = alerts.filter((a) => ALERT_LEVEL[a.level] >= 1 && !state.done.has(kunciAlert(a))).length;

  $("summaryPills").innerHTML = `
    ${tag("ok", `${onlineCnt}/${state.devices.length} Device Online`)}
    ${tag(activeAlertCnt ? "warn" : "none", `${activeAlertCnt} Peringatan`)}
  `;
  $("cntAll").textContent = state.devices.length;
  $("cntOn").textContent = onlineCnt;
  $("cntIssue").textContent = issueCnt;

  document.querySelectorAll("#devPills .pill").forEach((b) => {
    b.classList.toggle("on", b.dataset.pill === state.pill);
  });

  const q = $("inpSearch").value.trim().toLowerCase();
  const stFilter = $("selStatus").value;

  const list = state.devices.filter((d) => {
    const h = state.deviceHealth[d.device_id] || { status: "no_data" };
    if (state.pill === "online" && h.status !== "online") return false;
    if (state.pill === "issue" && h.status === "online") return false;
    if (stFilter !== "all" && h.status !== stFilter) return false;
    if (!q) return true;
    const pName = d.plot_id && plots[d.plot_id] ? plots[d.plot_id].name : "";
    const hay = `${d.name} ${d.device_id} ${d.region || ""} ${d.plant || ""} ${pName}`.toLowerCase();
    return hay.includes(q);
  });

  $("deviceList").innerHTML = list.length
    ? list.map((d) => {
        const h = state.deviceHealth[d.device_id] || { status: "no_data", score: 0, last_seen: null };
        const st = STATUS[h.status] || STATUS.no_data;
        const skor = Math.round((h.score || 0) * 100);
        const bc = skor < 40 ? LEVEL_COL[2] : skor < 70 ? LEVEL_COL[1] : LEVEL_COL[0];
        const pMeta = d.plot_id ? plots[d.plot_id] : null;
        const petakInfo = pMeta ? pMeta.name : (d.plot_id ? shortId(d.plot_id) : "-");

        return `<div class="dev-card" data-dev="${esc(d.device_id)}" tabindex="0" role="button">
          <div>
            <div class="dev-name">${esc(d.name)}</div>
            <span class="dev-id-badge">ID: ${esc(d.device_id)}</span>
          </div>
          <div class="dev-meta">
            <span>Lokasi: ${esc(d.region || "-")} · Petak: ${esc(petakInfo)}${d.plant ? " (" + esc(d.plant) + ")" : ""}</span>
            <span>Last Seen: ${esc(lalu(h.last_seen))}</span>
          </div>
          <div class="dev-foot">
            <div class="health-mini"><div class="health-bar"><i style="width:${skor}%;background:${bc}"></i></div><span>${skor}%</span></div>
            ${tag(st.cls, st.text)}
          </div>
        </div>`;
      }).join("")
    : `<div class="empty">Tidak ada perangkat yang sesuai filter.</div>`;
}

/* RENDER 1B: DETAIL DEVICE */
function renderDetail() {
  const dev = state.devices.find((d) => d.device_id === state.selectedDevice);
  if (!dev) return;
  const plots = plotMap();
  const pMeta = dev.plot_id ? plots[dev.plot_id] : null;
  const h = state.deviceHealth[dev.device_id] || { status: "no_data", score: 0, sample_count: 0, unusable_ratio: 0, last_seen: null };
  const r = state.deviceLatest[dev.device_id];
  const st = STATUS[h.status] || STATUS.no_data;
  const qBadge = r && QUALITY_LABEL[r.quality] ? tag(QUALITY_LABEL[r.quality].cls, QUALITY_LABEL[r.quality].text) : tag("none", "Belum ada data");
  const npkBadge = r && NPK_CAT[r.npk_category] ? tag(NPK_CAT[r.npk_category].cls, NPK_CAT[r.npk_category].text) : "";

  $("selDeviceDetail").innerHTML = state.devices
    .map((d) => `<option value="${esc(d.device_id)}">${esc(d.name)} (${shortId(d.device_id)})</option>`)
    .join("");
  $("selDeviceDetail").value = dev.device_id;

  $("detTitle").textContent = dev.name;
  $("detIdLine").innerHTML = `Device ID: <code>${esc(dev.device_id)}</code>`;
  $("detSub").textContent = r ? `Pembacaan layak pakai terakhir: ${waktu(r.ts)}` : "Belum ada pembacaan layak pakai";
  $("detBadges").innerHTML = `${tag(st.cls, st.text)} ${qBadge} ${npkBadge}`;

  $("kpi").innerHTML = PARAM_KEYS.map((k) => {
    const c = PARAM[k];
    const val = r ? r[c.field] : null;
    if (!has(val)) {
      return `<div class="kpi-card">
        <div class="k-lbl">${esc(c.label)}</div>
        <div class="k-unit">${c.unit ? "(" + esc(c.unit) + ")" : "&nbsp;"}</div>
        <div class="k-val">-</div>
        <div class="k-bar"><i style="width:0%"></i></div>
        ${tag("none", "Kosong")}
      </div>`;
    }
    const lv = levelOf(k, val, r);
    const badge = k === "npk" && r && NPK_CAT[r.npk_category]
      ? tag(NPK_CAT[r.npk_category].cls, NPK_CAT[r.npk_category].text)
      : tag(LEVEL_CLS[lv], LEVEL_TXT[lv]);
    const pct = k === "moisture" || k === "npk" ? Math.min(100, Math.max(5, val)) : k === "ph" ? (val / 14) * 100 : 75;

    return `<div class="kpi-card">
      <div class="k-lbl">${esc(c.label)}</div>
      <div class="k-unit">${c.unit ? "(" + esc(c.unit) + ")" : "(skala pH)"}</div>
      <div class="k-val">${Number(val).toFixed(c.dec).replace(".", ",")}</div>
      <div class="k-bar"><i style="width:${pct}%;background:${LEVEL_COL[lv]}"></i></div>
      ${badge}
    </div>`;
  }).join("");

  $("detailChips").innerHTML = PARAM_KEYS.map((k) =>
    `<button type="button" role="tab" data-dp="${k}" aria-selected="${k === state.detailParam}">${esc(PARAM[k].label)}</button>`
  ).join("");

  const ch = state.detailSeries ? state.detailSeries.change : null;
  const trendBadge = ch
    ? tag(ch.direction === "stable" ? "ok" : "info", `Tren: ${TREND_TXT[ch.direction] || ch.direction} (${ch.delta >= 0 ? "+" : ""}${ch.delta.toFixed(PARAM[state.detailParam].dec)} ${PARAM[state.detailParam].unit})`)
    : tag("none", "Belum ada tren");
  $("detailChartMeta").innerHTML = `${trendBadge} <span>Perangkat: <b>${esc(dev.name)}</b> · Parameter: <b>${esc(PARAM[state.detailParam].label)}</b></span>`;

  const buckets = state.detailSeries ? state.detailSeries.buckets : [];
  drawLineChart($("detailChart"), state.detailParam, [{ color: PARAM[state.detailParam].color, buckets }], state.fromMs, state.toMs, true, 270);

  const skor = Math.round((h.score || 0) * 100);
  const coords = has(dev.latitude) && has(dev.longitude) ? `${dev.latitude}, ${dev.longitude}` : "-";
  $("sensorInfo").innerHTML = `
    <div class="info-title">Sensor Info</div>
    <div class="info-list">
      <div class="info-row"><span>Nama Device</span><b>${esc(dev.name)}</b></div>
      <div class="info-row"><span>Device ID</span><code>${esc(dev.device_id)}</code></div>
      <div class="info-row"><span>Status</span>${tag(st.cls, st.text)}</div>
      <div class="info-row"><span>Kesehatan Sensor</span><b>${skor}%</b></div>
      <div class="info-row"><span>Kualitas Bacaan</span>${qBadge}</div>
      <div class="info-row"><span>Wilayah</span><b>${esc(dev.region || "-")}</b></div>
      <div class="info-row"><span>Petak Lahan</span><b>${esc(pMeta ? pMeta.name : (dev.plot_id || "-"))}</b></div>
      <div class="info-row"><span>Tanaman</span><b>${esc(dev.plant || (pMeta && pMeta.plant) || "-")}</b></div>
      <div class="info-row"><span>Koordinat</span><b>${esc(coords)}</b></div>
      <div class="info-row"><span>Sampel (24 jam)</span><b>${h.sample_count} data</b></div>
      <div class="info-row"><span>Data Bermasalah</span><b>${Math.round((h.unusable_ratio || 0) * 100)}%</b></div>
      <div class="info-row"><span>Terakhir Kirim</span><b>${esc(lalu(h.last_seen))}</b></div>
    </div>`;
}

/* RENDER 2: PERBANDINGAN (HALUS + BERPUSAT PADA DEVICE) */
function renderCompare() {
  document.querySelectorAll("#cmpModeTabs .pill").forEach((b) => {
    b.classList.toggle("on", b.dataset.cmode === state.cmpMode);
  });
  $("cmp-device-panel").hidden = state.cmpMode !== "device";
  $("cmp-plot-panel").hidden = state.cmpMode !== "plot";

  if (state.cmpMode === "plot") {
    if (!$("selPlotParam").options.length) {
      $("selPlotParam").innerHTML = PARAM_KEYS.map((k) => `<option value="${k}">${esc(PARAM[k].label)}</option>`).join("");
    }
    renderPlotCompare();
    return;
  }

  const chipItems = PARAM_KEYS.map((k) => [k, `${PARAM[k].label}${PARAM[k].unit ? " (" + PARAM[k].unit + ")" : ""}`]);
  chipItems.push(["all", "Semua (5 Grafik)"]);
  $("cmpParamChips").innerHTML = chipItems
    .map(([k, lbl]) => `<button type="button" role="tab" data-cp="${k}" aria-selected="${k === state.cmpParam}">${esc(lbl)}</button>`)
    .join("");

  if (!state.devices.length) {
    $("cmpDevicesCharts").innerHTML = `<div class="empty">Belum ada perangkat untuk dibandingkan.</div>`;
    return;
  }

  const keysToShow = state.cmpParam === "all" ? PARAM_KEYS : [state.cmpParam];
  $("cmpDevicesCharts").className = keysToShow.length === 1 ? "cmp-grid single" : "cmp-grid";
  const devMap = Object.fromEntries(state.devices.map((d) => [d.device_id, d]));

  $("cmpDevicesCharts").innerHTML = keysToShow.map((k) => {
    const c = PARAM[k];
    const stats = state.compareStats[k] || [];
    const legend = state.devices
      .map((d) => `<span><i style="background:${deviceColor(d.device_id)}"></i>${esc(d.name)} (${shortId(d.device_id)})</span>`)
      .join("");
    const rows = stats.map((st) => {
      const dev = devMap[st.device_id];
      return `<div class="cmp-row">
        <span><b>${esc(st.device_name)}</b> <code style="font-size:11px;color:#787168">${shortId(st.device_id)}</code></span>
        <span>Terbaru: <b>${fmt(k, st.latest)}</b> · Rata²: ${fmt(k, st.mean)} · Min: ${fmt(k, st.min)} · Max: ${fmt(k, st.max)} (${st.count} data)</span>
      </div>`;
    }).join("");

    return `<div class="cmp-card">
      <h3>${esc(c.label)}${c.unit ? " (" + esc(c.unit) + ")" : ""}</h3>
      <div class="legend">${legend}</div>
      <div class="scroll"><canvas id="cchart-${k}" height="${keysToShow.length === 1 ? 260 : 210}"></canvas></div>
      <div class="cmp-stats">${rows}</div>
    </div>`;
  }).join("");

  requestAnimationFrame(() => {
    keysToShow.forEach((k) => {
      const perDev = state.compareSeries[k] || {};
      const seriesList = state.devices.map((d) => ({
        color: deviceColor(d.device_id),
        buckets: perDev[d.device_id] ? perDev[d.device_id].buckets : [],
      }));
      drawLineChart($(`cchart-${k}`), k, seriesList, state.cmpFromMs, state.cmpToMs, false, keysToShow.length === 1 ? 260 : 210);
    });
  });
}

function renderPlotCompare() {
  const plots = state.overview ? state.overview.plots : [];
  if (!plots.length) {
    $("bars").innerHTML = `<div class="empty">Belum ada data petak.</div>`;
    return;
  }
  const k = $("selPlotParam").value || "moisture";
  const vals = plots.map((p) => ({
    n: p.plot.name,
    v: p.latest ? p.latest[PARAM[k].field] : null,
    r: p.latest,
  }));
  const mx = Math.max(1e-9, ...vals.filter((x) => has(x.v)).map((x) => Math.abs(x.v)));
  $("bars").innerHTML = vals.map((x) => `<div class="b">
    <span class="n" title="${esc(x.n)}">${esc(x.n)}</span>
    <div class="t"><div class="f" style="width:${has(x.v) ? (Math.abs(x.v) / mx) * 100 : 0}%;background:${has(x.v) ? LEVEL_COL[levelOf(k, x.v, x.r)] : "#d6d0c7"}"></div></div>
    <span class="v">${fmt(k, x.v)}</span>
  </div>`).join("");
}

/* RENDER 3: PERINGATAN */
function renderAlerts() {
  document.querySelectorAll("#alertTabs .pill").forEach((b) => {
    b.classList.toggle("on", Number(b.dataset.lvl) === state.alertMinLevel);
  });
  const plots = plotMap();
  const byPlot = devicesByPlot();
  const alerts = state.overview ? state.overview.alerts : [];
  const rows = alerts.filter((a) => ALERT_LEVEL[a.level] >= state.alertMinLevel);

  $("alertBody").innerHTML = rows.length
    ? rows.map((a, i) => {
        const key = kunciAlert(a), done = state.done.has(key), l = ALERT_LEVEL[a.level], pv = a.provenance;
        const devs = byPlot[a.plot_id] || [];
        const devTxt = devs.length ? devs.map((d) => `${d.name} (${shortId(d.device_id)})`).join(", ") : "-";
        const pName = plots[a.plot_id] ? plots[a.plot_id].name : shortId(a.plot_id);
        const cls = l === 2 ? "bad" : l === 1 ? "warn" : "info";
        return `<tr>
          <td>${i + 1}</td>
          <td>${esc(waktu(a.ts))}</td>
          <td><b>${esc(devTxt)}</b><div style="font-size:12px;color:#787168">Petak: ${esc(pName)}</div></td>
          <td title="${esc(pv.source + " v" + pv.version + " · " + pv.method)}">${esc(a.message)}</td>
          <td>${tag(cls, ALERT_NAME[l])}</td>
          <td><button type="button" class="btn-ghost" data-ack="${esc(key)}">${done ? "Selesai ✓" : "Tandai"}</button></td>
        </tr>`;
      }).join("")
    : `<tr><td colspan="6" class="empty">Tidak ada peringatan pada pilihan ini.</td></tr>`;
}

/* GAMBAR GRAFIK GARIS */
function drawLineChart(cv, paramKey, seriesList, fromMs, toMs, showThresholds, H) {
  if (!cv) return;
  const dpr = window.devicePixelRatio || 1;
  const W = Math.max(300, cv.clientWidth || 520);
  cv.width = W * dpr;
  cv.height = H * dpr;
  const g = cv.getContext("2d");
  g.scale(dpr, dpr);
  g.clearRect(0, 0, W, H);

  const c = PARAM[paramKey];
  const allVals = seriesList.flatMap((s) => s.buckets.map((b) => b.mean)).filter(has);
  if (!allVals.length) {
    g.fillStyle = "#787168";
    g.font = "13px system-ui";
    g.textAlign = "center";
    g.fillText("Belum ada data pada rentang tanggal & jam ini", W / 2, H / 2);
    return;
  }

  const batas = showThresholds
    ? [[c.lowBad, LEVEL_COL[2], "Bahaya"], [c.lowWarn, LEVEL_COL[1], "Waspada"], [c.highWarn, LEVEL_COL[1], "Waspada"], [c.highBad, LEVEL_COL[2], "Bahaya"]].filter(([v]) => v != null)
    : [];
  const scaleVals = allVals.concat(batas.map(([v]) => v));
  let min = Math.min(...scaleVals), max = Math.max(...scaleVals);
  const pad = (max - min) * 0.12 || 1;
  min -= pad; max += pad;

  const L = 48, R = 16, T = 12, B = 30;
  const w = W - L - R, h = H - T - B;
  const spanMs = Math.max(1, toMs - fromMs);
  const X = (ms) => L + Math.max(0, Math.min(1, (ms - fromMs) / spanMs)) * w;
  const Y = (v) => T + (1 - (v - min) / (max - min)) * h;

  g.font = "11px system-ui";
  g.lineWidth = 1;
  for (let i = 0; i <= 3; i++) {
    const v = min + ((max - min) * i) / 3, y = Y(v);
    g.strokeStyle = "#ece7df";
    g.beginPath(); g.moveTo(L, y); g.lineTo(W - R, y); g.stroke();
    g.fillStyle = "#787168"; g.textAlign = "right";
    g.fillText(v.toFixed(c.dec), L - 6, y + 4);
  }

  batas.forEach(([v, col, txt]) => {
    const y = Y(v);
    g.setLineDash([5, 4]); g.strokeStyle = col;
    g.beginPath(); g.moveTo(L, y); g.lineTo(W - R, y); g.stroke();
    g.setLineDash([]); g.fillStyle = col; g.textAlign = "left";
    g.fillText(txt, L + 4, y - 4);
  });

  g.fillStyle = "#787168"; g.textAlign = "center";
  [0, 0.5, 1].forEach((f) => {
    const d = new Date(fromMs + f * spanMs);
    const lbl = d.toLocaleString("id-ID", { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
    g.fillText(lbl, L + f * w, H - 8);
  });

  seriesList.forEach((s) => {
    const pts = s.buckets.filter((b) => has(b.mean)).map((b) => ({ x: X(new Date(b.start).getTime()), y: Y(b.mean) }));
    if (!pts.length) return;
    g.strokeStyle = s.color; g.fillStyle = s.color; g.lineWidth = 2.5; g.lineJoin = "round";
    g.beginPath();
    pts.forEach((p, idx) => (idx === 0 ? g.moveTo(p.x, p.y) : g.lineTo(p.x, p.y)));
    g.stroke();
    pts.forEach((p) => { g.beginPath(); g.arc(p.x, p.y, 2.8, 0, Math.PI * 2); g.fill(); });
  });
}

function renderAll() {
  if (state.view === "devices") {
    if (state.selectedDevice) renderDetail();
    else renderDeviceGrid();
  } else if (state.view === "compare") {
    renderCompare();
  } else if (state.view === "alerts") {
    renderAlerts();
  }
}

async function bukaDevice(id) {
  state.selectedDevice = id;
  try {
    await muatDetailSeries();
  } catch (e) {
    tampilkanBanner(e.message, true);
  }
  setView("devices");
}

/* EVENT LISTENERS */
$("nav").addEventListener("click", (e) => {
  const btn = e.target.closest(".nav-btn[data-view]");
  if (!btn) return;
  if (btn.dataset.view === "devices") state.selectedDevice = null;
  setView(btn.dataset.view);
});

$("btnBack").onclick = () => {
  state.selectedDevice = null;
  setView("devices");
};

$("selDeviceDetail").onchange = (e) => bukaDevice(e.target.value);
$("btnMuat").onclick = () => muatSemua(false);
$("inpSearch").oninput = () => renderDeviceGrid();
$("selStatus").onchange = () => renderDeviceGrid();
$("selPlotParam").onchange = () => renderPlotCompare();

$("btnTerapkan").onclick = () => {
  try {
    const [fMs, tMs] = bacaInputTanggal($("inpFrom"), $("inpTo"));
    state.fromMs = fMs;
    state.toMs = tMs;
    document.querySelectorAll(".q-btn").forEach((b) => b.classList.remove("on"));
    muatDetailSeries().then(renderDetail).catch((e) => tampilkanBanner(e.message, true));
  } catch (e) {
    tampilkanBanner(e.message, true);
  }
};

$("btnCmpTerapkan").onclick = () => {
  try {
    const [fMs, tMs] = bacaInputTanggal($("cmpFrom"), $("cmpTo"));
    state.cmpFromMs = fMs;
    state.cmpToMs = tMs;
    document.querySelectorAll(".q-cmp").forEach((b) => b.classList.remove("on"));
    muatPerbandingan(true).then(renderCompare).catch((e) => tampilkanBanner(e.message, true));
  } catch (e) {
    tampilkanBanner(e.message, true);
  }
};

document.addEventListener("click", (e) => {
  const pill = e.target.closest("#devPills .pill[data-pill]");
  if (pill) { state.pill = pill.dataset.pill; renderDeviceGrid(); return; }

  const card = e.target.closest(".dev-card[data-dev]");
  if (card) { bukaDevice(card.dataset.dev); return; }

  const qBtn = e.target.closest(".q-btn[data-hours]");
  if (qBtn) {
    const jam = Number(qBtn.dataset.hours);
    const now = Date.now();
    state.fromMs = now - jam * 3600 * 1000;
    state.toMs = now;
    isiInputTanggal($("inpFrom"), $("inpTo"), state.fromMs, state.toMs);
    document.querySelectorAll(".q-btn").forEach((b) => b.classList.toggle("on", b === qBtn));
    muatDetailSeries().then(renderDetail).catch((err) => tampilkanBanner(err.message, true));
    return;
  }

  const qCmp = e.target.closest(".q-cmp[data-hours]");
  if (qCmp) {
    const jam = Number(qCmp.dataset.hours);
    const now = Date.now();
    state.cmpFromMs = now - jam * 3600 * 1000;
    state.cmpToMs = now;
    isiInputTanggal($("cmpFrom"), $("cmpTo"), state.cmpFromMs, state.cmpToMs);
    document.querySelectorAll(".q-cmp").forEach((b) => b.classList.toggle("on", b === qCmp));
    muatPerbandingan(true).then(renderCompare).catch((err) => tampilkanBanner(err.message, true));
    return;
  }

  const chip = e.target.closest("#detailChips button[data-dp]");
  if (chip) {
    state.detailParam = chip.dataset.dp;
    muatDetailSeries().then(renderDetail).catch((err) => tampilkanBanner(err.message, true));
    return;
  }

  const cMode = e.target.closest("#cmpModeTabs .pill[data-cmode]");
  if (cMode) {
    state.cmpMode = cMode.dataset.cmode;
    muatPerbandingan(false).then(renderCompare).catch((err) => tampilkanBanner(err.message, true));
    return;
  }

  const cChip = e.target.closest("#cmpParamChips button[data-cp]");
  if (cChip) {
    state.cmpParam = cChip.dataset.cp;
    muatPerbandingan(false).then(renderCompare).catch((err) => tampilkanBanner(err.message, true));
    return;
  }

  const aTab = e.target.closest("#alertTabs .pill[data-lvl]");
  if (aTab) { state.alertMinLevel = Number(aTab.dataset.lvl); renderAlerts(); return; }

  const ack = e.target.closest("button[data-ack]");
  if (ack) {
    const key = ack.dataset.ack;
    state.done.has(key) ? state.done.delete(key) : state.done.add(key);
    renderAlerts();
  }
});

document.addEventListener("keydown", (e) => {
  if (e.key === "Enter" || e.key === " ") {
    const card = e.target.closest(".dev-card[data-dev]");
    if (card) { e.preventDefault(); bukaDevice(card.dataset.dev); }
  }
});

let resizeTimer = null;
window.addEventListener("resize", () => {
  clearTimeout(resizeTimer);
  resizeTimer = setTimeout(() => renderAll(), 120);
});

isiInputTanggal($("inpFrom"), $("inpTo"), state.fromMs, state.toMs);
isiInputTanggal($("cmpFrom"), $("cmpTo"), state.cmpFromMs, state.cmpToMs);
setView("devices");
muatSemua(false);
setInterval(() => muatSemua(true), 60000);