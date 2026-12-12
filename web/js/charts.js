/* Modul grafik Chart.js untuk Riwayat Perangkat dan Perbandingan Perangkat. */

import { PARAM } from "./constants.js";
import { axisLabel, formatDateTime, formatNumber, formatValue, isNum } from "./pure.js";

export function getChartTheme(isDark) {
  return {
    grid: isDark ? "rgba(255, 255, 255, 0.10)" : "rgba(24, 34, 27, 0.09)",
    text: isDark ? "#a3b2a7" : "#4c5b51",
  };
}

function actualSpanHours(timestamps, fallbackHours) {
  if (!timestamps || timestamps.length < 2) return fallbackHours;
  const first = Date.parse(timestamps[0]);
  const last = Date.parse(timestamps[timestamps.length - 1]);
  if (!Number.isFinite(first) || !Number.isFinite(last) || last <= first) return fallbackHours;
  return Math.max(1, (last - first) / 3600000);
}

export function createHistoryChart(canvas, opts) {
  const { buckets, paramKey, spanHours, isDark } = opts;
  const cfg = PARAM[paramKey];
  const theme = getChartTheme(isDark);
  const isCompact = (canvas.parentElement ? canvas.parentElement.clientWidth : window.innerWidth) < 520;
  const labelSpan = actualSpanHours(buckets.map((b) => b.start), spanHours);
  const labels = buckets.map((bucket) => axisLabel(bucket.start, labelSpan, isCompact));
  const values = buckets.map((bucket) => (isNum(bucket.mean) ? bucket.mean : null));

  return new window.Chart(canvas.getContext("2d"), {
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
              return cfg.label + ": " + formatValue(paramKey, context.parsed.y);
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
}

export function createCompareChart(canvas, opts) {
  const { devices, compareSeries, paramKey, spanHours, isDark, deviceColor } = opts;

  const timeSet = new Set();
  devices.forEach((device) => {
    const series = compareSeries[device.device_id];
    if (series && Array.isArray(series.buckets)) {
      series.buckets.forEach(function (bucket) { timeSet.add(bucket.start); });
    }
  });
  const times = Array.from(timeSet).sort(function (a, b) { return Date.parse(a) - Date.parse(b); });
  if (!times.length) return null;

  const cfg = PARAM[paramKey];
  const theme = getChartTheme(isDark);
  const isCompact = (canvas.parentElement ? canvas.parentElement.clientWidth : window.innerWidth) < 520;
  const labelSpan = actualSpanHours(times, spanHours);
  const labels = times.map((iso) => axisLabel(iso, labelSpan, isCompact));

  const datasets = devices.map((device) => {
    const series = compareSeries[device.device_id];
    const byStart = {};
    if (series && Array.isArray(series.buckets)) {
      series.buckets.forEach(function (bucket) { byStart[bucket.start] = bucket; });
    }
    const color = deviceColor(device.device_id);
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

  const hasAny = datasets.some((d) => d.data.some((v) => isNum(v)));
  if (!hasAny) return null;

  return new window.Chart(canvas.getContext("2d"), {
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
              return context.dataset.label + ": " + formatValue(paramKey, context.parsed.y);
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
}
