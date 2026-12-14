//! Anggota 1: Pipeline orkestrasi fungsional monadik multi-parameter.

use chrono::{DateTime, Utc};
use soil_contracts::{AnalysisResult, Confidence, Parameter, Provenance, ReadingWindow, Trend};

use crate::analytics::{
    anomaly, forecast, ordered_finite_series, quality_weighted_confidence, sqi, statistics, trends,
};
use crate::error::{Result, SoilError};
use crate::{ID, VERSION};

/// Parameter tanah yang dianalisis dalam pipeline terpadu.
const MONITORED_PARAMETERS: [Parameter; 5] = [
    Parameter::Moisture,
    Parameter::Ph,
    Parameter::Ec,
    Parameter::Temperature,
    Parameter::Npk,
];

/// Ukuran jendela perataan SMA *(kalibrasi operasional tim)* untuk mereduksi jitter noise
/// sesaat pada pembacaan sensor dengan latensi respons minimum.
const SMA_WINDOW: usize = 3;

/// Menghaluskan deret waktu sensor menggunakan closure SMA murni fungsional.
///
/// Jendela 3 sampel dipilih untuk meredam lonjakan sesaat (*transient jitter*) dengan
/// latensi respons minimum sebelum perhitungan rata-rata dan regresi tren.
fn smooth_series(series: &[(DateTime<Utc>, f32)]) -> Vec<(DateTime<Utc>, f32)> {
    if series.len() < SMA_WINDOW {
        return series.to_vec();
    }
    let raw_f64: Vec<f64> = series.iter().map(|(_, v)| f64::from(*v)).collect();
    let sma_calc = statistics::simple_moving_average(SMA_WINDOW);
    let smoothed = sma_calc(&raw_f64);

    series
        .iter()
        .zip(smoothed)
        .map(|(&(ts, raw), avg)| (ts, avg.map(|a| a as f32).unwrap_or(raw)))
        .collect()
}

/// Ringkasan statistik per parameter hasil ekstraksi monadik pipeline.
struct ParamSummary {
    param: Parameter,
    /// Rata-rata seluruh jendela historis (dipakai untuk ringkasan provenance).
    mean: Option<f32>,
    /// Nilai terkini hasil penghalusan SMA-3 (dipakai untuk evaluasi risiko & SQI saat ini).
    latest: Option<f32>,
    trend: Option<Trend>,
}

/// Mengevaluasi satu parameter terpantau: mengurutkan deret finite, menghaluskan dengan
/// SMA-3, lalu menghitung rata-rata jendela, nilai terkini terhaluskan, dan tren per jam.
fn summarize_parameter(
    window: &ReadingWindow,
    param: Parameter,
    confidence: Confidence,
) -> Option<ParamSummary> {
    let raw = ordered_finite_series(window, param);
    if raw.is_empty() {
        return None;
    }
    let smoothed = smooth_series(&raw);
    let vals_f64: Vec<f64> = smoothed.iter().map(|(_, v)| f64::from(*v)).collect();
    let mean = statistics::mean(&vals_f64).map(|avg| avg as f32);
    let latest = smoothed.last().map(|&(_, v)| v);
    let trend = trends::evaluate_trend(param, &smoothed, confidence);
    Some(ParamSummary {
        param,
        mean,
        latest,
        trend,
    })
}

/// Mengambil nilai terkini hasil penghalusan SMA-3 untuk satu parameter dari daftar ringkasan.
fn latest_for(summaries: &[ParamSummary], target: Parameter) -> Option<f32> {
    summaries
        .iter()
        .find(|item| item.param == target)
        .and_then(|item| item.latest)
}

/// Label kunci provenance untuk rata-rata historis masing-masing parameter tanah.
fn param_label(param: Parameter) -> &'static str {
    match param {
        Parameter::Moisture => "mean_moisture_pct",
        Parameter::Ph => "mean_ph",
        Parameter::Ec => "mean_ec_ms_cm",
        Parameter::Temperature => "mean_temperature_c",
        Parameter::Npk => "mean_npk_pct",
    }
}

/// Menyusun entri provenance SQI bila nilai terkini kelembapan, pH, dan EC tersedia.
fn build_sqi_inputs(
    current_moisture: f32,
    current_ph: Option<f32>,
    current_ec: Option<f32>,
) -> Vec<String> {
    current_ph
        .zip(current_ec)
        .and_then(|(ph, ec)| {
            sqi::calculate_sqi(f64::from(current_moisture), f64::from(ph), f64::from(ec)).ok()
        })
        .map(|idx| {
            vec![
                format!("sqi_score={:.1}", idx.score),
                format!("sqi_category={:?}", idx.category),
            ]
        })
        .unwrap_or_default()
}

/// Menyusun entri provenance prakiraan 12 jam dari hasil `forecast::forecast_soil`.
fn build_forecast_inputs(window: &ReadingWindow) -> Vec<String> {
    let Some(h12) = forecast::forecast_soil(window).ok().and_then(|rep| {
        rep.horizons
            .into_iter()
            .find(|h| (h.horizon_hours - 12.0).abs() < f32::EPSILON)
    }) else {
        return Vec::new();
    };

    let moisture_entry = h12
        .parameters
        .iter()
        .find(|p| p.parameter == Parameter::Moisture)
        .map(|p| format!("forecast_12h_moisture_pct={:.2}", p.predicted_value));
    let sqi_entry = h12
        .predicted_sqi
        .map(|s| format!("forecast_12h_sqi={:.1}({:?})", s.score, s.category));
    let conf_entry = Some(format!(
        "forecast_12h_confidence={:.2}",
        h12.confidence.value()
    ));

    [moisture_entry, sqi_entry, conf_entry]
        .into_iter()
        .flatten()
        .collect()
}

/// Jalankan pipeline analitik fungsional secara monadik tanpa mutasi variabel.
///
/// Parameter `window: &ReadingWindow` (dari `soil_contracts`) adalah wadah kumpulan
/// data pembacaan sensor milik satu petak (`plot_id`) pada rentang waktu `from..to`.
/// Pipeline mengekstrak deret tiap parameter lewat `ordered_finite_series`, menghaluskannya
/// dengan SMA-3, lalu menghitung rata-rata jendela (historis), kondisi terkini terhaluskan
/// (`latest` untuk skor risiko & SQI agar transisi kering↔jenuh tidak tertutupi rata-rata
/// 24 jam), tren (`trends::evaluate_trend`), prakiraan 12 jam (`forecast::forecast_soil`),
/// dan deteksi anomali.
pub fn process_soil_pipeline(window: &ReadingWindow) -> Result<AnalysisResult> {
    let moisture = ordered_finite_series(window, Parameter::Moisture);
    if moisture.is_empty() {
        return Err(SoilError::EmptyDataset);
    }

    let confidence = quality_weighted_confidence(window);
    let per_param: Vec<ParamSummary> = MONITORED_PARAMETERS
        .iter()
        .filter_map(|&param| summarize_parameter(window, param, confidence))
        .collect();

    let current_moisture = latest_for(&per_param, Parameter::Moisture).unwrap_or(0.0);
    let current_ph = latest_for(&per_param, Parameter::Ph);
    let current_ec = latest_for(&per_param, Parameter::Ec);

    let sqi_inputs = build_sqi_inputs(current_moisture, current_ph, current_ec);
    let forecast_inputs = build_forecast_inputs(window);

    let base_inputs = vec![
        format!("samples={}", moisture.len()),
        format!("aggregation=sma_{SMA_WINDOW}"),
        format!("risk_basis=latest_sma_{SMA_WINDOW}"),
        format!("current_moisture_pct={current_moisture:.2}"),
    ];
    let current_chem_inputs: Vec<String> = [
        current_ph.map(|v| format!("current_ph={v:.2}")),
        current_ec.map(|v| format!("current_ec_ms_cm={v:.2}")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mean_inputs: Vec<String> = per_param
        .iter()
        .filter_map(|item| {
            item.mean
                .map(|avg| format!("{}={avg:.2}", param_label(item.param)))
        })
        .collect();
    let inputs: Vec<String> = [
        base_inputs,
        current_chem_inputs,
        mean_inputs,
        sqi_inputs,
        forecast_inputs,
    ]
    .into_iter()
    .flatten()
    .collect();

    let trends: Vec<Trend> = per_param
        .into_iter()
        .filter_map(|item| item.trend)
        .collect();

    let risks = anomaly::evaluate_risks_full(
        &anomaly::RiskInputs {
            mean_moisture: current_moisture,
            mean_ph: current_ph,
            mean_ec: current_ec,
        },
        confidence,
    );
    let anomalies = anomaly::detect_anomalies(window);

    Ok(AnalysisResult {
        plot_id: window.plot_id,
        window_from: window.from,
        window_to: window.to,
        risks,
        anomalies,
        trends,
        sample_count: moisture.len(),
        provenance: Provenance {
            source: ID.into(),
            version: VERSION.into(),
            method: "functional_pipeline_m4".into(),
            inputs,
            generated_at: window.to,
        },
    })
}

#[cfg(test)]
#[path = "pipeline_tests.rs"]
mod tests;
