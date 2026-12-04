//! Modul Edge Processing: Validasi Sensor Tanah Gambut, Deteksi Anomali, & Kontrol Interval Sampling.
//!
//! Seluruh fungsi di dalam modul ini adalah **100% Pure Functions (Fungsi Murni)**
//! yang menyelaraskan spesifikasi 5 sensor Modul 1 (`crates/m1_sensing` & `firmware/`)
//! dengan kontrak Modul 3.

pub mod classifiers;
pub mod rules;
#[cfg(test)]
mod tests;

pub use classifiers::*;
pub use rules::*;

use crate::contracts::{PlotMeta, QualityFlag, RawReading, SoilReading};
use serde::{Deserialize, Serialize};

/// Kategori status hasil pemeriksaan satu parameter sensor di sisi Edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SensorStatus {
    /// Nilai berada dalam rentang normal lahan gambut.
    Normal,
    /// Nilai berada di luar kondisi ideal gambut namun masih dalam batas fisik sensor (`Suspect`).
    Warning,
    /// Nilai di luar batas fisik sensor atau indikasi kabel sensor terputus (`Bad` -> aktifkan Buzzer).
    CriticalAnomaly,
}

/// Fungsi murni: Mengecek apakah interval waktu sampling sudah terpenuhi.
///
/// Digunakan untuk menghemat daya baterai Li-Ion 18650 (3x) dan kuota modem SIM7000E.
pub fn check_interval(current_time: u64, last_time: u64, interval: u64) -> bool {
    current_time.saturating_sub(last_time) >= interval
}

/// Fungsi murni: Menentukan [`QualityFlag`] dari pembacaan mentah berdasarkan status 5 sensor.
pub fn determine_quality(raw: &RawReading) -> QualityFlag {
    let statuses = [
        classify_moisture(raw.moisture_raw),
        classify_temperature(raw.temperature_raw),
        classify_npk(raw.npk_raw).1,
        classify_ph(raw.ph_raw),
        classify_ec(raw.ec_raw),
    ];

    if statuses.contains(&SensorStatus::CriticalAnomaly) {
        QualityFlag::Bad
    } else if statuses.contains(&SensorStatus::Warning) {
        QualityFlag::Suspect
    } else {
        QualityFlag::Good
    }
}

/// Fungsi murni: Menentukan apakah Buzzer Active 5V (RAB Modul 1 No. 9) harus berbunyi.
///
/// Buzzer berbunyi jika kualitas data `Bad` (indikasi sensor dicuri/terputus atau rusak).
pub fn should_trigger_buzzer(quality: QualityFlag) -> bool {
    matches!(quality, QualityFlag::Bad)
}

/// Fungsi murni: Validasi identitas dasar pada payload (`event_id` dan `device_id`).
pub fn validate_identity_fields(raw: &RawReading) -> Result<&RawReading, String> {
    if raw.event_id.trim().is_empty() {
        Err("event_id tidak boleh kosong".to_string())
    } else if raw.device_id.trim().is_empty() {
        Err("device_id tidak boleh kosong".to_string())
    } else {
        Ok(raw)
    }
}

/// Fungsi murni: Validasi angka numerik agar bukan `NaN` atau `Infinity`.
pub fn validate_finite_numbers(raw: &RawReading) -> Result<&RawReading, String> {
    let values = [
        raw.moisture_raw,
        raw.temperature_raw,
        raw.npk_raw,
        raw.ph_raw,
        raw.ec_raw,
    ];
    if values.iter().all(|v| v.is_finite()) {
        Ok(raw)
    } else {
        Err("Nilai sensor mengandung NaN atau Infinity (kabel sensor terputus)".to_string())
    }
}

/// Komposisi Fungsi (*Function Composition* dengan `.and_then`):
/// Memvalidasi [`RawReading`] lalu mentransformasikannya menjadi [`SoilReading`] siap kirim ke Modul 3.
pub fn validate_and_transform(raw: &RawReading, plot: &PlotMeta) -> Result<SoilReading, String> {
    validate_identity_fields(raw)
        .and_then(validate_finite_numbers)
        .map(|valid_raw| SoilReading {
            device_id: valid_raw.device_id.clone(),
            plot_id: plot.plot_id.clone(),
            ts: valid_raw.ts.clone(),
            moisture_pct: valid_raw.moisture_raw,
            temperature_c: valid_raw.temperature_raw,
            npk_pct: valid_raw.npk_raw,
            npk_category: classify_npk(valid_raw.npk_raw).0,
            ph: valid_raw.ph_raw,
            ec_ms_cm: valid_raw.ec_raw,
            quality: determine_quality(valid_raw),
        })
}
