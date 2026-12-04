// ============================================================================
// FILE: src/pipeline/seed.rs
// STATUS: IMMUTABLE SEED DATA — Akun Awal, Perangkat Terdaftar, & Data Demo
// ============================================================================

use super::{process_sensor_event_pure, GatewaySnapshot};
use crate::contracts::{PlotMeta, RawReading};
use crate::device::{Device, Registry};
use crate::rbac::Role;
use crate::user::{sinkron_perangkat_user_murni, Kepemilikan, User};
use std::collections::{HashMap, HashSet};

impl GatewaySnapshot {
    /// Fungsi murni: Membuat state awal sistem beserta akun pengguna (`Admin`, `Operator`, `Viewer`),
    /// perangkat terdaftar, dan pemetaan petak lahan gambut.
    pub fn initial_seed() -> Self {
        let dev1 = Device::provision(
            "ESP32-GAMBUT-01",
            "Node Sensor Gambut Blok A (Kalimantan)",
            "ESP32-DOIT + SIM7000E + ADS1115 + DS18B20 + DFRobot Moisture/pH/EC",
            10,
        )
        .unwrap_or_else(|_| Device::new("ESP32-GAMBUT-01", "Node Blok A", "ESP32"));

        let dev2 = Device::provision(
            "ESP32-GAMBUT-02",
            "Node Sensor Gambut Blok B (Kalimantan)",
            "ESP32-DOIT + SIM7000E + ADS1115 + DS18B20 + DFRobot Moisture/pH/EC",
            15,
        )
        .unwrap_or_else(|_| Device::new("ESP32-GAMBUT-02", "Node Blok B", "ESP32"));

        let registry = Registry::new()
            .registrasi_murni(dev1)
            .and_then(|r| r.registrasi_murni(dev2))
            .unwrap_or_default();

        let plot1 = PlotMeta {
            plot_id: "PLOT-KALTENG-01".to_string(),
            name: "Petak Nanas Gambut Blok A".to_string(),
            latitude: -2.2083,
            longitude: 113.9167,
            area_ha: 1.5,
            plant: "nanas".to_string(),
        };
        let plot2 = PlotMeta {
            plot_id: "PLOT-KALTENG-02".to_string(),
            name: "Petak Padi Rawa Gambut Blok B".to_string(),
            latitude: -2.2150,
            longitude: 113.9220,
            area_ha: 2.2,
            plant: "padi-gambut".to_string(),
        };

        let kepemilikan = Kepemilikan::new()
            .tetapkan_lengkap_murni("ESP32-GAMBUT-01", "petani_budi", plot1)
            .tetapkan_lengkap_murni("ESP32-GAMBUT-02", "petani_siti", plot2);

        let base_users = vec![
            User::new("admin_utama", Role::Admin).with_password("admin123"),
            User::new("petani_budi", Role::Operator).with_password("budi123"),
            User::new("petani_siti", Role::Operator).with_password("siti123"),
            User::new("peneliti_rina", Role::Viewer).with_password("rina123"),
        ];
        let users = sinkron_perangkat_user_murni(&base_users, &kepemilikan);

        Self {
            registry,
            kepemilikan,
            users,
            network_online: true,
            offline_buffer: Vec::new(),
            processed_events: HashSet::new(),
            last_sampling_time: HashMap::new(),
            m3_sink_records: Vec::new(),
        }
    }

    /// Fungsi murni: Membuat state awal server lengkap dengan deret data pembacaan awal
    /// untuk 2 petak lahan (Petani Budi & Petani Siti).
    pub fn initial_seed_with_readings() -> Self {
        let initial_readings: Vec<RawReading> = vec![
            RawReading {
                event_id: "evt-init-budi-01".to_string(),
                device_id: "ESP32-GAMBUT-01".to_string(),
                ts: "2026-11-30T01:00:00Z".to_string(),
                timestamp_sec: 100,
                moisture_raw: 62.0,
                temperature_raw: 27.6,
                npk_raw: 52.0,
                ph_raw: 4.5,
                ec_raw: 1.05,
            },
            RawReading {
                event_id: "evt-init-budi-02".to_string(),
                device_id: "ESP32-GAMBUT-01".to_string(),
                ts: "2026-11-30T02:00:00Z".to_string(),
                timestamp_sec: 120,
                moisture_raw: 64.5,
                temperature_raw: 28.0,
                npk_raw: 54.0,
                ph_raw: 4.6,
                ec_raw: 1.10,
            },
            RawReading {
                event_id: "evt-init-siti-01".to_string(),
                device_id: "ESP32-GAMBUT-02".to_string(),
                ts: "2026-11-30T01:00:00Z".to_string(),
                timestamp_sec: 100,
                moisture_raw: 72.0,
                temperature_raw: 27.2,
                npk_raw: 45.0,
                ph_raw: 4.8,
                ec_raw: 1.30,
            },
            RawReading {
                event_id: "evt-init-siti-02".to_string(),
                device_id: "ESP32-GAMBUT-02".to_string(),
                ts: "2026-11-30T02:00:00Z".to_string(),
                timestamp_sec: 120,
                moisture_raw: 84.0,
                temperature_raw: 27.8,
                npk_raw: 48.0,
                ph_raw: 4.9,
                ec_raw: 1.42,
            },
        ];

        initial_readings
            .into_iter()
            .fold(Self::initial_seed(), |snap, raw| {
                process_sensor_event_pure(&snap, raw).0
            })
    }
}
