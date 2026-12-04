# m2_gateway

**M2 - Komunikasi IoT, Edge Processing, & User Management (RBAC)**. Milik Kelompok 2.

Trait kontrak yang diimplementasikan / dipakai: `DeviceDirectory`, `ReadingValidator`, `ReadingSink` (dari `soil_contracts`).

## Struktur Folder Modular (`src/`)

```text
src/
├── lib.rs             # Adapter trait soil_contracts (StaticDirectory, Gateway) & re-export Pure Core
├── contracts/
│   ├── mod.rs         # Kontrak bersama: RawReading, SoilReading, PlotMeta, NutrientCategory, QualityFlag
│   └── m1_adapter.rs  # Parser JSON snapshot ESP32 M1, konversi EC µS/cm -> mS/cm, & indeks NPK
├── anomaly/
│   ├── mod.rs         # check_interval (429), determine_quality, should_trigger_buzzer (5V), validate_and_transform
│   ├── classifiers.rs # Klasifikasi 5 sensor (Moisture, Temp, pH, EC, NPK 33.3%/66.6% selaras M1)
│   ├── rules.rs       # Higher-Order Function evaluate_with_rules & aturan gambut
│   └── tests.rs       # Unit test edge processing & snapshot M1
├── retry/
│   ├── mod.rs         # Kebijakan retry, rekursi backoff murni, parse_mqtt_topic, & runner async
│   └── buffer.rs      # Offline buffer imutabel & batching reconnect
├── device/
│   ├── mod.rs         # Re-export device
│   ├── model.rs       # Provisioning Device, token devtok-*, & verifikasi_token
│   └── registrasi.rs  # Registry imutabel (registrasi, ubah interval, hapus)
├── user/
│   ├── mod.rs         # Re-export user & kepemilikan
│   ├── model.rs       # Autentikasi (verifikasi_login) & manajemen user/role imutabel
│   └── kepemilikan.rs # Pemetaan device_id -> username pemilik & PlotMeta
├── rbac/
│   ├── mod.rs         # Re-export RBAC
│   ├── role.rs        # Definisi Role & Aksi
│   └── validasi.rs    # Matriks RBAC, isolasi data per pemilik, & parser Basic/Bearer Auth
└── pipeline/
    ├── mod.rs         # Jantung pipeline murni HTTP/MQTT/M1 & flush_offline_buffer_pure (.fold)
    ├── seed.rs        # Data seed awal demo
    └── tests.rs       # Pengujian end-to-end Pure Core
```

## Menjalankan Tes & Clippy

```bash
cargo test -p m2_gateway
cargo clippy -p m2_gateway --all-targets -- -D warnings
```
