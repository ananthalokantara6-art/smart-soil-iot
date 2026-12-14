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
