use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::ids::{DeviceId, PlotId};

/// Parameter tanah minimum yang diwajibkan dosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Parameter {
    Moisture,
    Temperature,
    Npk,
    Ph,
    Ec,
}

/// Kategori kondisi NPK berdasarkan persentase dari sensor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NutrientCategory {
    TooLittle,
    Ideal,
    TooMuch,
}

/// Kualitas pengukuran setelah proses validasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityFlag {
    /// Pengukuran memenuhi kriteria kualitas.
    Good,
    /// Pengukuran mencurigakan dan perlu diperhatikan.
    Suspect,
    /// Pengukuran tidak layak digunakan untuk analitik.
    Bad,
    /// Sensor sedang dikalibrasi.
    Calibrating,
}

/// Pembacaan mentah dari node sebelum validasi.
/// Satuan mengikuti keluaran sensor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawReading {
    pub device_id: DeviceId,
    pub ts: DateTime<Utc>,
    pub moisture_raw: f32,
    pub temperature_raw: f32,
    pub npk_raw: f32,
    pub ph_raw: f32,
    pub ec_raw: f32,
}

/// Pembacaan tanah tervalidasi.
/// Data standar yang mengalir dari M2 ke M3 dan M4.
///
/// Satuan:
/// - Moisture: %
/// - Temperature: derajat Celsius
/// - NPK: %
/// - pH: skala pH
/// - EC: mS/cm
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoilReading {
    pub device_id: DeviceId,
    pub plot_id: PlotId,
    pub ts: DateTime<Utc>,

    pub moisture_pct: f32,
    pub temperature_c: f32,
    pub npk_pct: f32,
    pub npk_category: NutrientCategory,
    pub ph: f32,
    pub ec_ms_cm: f32,

    pub quality: QualityFlag,
}

impl SoilReading {
    /// Data dapat digunakan untuk analitik jika kualitasnya Good atau Suspect.
    pub fn is_usable(&self) -> bool {
        matches!(self.quality, QualityFlag::Good | QualityFlag::Suspect)
    }

    /// Mengambil nilai numerik berdasarkan parameter.
    pub fn value(&self, p: Parameter) -> f32 {
        match p {
            Parameter::Moisture => self.moisture_pct,
            Parameter::Temperature => self.temperature_c,
            Parameter::Npk => self.npk_pct,
            Parameter::Ph => self.ph,
            Parameter::Ec => self.ec_ms_cm,
        }
    }
}

/// Jendela data historis untuk satu petak, dipakai M4.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingWindow {
    pub plot_id: PlotId,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub readings: Vec<SoilReading>,
}

impl ReadingWindow {
    /// Deret waktu satu parameter, hanya dari pembacaan yang layak digunakan.
    pub fn series(&self, p: Parameter) -> Vec<(DateTime<Utc>, f32)> {
        self.readings
            .iter()
            .filter(|r| r.is_usable())
            .map(|r| (r.ts, r.value(p)))
            .collect()
    }
}
