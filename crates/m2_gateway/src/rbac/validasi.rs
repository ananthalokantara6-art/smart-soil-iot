// ============================================================================
// FILE: src/rbac/validasi.rs
// STATUS: 100% PURE FUNCTIONS (RBAC Matrix, Ownership Access, & Basic/Bearer Auth Parser)
// TUGAS MODUL 2:
//   - Basic Authentication & Bearer Session Verification
//   - Role-Based Access Control (Admin, Operator/Petani, Viewer)
//   - Device-User Ownership Access Control & Data Isolation
// ============================================================================

use super::role::Role;
use crate::user::Kepemilikan;
use serde::{Deserialize, Serialize};

/// Aksi Sistem Smart Soil IoT:
/// - `Baca`: Melihat data sensor yang masuk (`Admin`, `Operator` pemilik, `Viewer`)
/// - `Kontrol`: Mengatur interval sampling perangkat (`Admin`, `Operator` pemilik sah)
/// - `Hapus`: Menghapus perangkat dari sistem (Khusus `Admin`)
/// - `Registrasi`: Provisioning / mendaftarkan perangkat baru & ubah pemilik (Khusus `Admin`)
/// - `KelolaUser`: Menambah user, mengubah role, atau menghapus user (Khusus `Admin`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aksi {
    Baca,
    Kontrol,
    Hapus,
    Registrasi,
    KelolaUser,
}

impl Aksi {
    /// Fungsi murni: Mengubah string dari HTTP request menjadi enum `Aksi`.
    pub fn from_str_aksi(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "baca" | "read" => Some(Self::Baca),
            "kontrol" | "control" => Some(Self::Kontrol),
            "hapus" | "delete" => Some(Self::Hapus),
            "registrasi" | "register" => Some(Self::Registrasi),
            "kelola_user" | "manage_user" => Some(Self::KelolaUser),
            _ => None,
        }
    }
}

/// Bukti Pemrograman Fungsional: Pure Pattern Matching Tuple `(role, aksi)`.
pub fn validasi_akses(role: &Role, aksi: &Aksi) -> bool {
    matches!(
        (role, aksi),
        (Role::Admin, _)
            | (Role::Operator, Aksi::Baca | Aksi::Kontrol)
            | (Role::Viewer, Aksi::Baca)
    )
}

/// Filter visibilitas perangkat di backend (Pure Predicate):
/// Memastikan Petani hanya melihat perangkat miliknya sendiri.
pub fn boleh_lihat_perangkat(role: &Role, username: &str, pemilik_perangkat: Option<&str>) -> bool {
    match role {
        Role::Admin | Role::Viewer => true,
        Role::Operator => pemilik_perangkat == Some(username),
    }
}

/// Filter visibilitas data pembacaan sensor di backend (Pure Predicate).
pub fn boleh_lihat_reading(role: &Role, username: &str, owner_reading: &str) -> bool {
    match role {
        Role::Admin | Role::Viewer => true,
        Role::Operator => owner_reading == username,
    }
}

/// Verifikasi key perangkat / gateway (`X-API-Key`).
pub fn verify_api_key(provided: Option<&str>, expected: &str) -> Result<(), String> {
    match provided {
        Some(key) if key == expected => Ok(()),
        Some(_) => Err("API Key tidak valid (Unauthorized)".to_string()),
        None => Err("Header X-API-Key tidak ditemukan".to_string()),
    }
}

/// Pure parser untuk header autentikasi HTTP `Authorization: Bearer <token>`.
pub fn parse_bearer_token(auth_header: &str) -> Option<&str> {
    auth_header
        .trim()
        .strip_prefix("Bearer ")
        .or_else(|| auth_header.trim().strip_prefix("bearer "))
        .map(str::trim)
        .filter(|t| !t.is_empty())
}

/// Pure parser untuk header autentikasi HTTP `Authorization: Basic base64(username:password)`.
pub fn parse_basic_auth(auth_header: &str) -> Option<(String, String)> {
    let encoded = auth_header
        .trim()
        .strip_prefix("Basic ")
        .or_else(|| auth_header.trim().strip_prefix("basic "))?
        .trim();

    let decoded_bytes = decode_base64_murni(encoded)?;
    let decoded_str = String::from_utf8(decoded_bytes).ok()?;
    let (user, pass) = decoded_str.split_once(':')?;
    Some((user.to_string(), pass.to_string()))
}

/// Fungsi murni: Decoder Base64 tanpa library eksternal (Pure Functional).
fn decode_base64_murni(input: &str) -> Option<Vec<u8>> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .collect();

    let vals: Option<Vec<u8>> = clean
        .into_iter()
        .map(|b| match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        })
        .collect();

    let sextets = vals?;
    let mut out = Vec::new();
    for chunk in sextets.chunks(4) {
        if chunk.len() >= 2 {
            out.push((chunk[0] << 2) | (chunk[1] >> 4));
        }
        if chunk.len() >= 3 {
            out.push((chunk[1] << 4) | (chunk[2] >> 2));
        }
        if chunk.len() == 4 {
            out.push((chunk[2] << 6) | chunk[3]);
        }
    }
    Some(out)
}

/// Bukti Pemrograman Fungsional: Function Composition (RBAC + Kepemilikan).
pub fn otorisasi_aksi_perangkat(
    username: &str,
    role: &Role,
    aksi: &Aksi,
    device_id: &str,
    kepemilikan: &Kepemilikan,
) -> Result<String, String> {
    if !validasi_akses(role, aksi) {
        return Err(format!(
            "Akses ditolak (RBAC): Role {role:?} tidak diizinkan melakukan aksi {aksi:?}"
        ));
    }

    if *role == Role::Operator && matches!(aksi, Aksi::Kontrol | Aksi::Baca) {
        match kepemilikan.pemilik(device_id) {
            Some(owner) if owner == username => Ok(format!(
                "Diizinkan: Operator '{username}' adalah pemilik sah perangkat '{device_id}'"
            )),
            Some(other_owner) => Err(format!(
                "Akses ditolak (Ownership): Perangkat '{device_id}' adalah milik '{other_owner}', bukan '{username}'"
            )),
            None => Err(format!(
                "Perangkat '{device_id}' belum memiliki pemetaan pemilik"
            )),
        }
    } else {
        Ok(format!(
            "Diizinkan: '{username}' ({role:?}) berhak melakukan {aksi:?} pada '{device_id}'"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::PlotMeta;

    #[test]
    fn test_rbac_matrix() {
        assert!(validasi_akses(&Role::Admin, &Aksi::Hapus));
        assert!(validasi_akses(&Role::Admin, &Aksi::Registrasi));
        assert!(validasi_akses(&Role::Admin, &Aksi::KelolaUser));
        assert!(validasi_akses(&Role::Operator, &Aksi::Kontrol));
        assert!(!validasi_akses(&Role::Operator, &Aksi::Hapus));
        assert!(!validasi_akses(&Role::Operator, &Aksi::Registrasi));
        assert!(validasi_akses(&Role::Viewer, &Aksi::Baca));
        assert!(!validasi_akses(&Role::Viewer, &Aksi::Kontrol));
    }

    #[test]
    fn test_basic_auth_and_visibility_pure() {
        // "petani_budi:budi123" dalam Base64 = "cGV0YW5pX2J1ZGk6YnVkaTEyMw=="
        let parsed = parse_basic_auth("Basic cGV0YW5pX2J1ZGk6YnVkaTEyMw==").unwrap();
        assert_eq!(parsed, ("petani_budi".to_string(), "budi123".to_string()));

        assert!(boleh_lihat_perangkat(
            &Role::Operator,
            "petani_budi",
            Some("petani_budi")
        ));
        assert!(!boleh_lihat_perangkat(
            &Role::Operator,
            "petani_budi",
            Some("petani_siti")
        ));
        assert!(boleh_lihat_reading(
            &Role::Viewer,
            "peneliti_rina",
            "petani_siti"
        ));
    }

    #[test]
    fn test_device_ownership_authorization() {
        let plot = PlotMeta {
            plot_id: "PLOT-01".to_string(),
            name: "Petak A".to_string(),
            latitude: -2.2,
            longitude: 113.9,
            area_ha: 1.0,
            plant: "nanas".to_string(),
        };
        let kep = Kepemilikan::new().tetapkan_lengkap_murni("ESP32-01", "petani_budi", plot);

        // Budi (Operator & pemilik) boleh Kontrol ESP32-01
        assert!(otorisasi_aksi_perangkat(
            "petani_budi",
            &Role::Operator,
            &Aksi::Kontrol,
            "ESP32-01",
            &kep
        )
        .is_ok());

        // Andi (Operator tapi BUKAN pemilik ESP32-01) ditolak saat Kontrol ESP32-01
        assert!(otorisasi_aksi_perangkat(
            "petani_andi",
            &Role::Operator,
            &Aksi::Kontrol,
            "ESP32-01",
            &kep
        )
        .is_err());

        // Admin boleh Hapus walaupun pemiliknya petani_budi
        assert!(otorisasi_aksi_perangkat(
            "admin_utama",
            &Role::Admin,
            &Aksi::Hapus,
            "ESP32-01",
            &kep
        )
        .is_ok());
    }
}
