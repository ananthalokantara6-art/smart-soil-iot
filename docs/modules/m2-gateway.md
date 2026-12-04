# Planning Module — Modul 2: IoT Communication, Edge Processing, and User Management

Dokumen ini merangkum seluruh fungsi murni (*Pure Functions*) dan fungsi berefek samping (*Side-Effect Functions*) pada Modul 2 (`m2_gateway`).

## 1. Tabel Fungsi Murni (Pure Core)

| Modul & File | Fungsi | Signature | Konsep FP & Deskripsi |
|--------------|--------|-----------|-----------------------|
| `contracts/m1_adapter` | `ec_us_cm_to_ms_cm` / `npk_index_to_pct` | `fn(f32) -> f32` | **Pure Function**: Mengonversi EC µS/cm -> mS/cm (`/ 1000.0`) dan indeks NPK `0..300` -> `0..100%` dari firmware ESP32 M1. |
| `contracts/m1_adapter` | `parse_m1_snapshot_json` | `fn(&str, &str, &str, &str, u64) -> Result<RawReading, String>` | **Pure Parser**: Mem-parsing JSON `"snapshot"` ESP32 M1 (termasuk menangani sensor `null`/timeout) ke [`RawReading`]. |
| `anomaly/mod` | `check_interval` | `fn(u64, u64, u64) -> bool` | **Pure Function**: Mengecek apakah jadwal sampling perangkat sudah tercapai (`HTTP 429` rate limit). |
| `anomaly/classifiers` | `classify_moisture` / `temperature` / `npk` / `ph` / `ec` | `fn(f32) -> SensorStatus` / `(NutrientCategory, SensorStatus)` | **Pure Function**: Mengklasifikasikan 5 parameter sensor tanah gambut selaras dengan Modul 1 (NPK `<33.3%` TooLittle, `33.3..=66.6%` Ideal, `>66.6%` TooMuch). |
| `anomaly/rules` | `evaluate_with_rules` | `fn(&RawReading, &[RuleFn]) -> Vec<String>` | **Higher-Order Function**: Menerima slice fungsi aturan (`RuleFn`) dan mengevaluasinya dengan `filter_map`. |
| `anomaly/mod` | `should_trigger_buzzer` | `fn(QualityFlag) -> bool` | **Pure Predicate**: Mengaktifkan sinyal alarm buzzer 5V jika kualitas pembacaan sensor `Bad`. |
| `anomaly/mod` | `validate_and_transform` | `fn(&RawReading, &PlotMeta) -> Result<SoilReading, String>` | **Function Composition (`.and_then`)**: Memvalidasi data mentah lalu mentransformasikannya menjadi `SoilReading` untuk Modul 3. |
| `retry/mod` | `should_retry` | `fn(Option<u16>) -> bool` | **Pure Pattern Matching**: Menentukan apakah kode HTTP perlu dicoba ulang. |
| `retry/mod` | `hitung_backoff_ms` | `fn(u32, u64) -> u64` | **Pure Recursion**: Menghitung jeda waktu *exponential backoff* secara rekursif (500ms -> 1000ms -> 2000ms). |
| `retry/mod` | `rencanakan_jadwal_retry` | `fn(u32, u64) -> Vec<u64>` | **HOF + Rekursi**: Menyusun daftar jadwal tunggu retry secara deklaratif. |
| `retry/mod` | `parse_mqtt_topic` | `fn(&str) -> Result<String, String>` | **Pure Parser**: Memvalidasi dan mengekstrak `device_id` dari topik MQTT `smart-soil/v1/{device_id}/telemetry`. |
| `retry/buffer` | `enqueue_after_retry_exhausted` | `fn(&[BufferedItem], RawReading, &str, u32, u64) -> Vec<BufferedItem>` | **Immutability**: Menambahkan pembacaan ke antrean offline setelah percobaan retry habis tanpa mengubah slice asli. |
| `retry/buffer` | `take_reconnect_batch` | `fn(&[BufferedItem], usize) -> (Vec<BufferedItem>, Vec<BufferedItem>)` | **Immutability**: Memisahkan batch antrean offline yang siap di-upload saat koneksi pulih. |
| `device/model` | `Device::provision` | `fn(&str, &str, &str, u64) -> Result<Device, String>` | **Pure Provisioning**: Mendaftarkan perangkat baru beserta konfigurasi interval awal dan `device_token` unik. |
| `device/model` | `buat_token_perangkat_murni` | `fn(&str) -> String` | **Pure Function**: Menghasilkan token identifikasi perangkat deterministik (`devtok-*`). |
| `device/registrasi` | `Registry::registrasi_murni` / `ubah_interval_murni` / `hapus_murni` | `fn(&self, ...) -> Result<Registry, String>` | **Immutability & HOF**: Menghasilkan `Registry` baru menggunakan `.map()`, `.filter()`, dan `.chain()` tanpa mutasi `&mut`. |
| `user/model` | `verifikasi_login` | `fn(&[User], &str, &str) -> Result<&User, String>` | **Pure Authentication**: Memverifikasi kredensial username dan password pengguna. |
| `user/model` | `tambah_user_murni` / `ubah_role_murni` / `hapus_user_murni` | `fn(&[User], ...) -> Result<Vec<User>, String>` | **Immutability & HOF**: Mengelola akun pengguna dan peran RBAC tanpa mengubah state lama. |
| `user/kepemilikan` | `Kepemilikan::tetapkan_lengkap_murni` / `ubah_pemilik_murni` | `fn(&self, ...) -> ...` | **Immutability**: Memetakan dan memindahkan kepemilikan `device_id` ke `username` dan `PlotMeta`. |
| `rbac/validasi` | `validasi_akses` | `fn(&Role, &Aksi) -> bool` | **Pure Pattern Matching**: Matriks RBAC (`Admin`, `Operator`, `Viewer` terhadap `Baca`, `Kontrol`, `Hapus`, `Registrasi`, `KelolaUser`). |
| `rbac/validasi` | `boleh_lihat_perangkat` / `boleh_lihat_reading` | `fn(&Role, &str, ...) -> bool` | **Pure Predicate (Data Isolation)**: Memastikan `Operator` (Petani) hanya melihat perangkat dan pembacaan lahan miliknya sendiri. |
| `rbac/validasi` | `parse_basic_auth` / `parse_bearer_token` | `fn(&str) -> Option<...>` | **Pure Parser**: Mengekstrak kredensial dari header HTTP `Authorization: Basic` dan `Bearer`. |
| `rbac/validasi` | `otorisasi_aksi_perangkat` | `fn(&str, &Role, &Aksi, &str, &Kepemilikan) -> Result<String, String>` | **Pure Composition**: Menggabungkan validasi RBAC dengan verifikasi kepemilikan perangkat. |
| `pipeline/mod` | `process_sensor_event_with_protocol_pure` / `process_m1_snapshot_pure` | `fn(&GatewaySnapshot, ...) -> (GatewaySnapshot, PipelineOutcome)` | **Pure State Transition**: Menjalankan seluruh alur Modul 2 (HTTP, MQTT, & snapshot JSON ESP32 M1) tanpa efek samping. |
| `pipeline/mod` | `flush_offline_buffer_pure` | `fn(&GatewaySnapshot) -> (GatewaySnapshot, Vec<PipelineOutcome>)` | **Higher-Order Fold**: Mengirimkan seluruh isi *Offline Buffer* menggunakan `.fold()` saat kembali *Online*. |

## 2. Matriks Hak Akses (RBAC) & Isolasi Data

| Role | Baca Data | Kontrol (Ubah Interval Sampling) | Provisioning / Hapus Perangkat | Kelola Pengguna & Peran |
|------|-----------|----------------------------------|--------------------------------|-------------------------|
| **Admin** | ✅ Semua Alat & Petak | ✅ Semua Alat | ✅ Semua Alat | ✅ Diizinkan |
| **Operator (Petani)** | ✅ Hanya Alat & Petak Miliknya Sendiri | ✅ Hanya Alat Miliknya Sendiri | ❌ Ditolak | ❌ Ditolak |
| **Viewer (Peneliti)** | ✅ Semua Alat & Petak (Read-Only) | ❌ Ditolak | ❌ Ditolak | ❌ Ditolak |
