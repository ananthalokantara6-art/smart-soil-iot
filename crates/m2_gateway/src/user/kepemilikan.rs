// ============================================================================
// FILE: src/user/kepemilikan.rs
// STATUS: IMMUTABLE STRUCT — Pemetaan Kepemilikan Perangkat & Plot Lahan
// ============================================================================

use crate::contracts::PlotMeta;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Kepemilikan {
    mapping: HashMap<String, String>,
    plots: HashMap<String, PlotMeta>,
}

impl Kepemilikan {
    /// Fungsi murni: Membuat data kepemilikan kosong.
    pub fn new() -> Self {
        Self {
            mapping: HashMap::new(),
            plots: HashMap::new(),
        }
    }

    /// Memetakan perangkat baru ke username pemilik dan metadata petak (`PlotMeta`)
    /// secara immutable tanpa mutasi memori lama.
    pub fn tetapkan_lengkap_murni(&self, device_id: &str, username: &str, plot: PlotMeta) -> Self {
        let next_mapping = self
            .mapping
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .chain(std::iter::once((
                device_id.to_string(),
                username.to_string(),
            )))
            .collect();

        let next_plots = self
            .plots
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .chain(std::iter::once((device_id.to_string(), plot)))
            .collect();

        Self {
            mapping: next_mapping,
            plots: next_plots,
        }
    }

    /// Memindahkan kepemilikan perangkat ke pengguna lain secara immutable.
    pub fn ubah_pemilik_murni(&self, device_id: &str, pemilik_baru: &str) -> Result<Self, String> {
        if pemilik_baru.trim().is_empty() {
            return Err("Username pemilik baru tidak boleh kosong".to_string());
        }
        if !self.mapping.contains_key(device_id) {
            return Err(format!("Pemetaan perangkat '{device_id}' tidak ditemukan"));
        }

        let next_mapping = self
            .mapping
            .iter()
            .map(|(k, v)| {
                if k == device_id {
                    (k.clone(), pemilik_baru.trim().to_string())
                } else {
                    (k.clone(), v.clone())
                }
            })
            .collect();

        Ok(Self {
            mapping: next_mapping,
            plots: self.plots.clone(),
        })
    }

    /// Fungsi murni: Menghapus pemetaan pemilik & petak ketika perangkat dihapus oleh Admin.
    pub fn hapus_pemetaan_murni(&self, device_id: &str) -> Self {
        let next_mapping = self
            .mapping
            .iter()
            .filter(|(k, _)| k.as_str() != device_id)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        let next_plots = self
            .plots
            .iter()
            .filter(|(k, _)| k.as_str() != device_id)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        Self {
            mapping: next_mapping,
            plots: next_plots,
        }
    }

    /// Kompatibilitas method (wrapper mutabel).
    pub fn tetapkan(&mut self, device_id: &str, username: &str) {
        self.mapping
            .insert(device_id.to_string(), username.to_string());
    }

    /// Mengambil pemilik sah perangkat untuk validasi otorisasi RBAC.
    pub fn pemilik(&self, device_id: &str) -> Option<&String> {
        self.mapping.get(device_id)
    }

    /// Mengambil PlotMeta untuk digabungkan ke SoilReading Modul 3.
    pub fn plot_of(&self, device_id: &str) -> Option<&PlotMeta> {
        self.plots.get(device_id)
    }

    /// Higher-Order Function: Mencari seluruh ID perangkat milik username tertentu.
    pub fn perangkat_milik(&self, username: &str) -> Vec<String> {
        self.mapping
            .iter()
            .filter(|(_, owner)| owner.as_str() == username)
            .map(|(dev_id, _)| dev_id.clone())
            .collect()
    }
}

impl Default for Kepemilikan {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rbac::Role;
    use crate::user::User;

    #[test]
    fn test_user_and_ownership_immutability() {
        let u0 = User::new("petani_budi", Role::Operator);
        let u1 = u0.tambah_perangkat_murni("ESP32-01");
        assert!(!u0.memiliki("ESP32-01"));
        assert!(u1.memiliki("ESP32-01"));

        let plot = PlotMeta {
            plot_id: "PLOT-01".to_string(),
            name: "Lahan Gambut A".to_string(),
            latitude: -2.21,
            longitude: 113.92,
            area_ha: 2.0,
            plant: "nanas".to_string(),
        };
        let k0 = Kepemilikan::new();
        let k1 = k0.tetapkan_lengkap_murni("ESP32-01", "petani_budi", plot);
        assert!(k0.pemilik("ESP32-01").is_none());
        assert_eq!(k1.pemilik("ESP32-01").unwrap(), "petani_budi");
        assert_eq!(k1.plot_of("ESP32-01").unwrap().plant, "nanas");

        let k2 = k1.ubah_pemilik_murni("ESP32-01", "petani_siti").unwrap();
        assert_eq!(k1.pemilik("ESP32-01").unwrap(), "petani_budi");
        assert_eq!(k2.pemilik("ESP32-01").unwrap(), "petani_siti");
    }
}
