//! Anggota 4: Deteksi anomali agroekologi dan validasi fisik sensor.

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, Utc};

use soil_contracts::{
    Anomaly, Confidence, Parameter, ReadingWindow, RiskKind, RiskLevel, RiskScore,
};

type Series = Vec<(DateTime<Utc>, f32)>;

// ---------- validasi domain fisik ----------

/// Validasi rentang nilai fisik: kelembapan 0-100%, pH 0-14, EC non-negatif.
/// NaN dan infinity ditolak.
pub fn is_physically_valid(moisture: f32, ph: f32, ec: f32) -> bool {
    (0.0..=100.0).contains(&moisture) && (0.0..=14.0).contains(&ph) && ec.is_finite() && ec >= 0.0
}

// ---------- konfigurasi ambang (bisa diubah, bukan angka tertanam) ----------

#[derive(Debug, Clone)]
pub struct WaterloggingConfig {
    pub moisture_threshold_pct: f32,
    pub min_duration: Duration,
}

impl Default for WaterloggingConfig {
    fn default() -> Self {
        Self {
            moisture_threshold_pct: 85.0,
            min_duration: Duration::minutes(30),
        }
    }
}

#[derive(Debug, Clone)]
pub struct AcidShockConfig {
    /// Penurunan pH minimum antar dua sampel berurutan.
    pub min_drop: f32,
    /// Jarak waktu maksimum antar dua sampel agar dianggap "mendadak".
    pub max_interval: Duration,
}

impl Default for AcidShockConfig {
    fn default() -> Self {
        Self {
            min_drop: 0.8,
            max_interval: Duration::minutes(60),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SalinityConfig {
    pub ec_threshold_ms_cm: f32,
    pub min_consecutive: usize,
}

impl Default for SalinityConfig {
    fn default() -> Self {
        Self {
            ec_threshold_ms_cm: 2.0,
            min_consecutive: 2,
        }
    }
}

// ---------- helper ----------

/// Deret satu parameter: hanya data usable, nilai valid, terurut waktu.
/// Pengurutan lewat BTreeMap dengan kunci (waktu, urutan asli), jadi stabil dan tanpa variabel yang diubah.
fn series_of(window: &ReadingWindow, p: Parameter) -> Series {
    window
        .series(p)
        .into_iter()
        .filter(|(_, v)| v.is_finite())
        .enumerate()
        .map(|(i, (ts, v))| ((ts, i), v))
        .collect::<BTreeMap<_, _>>()
        .into_iter()
        .map(|((ts, _), v)| (ts, v))
        .collect()
}

#[derive(Debug, Clone, Copy)]
struct Run {
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    count: usize,
    peak: f32,
}

/// Cari rentetan sampel berurutan yang memenuhi syarat.
fn find_runs(series: &Series, pred: impl Fn(f32) -> bool) -> Vec<Run> {
    let (done, last) =
        series
            .iter()
            .fold((Vec::<Run>::new(), None::<Run>), |(done, cur), &(ts, v)| {
                if pred(v) {
                    let next = match cur {
                        Some(r) => Run {
                            end: ts,
                            count: r.count + 1,
                            peak: r.peak.max(v),
                            ..r
                        },
                        None => Run {
                            start: ts,
                            end: ts,
                            count: 1,
                            peak: v,
                        },
                    };
                    (done, Some(next))
                } else {
                    match cur {
                        Some(r) => (done.into_iter().chain([r]).collect(), None),
                        None => (done, None),
                    }
                }
            });
    done.into_iter().chain(last).collect()
}

// ---------- tiga detektor ----------

/// Kelembapan tinggi kontinu selama minimal `min_duration`.
pub fn detect_waterlogging(window: &ReadingWindow, cfg: &WaterloggingConfig) -> Vec<Anomaly> {
    let series = series_of(window, Parameter::Moisture);
    find_runs(&series, |v| v >= cfg.moisture_threshold_pct)
        .into_iter()
        .filter(|r| r.end - r.start >= cfg.min_duration)
        .map(|r| {
            let dur = r.end - r.start;
            let severity = if dur >= cfg.min_duration * 2 {
                RiskLevel::High
            } else {
                RiskLevel::Medium
            };
            Anomaly {
                ts: r.end,
                parameter: Parameter::Moisture,
                description: format!(
                    "Genangan: kelembapan >= {:.0}% selama {} menit (puncak {:.1}%)",
                    cfg.moisture_threshold_pct,
                    dur.num_minutes(),
                    r.peak
                ),
                severity,
            }
        })
        .collect()
}

/// Lonjakan keasaman mendadak: pH turun tajam antar dua sampel berdekatan.
pub fn detect_acid_shock(window: &ReadingWindow, cfg: &AcidShockConfig) -> Vec<Anomaly> {
    let series = series_of(window, Parameter::Ph);
    series
        .windows(2)
        .filter_map(|pair| {
            let (t0, p0) = pair[0];
            let (t1, p1) = pair[1];
            let drop = p0 - p1;
            if drop >= cfg.min_drop && t1 - t0 <= cfg.max_interval {
                let severity = if drop >= cfg.min_drop * 2.0 {
                    RiskLevel::Critical
                } else {
                    RiskLevel::High
                };
                Some(Anomaly {
                    ts: t1,
                    parameter: Parameter::Ph,
                    description: format!(
                        "Acid shock: pH turun {drop:.2} (dari {p0:.2} ke {p1:.2})"
                    ),
                    severity,
                })
            } else {
                None
            }
        })
        .collect()
}

/// EC di atas ambang toleransi selama minimal `min_consecutive` sampel berturut-turut.
pub fn detect_salinity_stress(window: &ReadingWindow, cfg: &SalinityConfig) -> Vec<Anomaly> {
    let series = series_of(window, Parameter::Ec);
    find_runs(&series, |v| v > cfg.ec_threshold_ms_cm)
        .into_iter()
        .filter(|r| r.count >= cfg.min_consecutive)
        .map(|r| {
            let severity = if r.peak >= cfg.ec_threshold_ms_cm * 1.5 {
                RiskLevel::High
            } else {
                RiskLevel::Medium
            };
            Anomaly {
                ts: r.end,
                parameter: Parameter::Ec,
                description: format!(
                    "Stres salinitas: EC > {:.1} mS/cm pada {} sampel berturut-turut (puncak {:.2})",
                    cfg.ec_threshold_ms_cm, r.count, r.peak
                ),
                severity,
            }
        })
        .collect()
}

/// Deteksi semua anomali pada jendela data (dipakai oleh pipeline).
/// Hasil diurutkan menurut waktu (stabil bila waktunya sama).
pub fn detect_anomalies(window: &ReadingWindow) -> Vec<Anomaly> {
    detect_waterlogging(window, &WaterloggingConfig::default())
        .into_iter()
        .chain(detect_acid_shock(window, &AcidShockConfig::default()))
        .chain(detect_salinity_stress(window, &SalinityConfig::default()))
        .enumerate()
        .map(|(i, a)| ((a.ts, i), a))
        .collect::<BTreeMap<_, _>>()
        .into_values()
        .collect()
}

// ---------- skor risiko ----------

/// Rata-rata parameter pada jendela data, masukan untuk skor risiko.
/// `mean_ph` dan `mean_ec` bernilai `None` bila parameternya tidak tersedia.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RiskInputs {
    pub mean_moisture: f32,
    pub mean_ph: Option<f32>,
    pub mean_ec: Option<f32>,
}

/// Ambang skor risiko pH dan EC untuk lahan gambut (bisa diubah, bukan angka tertanam).
#[derive(Debug, Clone)]
pub struct RiskConfig {
    /// Batas bawah rentang pH yang wajar.
    pub ph_ideal_min: f32,
    /// Batas atas rentang pH yang wajar.
    pub ph_ideal_max: f32,
    /// Simpangan pH di luar rentang yang dihitung sebagai skor 1.0.
    pub ph_scale: f32,
    /// Batas atas EC (mS/cm) yang masih wajar.
    pub ec_ideal_max: f32,
    /// Kelebihan EC di atas batas yang dihitung sebagai skor 1.0.
    pub ec_scale: f32,
}

impl Default for RiskConfig {
    fn default() -> Self {
        Self {
            ph_ideal_min: 3.5,
            ph_ideal_max: 5.5,
            ph_scale: 1.0,
            ec_ideal_max: 1.0,
            ec_scale: 2.0,
        }
    }
}

fn risk_level(score: f32) -> RiskLevel {
    if score >= 0.85 {
        RiskLevel::Critical
    } else if score >= 0.6 {
        RiskLevel::High
    } else if score >= 0.3 {
        RiskLevel::Medium
    } else {
        RiskLevel::Low
    }
}

fn make_score(kind: RiskKind, raw: f32, confidence: Confidence) -> RiskScore {
    let score = raw.clamp(0.0, 1.0);
    RiskScore {
        kind,
        score,
        level: risk_level(score),
        confidence,
    }
}

/// Skor risiko lengkap: Waterlogging, Dryness, serta PhShift dan EcAnomaly
/// (dua terakhir hanya dihitung bila rata-ratanya tersedia).
pub fn evaluate_risks_with(
    inputs: &RiskInputs,
    confidence: Confidence,
    cfg: &RiskConfig,
) -> Vec<RiskScore> {
    let wet = (inputs.mean_moisture - 75.0) / 20.0;
    let dry = -(inputs.mean_moisture - 45.0) / 25.0;
    let ph_risk = inputs.mean_ph.map(|ph| {
        let deviation = (cfg.ph_ideal_min - ph).max(ph - cfg.ph_ideal_max).max(0.0);
        make_score(RiskKind::PhShift, deviation / cfg.ph_scale, confidence)
    });
    let ec_risk = inputs.mean_ec.map(|ec| {
        let excess = (ec - cfg.ec_ideal_max).max(0.0);
        make_score(RiskKind::EcAnomaly, excess / cfg.ec_scale, confidence)
    });
    [
        make_score(RiskKind::Waterlogging, wet, confidence),
        make_score(RiskKind::Dryness, dry, confidence),
    ]
    .into_iter()
    .chain(ph_risk)
    .chain(ec_risk)
    .collect()
}

/// Skor risiko lengkap dengan ambang bawaan.
pub fn evaluate_risks_full(inputs: &RiskInputs, confidence: Confidence) -> Vec<RiskScore> {
    evaluate_risks_with(inputs, confidence, &RiskConfig::default())
}

/// Versi lama (hanya kelembapan), dipertahankan agar pemanggil lain tidak rusak.
pub fn evaluate_risks(mean_moisture: f32, confidence: Confidence) -> Vec<RiskScore> {
    evaluate_risks_full(
        &RiskInputs {
            mean_moisture,
            mean_ph: None,
            mean_ec: None,
        },
        confidence,
    )
}

#[cfg(test)]
#[path = "anomaly_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "anomaly_risk_tests.rs"]
mod risk_tests;
