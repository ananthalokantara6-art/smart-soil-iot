//! Kalibrasi linear, kalibrasi 2-titik, deteksi drift, dan rekalibrasi otomatis imutabel.

use soil_contracts::{ContractError, Parameter, RawReading, Result};

use crate::filter::median;

/// Kalibrasi linear: `nilai = raw * gain + offset`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Linear {
    pub gain: f32,
    pub offset: f32,
}

impl Linear {
    pub const IDENTITY: Linear = Linear {
        gain: 1.0,
        offset: 0.0,
    };

    /// Menerapkan transformasi kalibrasi linear pada nilai mentah.
    pub fn apply(self, raw: f32) -> f32 {
        raw * self.gain + self.offset
    }

    /// Membentuk kalibrasi linear dari dua titik referensi (mis. buffer pH 4.0 & 7.0).
    pub fn from_two_points(
        raw_low: f32,
        ref_low: f32,
        raw_high: f32,
        ref_high: f32,
    ) -> Result<Self> {
        let inputs = [raw_low, ref_low, raw_high, ref_high];
        if inputs.iter().any(|v| !v.is_finite()) {
            return Err(ContractError::Validation(
                "titik kalibrasi harus berupa angka finite".into(),
            ));
        }

        let raw_span = raw_high - raw_low;
        if raw_span.abs() <= f32::EPSILON {
            return Err(ContractError::Validation(
                "dua titik raw kalibrasi tidak boleh identik".into(),
            ));
        }

        let gain = (ref_high - ref_low) / raw_span;
        let offset = ref_low - gain * raw_low;
        Ok(Self { gain, offset })
    }

    /// Mengembalikan salinan `Linear` baru dengan pergeseran offset.
    pub fn with_offset_delta(self, delta: f32) -> Self {
        Self {
            gain: self.gain,
            offset: self.offset + delta,
        }
    }
}

/// Kumpulan 5 nilai sensor yang telah dikalibrasi dalam satuan kontrak.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CalibratedValues {
    pub moisture: f32,
    pub temperature: f32,
    pub npk: f32,
    pub ph: f32,
    pub ec: f32,
}

impl CalibratedValues {
    pub fn value(self, param: Parameter) -> f32 {
        match param {
            Parameter::Moisture => self.moisture,
            Parameter::Temperature => self.temperature,
            Parameter::Npk => self.npk,
            Parameter::Ph => self.ph,
            Parameter::Ec => self.ec,
        }
    }
}

/// Mengambil nilai mentah satu parameter dari `RawReading`.
pub fn raw_value_of(raw: &RawReading, param: Parameter) -> f32 {
    match param {
        Parameter::Moisture => raw.moisture_raw,
        Parameter::Temperature => raw.temperature_raw,
        Parameter::Npk => raw.npk_raw,
        Parameter::Ph => raw.ph_raw,
        Parameter::Ec => raw.ec_raw,
    }
}

/// Profil kalibrasi untuk seluruh parameter minimum tanah.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Calibration {
    pub moisture: Linear,
    pub temperature: Linear,
    pub npk: Linear,
    pub ph: Linear,
    pub ec: Linear,
}

impl Default for Calibration {
    fn default() -> Self {
        Self {
            moisture: Linear::IDENTITY,
            temperature: Linear::IDENTITY,
            npk: Linear::IDENTITY,
            ph: Linear::IDENTITY,
            ec: Linear::IDENTITY,
        }
    }
}

impl Calibration {
    /// Preset konversi satuan saat gateway meneruskan output JSON ESP32
    /// (`ec_us_cm` -> `mS/cm` dan `npk.index` 0..300 -> `npk_pct` 0..100).
    pub fn esp32_gateway_default() -> Self {
        Self {
            npk: Linear {
                gain: 1.0 / 3.0,
                offset: 0.0,
            },
            ec: Linear {
                gain: 0.001,
                offset: 0.0,
            },
            ..Self::default()
        }
    }

    pub fn apply_all(&self, raw: &RawReading) -> CalibratedValues {
        CalibratedValues {
            moisture: self.moisture.apply(raw.moisture_raw),
            temperature: self.temperature.apply(raw.temperature_raw),
            npk: self.npk.apply(raw.npk_raw),
            ph: self.ph.apply(raw.ph_raw),
            ec: self.ec.apply(raw.ec_raw),
        }
    }

    pub fn get(&self, param: Parameter) -> Linear {
        match param {
            Parameter::Moisture => self.moisture,
            Parameter::Temperature => self.temperature,
            Parameter::Npk => self.npk,
            Parameter::Ph => self.ph,
            Parameter::Ec => self.ec,
        }
    }

    /// Mengembalikan `Calibration` baru dengan satu parameter diperbarui (imutabel).
    pub fn with_parameter(&self, param: Parameter, linear: Linear) -> Self {
        match param {
            Parameter::Moisture => Self {
                moisture: linear,
                ..*self
            },
            Parameter::Temperature => Self {
                temperature: linear,
                ..*self
            },
            Parameter::Npk => Self {
                npk: linear,
                ..*self
            },
            Parameter::Ph => Self {
                ph: linear,
                ..*self
            },
            Parameter::Ec => Self {
                ec: linear,
                ..*self
            },
        }
    }
}

/// Titik ukur referensi (misalnya larutan buffer atau alat ukur standar lapangan).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReferenceMeasurement {
    pub parameter: Parameter,
    pub expected_value: f32,
    pub measured_raw: f32,
}

/// Konfigurasi ambang drift dan faktor redaman saat rekalibrasi otomatis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecalibrationConfig {
    pub moisture_drift_tolerance: f32,
    pub temperature_drift_tolerance: f32,
    pub npk_drift_tolerance: f32,
    pub ph_drift_tolerance: f32,
    pub ec_drift_tolerance: f32,
    /// Bobot koreksi offset `0.0..=1.0` agar koreksi bertahap tidak melonjak ekstrem.
    pub smoothing_factor: f32,
}

impl Default for RecalibrationConfig {
    fn default() -> Self {
        Self {
            moisture_drift_tolerance: 5.0,
            temperature_drift_tolerance: 1.0,
            npk_drift_tolerance: 5.0,
            ph_drift_tolerance: 0.3,
            ec_drift_tolerance: 0.2,
            smoothing_factor: 1.0,
        }
    }
}

impl RecalibrationConfig {
    pub fn tolerance_for(&self, param: Parameter) -> f32 {
        match param {
            Parameter::Moisture => self.moisture_drift_tolerance,
            Parameter::Temperature => self.temperature_drift_tolerance,
            Parameter::Npk => self.npk_drift_tolerance,
            Parameter::Ph => self.ph_drift_tolerance,
            Parameter::Ec => self.ec_drift_tolerance,
        }
    }
}

/// Laporan hasil evaluasi drift dan pembaruan kalibrasi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DriftReport {
    pub parameter: Parameter,
    /// Selisih `expected - predicted` sebelum koreksi.
    pub drift: f32,
    pub recalibrated: bool,
    pub updated_linear: Linear,
}

/// Memperbarui kalibrasi 1 parameter memakai dua titik referensi tanpa memutasi profil lama.
pub fn recalibrate_two_point(
    current: &Calibration,
    param: Parameter,
    low_point: (f32, f32),
    high_point: (f32, f32),
) -> Result<Calibration> {
    let linear = Linear::from_two_points(low_point.0, low_point.1, high_point.0, high_point.1)?;
    Ok(current.with_parameter(param, linear))
}

/// Mendeteksi drift terhadap satu pengukuran referensi dan mengoreksi offset jika melampaui ambang.
pub fn recalibrate_from_reference(
    current: &Calibration,
    reference: ReferenceMeasurement,
    config: &RecalibrationConfig,
) -> Result<(Calibration, DriftReport)> {
    if !reference.expected_value.is_finite() || !reference.measured_raw.is_finite() {
        return Err(ContractError::Validation(
            "nilai referensi kalibrasi harus finite".into(),
        ));
    }

    let linear = current.get(reference.parameter);
    let predicted = linear.apply(reference.measured_raw);
    let drift = reference.expected_value - predicted;
    let tolerance = config.tolerance_for(reference.parameter);

    if drift.abs() > tolerance {
        let factor = config.smoothing_factor.clamp(0.0, 1.0);
        let updated = linear.with_offset_delta(drift * factor);
        let next_cal = current.with_parameter(reference.parameter, updated);
        Ok((
            next_cal,
            DriftReport {
                parameter: reference.parameter,
                drift,
                recalibrated: true,
                updated_linear: updated,
            },
        ))
    } else {
        Ok((
            *current,
            DriftReport {
                parameter: reference.parameter,
                drift,
                recalibrated: false,
                updated_linear: linear,
            },
        ))
    }
}

/// Rekalibrasi otomatis berbasis median jendela pembacaan mentah terhadap baseline referensi.
pub fn auto_recalibrate_baseline(
    current: &Calibration,
    param: Parameter,
    raw_window: &[RawReading],
    expected_baseline: f32,
    config: &RecalibrationConfig,
) -> Result<(Calibration, DriftReport)> {
    let samples: Vec<f32> = raw_window.iter().map(|r| raw_value_of(r, param)).collect();
    let median_raw = median(&samples).ok_or_else(|| {
        ContractError::Validation("jendela sampel kosong untuk rekalibrasi otomatis".into())
    })?;

    recalibrate_from_reference(
        current,
        ReferenceMeasurement {
            parameter: param,
            expected_value: expected_baseline,
            measured_raw: median_raw,
        },
        config,
    )
}
