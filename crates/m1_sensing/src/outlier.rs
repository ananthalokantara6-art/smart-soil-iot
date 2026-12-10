//! Validasi rentang fisik dan deteksi outlier berlapis (MAD, rate-of-change, stuck sensor).

use soil_contracts::{Parameter, QualityFlag};

use crate::calibration::CalibratedValues;
use crate::filter::median;

const ALL_PARAMETERS: [Parameter; 5] = [
    Parameter::Moisture,
    Parameter::Temperature,
    Parameter::Npk,
    Parameter::Ph,
    Parameter::Ec,
];

/// Rentang fisik inklusif untuk satu parameter sensor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicalRange {
    pub min: f32,
    pub max: f32,
}

impl PhysicalRange {
    pub const fn new(min: f32, max: f32) -> Self {
        Self { min, max }
    }

    pub fn contains(self, value: f32) -> bool {
        (self.min..=self.max).contains(&value)
    }
}

/// Batas fisik kelima parameter tanah.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicalBounds {
    pub moisture: PhysicalRange,
    pub temperature: PhysicalRange,
    pub npk: PhysicalRange,
    pub ph: PhysicalRange,
    pub ec: PhysicalRange,
}

impl Default for PhysicalBounds {
    fn default() -> Self {
        Self {
            moisture: PhysicalRange::new(0.0, 100.0),
            temperature: PhysicalRange::new(-10.0, 80.0),
            npk: PhysicalRange::new(0.0, 100.0),
            ph: PhysicalRange::new(0.0, 14.0),
            ec: PhysicalRange::new(0.0, 20.0),
        }
    }
}

impl PhysicalBounds {
    /// Batas operasional ketat untuk lahan gambut tropis (pH asam 2.0..=8.5 tetap valid).
    pub fn peatland_tropical() -> Self {
        Self {
            moisture: PhysicalRange::new(0.0, 100.0),
            temperature: PhysicalRange::new(10.0, 55.0),
            npk: PhysicalRange::new(0.0, 100.0),
            ph: PhysicalRange::new(2.0, 8.5),
            ec: PhysicalRange::new(0.0, 12.0),
        }
    }

    pub fn range_for(&self, param: Parameter) -> PhysicalRange {
        match param {
            Parameter::Moisture => self.moisture,
            Parameter::Temperature => self.temperature,
            Parameter::Npk => self.npk,
            Parameter::Ph => self.ph,
            Parameter::Ec => self.ec,
        }
    }
}

/// Batas laju perubahan maksimum (per menit) sebelum dianggap lonjakan mencurigakan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RateLimits {
    pub moisture_per_min: f32,
    pub temperature_per_min: f32,
    pub npk_per_min: f32,
    pub ph_per_min: f32,
    pub ec_per_min: f32,
}

impl Default for RateLimits {
    fn default() -> Self {
        Self {
            moisture_per_min: 30.0,
            temperature_per_min: 6.0,
            npk_per_min: 30.0,
            ph_per_min: 2.0,
            ec_per_min: 3.0,
        }
    }
}

impl RateLimits {
    pub fn limit_for(&self, param: Parameter) -> f32 {
        match param {
            Parameter::Moisture => self.moisture_per_min,
            Parameter::Temperature => self.temperature_per_min,
            Parameter::Npk => self.npk_per_min,
            Parameter::Ph => self.ph_per_min,
            Parameter::Ec => self.ec_per_min,
        }
    }
}

/// Konfigurasi detektor outlier untuk modul validasi M1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutlierConfig {
    pub bounds: PhysicalBounds,
    pub rate_limits: RateLimits,
    /// Ambang Modified Z-Score berbasis MAD (standar Iglewicz & Hoaglin = 3.5).
    pub mad_threshold: f32,
    /// Jumlah pembacaan identik beruntun sebelum ditandai sensor macet.
    pub stuck_min_samples: usize,
    /// Toleransi selisih untuk mendeteksi nilai identik pada sensor macet.
    pub stuck_epsilon: f32,
}

impl Default for OutlierConfig {
    fn default() -> Self {
        Self {
            bounds: PhysicalBounds::default(),
            rate_limits: RateLimits::default(),
            mad_threshold: 3.5,
            stuck_min_samples: 8,
            stuck_epsilon: 1e-4,
        }
    }
}

/// Alasan terstruktur mengapa suatu pembacaan ditandai `Bad` atau `Suspect`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnomalyReason {
    OutOfPhysicalRange(Parameter),
    StatisticalOutlier(Parameter),
    RateSpike(Parameter),
    StuckSensor(Parameter),
}

/// Menghitung `(median, MAD)` dari sekumpulan sampel secara murni.
pub fn mad(samples: &[f32]) -> Option<(f32, f32)> {
    let med = median(samples)?;
    let deviations: Vec<f32> = samples
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .map(|v| (v - med).abs())
        .collect();
    let mad_val = median(&deviations)?;
    Some((med, mad_val))
}

/// Deteksi outlier statistik menggunakan Modified Z-Score berbasis Median + MAD.
pub fn is_mad_outlier(history: &[f32], value: f32, threshold: f32) -> bool {
    if history.len() < 3 || !value.is_finite() {
        return false;
    }
    let Some((med, mad_val)) = mad(history) else {
        return false;
    };
    if mad_val <= f32::EPSILON {
        return false;
    }
    let modified_z = 0.6745 * (value - med).abs() / mad_val;
    modified_z > threshold
}

/// Deteksi lonjakan ekstrem antar-siklus berdasarkan laju perubahan per menit.
pub fn is_rate_spike(prev: f32, current: f32, dt_secs: f32, max_delta_per_min: f32) -> bool {
    if !prev.is_finite() || !current.is_finite() || !dt_secs.is_finite() || dt_secs < 1.0 {
        return false;
    }
    let rate_per_min = (current - prev).abs() / (dt_secs / 60.0);
    rate_per_min > max_delta_per_min
}

/// Deteksi sensor macet (nilai identik terus-menerus dalam `min_consecutive` pembacaan).
pub fn is_stuck_sensor(
    history: &[f32],
    current: f32,
    min_consecutive: usize,
    epsilon: f32,
) -> bool {
    if min_consecutive < 2 || history.len() + 1 < min_consecutive || !current.is_finite() {
        return false;
    }
    let tail_start = history.len() - (min_consecutive - 1);
    history[tail_start..]
        .iter()
        .all(|&v| (v - current).abs() <= epsilon)
}

/// Menilai kualitas 1 pembacaan terkalibrasi terhadap rentang fisik dan riwayatnya.
pub fn assess_quality(
    current: &CalibratedValues,
    history: &[CalibratedValues],
    prev_dt_secs: Option<f32>,
    config: &OutlierConfig,
) -> (QualityFlag, Vec<AnomalyReason>) {
    let reasons: Vec<AnomalyReason> = ALL_PARAMETERS
        .iter()
        .copied()
        .flat_map(|param| {
            let val = current.value(param);
            if !config.bounds.range_for(param).contains(val) {
                return vec![AnomalyReason::OutOfPhysicalRange(param)];
            }

            let series: Vec<f32> = history.iter().map(|c| c.value(param)).collect();
            let mut param_reasons = Vec::new();

            if is_mad_outlier(&series, val, config.mad_threshold) {
                param_reasons.push(AnomalyReason::StatisticalOutlier(param));
            }
            if let (Some(&prev), Some(dt)) = (series.last(), prev_dt_secs) {
                if is_rate_spike(prev, val, dt, config.rate_limits.limit_for(param)) {
                    param_reasons.push(AnomalyReason::RateSpike(param));
                }
            }
            if is_stuck_sensor(&series, val, config.stuck_min_samples, config.stuck_epsilon) {
                param_reasons.push(AnomalyReason::StuckSensor(param));
            }
            param_reasons
        })
        .collect();

    let quality = if reasons
        .iter()
        .any(|r| matches!(r, AnomalyReason::OutOfPhysicalRange(_)))
    {
        QualityFlag::Bad
    } else if !reasons.is_empty() {
        QualityFlag::Suspect
    } else {
        QualityFlag::Good
    };

    (quality, reasons)
}
