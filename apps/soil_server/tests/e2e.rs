//! E2E-01: sensor -> M2/M1 -> M3 -> M4 -> M5, dengan M4 dan M5 dipasang lewat M6.

use chrono::{Duration, Utc};
use soil_contracts::{
    AlertLevel, ContractError, DeviceId, GrowthStage, PlantId, PlotId, Priority, RawReading, UserId,
};
use soil_server::App;

fn raw(device: DeviceId, ts: chrono::DateTime<Utc>, moisture: f32) -> RawReading {
    RawReading {
        device_id: device,
        ts,
        moisture_raw: moisture,
        temperature_raw: 27.0,
        npk_raw: 50.0,
        ph_raw: 4.0,
        ec_raw: 0.5,
    }
}

async fn feed(app: &App, device: DeviceId, moisture: f32, count: i64) -> chrono::DateTime<Utc> {
    let start = Utc::now() - Duration::minutes(count);
    for i in 0..count {
        app.ingest(raw(device, start + Duration::minutes(i), moisture))
            .await
            .unwrap();
    }
    start
}

#[tokio::test]
async fn waterlogged_plot_gets_drainage_recommendation_and_alert() {
    let (device, plot) = (DeviceId::new(), PlotId::new());
    let app = App::new(device, UserId::new(), plot).unwrap();
    let start = feed(&app, device, 93.0, 30).await;

    let (analysis, rec) = app
        .assess(
            &PlantId::new("nanas"),
            GrowthStage::Vegetative,
            start,
            Utc::now(),
        )
        .await
        .unwrap();

    assert_eq!(analysis.sample_count, 30);
    assert!(rec.action.contains("drainase"));
    assert!(rec.priority >= Priority::Normal);
    assert!(!rec.fired_rules.is_empty());
    assert_eq!(rec.provenance.source, "m5.basic_rules");
    assert_eq!(analysis.provenance.source, "m4.threshold_risk");

    let alerts = app.platform.alerts_for(&plot).unwrap();
    assert!(!alerts.is_empty());
    assert!(alerts.iter().any(|a| a.level >= AlertLevel::Warning));
}

#[tokio::test]
async fn healthy_plot_has_no_alert() {
    let (device, plot) = (DeviceId::new(), PlotId::new());
    let app = App::new(device, UserId::new(), plot).unwrap();
    let start = feed(&app, device, 60.0, 30).await;

    let (_, rec) = app
        .assess(
            &PlantId::new("nanas"),
            GrowthStage::Fruiting,
            start,
            Utc::now(),
        )
        .await
        .unwrap();

    assert_eq!(rec.priority, Priority::Low);
    assert!(app.platform.alerts_for(&plot).unwrap().is_empty());
}

#[tokio::test]
async fn unknown_device_is_rejected_end_to_end() {
    let (device, plot) = (DeviceId::new(), PlotId::new());
    let app = App::new(device, UserId::new(), plot).unwrap();

    let err = app
        .ingest(raw(DeviceId::new(), Utc::now(), 60.0))
        .await
        .unwrap_err();
    assert!(matches!(err, ContractError::Unauthorized));
}

#[tokio::test]
async fn disabling_the_analyzer_plugin_stops_assessment() {
    let (device, plot) = (DeviceId::new(), PlotId::new());
    let mut app = App::new(device, UserId::new(), plot).unwrap();
    let start = feed(&app, device, 60.0, 5).await;

    app.registry
        .set_enabled("m4.threshold_risk", false)
        .unwrap();
    let err = app
        .assess(
            &PlantId::new("nanas"),
            GrowthStage::Vegetative,
            start,
            Utc::now(),
        )
        .await
        .unwrap_err();
    assert!(matches!(err, ContractError::Plugin(_)));
}

#[tokio::test]
async fn unified_web_server_has_zero_dummy_data_and_connects_m2_auth_to_m3() {
    use std::sync::Arc;

    use m2_gateway::m3_forwarder::M3Forwarder;
    use m3_platform::OrmPlatform;
    use soil_server::unified_server::build_unified_router;

    let platform = Arc::new(OrmPlatform::open_in_memory().await.unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let forwarder = M3Forwarder::from_base_url(&format!("http://{addr}"), None).ok();
    let (router, m2_state) = build_unified_router(platform.clone(), forwarder).await;

    // Pastikan database dimulai bersih: 1 perangkat fisik terdaftar (esp32-gambut-01), 0 pembacaan sensor dummy!
    let initial_devs = platform.list_devices().await.unwrap();
    assert_eq!(initial_devs.len(), 1);
    assert_eq!(
        initial_devs[0].external_id.as_deref(),
        Some("esp32-gambut-01")
    );
    let latest_initial = platform
        .latest_usable_for_device(&initial_devs[0].device_id)
        .await
        .unwrap();
    assert!(latest_initial.is_none());
    assert!(m2_state.snapshot.lock().unwrap().m3_sink_records.is_empty());

    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });

    // Kirim 1 snapshot ESP32 M1 ke server terpadu -> harus masuk ke M2 dan diteruskan ke OrmPlatform M3
    let snap_json = r#"{"type":"snapshot","cycle":1,"soil_moisture":{"status":"ok","raw":1410,"pct":65.0},"temperature":{"status":"ok","c":27.25},"npk":{"status":"ok","category_code":2,"category":"ideal","npk_pct":50.0},"ph":{"status":"ok","raw_12bit":1500,"adc_10bit":375,"value":4.0},"tds_ec":{"status":"ok","raw_12bit":900,"voltage":0.832,"ec_ms_cm":0.512,"tds_ppm":256.0,"temp_compensated":true}}"#;
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("x-device-id", "esp32-gambut-01".parse().unwrap());
    let resp = m2_gateway::http::post_m1_snapshot_handler(
        axum::extract::State(m2_state.clone()),
        headers,
        axum::Json(serde_json::from_str(snap_json).unwrap()),
    )
    .await;
    assert_eq!(resp.status(), axum::http::StatusCode::OK);

    let stored = platform
        .latest_usable_for_device(&initial_devs[0].device_id)
        .await
        .unwrap();
    assert!(stored.is_some());
    assert!((stored.unwrap().moisture_pct - 65.0).abs() < 1e-4);

    // Login sebagai admin_utama lewat handler RBAC M2 & tambah perangkat baru untuk petani_siti -> otomatis tersinkron ke OrmPlatform M3!
    let login_resp = axum::response::IntoResponse::into_response(
        m2_gateway::http_rbac::login_handler(
            axum::extract::State(m2_state.clone()),
            axum::Json(m2_gateway::http_rbac::LoginPayload {
                username: "admin_utama".to_string(),
                password: "admin123".to_string(),
            }),
        )
        .await,
    );
    assert_eq!(login_resp.status(), axum::http::StatusCode::OK);
    let login_bytes = axum::body::to_bytes(login_resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let login_body: m2_gateway::http_rbac::LoginResponse =
        serde_json::from_slice(&login_bytes).unwrap();
    let token = login_body.token.unwrap();

    let mut admin_hdr = axum::http::HeaderMap::new();
    admin_hdr.insert("Authorization", format!("Bearer {token}").parse().unwrap());
    let add_dev_resp = m2_gateway::http_rbac::register_device_handler(
        axum::extract::State(m2_state),
        admin_hdr,
        axum::Json(m2_gateway::http_rbac::RegisterDevicePayload {
            device_id: "esp32-gambut-02".to_string(),
            nama: "Alat Siti Blok B".to_string(),
            tipe: "ESP32 + Wi-Fi HTTP".to_string(),
            initial_interval_sec: Some(15),
            owner_username: "petani_siti".to_string(),
            plot_meta: m2_gateway::contracts::PlotMeta {
                plot_id: "PLOT-KALTENG-02".to_string(),
                name: "Lahan Siti Blok B".to_string(),
                latitude: -2.21,
                longitude: 113.92,
                area_ha: 1.4,
                plant: "padi".to_string(),
            },
        }),
    )
    .await;
    assert_eq!(add_dev_resp.status(), axum::http::StatusCode::CREATED);

    let after_devs = platform.list_devices().await.unwrap();
    assert_eq!(after_devs.len(), 2);
    assert!(after_devs
        .iter()
        .any(|d| d.external_id.as_deref() == Some("esp32-gambut-02")));
}

#[tokio::test]
async fn m2_all_write_paths_offline_buffer_and_rehydrate_survive_restart() {
    use std::sync::Arc;

    use m2_gateway::m3_forwarder::M3Forwarder;
    use m3_platform::OrmPlatform;
    use soil_server::unified_server::build_unified_router;

    let platform = Arc::new(OrmPlatform::open_in_memory().await.unwrap());

    // === SESI SERVER 1 ===
    let saved_admin_token = {
        // Forwarder sengaja diarahkan ke port mati (127.0.0.1:9) untuk menguji offline_buffer di DB
        let mut dead_fwd = M3Forwarder::from_base_url("http://127.0.0.1:9", None).unwrap();
        dead_fwd.max_attempts = 1;
        dead_fwd.timeout_ms = 100;
        let (_router1, state1) = build_unified_router(platform.clone(), Some(dead_fwd)).await;

        // 1. Register mandiri (dengan huruf besar + email asli) -> password di-hash SHA-256 & email utuh
        let reg_resp = axum::response::IntoResponse::into_response(
            m2_gateway::http_rbac::register_handler(
                axum::extract::State(state1.clone()),
                axum::Json(m2_gateway::http_rbac::RegisterUserPayload {
                    username: "BudiSantoso".to_string(),
                    email: "budi.asli@gambut.id".to_string(),
                    password: "PasswordKuat1".to_string(),
                    role: Some("Petani".to_string()),
                }),
            )
            .await,
        );
        assert_eq!(reg_resp.status(), axum::http::StatusCode::CREATED);

        let db_budi = platform.get_user("budisantoso").await.unwrap().unwrap();
        assert_eq!(db_budi.email, "budi.asli@gambut.id");
        assert!(db_budi.password_hash.starts_with("sha256:"));
        assert_ne!(db_budi.password_hash, "PasswordKuat1");

        // 2. Login Admin -> token UUID acak (bukan sess-1-admin_utama)
        let login_resp = axum::response::IntoResponse::into_response(
            m2_gateway::http_rbac::login_handler(
                axum::extract::State(state1.clone()),
                axum::Json(m2_gateway::http_rbac::LoginPayload {
                    username: "admin_utama".to_string(),
                    password: "admin123".to_string(),
                }),
            )
            .await,
        );
        let login_bytes = axum::body::to_bytes(login_resp.into_body(), usize::MAX)
            .await
            .unwrap();
        let login_body: m2_gateway::http_rbac::LoginResponse =
            serde_json::from_slice(&login_bytes).unwrap();
        let token = login_body.token.unwrap();
        assert!(!token.contains("admin_utama"));

        let mut admin_hdr = axum::http::HeaderMap::new();
        admin_hdr.insert("Authorization", format!("Bearer {token}").parse().unwrap());

        // 3. add_user_handler, update_user_role_handler, forgot_password_handler, delete_user_handler
        let add_u = m2_gateway::http_rbac::add_user_handler(
            axum::extract::State(state1.clone()),
            admin_hdr.clone(),
            axum::Json(m2_gateway::http_rbac::AddUserPayload {
                username: "PenelitiSementara".to_string(),
                email: Some("sementara@kampus.ac.id".to_string()),
                password: "Sementara123".to_string(),
                role: "Viewer".to_string(),
            }),
        )
        .await;
        assert_eq!(add_u.status(), axum::http::StatusCode::CREATED);
        assert!(platform
            .get_user("penelitisementara")
            .await
            .unwrap()
            .is_some());

        let del_u = m2_gateway::http_rbac::delete_user_handler(
            axum::extract::State(state1.clone()),
            admin_hdr.clone(),
            axum::Json(m2_gateway::http_rbac::DeleteUserPayload {
                username: "PenelitiSementara".to_string(),
            }),
        )
        .await;
        assert_eq!(del_u.status(), axum::http::StatusCode::OK);
        assert!(platform
            .get_user("penelitisementara")
            .await
            .unwrap()
            .is_none());

        let role_u = m2_gateway::http_rbac::update_user_role_handler(
            axum::extract::State(state1.clone()),
            admin_hdr.clone(),
            axum::Json(m2_gateway::http_rbac::UpdateUserRolePayload {
                username: "BudiSantoso".to_string(),
                new_role: "Viewer".to_string(),
            }),
        )
        .await;
        assert_eq!(role_u.status(), axum::http::StatusCode::OK);

        let reset_pw = axum::response::IntoResponse::into_response(
            m2_gateway::http_rbac::forgot_password_handler(
                axum::extract::State(state1.clone()),
                axum::Json(m2_gateway::http_rbac::ForgotPasswordPayload {
                    username: "BudiSantoso".to_string(),
                    email: "budi.asli@gambut.id".to_string(),
                    new_password: "PasswordBaru99".to_string(),
                }),
            )
            .await,
        );
        assert_eq!(reset_pw.status(), axum::http::StatusCode::OK);

        // 4. Ubah password seed user (petani_siti) untuk menguji DB menimpa seed saat restart
        let reset_seed = axum::response::IntoResponse::into_response(
            m2_gateway::http_rbac::forgot_password_handler(
                axum::extract::State(state1.clone()),
                axum::Json(m2_gateway::http_rbac::ForgotPasswordPayload {
                    username: "petani_siti".to_string(),
                    email: "petani.siti@smartsoil.id".to_string(),
                    new_password: "SitiBaru88".to_string(),
                }),
            )
            .await,
        );
        assert_eq!(reset_seed.status(), axum::http::StatusCode::OK);

        // 5. Register device baru, ubah interval & pemilik, tambah device sementara lalu hapus
        let reg_dev = m2_gateway::http_rbac::register_device_handler(
            axum::extract::State(state1.clone()),
            admin_hdr.clone(),
            axum::Json(m2_gateway::http_rbac::RegisterDevicePayload {
                device_id: "esp32-gambut-baru".to_string(),
                nama: "Node Baru Kalteng".to_string(),
                tipe: "ESP32".to_string(),
                initial_interval_sec: Some(30),
                owner_username: "BudiSantoso".to_string(),
                plot_meta: m2_gateway::contracts::PlotMeta {
                    plot_id: "PLOT-BARU-01".to_string(),
                    name: "Petak Baru".to_string(),
                    latitude: -2.2,
                    longitude: 113.9,
                    area_ha: 2.0,
                    plant: "nanas".to_string(),
                },
            }),
        )
        .await;
        assert_eq!(reg_dev.status(), axum::http::StatusCode::CREATED);

        let upd_int = m2_gateway::http_rbac::update_interval_handler(
            axum::extract::State(state1.clone()),
            admin_hdr.clone(),
            axum::Json(m2_gateway::http_rbac::UpdateIntervalPayload {
                device_id: "esp32-gambut-01".to_string(),
                interval_sec: 45,
            }),
        )
        .await;
        assert_eq!(upd_int.status(), axum::http::StatusCode::OK);

        let reg_temp_dev = m2_gateway::http_rbac::register_device_handler(
            axum::extract::State(state1.clone()),
            admin_hdr.clone(),
            axum::Json(m2_gateway::http_rbac::RegisterDevicePayload {
                device_id: "esp32-hapus".to_string(),
                nama: "Node Hapus".to_string(),
                tipe: "ESP32".to_string(),
                initial_interval_sec: Some(20),
                owner_username: "petani_budi".to_string(),
                plot_meta: m2_gateway::contracts::PlotMeta {
                    plot_id: "PLOT-HAPUS".to_string(),
                    name: "Petak Hapus".to_string(),
                    latitude: -2.2,
                    longitude: 113.9,
                    area_ha: 1.0,
                    plant: "nanas".to_string(),
                },
            }),
        )
        .await;
        assert_eq!(reg_temp_dev.status(), axum::http::StatusCode::CREATED);

        let del_dev = m2_gateway::http_rbac::delete_device_handler(
            axum::extract::State(state1.clone()),
            admin_hdr,
            axum::Json(m2_gateway::http_rbac::DeleteDevicePayload {
                device_id: "esp32-hapus".to_string(),
            }),
        )
        .await;
        assert_eq!(del_dev.status(), axum::http::StatusCode::OK);

        // 6. Kirim snapshot saat M3 forwarder mati -> tersimpan ke tabel offline_buffer DB!
        let snap_json = r#"{"type":"snapshot","cycle":7,"soil_moisture":{"status":"ok","raw":1410,"pct":62.0},"temperature":{"status":"ok","c":27.5},"npk":{"status":"ok","category_code":2,"category":"ideal","npk_pct":50.0},"ph":{"status":"ok","raw_12bit":1500,"adc_10bit":375,"value":4.2},"tds_ec":{"status":"ok","raw_12bit":900,"voltage":0.832,"ec_ms_cm":0.5,"tds_ppm":250.0,"temp_compensated":true}}"#;
        let mut dev_hdr = axum::http::HeaderMap::new();
        dev_hdr.insert("x-device-id", "esp32-gambut-baru".parse().unwrap());
        let snap_resp = m2_gateway::http::post_m1_snapshot_handler(
            axum::extract::State(state1),
            dev_hdr,
            axum::Json(serde_json::from_str(snap_json).unwrap()),
        )
        .await;
        assert_eq!(snap_resp.status(), axum::http::StatusCode::ACCEPTED);
        assert_eq!(platform.list_offline_buffer().await.unwrap().len(), 1);

        // Simpan 1 processed_event & 1 pembacaan asli di `readings` untuk menguji rehydrate `processed_events` dan `last_sampling_time`
        platform
            .record_processed_event("evt-esp32-sudah-diproses-01", "esp32-gambut-01")
            .await
            .unwrap();
        let dev01 = platform
            .device_by_external("esp32-gambut-01")
            .await
            .unwrap()
            .unwrap();
        soil_contracts::ReadingSink::ingest(
            platform.as_ref(),
            soil_contracts::SoilReading {
                device_id: dev01.device_id,
                plot_id: dev01.plot_id.unwrap(),
                ts: Utc::now(),
                moisture_pct: 64.0,
                temperature_c: 27.5,
                npk_pct: 50.0,
                npk_category: soil_contracts::reading::NutrientCategory::Ideal,
                ph: 4.5,
                ec_ms_cm: 0.5,
                quality: soil_contracts::QualityFlag::Good,
            },
        )
        .await
        .unwrap();

        token
    };

    // === SESI SERVER 2 (SIMULASI RESTART SERVER DARI DB YANG SAMA) ===
    {
        let (_router2, state2) = build_unified_router(platform.clone(), None).await;

        // Perangkat baru termuat kembali, perangkat yang dihapus tidak muncul, interval & owner utuh
        {
            let snap = state2.snapshot.lock().unwrap();
            assert!(snap.registry.cari("esp32-gambut-baru").is_some());
            assert!(snap.registry.cari("esp32-hapus").is_none());
            assert_eq!(
                snap.registry
                    .cari("esp32-gambut-01")
                    .unwrap()
                    .sampling_interval_sec,
                45
            );
            assert_eq!(
                snap.registry
                    .cari("esp32-gambut-baru")
                    .unwrap()
                    .sampling_interval_sec,
                30
            );
            assert_eq!(
                snap.kepemilikan
                    .pemilik("esp32-gambut-baru")
                    .map(String::as_str),
                Some("budisantoso")
            );
            assert_eq!(snap.offline_buffer.len(), 1);
            assert!(snap
                .processed_events
                .contains("evt-esp32-sudah-diproses-01"));
            assert!(snap.last_sampling_time.contains_key("esp32-gambut-01"));
        }

        // Token sesi admin dari Sesi Server 1 TETAP VALID setelah restart tanpa perlu login ulang!
        let mut persisted_hdr = axum::http::HeaderMap::new();
        persisted_hdr.insert(
            "Authorization",
            format!("Bearer {saved_admin_token}").parse().unwrap(),
        );
        let state_resp = m2_gateway::http_rbac::get_state_handler(
            axum::extract::State(state2.clone()),
            persisted_hdr.clone(),
        )
        .await;
        assert_eq!(state_resp.status(), axum::http::StatusCode::OK);

        // Saat logout dipanggil, token sesi ikut terhapus dari tabel `sessions` di DB
        let _ = m2_gateway::http_rbac::logout_handler(
            axum::extract::State(state2.clone()),
            persisted_hdr.clone(),
        )
        .await;
        assert!(!platform
            .list_sessions()
            .await
            .unwrap()
            .iter()
            .any(|(tok, _)| tok == &saved_admin_token));

        // Login case-insensitive ("BudiSantoso") dengan password hasil reset berhasil setelah restart!
        let login_budi = axum::response::IntoResponse::into_response(
            m2_gateway::http_rbac::login_handler(
                axum::extract::State(state2.clone()),
                axum::Json(m2_gateway::http_rbac::LoginPayload {
                    username: "BudiSantoso".to_string(),
                    password: "PasswordBaru99".to_string(),
                }),
            )
            .await,
        );
        assert_eq!(login_budi.status(), axum::http::StatusCode::OK);

        // Seed user (petani_siti) sudah tertimpa password barunya dari DB (password lama ditolak)
        let login_siti_old = axum::response::IntoResponse::into_response(
            m2_gateway::http_rbac::login_handler(
                axum::extract::State(state2.clone()),
                axum::Json(m2_gateway::http_rbac::LoginPayload {
                    username: "petani_siti".to_string(),
                    password: "siti123".to_string(),
                }),
            )
            .await,
        );
        assert_eq!(
            login_siti_old.status(),
            axum::http::StatusCode::UNAUTHORIZED
        );

        let login_siti_new = axum::response::IntoResponse::into_response(
            m2_gateway::http_rbac::login_handler(
                axum::extract::State(state2.clone()),
                axum::Json(m2_gateway::http_rbac::LoginPayload {
                    username: "petani_siti".to_string(),
                    password: "SitiBaru88".to_string(),
                }),
            )
            .await,
        );
        assert_eq!(login_siti_new.status(), axum::http::StatusCode::OK);

        // Bukti SELECT langsung ke DB saat login (tanpa restart server!):
        // Akun yang dimasukkan langsung ke tabel SQL `users` langsung bisa login detik itu juga,
        // dan jika dihapus langsung dari SQL `users`, login langsung ditolak 401.
        platform
            .upsert_user(m3_platform::orm_store::UserRecord {
                username: "dosen_uji".to_string(),
                user_id: "usr-dosen-uji".to_string(),
                email: "dosen@kampus.ac.id".to_string(),
                password_hash: m2_gateway::user::model::hash_password_murni("Dosen1234"),
                role: "Viewer".to_string(),
                devices: Vec::new(),
                updated_at: Utc::now(),
            })
            .await
            .unwrap();

        let login_direct_db = axum::response::IntoResponse::into_response(
            m2_gateway::http_rbac::login_handler(
                axum::extract::State(state2.clone()),
                axum::Json(m2_gateway::http_rbac::LoginPayload {
                    username: "Dosen_Uji".to_string(),
                    password: "Dosen1234".to_string(),
                }),
            )
            .await,
        );
        assert_eq!(login_direct_db.status(), axum::http::StatusCode::OK);

        platform.delete_user("dosen_uji").await.unwrap();
        let login_deleted_db = axum::response::IntoResponse::into_response(
            m2_gateway::http_rbac::login_handler(
                axum::extract::State(state2),
                axum::Json(m2_gateway::http_rbac::LoginPayload {
                    username: "dosen_uji".to_string(),
                    password: "Dosen1234".to_string(),
                }),
            )
            .await,
        );
        assert_eq!(
            login_deleted_db.status(),
            axum::http::StatusCode::UNAUTHORIZED
        );
    }
}

#[tokio::test]
async fn m4_reads_real_database_from_dotenv_database_url_and_reflects_db_changes() {
    use chrono::TimeZone;
    use m3_platform::OrmPlatform;
    use soil_contracts::reading::NutrientCategory;
    use soil_contracts::{QualityFlag, ReadingSink, RiskKind, RiskLevel, SoilReading};
    use soil_server::unified_server::{resolve_database_url_from, verify_m4_with_database_url};

    let unique = uuid::Uuid::new_v4();
    let temp_dir = std::env::temp_dir();
    let db_path = temp_dir.join(format!("smart_soil_m4_env_proof_{unique}.db"));
    let dotenv_path = temp_dir.join(format!("smart_soil_m4_env_proof_{unique}.env"));

    // 1. Tulis berkas .env nyata dengan DATABASE_URL menunjuk ke berkas SQLite di disk.
    let sqlite_url = format!(
        "sqlite://{}?mode=rwc",
        db_path.to_string_lossy().replace('\\', "/")
    );
    std::fs::write(&dotenv_path, format!("DATABASE_URL=\"{sqlite_url}\"\n")).unwrap();

    // 2. Buktikan resolve_database_url_from benar-benar membaca DATABASE_URL dari berkas .env.
    let resolved_url = resolve_database_url_from(None, &dotenv_path)
        .expect("DATABASE_URL harus terbaca dari berkas .env");
    assert_eq!(resolved_url, sqlite_url);

    let (dev, plot) = (DeviceId::new(), PlotId::new());
    let start = Utc.with_ymd_and_hms(2026, 7, 1, 0, 0, 0).unwrap();

    // 3. Simpan 6 baris data NORMAL (kelembapan 60%) ke tabel SQL `readings` via OrmPlatform M3.
    {
        let writer = OrmPlatform::connect(&resolved_url).await.unwrap();
        for i in 0..6 {
            writer
                .ingest(SoilReading {
                    device_id: dev,
                    plot_id: plot,
                    ts: start + Duration::minutes(10 * i),
                    moisture_pct: 60.0,
                    temperature_c: 27.0,
                    npk_pct: 50.0,
                    npk_category: NutrientCategory::Ideal,
                    ph: 4.5,
                    ec_ms_cm: 0.6,
                    quality: QualityFlag::Good,
                })
                .await
                .unwrap();
        }
    }

    // 4. Buka koneksi BARU dari DATABASE_URL dan alirkan ke seluruh fungsi M4 lewat ReadingSource.
    let end_normal = start + Duration::hours(1);
    let (analysis_normal, forecast_normal, rx_normal) =
        verify_m4_with_database_url(&resolved_url, &plot, start, end_normal)
            .await
            .unwrap();

    let wet_normal = analysis_normal
        .risks
        .iter()
        .find(|r| r.kind == RiskKind::Waterlogging)
        .unwrap();
    assert_eq!(analysis_normal.sample_count, 6);
    assert_eq!(analysis_normal.provenance.source, "m4.threshold_risk");
    assert_eq!(wet_normal.level, RiskLevel::Low);
    assert!(analysis_normal.anomalies.is_empty());
    assert!(!forecast_normal.horizons.is_empty());
    assert_eq!(rx_normal.sample_count, 6);

    // 5. Tambahkan 6 baris data GENANGAN (kelembapan 92% selama 50 menit) ke DB yang sama.
    {
        let writer = OrmPlatform::connect(&resolved_url).await.unwrap();
        for i in 6..12 {
            writer
                .ingest(SoilReading {
                    device_id: dev,
                    plot_id: plot,
                    ts: start + Duration::minutes(10 * i),
                    moisture_pct: 92.0,
                    temperature_c: 27.0,
                    npk_pct: 50.0,
                    npk_category: NutrientCategory::Ideal,
                    ph: 4.5,
                    ec_ms_cm: 0.6,
                    quality: QualityFlag::Good,
                })
                .await
                .unwrap();
        }
    }

    // 6. Panggil ulang fungsi M4 dari DATABASE_URL -> hasil M4 wajib berubah mengikuti isi DB!
    let end_flood = start + Duration::hours(2);
    let (analysis_flood, _, rx_flood) =
        verify_m4_with_database_url(&resolved_url, &plot, start, end_flood)
            .await
            .unwrap();

    let wet_flood = analysis_flood
        .risks
        .iter()
        .find(|r| r.kind == RiskKind::Waterlogging)
        .unwrap();
    assert_eq!(analysis_flood.sample_count, 12);
    assert!(wet_flood.level >= RiskLevel::High);
    assert!(analysis_flood
        .anomalies
        .iter()
        .any(|a| a.description.contains("Genangan")));
    assert!(rx_flood.irrigation.is_none());

    println!("[BUKTI DB->M4] .env DATABASE_URL = {resolved_url}");
    println!(
        "[BUKTI DB->M4] Tahap 1 (Normal 60%): samples={}, waterlogging={:?}, anomalies={}",
        analysis_normal.sample_count,
        wet_normal.level,
        analysis_normal.anomalies.len()
    );
    println!(
        "[BUKTI DB->M4] Tahap 2 (Genangan 92%): samples={}, waterlogging={:?}, anomalies={}",
        analysis_flood.sample_count,
        wet_flood.level,
        analysis_flood.anomalies.len()
    );

    let _ = std::fs::remove_file(&dotenv_path);
    let _ = std::fs::remove_file(&db_path);
}
