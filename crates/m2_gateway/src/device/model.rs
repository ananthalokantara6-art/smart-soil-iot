// ============================================================================
// FILE: src/device/model.rs
// STATUS: 100% PURE STRUCT & FUNCTIONS (Tanpa Efek Samping, Immutable)
// TUGAS MODUL 2: Device Provisioning, Initial Configuration, Identification, & Interval Control
// ============================================================================

use serde::{Deserialize, Serialize};

/// Representasi identitas & konfigurasi perangkat ESP32 di lapangan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub nama: String,
    pub tipe: String,
    pub sampling_interval_sec: u64,
    #[serde(default)]
    pub device_token: String,
}

impl Device {
    /// Fungsi murni: Membuat identitas perangkat baru dengan konfigurasi awal default (60 detik)
    /// dan token identifikasi unik perangkat (`device_token`).
    pub fn new(id: &str, nama: &str, tipe: &str) -> Self {
        let clean_id = id.trim();
        Self {
            id: clean_id.to_string(),
            nama: nama.trim().to_string(),
            tipe: tipe.trim().to_string(),
            sampling_interval_sec: 60,
            device_token: buat_token_perangkat_murni(clean_id),
        }
    }

    /// Fungsi murni: Device Provisioning & Initial Configuration.
    /// Mendaftarkan perangkat baru sekaligus memvalidasi ID dan interval awal.
    pub fn provision(
        id: &str,
        nama: &str,
        tipe: &str,
        initial_interval_sec: u64,
    ) -> Result<Self, String> {
        if id.trim().is_empty() {
            return Err("ID perangkat tidak boleh kosong".to_string());
        }
        if nama.trim().is_empty() {
            return Err("Nama perangkat tidak boleh kosong".to_string());
        }
        Self::new(id, nama, tipe).with_sampling_interval(initial_interval_sec)
    }

    /// Bukti Pemrograman Fungsional (Immutable Struct Update):
    /// Menghasilkan instance `Device` baru dengan interval baru tanpa memutasi (`&mut`) data lama.
    pub fn with_sampling_interval(&self, interval_sec: u64) -> Result<Self, String> {
        if !(10..=86_400).contains(&interval_sec) {
            return Err(
                "Interval sampling harus berada di antara 10 hingga 86400 detik".to_string(),
            );
        }
        Ok(Self {
            sampling_interval_sec: interval_sec,
            ..self.clone()
        })
    }

    /// Fungsi murni: Memverifikasi apakah token identifikasi perangkat cocok.
    pub fn verifikasi_token(&self, token: &str) -> bool {
        !self.device_token.is_empty() && self.device_token == token.trim()
    }
}

/// Fungsi murni deterministik: Menghasilkan token identifikasi perangkat dari `device_id`.
pub fn buat_token_perangkat_murni(device_id: &str) -> String {
    let slug: String = device_id
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    format!("devtok-{slug}")
}
