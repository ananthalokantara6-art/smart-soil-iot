//! Pipeline fungsional imutabel: `RawReading -> Calibrate -> Outlier Check -> Filter -> SoilReading`.

use soil_contracts::reading::NutrientCategory;
use soil_contracts::{
    ContractError, Parameter, PlotId, QualityFlag, RawReading, Result, SoilReading,
};

use crate::calibration::{CalibratedValues, Calibration, RecalibrationConfig};
use crate::filter::{apply_filter, FilterMethod};
use crate::outlier::{assess_quality, OutlierConfig};

/// Konfigurasi pipeline akuisisi & validasi M1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PipelineConfig {
    pub window_size: usize,
    pub filter_method: FilterMethod,
    pub outlier: OutlierConfig,
    pub recalibration: RecalibrationConfig,
    /// Jumlah sampel awal yang ditandai `QualityFlag::Calibrating` (0 = langsung aktif).
    pub warmup_samples: usize,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            window_size: 10,
            filter_method: FilterMethod::Median,
            outlier: OutlierConfig::default(),
            recalibration: RecalibrationConfig::default(),
            warmup_samples: 0,
        }
    }
}

/// State imutabel per perangkat sensor; setiap langkah mengembalikan salinan state baru.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceState {
    pub calibration: Calibration,
    pub raw_history: Vec<RawReading>,
    pub calibrated_history: Vec<CalibratedValues>,
    pub last_ts_millis: Option<i64>,
    pub calibrating: bool,
    pub samples_seen: usize,
}

impl DeviceState {
    pub fn new(calibration: Calibration) -> Self {
        Self {
            calibration,
            raw_history: Vec::new(),
            calibrated_history: Vec::new(),
            last_ts_millis: None,
            calibrating: false,
            samples_seen: 0,
        }
    }

    pub fn with_calibration(&self, calibration: Calibration) -> Self {
        let calibrated_history = self
            .raw_history
            .iter()
            .map(|raw| calibration.apply_all(raw))
            .collect();
        Self {
            calibration,
            calibrated_history,
            ..self.clone()
        }
    }

    pub fn with_calibrating(&self, calibrating: bool) -> Self {
        Self {
            calibrating,
            ..self.clone()
        }
    }
}

impl Default for DeviceState {
    fn default() -> Self {
        Self::new(Calibration::default())
    }
}

/// Klasifikasi kategori NPK berdasarkan persentase 0..=100.
pub fn classify_npk(npk_pct: f32) -> NutrientCategory {
    if npk_pct < 33.3 {
        NutrientCategory::TooLittle
    } else if npk_pct <= 66.6 {
        NutrientCategory::Ideal
    } else {
        NutrientCategory::TooMuch
    }
}

fn append_bounded<T: Clone>(items: &[T], next: T, max_len: usize) -> Vec<T> {
    if max_len == 0 {
        return Vec::new();
    }
    let skip = (items.len() + 1).saturating_sub(max_len);
    items
        .iter()
        .skip(skip)
        .cloned()
        .chain(core::iter::once(next))
        .collect()
}

fn filter_calibrated(
    history: &[CalibratedValues],
    current: CalibratedValues,
    method: FilterMethod,
) -> CalibratedValues {
    let smooth = |param: Parameter| {
        let series: Vec<f32> = history
            .iter()
            .map(|c| c.value(param))
            .chain(core::iter::once(current.value(param)))
            .collect();
        apply_filter(&series, method).unwrap_or_else(|| current.value(param))
    };

    CalibratedValues {
        moisture: smooth(Parameter::Moisture),
        temperature: smooth(Parameter::Temperature),
        npk: smooth(Parameter::Npk),
        ph: smooth(Parameter::Ph),
        ec: smooth(Parameter::Ec),
    }
}

/// Transisi fungsional murni untuk memproses 1 pembacaan sensor menjadi `(DeviceStateBaru, SoilReading)`.
pub fn process_reading(
    state: &DeviceState,
    raw: &RawReading,
    plot_id: PlotId,
    config: &PipelineConfig,
) -> Result<(DeviceState, SoilReading)> {
    let raw_values = [
        raw.moisture_raw,
        raw.temperature_raw,
        raw.npk_raw,
        raw.ph_raw,
        raw.ec_raw,
    ];
    if raw_values.iter().any(|v| !v.is_finite()) {
        return Err(ContractError::Validation(
            "nilai sensor NaN atau tak hingga".into(),
        ));
    }

    let calibrated = state.calibration.apply_all(raw);
    let current_ts_ms = raw.ts.timestamp_millis();
    let prev_dt_secs = state.last_ts_millis.and_then(|prev_ms| {
        let delta_ms = current_ts_ms - prev_ms;
        if delta_ms > 0 {
            Some(delta_ms as f32 / 1_000.0)
        } else {
            None
        }
    });

    let quality = if state.calibrating || state.samples_seen < config.warmup_samples {
        QualityFlag::Calibrating
    } else {
        let (flag, _) = assess_quality(
            &calibrated,
            &state.calibrated_history,
            prev_dt_secs,
            &config.outlier,
        );
        flag
    };

    // Data Bad tidak dirata-ratakan dan tidak masuk riwayat agar tidak meracuni siklus berikutnya.
    let (output, next_raw_history, next_cal_history) = match quality {
        QualityFlag::Bad => (
            calibrated,
            state.raw_history.clone(),
            state.calibrated_history.clone(),
        ),
        _ => (
            filter_calibrated(&state.calibrated_history, calibrated, config.filter_method),
            append_bounded(&state.raw_history, raw.clone(), config.window_size),
            append_bounded(&state.calibrated_history, calibrated, config.window_size),
        ),
    };

    let reading = SoilReading {
        device_id: raw.device_id,
        plot_id,
        ts: raw.ts,
        moisture_pct: output.moisture,
        temperature_c: output.temperature,
        npk_pct: output.npk,
        npk_category: classify_npk(output.npk),
        ph: output.ph,
        ec_ms_cm: output.ec,
        quality,
    };

    let next_state = DeviceState {
        calibration: state.calibration,
        raw_history: next_raw_history,
        calibrated_history: next_cal_history,
        last_ts_millis: Some(current_ts_ms),
        calibrating: state.calibrating,
        samples_seen: state.samples_seen.saturating_add(1),
    };

    Ok((next_state, reading))
}

/// Memproses deretan pembacaan secara fungsional memakai `try_fold`.
pub fn validate_stream(
    initial_state: DeviceState,
    readings: &[RawReading],
    plot_id: PlotId,
    config: &PipelineConfig,
) -> Result<(DeviceState, Vec<SoilReading>)> {
    readings.iter().try_fold(
        (initial_state, Vec::with_capacity(readings.len())),
        |(state, mut outputs), raw| {
            let (next_state, reading) = process_reading(&state, raw, plot_id, config)?;
            outputs.push(reading);
            Ok((next_state, outputs))
        },
    )
}
