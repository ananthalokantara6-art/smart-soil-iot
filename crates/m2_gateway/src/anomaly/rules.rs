//! Higher-Order Function & deklarasi aturan deteksi anomali 5 sensor tanah gambut.

use super::classifiers::{
    classify_ec, classify_moisture, classify_npk, classify_ph, classify_temperature,
};
use super::SensorStatus;
use crate::contracts::RawReading;

/// Tipe fungsi validator (digunakan untuk *Higher-Order Function* [`evaluate_with_rules`]).
pub type RuleFn = fn(&RawReading) -> Option<String>;

/// Higher-Order Function: Menerima daftar fungsi aturan (`&[RuleFn]`) dan mengeksekusinya
/// secara imutabel menggunakan `.iter().filter_map(...)` (tanpa variabel `mut Vec`).
pub fn evaluate_with_rules(raw: &RawReading, rules: &[RuleFn]) -> Vec<String> {
    rules.iter().filter_map(|rule_fn| rule_fn(raw)).collect()
}

/// Aturan 1: Cek anomali kelembapan tanah (DFRobot Capacitive Moisture).
pub fn rule_moisture(raw: &RawReading) -> Option<String> {
    match classify_moisture(raw.moisture_raw) {
        SensorStatus::Normal => None,
        SensorStatus::Warning => Some(format!(
            "Anomali Kelembapan Gambut: {:.1}% di luar rentang ideal (30-90%)",
            raw.moisture_raw
        )),
        SensorStatus::CriticalAnomaly => Some(format!(
            "KRITIS Sensor Moisture (DFRobot/ADS1115): nilai {:.1}% tidak valid / indikasi kabel putus!",
            raw.moisture_raw
        )),
    }
}

/// Aturan 2: Cek anomali suhu tanah (DS18B20 Waterproof Probe).
pub fn rule_temperature(raw: &RawReading) -> Option<String> {
    match classify_temperature(raw.temperature_raw) {
        SensorStatus::Normal => None,
        SensorStatus::Warning => Some(format!(
            "Anomali Suhu Tanah: {:.1}°C di luar rentang normal gambut (18-40°C)",
            raw.temperature_raw
        )),
        SensorStatus::CriticalAnomaly => Some(format!(
            "KRITIS Sensor Suhu (DS18B20): nilai {:.1}°C di luar batas fisik (-10..80°C)!",
            raw.temperature_raw
        )),
    }
}

/// Aturan 3: Cek anomali pH tanah (Sensor pH Analog + DMS).
pub fn rule_ph(raw: &RawReading) -> Option<String> {
    match classify_ph(raw.ph_raw) {
        SensorStatus::Normal => None,
        SensorStatus::Warning => Some(format!(
            "Anomali pH Gambut: {:.2} di luar rentang wajar (3.0-7.0)",
            raw.ph_raw
        )),
        SensorStatus::CriticalAnomaly => Some(format!(
            "KRITIS Sensor pH (+DMS): nilai {:.2} di luar skala pH (0-14)!",
            raw.ph_raw
        )),
    }
}

/// Aturan 4: Cek anomali konduktivitas listrik (DFRobot Gravity EC/TDS).
pub fn rule_ec(raw: &RawReading) -> Option<String> {
    match classify_ec(raw.ec_raw) {
        SensorStatus::Normal => None,
        SensorStatus::Warning => Some(format!(
            "Anomali EC Tanah: {:.2} mS/cm di luar rentang wajar gambut (0.05-4.0 mS/cm)",
            raw.ec_raw
        )),
        SensorStatus::CriticalAnomaly => Some(format!(
            "KRITIS Sensor EC (DFRobot): nilai {:.2} mS/cm di luar batas fisik (0-20 mS/cm)!",
            raw.ec_raw
        )),
    }
}

/// Aturan 5: Cek anomali kadar hara NPK (selaras dengan batas 33.3% - 66.6% Modul 1).
pub fn rule_npk(raw: &RawReading) -> Option<String> {
    let (category, status) = classify_npk(raw.npk_raw);
    match status {
        SensorStatus::Normal => None,
        SensorStatus::Warning => Some(format!(
            "Peringatan NPK Tanah: {:.1}% ({:?}) di luar ambang ideal Modul 1 (33.3-66.6%)",
            raw.npk_raw, category
        )),
        SensorStatus::CriticalAnomaly => Some(format!(
            "KRITIS Sensor NPK (UART2): nilai {:.1}% tidak valid / timeout / di luar rentang (0-100%)!",
            raw.npk_raw
        )),
    }
}

/// Daftar aturan standar untuk 5 parameter wajib tanah gambut (selaras dengan Modul 1).
pub const STANDARD_PEATLAND_RULES: [RuleFn; 5] =
    [rule_moisture, rule_temperature, rule_npk, rule_ph, rule_ec];

/// Fungsi murni: Memeriksa seluruh parameter sensor pada [`RawReading`] menggunakan
/// *Higher-Order Function* [`evaluate_with_rules`].
pub fn check_anomaly(raw: &RawReading) -> Vec<String> {
    evaluate_with_rules(raw, &STANDARD_PEATLAND_RULES)
}
