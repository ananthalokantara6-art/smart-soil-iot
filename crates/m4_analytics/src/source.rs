//! Lapisan batas (*Imperative Shell*) penghubung sumber data M3 (`ReadingSource`) ke
//! inti fungsional murni M4 (*Functional Core*).
//!
//! Seluruh akses database (SQLite / PostgreSQL via SeaORM di Modul 3) berada di balik
//! trait kontrak [`soil_contracts::ReadingSource`]. Modul ini menarik jendela data
//! historis lewat `source.window(plot_id, from, to).await?`, lalu meneruskannya ke
//! fungsi murni M4 ([`process_soil_pipeline`], [`forecast_soil`], [`prescribe`]) tanpa
//! memasukkan driver SQL atau variabel `mut` ke inti analitik.

use chrono::{DateTime, Utc};
use soil_contracts::{AnalysisResult, PlotId, ReadingSource};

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

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;
