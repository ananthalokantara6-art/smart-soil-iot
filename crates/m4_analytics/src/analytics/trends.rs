//! Regresi tren deret waktu multi-parameter untuk analitik tanah.

use chrono::{DateTime, Utc};
use soil_contracts::{Confidence, Parameter, ReadingWindow, Trend, TrendDirection};

use crate::analytics::ordered_finite_series;

/// Jumlah milidetik dalam satu jam untuk konversi sumbu waktu regresi OLS.
const MS_PER_HOUR: f64 = 3_600_000.0;

/// Menghitung kemiringan regresi linear (*Ordinary Least Squares*) dalam satuan per jam.
///
/// Mengekspresikan laju perubahan nilai terhadap waktu (mis. laju pengeringan kelembapan
/// `%/jam`: negatif berarti menurun/mengering, positif berarti meningkat/membasah). Titik
/// harus diberikan dalam urutan waktu dan tidak diurutkan atau dimutasi oleh fungsi.
///
/// Alur perhitungan OLS (Hyndman & Athanasopoulos, 2021, *Forecasting: Principles and
/// Practice*, 3rd ed., Bab 7 *Linear regression models*):
/// 1. Konversi setiap timestamp menjadi selisih jam `x_i` terhadap sampel pertama.
/// 2. Hitung rata-rata waktu `mean_x` dan rata-rata nilai `mean_y`.
/// 3. Hitung `slope = Σ((x_i - mean_x)(y_i - mean_y)) / Σ((x_i - mean_x)²)`.
///
/// Mengembalikan `None` jika jumlah titik kurang dari dua, semua timestamp
/// identik (`Σ(x_i - mean_x)² == 0`), atau ada nilai non-finite.
pub fn drying_rate_regression(points: &[(DateTime<Utc>, f64)]) -> Option<f64> {
    if points.len() < 2 || points.iter().any(|(_, value)| !value.is_finite()) {
        return None;
    }

    let start = points[0].0;
    let elapsed_hours: Vec<f64> = points
        .iter()
        .map(|(timestamp, _)| {
            timestamp.signed_duration_since(start).num_milliseconds() as f64 / MS_PER_HOUR
        })
        .collect();
    let n = points.len() as f64;
    let mean_x = elapsed_hours.iter().fold(0.0, |acc, x| acc + x) / n;
    let mean_y = points.iter().fold(0.0, |acc, (_, value)| acc + value) / n;
    let sum_squared_x = elapsed_hours
        .iter()
        .fold(0.0, |acc, x| acc + (x - mean_x).powi(2));

    if sum_squared_x == 0.0 || !sum_squared_x.is_finite() {
        return None;
    }

    let covariance = elapsed_hours
        .iter()
        .zip(points.iter())
        .fold(0.0, |acc, (x, (_, value))| {
            acc + (x - mean_x) * (value - mean_y)
        });

    let slope = covariance / sum_squared_x;
    slope.is_finite().then_some(slope)
}

/// Menghitung kemiringan regresi linear sederhana (satuan per jam) untuk data `f32`.
///
/// Mengembalikan `None` jika jumlah titik kurang dari dua, seluruh timestamp
/// identik, atau terdapat nilai non-finite.
pub fn slope_per_hour(points: &[(DateTime<Utc>, f32)]) -> Option<f32> {
    if points.len() < 2 || points.iter().any(|(_, y)| !y.is_finite()) {
        return None;
    }
    let points_f64: Vec<(DateTime<Utc>, f64)> =
        points.iter().map(|&(ts, y)| (ts, f64::from(y))).collect();
    let slope = drying_rate_regression(&points_f64)? as f32;
    slope.is_finite().then_some(slope)
}

/// Konfigurasi ambang sensitivitas perubahan per jam (*deadband* noise) untuk mengklasifikasikan
/// arah tren (`Rising`, `Falling`, `Stable`) tiap parameter tanah.
///
/// Seluruh ambang dipisahkan dalam struct konfigurasi agar dapat dikalibrasi per jenis sensor
/// atau komoditas tanpa angka tertanam:
/// - `moisture_pct_per_hour` (`0.5 %/jam`): skala 0–100% VWC; perubahan < 0.5%/jam setara noise
///   fluktuasi sensor kapasitif/TDR standar (~±1–2% VWC; FAO-56 / spesifikasi sensor tanah IoT).
/// - `temperature_c_per_hour` (`0.5 °C/jam`): berada dalam pita resolusi & drift termal harian
///   sensor suhu tanah (mis. DS18B20 ±0.5 °C).
/// - `npk_pct_per_hour` (`0.5 %/jam`): sensor NPK serial 3-kabel Modul 1 memetakan indeks
///   kesuburan komposit (`0..300`) secara linear ke skala `0–100%` (`(base + value) / 3.0`),
///   sehingga 1 step bulat setara `1/3 ≈ 0.33%`; deadband `0.5%/jam` menyaring jitter ±1 step.
/// - `ph_per_hour` (`0.05 unit pH/jam`): rentang biologis pH sempit (efektif 3.5–8.0) dan
///   logaritmik (Khaleel & Anderson, 2025, ISU Pressbooks), sehingga 0.05/jam (0.6 unit/12 jam)
///   sudah bermakna secara agronomis.
/// - `ec_ms_cm_per_hour` (`0.05 mS/cm/jam`): rentang operasional EC umumnya 0–4 mS/cm (FAO-29,
///   Ayers & Westcot, 1985, Tabel 1), sehingga 0.05 mS/cm/jam (0.6 mS/cm per 12 jam) cukup signifikan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrendThresholds {
    pub moisture_pct_per_hour: f32,
    pub temperature_c_per_hour: f32,
    pub npk_pct_per_hour: f32,
    pub ph_per_hour: f32,
    pub ec_ms_cm_per_hour: f32,
}

impl Default for TrendThresholds {
    fn default() -> Self {
        Self {
            // Skala 0–100% VWC (FAO-56 Bab 8 / spesifikasi sensor); deadband 0.5%/jam = kalibrasi tim
            moisture_pct_per_hour: 0.5,
            // Resolusi & drift termal sensor suhu tanah (DS18B20 ±0.5 °C); 0.5 °C/jam = kalibrasi tim
            temperature_c_per_hour: 0.5,
            // Skala NPK 0–100% (1 step ≈ 0.33% dari Modul 1); deadband 0.5%/jam = kalibrasi tim
            npk_pct_per_hour: 0.5,
            // Khaleel & Anderson (2025), ISU Pressbooks (pH logaritmik 10x H+); 0.05/jam = kalibrasi tim
            ph_per_hour: 0.05,
            // Ayers & Westcot (1985), FAO-29 Rev. 1, Tabel 1 (rentang 0–3+ dS/m); 0.05/jam = kalibrasi tim
            ec_ms_cm_per_hour: 0.05,
        }
    }
}

impl TrendThresholds {
    /// Mengembalikan ambang sensitivitas (*deadband*) per jam untuk parameter tertentu.
    pub fn for_parameter(&self, param: Parameter) -> f32 {
        match param {
            Parameter::Moisture => self.moisture_pct_per_hour,
            Parameter::Temperature => self.temperature_c_per_hour,
            Parameter::Npk => self.npk_pct_per_hour,
            Parameter::Ph => self.ph_per_hour,
            Parameter::Ec => self.ec_ms_cm_per_hour,
        }
    }
}

/// Evaluasi tren per jam untuk parameter tertentu dengan konfigurasi ambang kustom.
///
/// Menghitung kemiringan regresi linear per jam dan mengklasifikasikan arahnya menjadi
/// `Rising`, `Falling`, atau `Stable` berdasarkan [`TrendThresholds`].
pub fn evaluate_trend_with(
    param: Parameter,
    points: &[(DateTime<Utc>, f32)],
    confidence: Confidence,
    thresholds: &TrendThresholds,
) -> Option<Trend> {
    let slope = slope_per_hour(points)?;
    let threshold = thresholds.for_parameter(param);
    let direction = if slope > threshold {
        TrendDirection::Rising
    } else if slope < -threshold {
        TrendDirection::Falling
    } else {
        TrendDirection::Stable
    };

    Some(Trend {
        parameter: param,
        direction,
        slope_per_hour: slope,
        confidence,
    })
}

/// Evaluasi tren per jam untuk parameter tertentu menggunakan ambang bawaan [`TrendThresholds::default`].
///
/// Penggunaan di sistem:
/// - Dipanggil oleh `pipeline::process_soil_pipeline` untuk setiap parameter terpantau
///   dan disimpan ke `AnalysisResult.trends`.
/// - Hasil klasifikasi `TrendDirection` (`Rising`/`Falling`/`Stable`) dikonsumsi oleh
///   `presentation.rs` untuk ringkasan status lahan serta diselaraskan dengan proyeksi
///   `analytics::forecast`.
pub fn evaluate_trend(
    param: Parameter,
    points: &[(DateTime<Utc>, f32)],
    confidence: Confidence,
) -> Option<Trend> {
    evaluate_trend_with(param, points, confidence, &TrendThresholds::default())
}

/// Mengevaluasi tren per jam untuk beberapa parameter sekaligus dari satu `ReadingWindow`.
///
/// Parameter dengan data tidak cukup atau tidak valid dilewati tanpa menyebabkan panic.
pub fn evaluate_multi_parameter_trends(
    window: &ReadingWindow,
    parameters: &[Parameter],
    confidence: Confidence,
) -> Vec<Trend> {
    parameters
        .iter()
        .filter_map(|&param| {
            let series = ordered_finite_series(window, param);
            evaluate_trend(param, &series, confidence)
        })
        .collect()
}

#[cfg(test)]
#[path = "trends_tests.rs"]
mod tests;
