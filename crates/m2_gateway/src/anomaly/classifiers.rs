//! Fungsi murni klasifikasi 5 sensor tanah gambut selaras dengan Modul 1 (`crates/m1_sensing`).

use super::SensorStatus;
use crate::contracts::NutrientCategory;

/// Fungsi murni: Memeriksa kelembapan tanah (`moisture_pct` dalam % VWC).
///
/// - Batas fisik DFRobot Capacitive Sensor: `0.0% ..= 100.0%`
/// - Rentang normal lahan gambut: `30.0% ..= 90.0%`
pub fn check_moisture(moisture_pct: f32) -> &'static str {
    match classify_moisture(moisture_pct) {
        SensorStatus::Normal => "NORMAL",
        SensorStatus::Warning | SensorStatus::CriticalAnomaly => "ANOMALY",
    }
}

/// Fungsi murni: Klasifikasi detail kelembapan tanah.
pub fn classify_moisture(moisture_pct: f32) -> SensorStatus {
    if !moisture_pct.is_finite() || !(0.0..=100.0).contains(&moisture_pct) {
        SensorStatus::CriticalAnomaly
    } else if !(30.0..=90.0).contains(&moisture_pct) {
        SensorStatus::Warning
    } else {
        SensorStatus::Normal
    }
}

/// Fungsi murni: Memeriksa suhu tanah (`temperature_c` dalam °C).
///
/// - Batas fisik DS18B20 Waterproof Probe: `-10.0°C ..= 80.0°C`
/// - Rentang normal lahan gambut tropis: `18.0°C ..= 40.0°C`
pub fn check_temperature(temperature_c: f32) -> &'static str {
    match classify_temperature(temperature_c) {
        SensorStatus::Normal => "NORMAL",
        SensorStatus::Warning | SensorStatus::CriticalAnomaly => "ANOMALY",
    }
}

/// Fungsi murni: Klasifikasi detail suhu tanah.
pub fn classify_temperature(temperature_c: f32) -> SensorStatus {
    if !temperature_c.is_finite() || !(-10.0..=80.0).contains(&temperature_c) {
        SensorStatus::CriticalAnomaly
    } else if !(18.0..=40.0).contains(&temperature_c) {
        SensorStatus::Warning
    } else {
        SensorStatus::Normal
    }
}

/// Fungsi murni: Memeriksa pH tanah (`ph` skala 0-14).
///
/// - Batas fisik Sensor pH Analog + DMS: `0.0 ..= 14.0`
/// - Rentang wajar lahan gambut (alami asam s/d pasca-kapur): `3.0 ..= 7.0`
pub fn check_ph(ph: f32) -> &'static str {
    match classify_ph(ph) {
        SensorStatus::Normal => "NORMAL",
        SensorStatus::Warning | SensorStatus::CriticalAnomaly => "ANOMALY",
    }
}

/// Fungsi murni: Klasifikasi detail pH tanah gambut.
pub fn classify_ph(ph: f32) -> SensorStatus {
    if !ph.is_finite() || !(0.0..=14.0).contains(&ph) {
        SensorStatus::CriticalAnomaly
    } else if !(3.0..=7.0).contains(&ph) {
        SensorStatus::Warning
    } else {
        SensorStatus::Normal
    }
}

/// Fungsi murni: Memeriksa konduktivitas listrik (`ec_ms_cm` dalam mS/cm).
///
/// - Batas fisik DFRobot Gravity TDS/EC Sensor: `0.0 ..= 20.0 mS/cm`
/// - Rentang wajar lahan gambut: `0.05 ..= 4.0 mS/cm`
pub fn check_ec(ec_ms_cm: f32) -> &'static str {
    match classify_ec(ec_ms_cm) {
        SensorStatus::Normal => "NORMAL",
        SensorStatus::Warning | SensorStatus::CriticalAnomaly => "ANOMALY",
    }
}

/// Fungsi murni: Klasifikasi detail EC tanah.
pub fn classify_ec(ec_ms_cm: f32) -> SensorStatus {
    if !ec_ms_cm.is_finite() || !(0.0..=20.0).contains(&ec_ms_cm) {
        SensorStatus::CriticalAnomaly
    } else if !(0.05..=4.0).contains(&ec_ms_cm) {
        SensorStatus::Warning
    } else {
        SensorStatus::Normal
    }
}

/// Fungsi murni: Klasifikasi kadar hara NPK selaras dengan Modul 1 (`crates/m1_sensing`).
///
/// - Batas fisik: `0.0% ..= 100.0%`
/// - `< 33.3%`     : `NutrientCategory::TooLittle` (`Warning`)
/// - `33.3..=66.6%`: `NutrientCategory::Ideal` (`Normal`)
/// - `> 66.6%`     : `NutrientCategory::TooMuch` (`Warning`)
pub fn classify_npk(npk_pct: f32) -> (NutrientCategory, SensorStatus) {
    if !npk_pct.is_finite() || !(0.0..=100.0).contains(&npk_pct) {
        (NutrientCategory::TooLittle, SensorStatus::CriticalAnomaly)
    } else if npk_pct < 33.3 {
        (NutrientCategory::TooLittle, SensorStatus::Warning)
    } else if npk_pct > 66.6 {
        (NutrientCategory::TooMuch, SensorStatus::Warning)
    } else {
        (NutrientCategory::Ideal, SensorStatus::Normal)
    }
}
