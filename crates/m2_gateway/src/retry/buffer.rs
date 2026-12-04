// ============================================================================
// FILE: src/retry/buffer.rs
// STATUS: IMMUTABLE PURE FUNCTIONS — Antrean Offline Buffer & Batch Reconnect
// ============================================================================

use super::rencanakan_jadwal_retry;
use crate::contracts::RawReading;
use serde::{Deserialize, Serialize};

/// Item yang tersimpan di dalam antrean Offline Buffer saat sinyal lapangan putus.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BufferedItem {
    pub raw: RawReading,
    pub failed_attempts: u32,
    pub reason: String,
}

/// Bukti Pemrograman Fungsional: Immutability (Antrean Offline Buffer).
/// Menambahkan data sensor ke antrean buffer memakai `.chain()` yang menghasilkan
/// `Vec<BufferedItem>` baru tanpa memutasi slice buffer lama, serta mencegah duplikat `event_id`.
pub fn enqueue_offline(
    current_buffer: &[BufferedItem],
    raw: RawReading,
    reason: &str,
) -> Vec<BufferedItem> {
    enqueue_offline_with_attempts(current_buffer, raw, 1, reason)
}

pub fn enqueue_offline_with_attempts(
    current_buffer: &[BufferedItem],
    raw: RawReading,
    failed_attempts: u32,
    reason: &str,
) -> Vec<BufferedItem> {
    let already_exists = current_buffer
        .iter()
        .any(|item| item.raw.event_id == raw.event_id);

    if already_exists {
        current_buffer.to_vec()
    } else {
        current_buffer
            .iter()
            .cloned()
            .chain(std::iter::once(BufferedItem {
                raw,
                failed_attempts,
                reason: reason.to_string(),
            }))
            .collect()
    }
}

/// Fungsi murni: Menyimpan ke Offline Buffer setelah seluruh percobaan retry gagal.
pub fn enqueue_after_retry_exhausted(
    current_buffer: &[BufferedItem],
    raw: RawReading,
    protocol: &str,
    max_attempts: u32,
    base_ms: u64,
) -> Vec<BufferedItem> {
    let jadwal: Vec<String> = rencanakan_jadwal_retry(max_attempts, base_ms)
        .into_iter()
        .map(|ms| format!("{ms}ms"))
        .collect();
    let reason = format!(
        "[{protocol}] Gagal kirim setelah {max_attempts}x retry (backoff: {}) -> diamankan di Offline Buffer",
        jadwal.join(", ")
    );
    enqueue_offline_with_attempts(current_buffer, raw, max_attempts, &reason)
}

/// Upload-on-Reconnect Batching (Pure Function):
/// Memisahkan data antrean buffer yang siap dikirim otomatis saat koneksi pulih.
pub fn take_reconnect_batch(
    current_buffer: &[BufferedItem],
    batch_size: usize,
) -> (Vec<BufferedItem>, Vec<BufferedItem>) {
    let to_send = current_buffer.iter().take(batch_size).cloned().collect();
    let remaining = current_buffer.iter().skip(batch_size).cloned().collect();
    (to_send, remaining)
}

/// Filter antrean buffer berdasarkan `device_id`.
pub fn filter_buffer_by_device(
    current_buffer: &[BufferedItem],
    device_id: &str,
) -> Vec<BufferedItem> {
    current_buffer
        .iter()
        .filter(|item| item.raw.device_id == device_id)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_raw(event_id: &str, device_id: &str) -> RawReading {
        RawReading {
            event_id: event_id.to_string(),
            device_id: device_id.to_string(),
            ts: "2026-11-01T10:00:00Z".to_string(),
            timestamp_sec: 100,
            moisture_raw: 65.0,
            temperature_raw: 28.0,
            npk_raw: 50.0,
            ph_raw: 4.5,
            ec_raw: 1.1,
        }
    }

    #[test]
    fn test_immutable_offline_buffering_and_reconnect() {
        let empty: Vec<BufferedItem> = Vec::new();
        let buf1 =
            enqueue_after_retry_exhausted(&empty, sample_raw("evt-1", "ESP32-01"), "MQTT", 3, 500);
        assert!(empty.is_empty());
        assert_eq!(buf1.len(), 1);
        assert_eq!(buf1[0].failed_attempts, 3);

        let buf_dup = enqueue_offline(&buf1, sample_raw("evt-1", "ESP32-01"), "Offline");
        assert_eq!(buf_dup.len(), 1);

        let buf2 = enqueue_offline(&buf1, sample_raw("evt-2", "ESP32-02"), "Offline");
        assert_eq!(buf2.len(), 2);

        let (batch, remaining) = take_reconnect_batch(&buf2, 1);
        assert_eq!(batch.len(), 1);
        assert_eq!(remaining.len(), 1);
        assert_eq!(batch[0].raw.event_id, "evt-1");
        assert_eq!(remaining[0].raw.event_id, "evt-2");
    }
}
