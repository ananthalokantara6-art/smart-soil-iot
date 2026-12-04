//! Fungsi murni peredam noise sinyal sensor (Median, Trimmed Mean, EMA).

/// Metode penyaringan noise pada jendela pembacaan sensor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FilterMethod {
    /// Tanpa peredaman, mengambil sampel valid terbaru.
    None,
    /// Nilai tengah; efektif meredam lonjakan (spike) sesaat.
    Median,
    /// Rata-rata setelah membuang `trim` nilai terendah dan `trim` nilai tertinggi.
    TrimmedMean { trim: usize },
    /// Exponential Moving Average dengan bobot `alpha` pada rentang `0.0..=1.0`.
    Ema { alpha: f32 },
}

/// Menghitung median dari irisan sampel finite secara murni.
pub fn median(samples: &[f32]) -> Option<f32> {
    let mut sorted: Vec<f32> = samples.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(f32::total_cmp);
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        Some(sorted[mid])
    } else {
        Some((sorted[mid - 1] + sorted[mid]) * 0.5)
    }
}

/// Menghitung trimmed mean dengan membuang nilai ekstrem di kedua ujung.
pub fn trimmed_mean(samples: &[f32], trim: usize) -> Option<f32> {
    let mut sorted: Vec<f32> = samples.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(f32::total_cmp);
    let k = trim.min(sorted.len().saturating_sub(1) / 2);
    let kept = &sorted[k..sorted.len() - k];
    let sum: f32 = kept.iter().copied().sum();
    Some(sum / kept.len() as f32)
}

/// Menghitung Exponential Moving Average secara fungsional memakai `fold`.
pub fn ema(samples: &[f32], alpha: f32) -> Option<f32> {
    let a = alpha.clamp(0.0, 1.0);
    samples
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(None, |acc, x| match acc {
            None => Some(x),
            Some(prev) => Some(a * x + (1.0 - a) * prev),
        })
}

/// Menerapkan metode filter terpilih pada urutan sampel kronologis.
pub fn apply_filter(samples: &[f32], method: FilterMethod) -> Option<f32> {
    match method {
        FilterMethod::None => samples.iter().copied().rev().find(|v| v.is_finite()),
        FilterMethod::Median => median(samples),
        FilterMethod::TrimmedMean { trim } => trimmed_mean(samples, trim),
        FilterMethod::Ema { alpha } => ema(samples, alpha),
    }
}
