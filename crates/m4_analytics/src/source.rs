//! Lapisan batas (*Imperative Shell*) penghubung sumber data M3 (`ReadingSource`) ke
//! inti fungsional murni M4 (*Functional Core*).
//!
//! Seluruh akses database (SQLite / PostgreSQL via SeaORM di Modul 3) berada di balik
//! trait kontrak [`soil_contracts::ReadingSource`]. Modul ini menarik jendela data
//! historis lewat `source.window(plot_id, from, to).await?`, lalu meneruskannya ke
//! fungsi murni M4 ([`process_soil_pipeline`], [`forecast_soil`], [`prescribe`]) tanpa
//! memasukkan driver SQL atau variabel `mut` ke inti analitik.

use chrono::{DateTime, Utc};
use soil_contracts::{
    Alert, AlertLevel, AlertSink, AnalysisResult, PlotId, ReadingSource, RiskKind, RiskLevel,
};

use crate::analytics::forecast::{forecast_soil, SoilForecastReport};
use crate::decision::{prescribe, DecisionConfig, Prescription};
use crate::error::{Result, SoilError};
use crate::pipeline::process_soil_pipeline;

/// Menarik jendela pembacaan sensor dari sumber data M3 (`ReadingSource`) lalu
/// menjalankan pipeline analitik terpadu M4 ([`process_soil_pipeline`]).
pub async fn analyze_from_source(
    source: &dyn ReadingSource,
    plot_id: &PlotId,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<AnalysisResult> {
    let window = source
        .window(plot_id, from, to)
        .await
        .map_err(|err| SoilError::DataSourceError(err.to_string()))?;
    process_soil_pipeline(&window)
}

/// Menarik jendela pembacaan sensor dari sumber data M3 (`ReadingSource`) lalu
/// menyusun prakiraan kondisi tanah multi-horizon ([`forecast_soil`]).
pub async fn forecast_from_source(
    source: &dyn ReadingSource,
    plot_id: &PlotId,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<SoilForecastReport> {
    let window = source
        .window(plot_id, from, to)
        .await
        .map_err(|err| SoilError::DataSourceError(err.to_string()))?;
    forecast_soil(&window)
}

/// Menarik jendela pembacaan sensor dari sumber data M3 (`ReadingSource`) lalu
/// menyusun rekomendasi preskriptif irigasi & ameliorasi ([`prescribe`]).
pub async fn prescribe_from_source(
    source: &dyn ReadingSource,
    plot_id: &PlotId,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    cfg: &DecisionConfig,
) -> Result<Prescription> {
    let window = source
        .window(plot_id, from, to)
        .await
        .map_err(|err| SoilError::DataSourceError(err.to_string()))?;
    prescribe(&window, cfg)
}

fn risk_alert_level(level: RiskLevel) -> Option<AlertLevel> {
    match level {
        RiskLevel::Critical => Some(AlertLevel::Critical),
        RiskLevel::High => Some(AlertLevel::Warning),
        RiskLevel::Low | RiskLevel::Medium => None,
    }
}

fn risk_kind_label(kind: RiskKind) -> &'static str {
    match kind {
        RiskKind::Waterlogging => "Risiko genangan air",
        RiskKind::Dryness => "Risiko kekeringan",
        RiskKind::PhShift => "Pergeseran pH tanah",
        RiskKind::EcAnomaly => "Anomali salinitas (EC)",
    }
}

/// Mengonversi hasil analitik M4 ([`AnalysisResult`]) menjadi daftar [`Alert`] murni
/// untuk setiap risiko dan anomali berkategori `High` (`Warning`) atau `Critical` (`Critical`).
pub fn alerts_from_analysis(analysis: &AnalysisResult) -> Vec<Alert> {
    let risk_alerts: Vec<Alert> = analysis
        .risks
        .iter()
        .filter_map(|risk| {
            let level = risk_alert_level(risk.level)?;
            Some(Alert {
                plot_id: analysis.plot_id,
                ts: analysis.window_to,
                level,
                message: format!(
                    "{}: skor {:.0}% ({:?})",
                    risk_kind_label(risk.kind),
                    risk.score * 100.0,
                    risk.level
                ),
                provenance: analysis.provenance.clone(),
            })
        })
        .collect();

    let anomaly_alerts: Vec<Alert> = analysis
        .anomalies
        .iter()
        .filter_map(|anomaly| {
            let level = risk_alert_level(anomaly.severity)?;
            Some(Alert {
                plot_id: analysis.plot_id,
                ts: anomaly.ts,
                level,
                message: anomaly.description.clone(),
                provenance: analysis.provenance.clone(),
            })
        })
        .collect();

    [risk_alerts, anomaly_alerts]
        .into_iter()
        .flatten()
        .collect()
}

/// Menerbitkan seluruh peringatan `Warning`/`Critical` hasil [`AnalysisResult`] ke
/// penerima peringatan M3 (`AlertSink`) dan mengembalikan jumlah peringatan yang dikirim.
pub async fn publish_alerts_to_sink(
    analysis: &AnalysisResult,
    sink: &dyn AlertSink,
) -> Result<usize> {
    let alerts = alerts_from_analysis(analysis);
    let count = alerts.len();
    for alert in alerts {
        sink.raise(alert)
            .await
            .map_err(|err| SoilError::DataSourceError(err.to_string()))?;
    }
    Ok(count)
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;
