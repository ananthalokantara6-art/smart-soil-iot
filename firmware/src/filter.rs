/// Menghitung nilai tengah (median) secara murni pada salinan stack tanpa mengubah irisan asal.
pub fn median_u16<const N: usize>(samples: &[u16]) -> Option<u16> {
    if samples.is_empty() || samples.len() > N {
        return None;
    }

    let mut buf = [0u16; N];
    let len = samples.len();
    buf[..len].copy_from_slice(samples);
    buf[..len].sort_unstable();

    let mid = len / 2;
    if len % 2 == 1 {
        Some(buf[mid])
    } else {
        Some(((buf[mid - 1] as u32 + buf[mid] as u32) / 2) as u16)
    }
}

/// Menghitung trimmed mean dengan membuang `trim` nilai ekstrem atas dan bawah.
pub fn trimmed_mean_u16<const N: usize>(samples: &[u16], trim: usize) -> Option<u16> {
    if samples.is_empty() || samples.len() > N {
        return None;
    }

    let mut buf = [0u16; N];
    let len = samples.len();
    buf[..len].copy_from_slice(samples);
    buf[..len].sort_unstable();

    let k = trim.min(len.saturating_sub(1) / 2);
    let kept = &buf[k..len - k];
    let sum: u32 = kept.iter().map(|&v| v as u32).sum();
    Some((sum / kept.len() as u32) as u16)
}
