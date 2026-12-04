//! Anggota 3: Presentasi CLI/ASCII untuk hasil M4 dan DSS.
//!
//! # Kontrak UI
//!
//! `render_dashboard` adalah fungsi murni: `(DashboardView, RenderOptions) -> String`.
//!
//! * Masukan datanya hanya `AnalysisResult` (risiko, anomali, tren, asal-usul) dan
//!   `Prescription` (rekomendasi DSS). `ReadingWindow` dipakai semata untuk titik-titik
//!   kurva, karena `AnalysisResult` hanya menyimpan ringkasan, bukan deret waktunya.
//! * Tidak ada angka, status, atau teks hasil analisis yang tertanam di fungsi render.
//!   Semua yang tampil berasal dari masukan atau dihitung darinya.
//! * Tanpa jam sistem, angka acak, atau keadaan tersembunyi: masukan yang sama selalu
//!   menghasilkan keluaran yang sama (dijaga oleh tes di bagian bawah file ini).
//! * Hanya karakter ASCII (+ warna ANSI opsional) agar aman di terminal mana pun.

use std::fmt::Write;

use soil_contracts::{
    AnalysisResult, Parameter, ReadingWindow, RiskKind, RiskLevel, TrendDirection,
};

use crate::decision::{AmendmentAction, Prescription};

/// Semua yang dibutuhkan untuk menggambar satu layar dashboard.
pub struct DashboardView<'a> {
    pub window: &'a ReadingWindow,
    pub analysis: &'a AnalysisResult,
    pub prescription: &'a Prescription,
    /// Skor SQI 0-100 bila modul SQI sudah tersedia; `None` menampilkan placeholder.
    pub sqi: Option<f32>,
}

#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    pub color: bool,
    pub chart_width: usize,
    pub chart_height: usize,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            color: true,
            chart_width: 60,
            chart_height: 8,
        }
    }
}

const RULE: &str = "============================================================================";
const THIN: &str = "----------------------------------------------------------------------------";

/// Batang proporsi, mis. `[#####-----]`. `fraction` dipotong ke 0..=1.
pub fn bar(fraction: f32, width: usize) -> String {
    let f = if fraction.is_nan() {
        0.0
    } else {
        fraction.clamp(0.0, 1.0)
    };
    let filled = (f * width as f32).round() as usize;
    format!("[{}{}]", "#".repeat(filled), "-".repeat(width - filled))
}

/// Grafik garis ASCII. `reference` (mis. target kelembapan) digambar sebagai garis titik-titik.
pub fn ascii_chart(values: &[f32], width: usize, height: usize, reference: Option<f32>) -> String {
    ascii_chart_with_span(values, width, height, reference, 0.0)
}

/// Seperti [`ascii_chart`], tetapi sumbu-y dilebarkan minimal `min_span` supaya goyangan
/// noise sensor yang sangat kecil tidak tampak seperti perubahan besar.
pub fn ascii_chart_with_span(
    values: &[f32],
    width: usize,
    height: usize,
    reference: Option<f32>,
    min_span: f32,
) -> String {
    let finite: Vec<f32> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.is_empty() || width == 0 || height < 2 {
        return "(tidak ada data untuk digambar)\n".to_string();
    }

    let cols = width.min(finite.len());
    let sampled: Vec<f32> = (0..cols)
        .map(|i| {
            let idx = if cols == 1 {
                0
            } else {
                i * (finite.len() - 1) / (cols - 1)
            };
            finite[idx]
        })
        .collect();

    let mut lo = sampled.iter().copied().fold(f32::INFINITY, f32::min);
    let mut hi = sampled.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if let Some(r) = reference.filter(|r| r.is_finite()) {
        lo = lo.min(r);
        hi = hi.max(r);
    }
    if (hi - lo) < min_span {
        let non_negative = lo >= 0.0;
        let center = (hi + lo) / 2.0;
        lo = center - min_span / 2.0;
        hi = center + min_span / 2.0;
        if non_negative && lo < 0.0 {
            hi -= lo;
            lo = 0.0;
        }
    }
    if (hi - lo).abs() < 1e-6 {
        lo -= 1.0;
        hi += 1.0;
    }
    let decimals = if hi - lo < 1.0 { 2 } else { 1 };

    let row_of = |v: f32| -> usize {
        let r = ((v - lo) / (hi - lo) * (height - 1) as f32).round() as usize;
        (height - 1) - r.min(height - 1)
    };

    let mut grid = vec![vec![' '; cols]; height];
    if let Some(r) = reference.filter(|r| r.is_finite()) {
        let row = row_of(r);
        for cell in grid[row].iter_mut() {
            *cell = '.';
        }
    }
    for (x, v) in sampled.iter().enumerate() {
        grid[row_of(*v)][x] = '*';
    }

    let mut out = String::new();
    for (y, row) in grid.iter().enumerate() {
        let label = if y == 0 {
            format!("{hi:>7.decimals$}")
        } else if y == height - 1 {
            format!("{lo:>7.decimals$}")
        } else {
            " ".repeat(7)
        };
        let _ = writeln!(out, "{label} |{}", row.iter().collect::<String>());
    }
    let _ = writeln!(out, "{} +{}", " ".repeat(7), "-".repeat(cols));
    out
}

fn level_label(level: RiskLevel) -> &'static str {
    match level {
        RiskLevel::Low => "AMAN",
        RiskLevel::Medium => "WASPADA",
        RiskLevel::High => "TINGGI",
        RiskLevel::Critical => "KRITIS",
    }
}

fn level_color(level: RiskLevel) -> &'static str {
    match level {
        RiskLevel::Low => "32",
        RiskLevel::Medium => "33",
        RiskLevel::High => "31",
        RiskLevel::Critical => "1;31",
    }
}

fn paint(text: &str, code: &str, color: bool) -> String {
    if color {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

fn risk_name(kind: RiskKind) -> &'static str {
    match kind {
        RiskKind::Waterlogging => "Genangan (waterlogging)",
        RiskKind::Dryness => "Kekeringan (dryness)",
        RiskKind::PhShift => "Pergeseran pH",
        RiskKind::EcAnomaly => "Anomali EC/salinitas",
    }
}

fn param_name(p: Parameter) -> &'static str {
    match p {
        Parameter::Moisture => "Kelembapan",
        Parameter::Temperature => "Suhu",
        Parameter::Npk => "NPK",
        Parameter::Ph => "pH",
        Parameter::Ec => "EC",
    }
}

fn param_unit(p: Parameter) -> &'static str {
    match p {
        Parameter::Moisture | Parameter::Npk => "%",
        Parameter::Temperature => "C",
        Parameter::Ph => "",
        Parameter::Ec => "mS/cm",
    }
}

fn direction_name(d: TrendDirection) -> &'static str {
    match d {
        TrendDirection::Rising => "naik",
        TrendDirection::Falling => "turun",
        TrendDirection::Stable => "stabil",
    }
}

/// Satu panel parameter: ringkasan angka, tren, status risiko, dan kurva.
struct Panel<'a> {
    title: &'a str,
    unit: &'a str,
    param: Parameter,
    /// Jenis risiko yang menentukan status panel (diambil yang skornya tertinggi).
    kinds: &'a [RiskKind],
    /// Garis acuan pada grafik (target irigasi, target pH, dst.), bila ada.
    reference: Option<f32>,
    reference_note: &'a str,
    height: usize,
    /// Rentang minimal sumbu-y (satuan parameter) agar noise kecil tampak datar.
    min_span: f32,
}

fn mean_of(values: &[f32]) -> f32 {
    values.iter().sum::<f32>() / values.len() as f32
}

fn render_panel(o: &mut String, view: &DashboardView<'_>, opts: &RenderOptions, panel: &Panel<'_>) {
    let a = view.analysis;
    let series = view.window.series(panel.param);

    let unit_suffix = if panel.unit.is_empty() {
        String::new()
    } else {
        format!(" ({})", panel.unit)
    };
    let note = if panel.reference.is_some() {
        format!("   . = {}", panel.reference_note)
    } else {
        String::new()
    };
    let _ = writeln!(
        o,
        "\n{THIN}\n {}{}{}\n{THIN}",
        panel.title, unit_suffix, note
    );

    if series.is_empty() {
        let _ = writeln!(o, " (parameter ini tidak ada di data)");
        return;
    }

    let values: Vec<f32> = series.iter().map(|(_, v)| *v).collect();
    let last = series
        .iter()
        .max_by_key(|(ts, _)| *ts)
        .map(|(_, v)| *v)
        .unwrap_or(values[0]);
    let lo = values.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let _ = writeln!(
        o,
        " Terakhir {last:.2} | Rata-rata {:.2} | Min {lo:.2} | Maks {hi:.2}",
        mean_of(&values)
    );

    match a.trends.iter().find(|t| t.parameter == panel.param) {
        Some(t) => {
            let rate_unit = if panel.unit.is_empty() {
                "/jam".to_string()
            } else {
                format!(" {}/jam", panel.unit)
            };
            let _ = writeln!(
                o,
                " Tren    : {} ({:+.2}{})",
                direction_name(t.direction),
                t.slope_per_hour,
                rate_unit
            );
        }
        None => {
            let _ = writeln!(o, " Tren    : belum cukup data");
        }
    }

    let worst = a
        .risks
        .iter()
        .filter(|r| panel.kinds.contains(&r.kind))
        .max_by(|x, y| x.score.total_cmp(&y.score));
    match worst {
        Some(r) => {
            let tag = paint(
                &format!("{:<8}", level_label(r.level)),
                level_color(r.level),
                opts.color,
            );
            if r.level == RiskLevel::Low {
                let _ = writeln!(
                    o,
                    " Status  : {} (skor risiko tertinggi {:.2})",
                    tag, r.score
                );
            } else {
                let _ = writeln!(
                    o,
                    " Status  : {} {} (skor {:.2})",
                    tag,
                    risk_name(r.kind),
                    r.score
                );
            }
        }
        None => {
            let _ = writeln!(o, " Status  : tidak ada penilaian risiko");
        }
    }

    o.push_str(&ascii_chart_with_span(
        &values,
        opts.chart_width,
        panel.height,
        panel.reference,
        panel.min_span,
    ));
}

/// Gambar satu layar dashboard lengkap sebagai teks.
pub fn render_dashboard(view: &DashboardView<'_>, opts: &RenderOptions) -> String {
    let (a, p) = (view.analysis, view.prescription);
    let mut o = String::new();

    let _ = writeln!(o, "{RULE}");
    let _ = writeln!(o, " SMART SOIL IoT - DASHBOARD ANALITIK & KEPUTUSAN (M4)");
    let _ = writeln!(o, "{RULE}");
    let _ = writeln!(o, " Petak    : {}", a.plot_id);
    let _ = writeln!(
        o,
        " Rentang  : {} s/d {}",
        a.window_from.format("%Y-%m-%d %H:%M"),
        a.window_to.format("%Y-%m-%d %H:%M")
    );
    let _ = writeln!(
        o,
        " Sampel   : {} dipakai analitik dari {} pembacaan",
        a.sample_count,
        view.window.readings.len()
    );
    let _ = writeln!(
        o,
        " Terakhir : kelembapan {:.1} %   |   pH rata-rata {:.2}",
        p.current_moisture_pct, p.mean_ph
    );
    match view.sqi {
        Some(s) => {
            let _ = writeln!(o, " SQI      : {:>5.1}/100 {}", s, bar(s / 100.0, 20));
        }
        None => {
            let _ = writeln!(o, " SQI      : belum tersedia (menunggu modul SQI)");
        }
    }

    // ---- panel multi-parameter: kelembapan, pH, EC ----
    let side_height = opts.chart_height.saturating_sub(3).max(4);
    let moisture_target = p
        .irrigation
        .as_ref()
        .map(|r| p.current_moisture_pct + r.moisture_deficit_pct);
    let ph_target = p.amendment.as_ref().map(|act| act.target_ph());

    render_panel(
        &mut o,
        view,
        opts,
        &Panel {
            title: "KELEMBAPAN",
            unit: "%",
            param: Parameter::Moisture,
            kinds: &[RiskKind::Waterlogging, RiskKind::Dryness],
            reference: moisture_target,
            reference_note: "target irigasi",
            height: opts.chart_height,
            min_span: 10.0,
        },
    );
    render_panel(
        &mut o,
        view,
        opts,
        &Panel {
            title: "pH",
            unit: "",
            param: Parameter::Ph,
            kinds: &[RiskKind::PhShift],
            reference: ph_target,
            reference_note: "target pH ameliorasi",
            height: side_height,
            min_span: 1.0,
        },
    );
    render_panel(
        &mut o,
        view,
        opts,
        &Panel {
            title: "EC",
            unit: "mS/cm",
            param: Parameter::Ec,
            kinds: &[RiskKind::EcAnomaly],
            reference: None,
            reference_note: "",
            height: side_height,
            min_span: 1.0,
        },
    );

    let _ = writeln!(o, "\n{THIN}\n SKOR RISIKO\n{THIN}");
    for r in &a.risks {
        let tag = paint(
            &format!("{:<8}", level_label(r.level)),
            level_color(r.level),
            opts.color,
        );
        let _ = writeln!(
            o,
            " {:<24} {} {:.2} {} (kepercayaan {:.2})",
            risk_name(r.kind),
            bar(r.score, 20),
            r.score,
            tag,
            r.confidence.value()
        );
    }

    // tren parameter lain (mis. suhu) yang tidak punya panel sendiri
    let other: Vec<_> = a
        .trends
        .iter()
        .filter(|t| {
            !matches!(
                t.parameter,
                Parameter::Moisture | Parameter::Ph | Parameter::Ec
            )
        })
        .collect();
    if !other.is_empty() {
        let _ = writeln!(o, "\n{THIN}\n TREN PARAMETER LAIN\n{THIN}");
        for t in other {
            let _ = writeln!(
                o,
                " {:<11}: {} ({:+.2} {}/jam)",
                param_name(t.parameter),
                direction_name(t.direction),
                t.slope_per_hour,
                param_unit(t.parameter)
            );
        }
    }

    let _ = writeln!(
        o,
        "\n{THIN}\n PERINGATAN / ANOMALI ({})\n{THIN}",
        a.anomalies.len()
    );
    if a.anomalies.is_empty() {
        let _ = writeln!(o, " Tidak ada anomali terdeteksi.");
    }
    for an in a.anomalies.iter().take(5) {
        let tag = paint(
            &format!("[{}]", level_label(an.severity)),
            level_color(an.severity),
            opts.color,
        );
        let _ = writeln!(o, " {} {} {}", tag, an.ts.format("%H:%M"), an.description);
    }
    if a.anomalies.len() > 5 {
        let _ = writeln!(o, " ... dan {} anomali lain", a.anomalies.len() - 5);
    }

    let _ = writeln!(o, "\n{THIN}\n REKOMENDASI TINDAKAN\n{THIN}");
    match &p.irrigation {
        Some(r) => {
            let _ = writeln!(
                o,
                " [IRIGASI]    {:.1} L/m2 selama {} menit",
                r.water_volume_liters_per_m2, r.recommended_duration_minutes
            );
            let _ = writeln!(o, "              {}", r.reason);
        }
        None => {
            let _ = writeln!(
                o,
                " [IRIGASI]    Tidak perlu: kelembapan sudah mencapai target."
            );
        }
    }
    match &p.amendment {
        Some(act) => {
            let name = match act {
                AmendmentAction::ApplyAgriculturalLime { .. } => "kapur dolomit",
                AmendmentAction::ApplyElementalSulfur { .. } => "belerang elemental",
            };
            let _ = writeln!(o, " [AMELIORASI] {} {:.0} g/m2", name, act.grams_per_m2());
            let _ = writeln!(o, "              {}", act.rationale());
        }
        None => {
            let _ = writeln!(o, " [AMELIORASI] Tidak perlu: pH dalam rentang optimal.");
        }
    }

    let _ = writeln!(o, "\n{THIN}");
    let _ = writeln!(
        o,
        " Sumber: {} v{} | metode: {}",
        a.provenance.source, a.provenance.version, a.provenance.method
    );
    let _ = writeln!(o, "{RULE}");
    o
}

#[cfg(test)]
#[path = "presentation_tests.rs"]
mod tests;
