//! M1 - Soil Sensor Acquisition and Validation.
//!
//! Arsitektur Functional Core, Thin Thread-Safe Shell:
//! - `filter`: peredaman noise (Median, Trimmed Mean, EMA).
//! - `calibration`: kalibrasi linear, kalibrasi 2-titik, deteksi drift & rekalibrasi otomatis.
//! - `outlier`: validasi rentang fisik gambut, MAD outlier, rate-of-change, dan stuck sensor.
//! - `pipeline`: transisi state imutabel per pembacaan.

pub mod calibration;
pub mod filter;
pub mod outlier;
pub mod pipeline;

use std::collections::HashMap;
use std::sync::Mutex;

use soil_contracts::{
    ContractError, DeviceId, Parameter, PlotId, QualityFlag, RawReading, ReadingValidator, Result,
    SoilReading,
};

pub use calibration::{
    auto_recalibrate_baseline, recalibrate_from_reference, recalibrate_two_point, CalibratedValues,
    Calibration, DriftReport, Linear, RecalibrationConfig, ReferenceMeasurement,
};
pub use filter::{apply_filter, ema, median, trimmed_mean, FilterMethod};
pub use outlier::{
    assess_quality, is_mad_outlier, is_rate_spike, is_stuck_sensor, mad, AnomalyReason,
    OutlierConfig, PhysicalBounds, PhysicalRange, RateLimits,
};
pub use pipeline::{classify_npk, process_reading, validate_stream, DeviceState, PipelineConfig};

/// Validator stateless berbasis kalibrasi dan rentang fisik sensor (kompatibel lintas modul).
#[derive(Debug, Clone, Default)]
pub struct RangeValidator {
    pub calibration: Calibration,
    pub bounds: PhysicalBounds,
}

impl RangeValidator {
    pub fn new(calibration: Calibration) -> Self {
        Self {
            calibration,
            bounds: PhysicalBounds::default(),
        }
    }

    pub fn with_bounds(calibration: Calibration, bounds: PhysicalBounds) -> Self {
        Self {
            calibration,
            bounds,
        }
    }
}

impl ReadingValidator for RangeValidator {
    fn validate(&self, raw: &RawReading, plot_id: PlotId) -> Result<SoilReading> {
        let values = [
            raw.moisture_raw,
            raw.temperature_raw,
            raw.npk_raw,
            raw.ph_raw,
            raw.ec_raw,
        ];
        if values.iter().any(|v| !v.is_finite()) {
            return Err(ContractError::Validation(
                "nilai sensor NaN atau tak hingga".into(),
            ));
        }

        let cal = self.calibration.apply_all(raw);
        let in_range = self.bounds.moisture.contains(cal.moisture)
            && self.bounds.temperature.contains(cal.temperature)
            && self.bounds.npk.contains(cal.npk)
            && self.bounds.ph.contains(cal.ph)
            && self.bounds.ec.contains(cal.ec);

        Ok(SoilReading {
            device_id: raw.device_id,
            plot_id,
            ts: raw.ts,
            moisture_pct: cal.moisture,
            temperature_c: cal.temperature,
            npk_pct: cal.npk,
            npk_category: classify_npk(cal.npk),
            ph: cal.ph,
            ec_ms_cm: cal.ec,
            quality: if in_range {
                QualityFlag::Good
            } else {
                QualityFlag::Bad
            },
        })
    }
}

/// Validator penuh M1 (`Send + Sync`) dengan jendela per perangkat, filter noise,
/// deteksi outlier statistik, dan dukungan rekalibrasi otomatis.
#[derive(Debug)]
pub struct SmartSoilValidator {
    default_calibration: Calibration,
    config: PipelineConfig,
    states: Mutex<HashMap<DeviceId, DeviceState>>,
}

impl Default for SmartSoilValidator {
    fn default() -> Self {
        Self::new(Calibration::default(), PipelineConfig::default())
    }
}

impl SmartSoilValidator {
    pub fn new(calibration: Calibration, config: PipelineConfig) -> Self {
        Self {
            default_calibration: calibration,
            config,
            states: Mutex::new(HashMap::new()),
        }
    }

    /// Rekalibrasi 1 parameter perangkat berdasarkan titik ukur referensi.
    pub fn recalibrate_device_from_reference(
        &self,
        device_id: DeviceId,
        reference: ReferenceMeasurement,
    ) -> Result<DriftReport> {
        let mut guard = self
            .states
            .lock()
            .map_err(|_| ContractError::Internal("state lock teracuni".into()))?;
        let current = guard
            .get(&device_id)
            .cloned()
            .unwrap_or_else(|| DeviceState::new(self.default_calibration));

        let (next_cal, report) = recalibrate_from_reference(
            &current.calibration,
            reference,
            &self.config.recalibration,
        )?;
        guard.insert(device_id, current.with_calibration(next_cal));
        Ok(report)
    }

    /// Rekalibrasi otomatis 1 parameter perangkat memakai median jendela raw terbaru.
    pub fn auto_recalibrate_device_baseline(
        &self,
        device_id: DeviceId,
        param: Parameter,
        expected_baseline: f32,
    ) -> Result<DriftReport> {
        let mut guard = self
            .states
            .lock()
            .map_err(|_| ContractError::Internal("state lock teracuni".into()))?;
        let current = guard
            .get(&device_id)
            .cloned()
            .unwrap_or_else(|| DeviceState::new(self.default_calibration));

        let (next_cal, report) = auto_recalibrate_baseline(
            &current.calibration,
            param,
            &current.raw_history,
            expected_baseline,
            &self.config.recalibration,
        )?;
        guard.insert(device_id, current.with_calibration(next_cal));
        Ok(report)
    }

    /// Memperbarui kalibrasi 2-titik untuk satu parameter perangkat.
    pub fn recalibrate_device_two_point(
        &self,
        device_id: DeviceId,
        param: Parameter,
        low_point: (f32, f32),
        high_point: (f32, f32),
    ) -> Result<Calibration> {
        let mut guard = self
            .states
            .lock()
            .map_err(|_| ContractError::Internal("state lock teracuni".into()))?;
        let current = guard
            .get(&device_id)
            .cloned()
            .unwrap_or_else(|| DeviceState::new(self.default_calibration));

        let next_cal = recalibrate_two_point(&current.calibration, param, low_point, high_point)?;
        guard.insert(device_id, current.with_calibration(next_cal));
        Ok(next_cal)
    }

    /// Mengaktifkan atau menonaktifkan status `QualityFlag::Calibrating` pada perangkat.
    pub fn set_device_calibrating(&self, device_id: DeviceId, calibrating: bool) -> Result<()> {
        let mut guard = self
            .states
            .lock()
            .map_err(|_| ContractError::Internal("state lock teracuni".into()))?;
        let current = guard
            .get(&device_id)
            .cloned()
            .unwrap_or_else(|| DeviceState::new(self.default_calibration));
        guard.insert(device_id, current.with_calibrating(calibrating));
        Ok(())
    }
}

impl ReadingValidator for SmartSoilValidator {
    fn validate(&self, raw: &RawReading, plot_id: PlotId) -> Result<SoilReading> {
        let mut guard = self
            .states
            .lock()
            .map_err(|_| ContractError::Internal("state lock teracuni".into()))?;
        let current = guard
            .get(&raw.device_id)
            .cloned()
            .unwrap_or_else(|| DeviceState::new(self.default_calibration));

        let (next_state, reading) = process_reading(&current, raw, plot_id, &self.config)?;
        guard.insert(raw.device_id, next_state);
        Ok(reading)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{Duration, Utc};
    use soil_contracts::reading::NutrientCategory;
    use soil_contracts::{DeviceId, Parameter, PlotId, QualityFlag, RawReading, ReadingValidator};

    use super::*;

    fn raw_at(
        device_id: DeviceId,
        offset_secs: i64,
        moisture: f32,
        temp: f32,
        ph: f32,
    ) -> RawReading {
        RawReading {
            device_id,
            ts: Utc::now() + Duration::seconds(offset_secs),
            moisture_raw: moisture,
            temperature_raw: temp,
            npk_raw: 50.0,
            ph_raw: ph,
            ec_raw: 0.5,
        }
    }

    fn raw(moisture: f32, ph: f32) -> RawReading {
        raw_at(DeviceId::new(), 0, moisture, 27.0, ph)
    }

    // --- Test kompatibilitas RangeValidator ---

    #[test]
    fn normal_reading_is_good() {
        let v = RangeValidator::default();
        let r = v.validate(&raw(60.0, 4.0), PlotId::new()).unwrap();
        assert_eq!(r.quality, QualityFlag::Good);
        assert_eq!(r.npk_category, NutrientCategory::Ideal);
    }

    #[test]
    fn outlier_is_flagged_bad() {
        let v = RangeValidator::default();
        let r = v.validate(&raw(140.0, 4.0), PlotId::new()).unwrap();
        assert_eq!(r.quality, QualityFlag::Bad);
        assert!(!r.is_usable());
    }

    #[test]
    fn nan_is_rejected() {
        let v = RangeValidator::default();
        assert!(v.validate(&raw(f32::NAN, 4.0), PlotId::new()).is_err());
    }

    #[test]
    fn calibration_is_applied() {
        let v = RangeValidator::new(Calibration {
            ph: Linear {
                gain: 1.0,
                offset: 0.5,
            },
            ..Calibration::default()
        });
        let r = v.validate(&raw(60.0, 4.0), PlotId::new()).unwrap();
        assert!((r.ph - 4.5).abs() < 1e-6);
    }

    // --- Test Filter Noise ---

    #[test]
    fn median_and_trimmed_mean_reject_spike() {
        let samples = [27.0, 27.2, 26.9, 99.0, 27.1];
        assert!((median(&samples).unwrap() - 27.1).abs() < 1e-5);
        assert!((trimmed_mean(&samples, 1).unwrap() - 27.1).abs() < 1e-5);
    }

    #[test]
    fn ema_smooths_step_change() {
        let samples = [20.0, 20.0, 30.0];
        let val = ema(&samples, 0.5).unwrap();
        assert!((val - 25.0).abs() < 1e-5);
    }

    // --- Test Kalibrasi 2-Titik & Auto-Recalibration ---

    #[test]
    fn two_point_ph_calibration_computes_linear_model() {
        // Buffer pH 4.0 -> raw 373, Buffer pH 7.0 -> raw 244
        let lin = Linear::from_two_points(373.0, 4.0, 244.0, 7.0).unwrap();
        assert!((lin.apply(373.0) - 4.0).abs() < 1e-4);
        assert!((lin.apply(244.0) - 7.0).abs() < 1e-4);
    }

    #[test]
    fn auto_recalibration_corrects_baseline_drift() {
        let dev = DeviceId::new();
        let plot = PlotId::new();
        let validator = SmartSoilValidator::default();

        // Sensor pH melenceng +0.6 dari larutan referensi pH 4.0
        for i in 0..5 {
            let sample = raw_at(dev, i * 10, 65.0 + i as f32 * 0.2, 27.0, 4.6);
            validator.validate(&sample, plot).unwrap();
        }

        let report = validator
            .auto_recalibrate_device_baseline(dev, Parameter::Ph, 4.0)
            .unwrap();
        assert!(report.recalibrated);
        assert!((report.drift - (-0.6)).abs() < 1e-4);

        // Pembacaan baru dengan raw 4.6 sekarang terkoreksi mendekati 4.0
        let after = validator
            .validate(&raw_at(dev, 60, 66.0, 27.1, 4.6), plot)
            .unwrap();
        assert!((after.ph - 4.0).abs() < 1e-4);
        assert_eq!(after.quality, QualityFlag::Good);
    }

    // --- Test Outlier Detection & Pipeline ---

    #[test]
    fn spike_is_flagged_suspect_and_smoothed_by_median() {
        let dev = DeviceId::new();
        let plot = PlotId::new();
        let config = PipelineConfig {
            filter_method: FilterMethod::Median,
            ..PipelineConfig::default()
        };
        let validator: Arc<dyn ReadingValidator> =
            Arc::new(SmartSoilValidator::new(Calibration::default(), config));

        let normal_temps = [27.0, 27.2, 26.8, 27.1];
        for (idx, &t) in normal_temps.iter().enumerate() {
            let r = validator
                .validate(
                    &raw_at(dev, idx as i64 * 10, 70.0 + idx as f32, t, 3.8),
                    plot,
                )
                .unwrap();
            assert_eq!(r.quality, QualityFlag::Good);
        }

        // Lonjakan +12 C dalam 10 detik: masih dalam rentang fisik, tapi Suspect
        let spike = validator
            .validate(&raw_at(dev, 40, 72.0, 39.0, 3.8), plot)
            .unwrap();
        assert_eq!(spike.quality, QualityFlag::Suspect);
        assert!(spike.is_usable());
        // Median meredam output agar tidak melompat ke 39.0
        assert!(spike.temperature_c < 28.0);
    }

    #[test]
    fn stuck_sensor_is_flagged_suspect() {
        let dev = DeviceId::new();
        let plot = PlotId::new();
        let mut config = PipelineConfig::default();
        config.outlier.stuck_min_samples = 4;

        let inputs: Vec<RawReading> = (0..4)
            .map(|i| raw_at(dev, i * 10, 60.0, 27.0, 4.0))
            .collect();
        let (_, results) = validate_stream(DeviceState::default(), &inputs, plot, &config).unwrap();

        assert_eq!(results[2].quality, QualityFlag::Good);
        assert_eq!(results[3].quality, QualityFlag::Suspect);
    }

    #[test]
    fn warmup_mode_marks_readings_as_calibrating() {
        let dev = DeviceId::new();
        let plot = PlotId::new();
        let config = PipelineConfig {
            warmup_samples: 2,
            ..PipelineConfig::default()
        };
        let validator = SmartSoilValidator::new(Calibration::default(), config);

        let r1 = validator
            .validate(&raw_at(dev, 0, 70.0, 27.0, 3.6), plot)
            .unwrap();
        let r2 = validator
            .validate(&raw_at(dev, 10, 70.5, 27.1, 3.6), plot)
            .unwrap();
        let r3 = validator
            .validate(&raw_at(dev, 20, 71.0, 27.0, 3.7), plot)
            .unwrap();

        assert_eq!(r1.quality, QualityFlag::Calibrating);
        assert_eq!(r2.quality, QualityFlag::Calibrating);
        assert_eq!(r3.quality, QualityFlag::Good);
    }

    #[test]
    fn esp32_preset_converts_ec_and_npk_units() {
        let v = RangeValidator::new(Calibration::esp32_gateway_default());
        let mut sample = raw(72.0, 3.8);
        sample.ec_raw = 500.0; // 500 uS/cm -> 0.5 mS/cm
        sample.npk_raw = 150.0; // index 150/300 -> 50% (Ideal)

        let r = v.validate(&sample, PlotId::new()).unwrap();
        assert_eq!(r.quality, QualityFlag::Good);
        assert!((r.ec_ms_cm - 0.5).abs() < 1e-5);
        assert!((r.npk_pct - 50.0).abs() < 1e-4);
        assert_eq!(r.npk_category, NutrientCategory::Ideal);
    }
}
