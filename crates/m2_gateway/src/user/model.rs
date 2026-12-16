// ============================================================================
// FILE: src/user/model.rs
// STATUS: 100% PURE FUNCTIONS & IMMUTABLE DATA STRUCTURES (Tanpa `mut`, Early Return)
// FITUR : Registrasi Mandiri, Validasi Password Kuat, Lupa Password, & Manajemen Peran
// ============================================================================

use super::Kepemilikan;
use crate::rbac::Role;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Struktur Pengguna Sistem Smart Soil IoT.
/// Field `password` memakai `skip_serializing` agar tidak pernah bocor ke JSON response API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct User {
    #[serde(default)]
    pub id: String,
    pub username: String,
    #[serde(default)]
    pub email: String,
    pub role: Role,
    pub perangkat: Vec<String>,
    #[serde(default, skip_serializing)]
    pub password: Option<String>,
}

/// Fungsi murni deterministik: Membentuk ID unik pengguna (`usr-<slug>`) tanpa mutasi.
pub fn buat_id_user_murni(username: &str) -> String {
    let slug: String = username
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
    format!("usr-{slug}")
}

/// Fungsi murni: Validasi format dasar alamat email.
fn validasi_email_murni(email: &str) -> Result<String, String> {
    let clean = email.trim().to_lowercase();
    let Some((lokal, domain)) = clean.split_once('@') else {
        return Err("Format email tidak valid (harus memuat '@')".to_string());
    };
    if lokal.is_empty() || !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.')
    {
        return Err("Format domain email tidak valid".to_string());
    }
    Ok(clean)
}

/// Fungsi murni: Validasi syarat password akun baru / reset password:
/// minimal 8 karakter, memuat minimal 1 huruf besar (A-Z), dan minimal 1 angka (0-9).
pub fn validasi_password_kuat_murni(password: &str) -> Result<String, String> {
    let clean = password.trim();
    if clean.chars().count() < 8 {
        return Err("Password minimal 8 karakter".to_string());
    }
    if !clean.chars().any(|c| c.is_ascii_uppercase()) {
        return Err("Password harus mengandung minimal 1 huruf besar".to_string());
    }
    if !clean.chars().any(|c| c.is_ascii_digit()) {
        return Err("Password harus mengandung minimal 1 angka".to_string());
    }
    Ok(clean.to_string())
}

/// Fungsi murni: Menentukan role yang diizinkan saat pendaftaran mandiri (Self-Register).
/// Menolak keras percobaan mendaftar sebagai `Admin` dari halaman publik.
fn tentukan_role_register_mandiri(requested_role: Option<&str>) -> Result<Role, String> {
    let Some(raw) = requested_role.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(Role::Operator);
    };
    let Some(parsed) = Role::from_str_role(raw) else {
        return Err(format!(
            "Peran '{raw}' tidak dikenali (pilih Petani atau Peneliti)"
        ));
    };
    if parsed == Role::Admin {
        return Err(
            "Akses ditolak: Pendaftaran mandiri tidak diizinkan memilih peran Admin".to_string(),
        );
    }
    Ok(parsed)
}

impl User {
    /// Fungsi murni: Membuat pengguna baru lengkap dengan ID deterministik dan email default.
    pub fn new(username: &str, role: Role) -> Self {
        let clean = username.trim();
        let email_local: String = clean
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '.'
                }
            })
            .collect();
        let clean_local = email_local.trim_matches('.');
        let fallback_local = if clean_local.is_empty() {
            "user"
        } else {
            clean_local
        };
        Self {
            id: buat_id_user_murni(clean),
            username: clean.to_string(),
            email: format!("{fallback_local}@smartsoil.id"),
            role,
            perangkat: Vec::new(),
            password: None,
        }
    }

    /// Fungsi murni & Immutable: Menetapkan alamat email pengguna.
    pub fn with_email(self, email: &str) -> Self {
        Self {
            email: email.trim().to_lowercase(),
            ..self
        }
    }

    /// Fungsi murni & Immutable: Menetapkan password (otomatis di-hash SHA-256) untuk autentikasi backend.
    pub fn with_password(self, password: &str) -> Self {
        Self {
            password: Some(hash_password_murni(password)),
            ..self
        }
    }

    /// Fungsi murni & Immutable: Menghasilkan `User` baru dengan peran (`Role`) yang diperbarui.
    pub fn with_role(&self, role_baru: Role) -> Self {
        Self {
            role: role_baru,
            ..self.clone()
        }
    }

    /// Fungsi murni & Immutable: Menambahkan perangkat ke daftar milik user menggunakan `.chain()`.
    pub fn tambah_perangkat_murni(&self, device_id: &str) -> Self {
        if self.memiliki(device_id) {
            return self.clone();
        }
        let perangkat_baru = self
            .perangkat
            .iter()
            .cloned()
            .chain(std::iter::once(device_id.to_string()))
            .collect();
        Self {
            perangkat: perangkat_baru,
            ..self.clone()
        }
    }

    /// Fungsi murni: Mengecek apakah user memiliki perangkat tertentu.
    pub fn memiliki(&self, device_id: &str) -> bool {
        self.perangkat.iter().any(|id| id == device_id)
    }
}

/// Fungsi murni: Hash password deterministik SHA-256 (`sha256:<hex>`) tanpa crate eksternal.
/// Idempoten jika string sudah berawalan `sha256:` (misal saat rehydrate dari database).
pub fn hash_password_murni(password: &str) -> String {
    if password.starts_with("sha256:") {
        return password.to_string();
    }
    let salted = format!("smartsoil-m2-v1:{password}");
    format!("sha256:{}", sha256_hex_murni(salted.as_bytes()))
}

fn sha256_hex_murni(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let bit_len = (data.len() as u64) * 8;
    let rem = (data.len() + 1) % 64;
    let pad_zeros = if rem <= 56 { 56 - rem } else { 120 - rem };
    let padded: Vec<u8> = data
        .iter()
        .copied()
        .chain(std::iter::once(0x80))
        .chain(std::iter::repeat_n(0u8, pad_zeros))
        .chain(bit_len.to_be_bytes())
        .collect();

    let init_h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let final_h = padded.as_chunks::<64>().0.iter().fold(init_h, |h, chunk| {
        let w: Vec<u32> = (0..64).fold(Vec::with_capacity(64), |acc, i| {
            let next_word = if i < 16 {
                u32::from_be_bytes([
                    chunk[i * 4],
                    chunk[i * 4 + 1],
                    chunk[i * 4 + 2],
                    chunk[i * 4 + 3],
                ])
            } else {
                let s0 =
                    acc[i - 15].rotate_right(7) ^ acc[i - 15].rotate_right(18) ^ (acc[i - 15] >> 3);
                let s1 =
                    acc[i - 2].rotate_right(17) ^ acc[i - 2].rotate_right(19) ^ (acc[i - 2] >> 10);
                acc[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(acc[i - 7])
                    .wrapping_add(s1)
            };
            acc.into_iter().chain(std::iter::once(next_word)).collect()
        });

        let [a, b, c, d, e, f, g, hh] = (0..64).fold(h, |[a, b, c, d, e, f, g, hh], i| {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            [
                temp1.wrapping_add(temp2),
                a,
                b,
                c,
                d.wrapping_add(temp1),
                e,
                f,
                g,
            ]
        });

        [
            h[0].wrapping_add(a),
            h[1].wrapping_add(b),
            h[2].wrapping_add(c),
            h[3].wrapping_add(d),
            h[4].wrapping_add(e),
            h[5].wrapping_add(f),
            h[6].wrapping_add(g),
            h[7].wrapping_add(hh),
        ]
    });

    final_h.iter().map(|word| format!("{word:08x}")).collect()
}

/// Autentikasi (*Authentication*): Memverifikasi username (case-insensitive) & password secara fungsional murni.
pub fn verifikasi_login<'a>(
    users: &'a [User],
    username: &str,
    password: &str,
) -> Result<&'a User, String> {
    let clean_user = username.trim();
    let user = users
        .iter()
        .find(|u| u.username.eq_ignore_ascii_case(clean_user))
        .ok_or_else(|| "Username atau password salah".to_string())?;

    let expected_hash = hash_password_murni(password);
    match user.password.as_deref() {
        Some(saved) if saved.starts_with("sha256:") && saved == expected_hash => Ok(user),
        Some(saved) if !saved.starts_with("sha256:") && saved == password => Ok(user),
        _ => Err("Username atau password salah".to_string()),
    }
}

/// Registrasi Mandiri (*Self-Registration*):
/// Mengizinkan Petani (`Operator`) atau Peneliti (`Viewer`) membuat akun sendiri dengan aman:
/// - Username bebas (boleh memakai spasi atau huruf biasa tanpa garis bawah).
/// - Password wajib minimal 8 karakter, ada huruf besar, dan ada angka.
/// - Dilarang memilih role `Admin`.
pub fn register_mandiri_murni(
    users: &[User],
    username: &str,
    email: &str,
    password: &str,
    requested_role: Option<&str>,
) -> Result<Vec<User>, String> {
    let clean_name = username.trim();
    if clean_name.is_empty() {
        return Err("Username tidak boleh kosong".to_string());
    }
    let clean_email = validasi_email_murni(email)?;
    let valid_pass = validasi_password_kuat_murni(password)?;
    let role = tentukan_role_register_mandiri(requested_role)?;

    if users
        .iter()
        .any(|u| u.username.eq_ignore_ascii_case(clean_name))
    {
        return Err(format!("Username '{clean_name}' sudah terdaftar"));
    }
    if users
        .iter()
        .any(|u| !u.email.is_empty() && u.email.eq_ignore_ascii_case(&clean_email))
    {
        return Err(format!("Email '{clean_email}' sudah terdaftar"));
    }

    let user_baru = User::new(clean_name, role)
        .with_email(&clean_email)
        .with_password(&valid_pass);

    Ok(users
        .iter()
        .cloned()
        .chain(std::iter::once(user_baru))
        .collect())
}

/// Lupa Password (*Reset Password* tanpa OTP):
/// Memverifikasi kecocokan `username` + `email` yang terdaftar, lalu memperbarui password secara imutabel.
pub fn reset_password_murni(
    users: &[User],
    username: &str,
    email: &str,
    new_password: &str,
) -> Result<Vec<User>, String> {
    let clean_name = username.trim();
    if clean_name.is_empty() {
        return Err("Username wajib diisi".to_string());
    }
    let clean_email = validasi_email_murni(email)?;
    let valid_pass = validasi_password_kuat_murni(new_password)?;

    let matched = users.iter().any(|u| {
        u.username.eq_ignore_ascii_case(clean_name)
            && !u.email.is_empty()
            && u.email.eq_ignore_ascii_case(&clean_email)
    });
    if !matched {
        return Err("Username dan email tidak cocok dengan akun mana pun".to_string());
    }

    let next_users = users
        .iter()
        .map(|u| {
            if u.username.eq_ignore_ascii_case(clean_name) {
                u.clone().with_password(&valid_pass)
            } else {
                u.clone()
            }
        })
        .collect();

    Ok(next_users)
}

/// Manajemen User oleh Admin: Menambahkan pengguna baru dengan validasi password yang sama.
pub fn tambah_user_dengan_email_murni(
    users: &[User],
    username: &str,
    email: Option<&str>,
    password: &str,
    role: Role,
) -> Result<Vec<User>, String> {
    let clean_name = username.trim();
    if clean_name.is_empty() {
        return Err("Username tidak boleh kosong".to_string());
    }
    let valid_pass = validasi_password_kuat_murni(password)?;
    if users
        .iter()
        .any(|u| u.username.eq_ignore_ascii_case(clean_name))
    {
        return Err(format!("Username '{clean_name}' sudah terdaftar"));
    }

    let default_user = User::new(clean_name, role.clone());
    let resolved_email = match email.map(str::trim).filter(|e| !e.is_empty()) {
        Some(raw_email) => validasi_email_murni(raw_email)?,
        None => default_user.email.clone(),
    };

    if users
        .iter()
        .any(|u| !u.email.is_empty() && u.email.eq_ignore_ascii_case(&resolved_email))
    {
        return Err(format!("Email '{resolved_email}' sudah terdaftar"));
    }

    let user_baru = default_user
        .with_email(&resolved_email)
        .with_password(&valid_pass);

    Ok(users
        .iter()
        .cloned()
        .chain(std::iter::once(user_baru))
        .collect())
}

/// Manajemen User oleh Admin (kompatibel): Menambahkan user baru secara immutable menggunakan `.chain()`.
pub fn tambah_user_murni(
    users: &[User],
    username: &str,
    password: &str,
    role: Role,
) -> Result<Vec<User>, String> {
    tambah_user_dengan_email_murni(users, username, None, password, role)
}

/// Mengubah role user secara immutable menggunakan `.map()`, serta mencegah
/// penghapusan Admin terakhir agar sistem tidak terkunci.
pub fn ubah_role_murni(
    users: &[User],
    target_username: &str,
    role_baru: Role,
) -> Result<Vec<User>, String> {
    let target = users
        .iter()
        .find(|u| u.username.eq_ignore_ascii_case(target_username))
        .ok_or_else(|| format!("Pengguna '{target_username}' tidak ditemukan"))?;

    let jumlah_admin = users.iter().filter(|u| u.role == Role::Admin).count();
    if target.role == Role::Admin && role_baru != Role::Admin && jumlah_admin <= 1 {
        return Err("Tidak dapat mengubah peran satu-satunya Admin utama".to_string());
    }

    let next_users = users
        .iter()
        .map(|u| {
            if u.username.eq_ignore_ascii_case(target_username) {
                u.with_role(role_baru.clone())
            } else {
                u.clone()
            }
        })
        .collect();

    Ok(next_users)
}

/// Menghapus pengguna secara immutable menggunakan `.filter()`.
pub fn hapus_user_murni(users: &[User], target_username: &str) -> Result<Vec<User>, String> {
    let target = users
        .iter()
        .find(|u| u.username.eq_ignore_ascii_case(target_username))
        .ok_or_else(|| format!("Pengguna '{target_username}' tidak ditemukan"))?;

    let jumlah_admin = users.iter().filter(|u| u.role == Role::Admin).count();
    if target.role == Role::Admin && jumlah_admin <= 1 {
        return Err("Tidak dapat menghapus satu-satunya Admin utama".to_string());
    }

    Ok(users
        .iter()
        .filter(|u| !u.username.eq_ignore_ascii_case(target_username))
        .cloned()
        .collect())
}

/// Fungsi murni (HOF tanpa `mut`): Menyinkronkan daftar `perangkat` terurut pada setiap `User`
/// menggunakan `BTreeSet` berdasarkan pemetaan `Kepemilikan`.
pub fn sinkron_perangkat_user_murni(users: &[User], kepemilikan: &Kepemilikan) -> Vec<User> {
    users
        .iter()
        .map(|u| {
            let milik_terurut: Vec<String> = kepemilikan
                .perangkat_milik(&u.username)
                .into_iter()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            User {
                perangkat: milik_terurut,
                ..u.clone()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_authentication_and_role_management_pure() {
        let u_admin = User::new("admin_utama", Role::Admin)
            .with_email("admin@smartsoil.id")
            .with_password("admin123");
        let users0 = vec![u_admin];

        assert!(ubah_role_murni(&users0, "admin_utama", Role::Viewer).is_err());

        // Password lemah (tanpa huruf besar / kurang dari 8 karakter) ditolak
        assert!(register_mandiri_murni(
            &users0,
            "Rahmat",
            "rahmat@desa.id",
            "rahmat12",
            Some("Operator")
        )
        .is_err());

        // Username bebas tanpa '_' + password kuat (8+ karakter, huruf besar, angka) berhasil
        let users1 = register_mandiri_murni(
            &users0,
            "Rahmat Hidayat",
            "rahmat@desa.id",
            "Rahmat123",
            Some("Peneliti"),
        )
        .unwrap();
        assert_eq!(users1.len(), 2);
        let registered = verifikasi_login(&users1, "Rahmat Hidayat", "Rahmat123").unwrap();
        assert_eq!(registered.id, "usr-rahmat-hidayat");
        assert_eq!(registered.role, Role::Viewer);
        assert!(registered.perangkat.is_empty());

        // Lupa password dengan username + email cocok berhasil
        let users_reset =
            reset_password_murni(&users1, "Rahmat Hidayat", "rahmat@desa.id", "Baru9876").unwrap();
        assert!(verifikasi_login(&users_reset, "Rahmat Hidayat", "Baru9876").is_ok());
        assert!(
            reset_password_murni(&users_reset, "Rahmat Hidayat", "salah@desa.id", "Baru9876")
                .is_err()
        );

        // Percobaan daftar sebagai Admin ditolak
        assert!(register_mandiri_murni(
            &users_reset,
            "penyusup",
            "hacker@jahat.com",
            "Hack1234",
            Some("Admin")
        )
        .is_err());

        let users2 = ubah_role_murni(&users_reset, "Rahmat Hidayat", Role::Operator).unwrap();
        assert_eq!(users2[1].role, Role::Operator);

        let users3 = hapus_user_murni(&users2, "Rahmat Hidayat").unwrap();
        assert_eq!(users3.len(), 1);
    }
}
