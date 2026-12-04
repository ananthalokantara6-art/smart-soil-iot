// ============================================================================
// FILE: src/pipeline/mod.rs
// STATUS: 100% PURE FUNCTION COMPOSITION & IMMUTABLE STATE MACHINE (Jantung Gateway Modul 2)
// ============================================================================

mod seed;
#[cfg(test)]
mod tests;

use crate::anomaly::{
    check_anomaly, check_interval, should_trigger_buzzer, validate_and_transform,
};
use crate::contracts::{parse_m1_snapshot_json, M3IngestEnvelope, RawReading};
use crate::device::Registry;
use crate::retry::{enqueue_after_retry_exhausted, take_reconnect_batch, BufferedItem};
use crate::user::{Kepemilikan, User};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewaySnapshot {
    pub registry: Registry,
    pub kepemilikan: Kepemilikan,
    pub users: Vec<User>,
    pub network_online: bool,
    pub offline_buffer: Vec<BufferedItem>,
    pub processed_events: HashSet<String>,
    pub last_sampling_time: HashMap<String, u64>,
    pub m3_sink_records: Vec<M3IngestEnvelope>,
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PipelineOutcome {
    ForwardedToM3 {
        envelope: M3IngestEnvelope,
        message: String,
    },
    BufferedOffline {
        buffered_count: usize,
        message: String,
    },
    Rejected {
        code: u16,
        reason: String,
    },
}

/// Fungsi murni utama (default protokol HTTP).
pub fn process_sensor_event_pure(
    snapshot: &GatewaySnapshot,
    raw: RawReading,
) -> (GatewaySnapshot, PipelineOutcome) {
    process_sensor_event_with_protocol_pure(snapshot, raw, "HTTP")
}

/// Fungsi murni: Menerima JSON snapshot langsung dari firmware ESP32 Modul 1,
/// mengonversinya (termasuk EC µS/cm -> mS/cm dan NPK 0..300 -> 0..100%),
/// lalu menjalankan pipa pemrosesan Modul 2 secara imutabel.
pub fn process_m1_snapshot_pure(
    snapshot: &GatewaySnapshot,
    m1_json: &str,
    event_id: &str,
    device_id: &str,
    ts: &str,
    timestamp_sec: u64,
    protocol: &str,
) -> (GatewaySnapshot, PipelineOutcome) {
    match parse_m1_snapshot_json(m1_json, event_id, device_id, ts, timestamp_sec) {
        Ok(raw) => process_sensor_event_with_protocol_pure(snapshot, raw, protocol),
        Err(reason) => (
            snapshot.clone(),
            PipelineOutcome::Rejected { code: 400, reason },
        ),
    }
}

/// Jantung pipa pemrosesan murni Modul 2 (mendukung HTTP & MQTT).
pub fn process_sensor_event_with_protocol_pure(
    snapshot: &GatewaySnapshot,
    raw: RawReading,
    protocol: &str,
) -> (GatewaySnapshot, PipelineOutcome) {
    // 1. Cek jika jaringan sedang Offline -> retry habis -> simpan ke Offline Buffer (Immutable)
    if !snapshot.network_online {
        let next_buffer =
            enqueue_after_retry_exhausted(&snapshot.offline_buffer, raw.clone(), protocol, 3, 500);
        let count = next_buffer.len();
        let next_snapshot = GatewaySnapshot {
            offline_buffer: next_buffer,
            ..snapshot.clone()
        };
        return (
            next_snapshot,
            PipelineOutcome::BufferedOffline {
                buffered_count: count,
                message: format!(
                    "[{protocol}] Jaringan OFFLINE: Retry 3x (500ms, 1000ms, 2000ms) gagal -> Event '{}' dari '{}' disimpan ke Offline Buffer (Total antrean: {count})",
                    raw.event_id, raw.device_id
                ),
            },
        );
    }

    // 2. Cek duplikasi event_id (Idempotency)
    if snapshot.processed_events.contains(&raw.event_id) {
        return (
            snapshot.clone(),
            PipelineOutcome::Rejected {
                code: 409,
                reason: format!("Event '{}' sudah pernah diproses sebelumnya", raw.event_id),
            },
        );
    }

    // 3. Cek apakah perangkat terdaftar di Registry (Device Identification)
    let device = match snapshot.registry.cari(&raw.device_id) {
        Some(d) => d,
        None => {
            return (
                snapshot.clone(),
                PipelineOutcome::Rejected {
                    code: 401,
                    reason: format!(
                        "Perangkat '{}' tidak terdaftar di Registry Modul 2",
                        raw.device_id
                    ),
                },
            );
        }
    };

    // 4. Cek pemetaan pemilik & PlotMeta untuk kontrak Modul 3
    let (owner, plot_meta) = match (
        snapshot.kepemilikan.pemilik(&raw.device_id),
        snapshot.kepemilikan.plot_of(&raw.device_id),
    ) {
        (Some(o), Some(p)) => (o.clone(), p.clone()),
        _ => {
            return (
                snapshot.clone(),
                PipelineOutcome::Rejected {
                    code: 403,
                    reason: format!(
                        "Perangkat '{}' belum dipetakan ke pemilik atau PlotMeta",
                        raw.device_id
                    ),
                },
            );
        }
    };

    // 5. Cek Interval Sampling (Sampling Interval Control)
    if let Some(&last_ts) = snapshot
        .last_sampling_time
        .get(&raw.device_id)
        .filter(|&&last_ts| {
            !check_interval(raw.timestamp_sec, last_ts, device.sampling_interval_sec)
        })
    {
        let selisih = raw.timestamp_sec.saturating_sub(last_ts);
        return (
            snapshot.clone(),
            PipelineOutcome::Rejected {
                code: 429,
                reason: format!(
                    "Sampling terlalu cepat ({selisih}s < interval {}s). Menghemat baterai 18650 & kuota SIM7000E.",
                    device.sampling_interval_sec
                ),
            },
        );
    }

    // 6. Validasi & Transformasi Fungsional (RawReading -> SoilReading) + Deteksi Anomali Edge
    let soil_reading = match validate_and_transform(&raw, &plot_meta) {
        Ok(r) => r,
        Err(err_msg) => {
            return (
                snapshot.clone(),
                PipelineOutcome::Rejected {
                    code: 400,
                    reason: err_msg,
                },
            );
        }
    };

    let anomalies = check_anomaly(&raw);
    let buzzer_alarm_active = should_trigger_buzzer(soil_reading.quality);

    let envelope = M3IngestEnvelope {
        reading: soil_reading,
        plot_meta,
        owner_username: owner,
        anomalies,
        buzzer_alarm_active,
    };

    // 7. Bangun Snapshot Baru secara Immutable (Tanpa memutasi snapshot lama)
    let next_events: HashSet<String> = snapshot
        .processed_events
        .iter()
        .cloned()
        .chain(std::iter::once(raw.event_id.clone()))
        .collect();

    let next_last_time: HashMap<String, u64> = snapshot
        .last_sampling_time
        .iter()
        .map(|(k, v)| (k.clone(), *v))
        .chain(std::iter::once((raw.device_id.clone(), raw.timestamp_sec)))
        .collect();

    let next_m3_records: Vec<M3IngestEnvelope> = snapshot
        .m3_sink_records
        .iter()
        .cloned()
        .chain(std::iter::once(envelope.clone()))
        .collect();

    let next_snapshot = GatewaySnapshot {
        processed_events: next_events,
        last_sampling_time: next_last_time,
        m3_sink_records: next_m3_records,
        ..snapshot.clone()
    };

    let msg = if envelope.buzzer_alarm_active {
        format!(
            "[{protocol}] Diterima dengan ALARM BUZZER AKTIF (Quality: {:?}) -> Diteruskan ke ReadingSink M3",
            envelope.reading.quality
        )
    } else {
        format!(
            "[{protocol}] Validasi sukses (Quality: {:?}) -> SoilReading & PlotMeta diteruskan ke ReadingSink M3",
            envelope.reading.quality
        )
    };

    (
        next_snapshot,
        PipelineOutcome::ForwardedToM3 {
            envelope,
            message: msg,
        },
    )
}

/// Upload-on-Reconnect murni menggunakan Higher-Order Function `.fold()`.
pub fn flush_offline_buffer_pure(
    snapshot: &GatewaySnapshot,
) -> (GatewaySnapshot, Vec<PipelineOutcome>) {
    let online_snapshot = GatewaySnapshot {
        network_online: true,
        offline_buffer: Vec::new(),
        ..snapshot.clone()
    };

    let (batch_to_send, _) =
        take_reconnect_batch(&snapshot.offline_buffer, snapshot.offline_buffer.len());

    batch_to_send.into_iter().fold(
        (online_snapshot, Vec::new()),
        |(current_snap, outcomes), item| {
            let (next_snap, outcome) = process_sensor_event_pure(&current_snap, item.raw);
            let next_outcomes = outcomes
                .into_iter()
                .chain(std::iter::once(outcome))
                .collect();
            (next_snap, next_outcomes)
        },
    )
}
