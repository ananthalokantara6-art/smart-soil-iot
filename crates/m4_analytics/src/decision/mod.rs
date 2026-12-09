//! Mesin keputusan preskriptif (Anggota 3): irigasi dan ameliorasi.

pub mod amendment;
pub mod irrigation;

use soil_contracts::{Parameter, ReadingWindow};

use crate::analytics::statistics;
use crate::error::{Result, SoilError};

pub use amendment::{recommend_soil_amendment, AmendmentAction, AmendmentConfig, SoilTexture};
pub use irrigation::{
    calculate_irrigation, calculate_water_deficit, IrrigationConfig, IrrigationRecommendation,
};

/// Konfigurasi gabungan DSS untuk satu petak.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DecisionConfig {
    pub irrigation: IrrigationConfig,
    pub amendment: AmendmentConfig,
}

/// Hasil DSS untuk satu jendela data: nilai yang dipakai + tindakan yang disarankan.
#[derive(Debug, Clone, PartialEq)]
pub struct Prescription {
    pub sample_count: usize,
    /// Kelembapan pembacaan usable TERAKHIR (dasar keputusan irigasi).
    pub current_moisture_pct: f32,
    /// Rata-rata pH jendela (pH berubah lambat, rata-rata meredam noise).
    pub mean_ph: f32,
    pub irrigation: Option<IrrigationRecommendation>,
    pub amendment: Option<AmendmentAction>,
}

/// Susun resep tindakan dari jendela pembacaan (hanya pembacaan `usable`, sama seperti pipeline M4).
///
/// * Irigasi memakai kelembapan pembacaan terakhir: menyiram adalah keputusan "sekarang",
///   rata-rata jendela akan menyembunyikan tanah yang sedang cepat mengering.
/// * Ameliorasi memakai rata-rata pH jendela.
pub fn prescribe(window: &ReadingWindow, cfg: &DecisionConfig) -> Result<Prescription> {
    let moisture_series = window.series(Parameter::Moisture);
    let current_moisture = moisture_series
        .iter()
        .max_by_key(|(ts, _)| *ts)
        .map(|(_, v)| *v)
        .ok_or(SoilError::EmptyDataset)?;

    let ph: Vec<f64> = window
        .series(Parameter::Ph)
        .iter()
        .map(|(_, v)| f64::from(*v))
        .collect();
    let mean_ph = statistics::mean(&ph).ok_or(SoilError::EmptyDataset)? as f32;

    Ok(Prescription {
        sample_count: moisture_series.len(),
        current_moisture_pct: current_moisture,
        mean_ph,
        irrigation: calculate_irrigation(current_moisture, &cfg.irrigation)?,
        amendment: recommend_soil_amendment(mean_ph, &cfg.amendment)?,
    })
}

#[cfg(test)]
#[path = "decision_tests.rs"]
mod tests;
