//! Server Web & IoT Terpadu (`M1 -> M2 -> M3 -> M4 -> M5 -> M6`) tanpa data sensor dummy.
//!
//! Menyatukan:
//! - **Modul 2 (`m2_gateway`)**: Endpoint ESP32 (`POST /api/v1/m2/snapshot` di `:8080` & `:3000`),
//!   Login, Register, Lupa Password, RBAC, Kontrol Perangkat, Offline Buffer, & Manajemen Pengguna.
//! - **Modul 3 (`m3_platform`)**: Web Dashboard Terpadu (`web/`) + penyimpanan ORM (`OrmPlatform`).
//! - **Modul 4 (`m4_analytics`)**: `ThresholdAnalyzer`, Prakiraan (`forecast`), & Preskripsi (`prescription`).
//! - **Modul 5 (`m5_expert`)**: Katalog Tanaman, Basis Pengetahuan Pakar (`/expert/*`), & Rekomendasi.
//! - **Modul 6 (`m6_plugin`)**: Manajemen & eksekusi plugin analitik (`/api/v1/plugins/*`).

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;

use m2_gateway::contracts::{PlotMeta as M2PlotMeta, RawReading as M2RawReading};
use m2_gateway::device::Device as M2Device;
use m2_gateway::http::{build_router as build_m2_router, DeviceProvisionHook, M2HttpState};
use m2_gateway::m3_forwarder::{deterministic_uuid_from_slug, M3Forwarder};
use m2_gateway::rbac::Role as M2Role;
use m2_gateway::retry::enqueue_offline_with_attempts;
use m2_gateway::user::{sinkron_perangkat_user_murni, User as M2User};
use m3_platform::devices::DeviceMeta as M3DeviceMeta;
use m3_platform::orm_store::{
    OfflineBufferRecord as M3OfflineBufferRecord, UserRecord as M3UserRecord,
};
use m3_platform::plots::PlotMeta as M3PlotMeta;
use m3_platform::{api as m3_api, OrmPlatform};
use m4_analytics::analytics::forecast::SoilForecastReport;
use m4_analytics::analytics::sqi::SqiCategory;
use m4_analytics::decision::{AmendmentAction, AmendmentConfig, DecisionConfig, Prescription};
use m4_analytics::{
    analyze_from_source, forecast_from_source, prescribe_from_source, ThresholdAnalyzer,
};
use m5_expert::knowledge_base::KnowledgeBaseRuleEvaluator;
use m6_plugin::{NativeLoader, PluginManager, PluginRoot, SourceBuilder};
use soil_contracts::{
    AnalysisResult, Analyzer, ContractError, DeviceId, GrowthStage, Parameter, PlantCatalog,
    PlantId, PlantProfile, PlotId, Priority, Provenance, ReadingSource, Recommendation, RiskKind,
    RiskLevel, RiskScore, RuleCondition, RuleEvaluator, RuleRepository, TreatmentRule,
    TrendDirection, UserId,
};

struct OrmProvisionHook {
    platform: Arc<OrmPlatform>,
    catalog: Arc<dyn PlantCatalog>,
}

#[async_trait]
impl DeviceProvisionHook for OrmProvisionHook {
    async fn on_device_provisioned(
        &self,
        device_id: &str,
        name: &str,
        plot: &M2PlotMeta,
    ) -> Result<(), String> {
        sync_m2_device_to_orm(&self.platform, self.catalog.as_ref(), device_id, name, plot).await
    }

    async fn on_device_deleted(&self, device_id: &str) -> Result<(), String> {
        let _ = self
            .platform
            .delete_device(device_id)
            .await
            .map_err(|e| format!("Gagal menghapus perangkat dari database: {e}"))?;
        Ok(())
    }

    async fn on_interval_updated(&self, device_id: &str, interval_sec: u64) -> Result<(), String> {
        let updated = self
            .platform
            .update_device_sampling_interval(device_id, interval_sec as i64)
            .await
            .map_err(|e| format!("Gagal menyimpan jeda kirim ke database: {e}"))?;
        if !updated {
            return Err(format!(
                "Perangkat '{device_id}' tidak ditemukan di database"
            ));
        }
        Ok(())
    }

    async fn on_owner_updated(&self, device_id: &str, owner_username: &str) -> Result<(), String> {
        let updated = self
            .platform
            .update_device_owner(device_id, Some(owner_username))
            .await
            .map_err(|e| format!("Gagal menyimpan pemilik perangkat ke database: {e}"))?;
        if !updated {
            return Err(format!(
                "Perangkat '{device_id}' tidak ditemukan di database"
            ));
        }
        Ok(())
    }

    async fn on_user_upserted(
        &self,
        username: &str,
        email: &str,
        password: &str,
        role: &str,
        devices: &[String],
    ) -> Result<(), String> {
        let rec = M3UserRecord {
            username: username.to_string(),
            user_id: username.to_string(),
            email: email.to_string(),
            password_hash: password.to_string(),
            role: role.to_string(),
            devices: devices.to_vec(),
            updated_at: Utc::now(),
        };
        self.platform
            .upsert_user(rec)
            .await
            .map_err(|e| format!("Gagal menyimpan pengguna ke database: {e}"))
    }

    async fn on_user_deleted(&self, username: &str) -> Result<(), String> {
        let _ = self
            .platform
            .delete_user(username)
            .await
            .map_err(|e| format!("Gagal menghapus pengguna dari database: {e}"))?;
        Ok(())
    }

    async fn fetch_user_from_db(&self, username: &str) -> Result<Option<M2User>, String> {
        let maybe_rec = self
            .platform
            .get_user(username)
            .await
            .map_err(|e| format!("Gagal membaca akun pengguna dari database: {e}"))?;
        Ok(maybe_rec.map(|u| {
            let role = match u.role.as_str() {
                "Admin" => M2Role::Admin,
                "Viewer" => M2Role::Viewer,
                _ => M2Role::Operator,
            };
            M2User {
                id: u.user_id,
                username: u.username,
                email: u.email,
                password: Some(u.password_hash),
                role,
                perangkat: u.devices,
            }
        }))
    }

    async fn on_session_created(&self, token: &str, username: &str) -> Result<(), String> {
        self.platform
            .insert_session(token, username)
            .await
            .map_err(|e| format!("Gagal menyimpan sesi login ke database: {e}"))
    }

    async fn on_session_deleted(&self, token: &str) -> Result<(), String> {
        let _ = self
            .platform
            .delete_session(token)
            .await
            .map_err(|e| format!("Gagal menghapus sesi login dari database: {e}"))?;
        Ok(())
    }

    async fn on_processed_event_recorded(
        &self,
        event_id: &str,
        device_id: &str,
    ) -> Result<(), String> {
        self.platform
            .record_processed_event(event_id, device_id)
            .await
            .map_err(|e| format!("Gagal mencatat event_id ke database: {e}"))
    }

    async fn on_offline_buffer_enqueued(
        &self,
        raw: &M2RawReading,
        protocol: &str,
        retry_count: u32,
    ) -> Result<(), String> {
        let raw_json = serde_json::to_string(raw)
            .map_err(|e| format!("Gagal serialisasi RawReading buffer: {e}"))?;
        let rec = M3OfflineBufferRecord {
            event_id: raw.event_id.clone(),
            device_id: raw.device_id.clone(),
            raw_json,
            protocol: protocol.to_string(),
            retry_count: retry_count as i32,
            created_at: Utc::now(),
        };
        self.platform
            .enqueue_offline_buffer(rec)
            .await
            .map_err(|e| format!("Gagal menyimpan antrean offline ke database: {e}"))
    }

    async fn on_offline_buffer_removed(&self, event_ids: &[String]) -> Result<(), String> {
        for eid in event_ids {
            self.platform
                .remove_offline_buffer(eid)
                .await
                .map_err(|e| format!("Gagal menghapus antrean offline '{eid}' di database: {e}"))?;
        }
        Ok(())
    }
}

fn parse_or_deterministic_uuid(raw: &str) -> uuid::Uuid {
    uuid::Uuid::parse_str(raw.trim()).unwrap_or_else(|_| {
        let det = deterministic_uuid_from_slug(raw);
        uuid::Uuid::parse_str(&det).expect("deterministic UUID RFC 4122 valid")
    })
}

async fn sync_m2_device_to_orm(
    platform: &OrmPlatform,
    catalog: &dyn PlantCatalog,
    device_slug: &str,
    device_name: &str,
    plot: &M2PlotMeta,
) -> Result<(), String> {
    let dev_uuid = DeviceId(parse_or_deterministic_uuid(device_slug));
    let plot_uuid = PlotId(parse_or_deterministic_uuid(&plot.plot_id));
    let plant_opt = {
        let p = plot.plant.trim();
        if p.is_empty() {
            None
        } else {
            Some(p.to_string())
        }
    };

    let m3_plot = M3PlotMeta {
        plot_id: plot_uuid,
        name: plot.name.clone(),
        area_ha: Some(f64::from(plot.area_ha)),
        plant: plant_opt.clone(),
    };
    platform
        .register_plot(m3_plot)
        .await
        .map_err(|e| format!("Gagal menyimpan petak lahan ke database: {e}"))?;
    platform
        .register_plot_alias(&plot.plot_id, &plot_uuid)
        .await
        .map_err(|e| format!("Gagal menyimpan alias petak ke database: {e}"))?;

    let m3_dev = M3DeviceMeta {
        device_id: dev_uuid,
        external_id: Some(device_slug.to_string()),
        name: device_name.to_string(),
        region: Some("Kalimantan".to_string()),
        plot_id: Some(plot_uuid),
        plant: plant_opt.clone(),
    };
    platform
        .register_device(m3_dev)
        .await
        .map_err(|e| format!("Gagal menyimpan perangkat ke database: {e}"))?;

    if let Some(p) = plant_opt {
        let slug = plant_slug(&p);
        if !slug.is_empty() {
            let _ = catalog.assign_plot(plot_uuid, PlantId::new(slug)).await;
        }
    }
    Ok(())
}

/// Membangun router lengkap Smart Soil IoT (M2 + M3 + M4 + M5 + M6) tanpa data sensor dummy.
pub async fn build_unified_router(
    platform: Arc<OrmPlatform>,
    m3_forwarder: Option<M3Forwarder>,
) -> (Router, M2HttpState) {
    let expert_catalog: Arc<dyn PlantCatalog> = platform.clone();
    let expert_rules: Arc<dyn RuleRepository> = platform.clone();
    seed_expert_knowledge(expert_catalog.as_ref(), expert_rules.as_ref()).await;

    let hook = Arc::new(OrmProvisionHook {
        platform: platform.clone(),
        catalog: expert_catalog.clone(),
    });
    let m2_state = M2HttpState::new_default()
        .with_m3_forwarder(m3_forwarder)
        .with_provision_hook(Some(hook));

    // Muat ulang perangkat, interval sampling, pemilik, user, dan offline buffer dari database (anti-reset).
    let db_plots: HashMap<PlotId, M3PlotMeta> = platform
        .list_plots()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.plot_id, p))
        .collect();
    let db_devices = platform.list_devices().await.unwrap_or_default();
    let existing_device_keys: std::collections::HashSet<String> = db_devices
        .iter()
        .map(|d| {
            d.external_id
                .clone()
                .unwrap_or_else(|| d.device_id.to_string())
                .to_lowercase()
        })
        .collect();
    let db_intervals = platform
        .list_device_sampling_intervals()
        .await
        .unwrap_or_default();
    let db_owners = platform.list_device_owners().await.unwrap_or_default();
    let owner_map: HashMap<String, String> = db_owners.iter().cloned().collect();
    let db_users = platform.list_users().await.unwrap_or_default();
    let db_buffer = platform.list_offline_buffer().await.unwrap_or_default();
    let db_sessions = platform.list_sessions().await.unwrap_or_default();
    let db_processed_events = platform.list_processed_events().await.unwrap_or_default();

    // Ambil timestamp pembacaan terakhir tiap perangkat dari tabel `readings` untuk `last_sampling_time` (cek HTTP 429 lintas restart).
    let mut db_last_sampling: Vec<(String, u64)> = Vec::new();
    for dev in &db_devices {
        if let Ok(Some(latest)) = platform.latest_for_device(&dev.device_id).await {
            let key = dev
                .external_id
                .clone()
                .unwrap_or_else(|| dev.device_id.to_string());
            let ts_sec = latest.ts.timestamp().max(0) as u64;
            if ts_sec > 0 {
                db_last_sampling.push((key, ts_sec));
            }
        }
    }

    if !db_sessions.is_empty() {
        let mut sess_guard = m2_state.sessions.lock().unwrap();
        for (tok, usr) in db_sessions {
            sess_guard.insert(tok, usr);
        }
    }

    let existing_interval_keys: std::collections::HashSet<String> = db_intervals
        .iter()
        .map(|(k, _)| k.to_lowercase())
        .collect();
    let existing_owner_keys: std::collections::HashSet<String> = db_owners
        .iter()
        .map(|(k, _)| k.to_lowercase())
        .collect();
    let existing_user_keys: std::collections::HashSet<String> = db_users
        .iter()
        .map(|u| u.username.to_lowercase())
        .collect();

    let mut clamped_intervals_to_persist: Vec<(String, i64)> = Vec::new();
    {
        let mut snap = m2_state.snapshot.lock().unwrap();

        // 1. Muat ulang perangkat baru yang terdaftar di DB ke registry & kepemilikan.
        for dev in db_devices {
            let key = dev
                .external_id
                .clone()
                .unwrap_or_else(|| dev.device_id.to_string());
            if snap.registry.cari(&key).is_none() {
                let m2_dev = M2Device::new(&key, &dev.name, "ESP32");
                if let Ok(next_reg) = snap.registry.registrasi_murni(m2_dev) {
                    snap.registry = next_reg;
                }
                let plot_info = dev.plot_id.and_then(|pid| db_plots.get(&pid));
                let m2_plot = M2PlotMeta {
                    plot_id: dev
                        .plot_id
                        .map(|p| p.to_string())
                        .unwrap_or_else(|| format!("PLOT-{key}")),
                    name: plot_info
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| dev.name.clone()),
                    latitude: -2.2083,
                    longitude: 113.9167,
                    area_ha: plot_info.and_then(|p| p.area_ha).unwrap_or(1.0) as f32,
                    plant: dev
                        .plant
                        .clone()
                        .or_else(|| plot_info.and_then(|p| p.plant.clone()))
                        .unwrap_or_else(|| "nanas".to_string()),
                };
                let owner = owner_map
                    .get(&key)
                    .cloned()
                    .unwrap_or_else(|| "admin_utama".to_string());
                snap.kepemilikan = snap
                    .kepemilikan
                    .tetapkan_lengkap_murni(&key, &owner, m2_plot);
            }
        }

        // 2. Muat ulang interval sampling tersimpan (minimal 10 detik sesuai siklus sensor Modul 1).
        for (dev_id, sec) in db_intervals {
            if sec > 0 {
                let valid_sec = (sec as u64).max(10);
                if (sec as u64) < 10 {
                    clamped_intervals_to_persist.push((dev_id.clone(), 10));
                }
                if let Ok(next_reg) = snap.registry.ubah_interval_murni(&dev_id, valid_sec) {
                    snap.registry = next_reg;
                }
            }
        }

        // 3. Muat ulang pemilik perangkat tersimpan.
        for (dev_id, owner) in db_owners {
            if let Ok(next_kep) = snap.kepemilikan.ubah_pemilik_murni(&dev_id, &owner) {
                snap.kepemilikan = next_kep;
            }
        }

        // 4. Muat ulang user tersimpan (timpa user seed bawaan jika sudah ada di DB).
        for u in db_users {
            let role = match u.role.as_str() {
                "Admin" => M2Role::Admin,
                "Viewer" => M2Role::Viewer,
                _ => M2Role::Operator,
            };
            let rehydrated = M2User {
                id: u.user_id,
                username: u.username.clone(),
                email: u.email,
                password: Some(u.password_hash),
                role,
                perangkat: u.devices,
            };
            if let Some(existing) = snap
                .users
                .iter_mut()
                .find(|x| x.username.eq_ignore_ascii_case(&u.username))
            {
                *existing = rehydrated;
            } else {
                snap.users.push(rehydrated);
            }
        }
        snap.users = sinkron_perangkat_user_murni(&snap.users, &snap.kepemilikan);

        // 5. Muat ulang antrean offline_buffer tersimpan.
        for rec in db_buffer {
            if let Ok(raw) = serde_json::from_str::<M2RawReading>(&rec.raw_json) {
                let reason = format!(
                    "[{}] Dimuat ulang dari Offline Buffer DB",
                    rec.protocol
                );
                snap.offline_buffer = enqueue_offline_with_attempts(
                    &snap.offline_buffer,
                    raw,
                    rec.retry_count.max(1) as u32,
                    &reason,
                );
            }
        }

        // 6. Muat ulang `processed_events` (idempotensi event_id lintas restart) & `last_sampling_time` (dari tabel `readings`).
        for eid in db_processed_events {
            snap.processed_events.insert(eid);
        }
        for (dev_key, ts_sec) in db_last_sampling {
            snap.last_sampling_time.insert(dev_key, ts_sec);
        }
    }

    for (dev_id, clamped_sec) in clamped_intervals_to_persist {
        let _ = platform
            .update_device_sampling_interval(&dev_id, clamped_sec)
            .await;
    }

    // Sinkronkan metadata perangkat awal & akun seed yang belum ada di database (tanpa menimpa data DB).
    let (initial_devices, seed_users_to_sync) = {
        let snap = m2_state.snapshot.lock().unwrap();
        let devs: Vec<(String, String, u64, Option<String>, M2PlotMeta)> = snap
            .registry
            .daftar_semua()
            .into_iter()
            .filter_map(|d| {
                let owner = snap.kepemilikan.pemilik(&d.id).cloned();
                snap.kepemilikan
                    .plot_of(&d.id)
                    .cloned()
                    .map(|p| (d.id, d.nama, d.sampling_interval_sec, owner, p))
            })
            .collect();
        let users_missing: Vec<M2User> = snap
            .users
            .iter()
            .filter(|u| !existing_user_keys.contains(&u.username.to_lowercase()))
            .cloned()
            .collect();
        (devs, users_missing)
    };
    for (dev_id, dev_name, interval_sec, owner_opt, plot_meta) in initial_devices {
        if !existing_device_keys.contains(&dev_id.to_lowercase()) {
            if let Err(err) = sync_m2_device_to_orm(
                &platform,
                expert_catalog.as_ref(),
                &dev_id,
                &dev_name,
                &plot_meta,
            )
            .await
            {
                eprintln!("Peringatan: gagal sinkronkan perangkat awal '{dev_id}' ke DB: {err}");
            }
        }
        if !existing_interval_keys.contains(&dev_id.to_lowercase()) {
            let _ = platform
                .update_device_sampling_interval(&dev_id, interval_sec as i64)
                .await;
        }
        if !existing_owner_keys.contains(&dev_id.to_lowercase()) {
            if let Some(owner) = owner_opt.as_deref() {
                let _ = platform.update_device_owner(&dev_id, Some(owner)).await;
            }
        }
    }
    for u in seed_users_to_sync {
        let rec = M3UserRecord {
            username: u.username.clone(),
            user_id: u.id,
            email: u.email,
            password_hash: u.password.unwrap_or_default(),
            role: format!("{:?}", u.role),
            devices: u.perangkat,
            updated_at: Utc::now(),
        };
        if let Err(err) = platform.upsert_user(rec).await {
            eprintln!(
                "Peringatan: gagal sinkronkan akun awal '{}' ke DB: {err}",
                u.username
            );
        }
    }

    let expert_reco_router = Router::new()
        .route("/api/v1/recommendations", get(expert_recommendations))
        .with_state(ExpertRecoState {
            platform: platform.clone(),
            catalog: expert_catalog.clone(),
            rules: expert_rules.clone(),
        });
    let expert_router =
        m5_expert::api::router(expert_catalog, expert_rules.clone()).merge(expert_reco_router);

    let m4_extra_routes = Router::new()
        .route(
            "/api/v1/mode",
            get(|| async { Json(json!({ "auth_required": true })) }),
        )
        .route("/api/v1/plots/{id}/forecast", get(forecast_plot))
        .route("/api/v1/devices/{id}/forecast", get(forecast_device))
        .route("/api/v1/plots/{id}/prescription", get(prescription_plot))
        .route(
            "/api/v1/devices/{id}/prescription",
            get(prescription_device),
        )
        .with_state(platform.clone());

    let plugin_routes = plugin_router(platform.clone(), expert_rules).await;

    let app = m3_api::router_with_analyzer(platform, None, Some(Arc::new(ThresholdAnalyzer)))
        .merge(build_m2_router(m2_state.clone()))
        .merge(m4_extra_routes)
        .merge(plugin_routes)
        .nest("/expert", expert_router);

    (app, m2_state)
}

/// Membaca nilai `DATABASE_URL` dari environment variable proses, atau fallback ke berkas `.env`.
pub fn resolve_database_url_from(
    env_value: Option<String>,
    dotenv_path: &std::path::Path,
) -> Option<String> {
    if let Some(url) = env_value.filter(|s| !s.trim().is_empty()) {
        return Some(url.trim().to_string());
    }
    let raw = std::fs::read_to_string(dotenv_path).ok()?;
    raw.lines().find_map(|line| {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return None;
        }
        let (key, val) = trimmed.split_once('=')?;
        if key.trim() != "DATABASE_URL" {
            return None;
        }
        let cleaned = val.trim().trim_matches('"').trim_matches('\'').trim();
        (!cleaned.is_empty()).then(|| cleaned.to_string())
    })
}

/// Menyensor bagian password pada `DATABASE_URL` agar aman ditampilkan di log/terminal.
pub fn mask_database_url(url: &str) -> String {
    let Some((scheme_and_user, rest)) = url.rsplit_once('@') else {
        return url.to_string();
    };
    let Some((scheme, creds)) = scheme_and_user.split_once("://") else {
        return format!("***@{rest}");
    };
    let user = creds.split(':').next().unwrap_or("***");
    format!("{scheme}://{user}:***@{rest}")
}

/// Membaca `DATABASE_URL` dari environment proses atau berkas `.env` di direktori aktif.
pub fn resolve_database_url() -> Option<String> {
    resolve_database_url_from(
        std::env::var("DATABASE_URL").ok(),
        std::path::Path::new(".env"),
    )
}

/// Membuka koneksi `OrmPlatform` (SeaORM PostgreSQL/SQLite) dari `DATABASE_URL` (env / `.env`)
/// lalu langsung mengalirkan datanya ke seluruh pilar M4 (`analyze_from_source`,
/// `forecast_from_source`, `prescribe_from_source`) melalui trait `ReadingSource`.
pub async fn verify_m4_with_database_url(
    database_url: &str,
    plot_id: &PlotId,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> std::result::Result<(AnalysisResult, SoilForecastReport, Prescription), ContractError> {
    let platform = OrmPlatform::connect(database_url).await?;
    let analysis = analyze_from_source(&platform, plot_id, from, to)
        .await
        .map_err(ContractError::from)?;
    let forecast = forecast_from_source(&platform, plot_id, from, to)
        .await
        .map_err(ContractError::from)?;
    let cfg = DecisionConfig {
        amendment: AmendmentConfig::peatland(),
        ..Default::default()
    };
    let prescription = prescribe_from_source(&platform, plot_id, from, to, &cfg)
        .await
        .map_err(ContractError::from)?;
    Ok((analysis, forecast, prescription))
}

/// Menjalankan server utama bersama (Web Dashboard di `:3000` & Endpoint ESP32 M1 di `:8080`).
pub async fn run_unified_server() -> std::io::Result<()> {
    let web_port: u16 = std::env::var("WEB_PORT")
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(3000);
    let m2_port: u16 = std::env::var("M2_PORT")
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(8080);

    let allow_in_memory = std::env::var("ALLOW_IN_MEMORY_DB")
        .map(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "yes"))
        .unwrap_or(false);

    let (platform, db_label) = match resolve_database_url() {
        Some(url) => {
            let orm = OrmPlatform::connect(&url)
                .await
                .expect("gagal terhubung ke DATABASE_URL");
            let safe_label = mask_database_url(&url);
            (Arc::new(orm), safe_label)
        }
        None if allow_in_memory => {
            let orm = OrmPlatform::open_in_memory()
                .await
                .expect("gagal menyiapkan database ORM");
            (
                Arc::new(orm),
                "SQLite In-Memory (ALLOW_IN_MEMORY_DB=1, sementara)".to_string(),
            )
        }
        _ => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "DATABASE_URL wajib diset agar seluruh data tersimpan ke PostgreSQL/Supabase! (Set ALLOW_IN_MEMORY_DB=1 jika sengaja ingin mode memori sementara)",
            ));
        }
    };

    let forwarder = M3Forwarder::from_base_url(&format!("http://127.0.0.1:{web_port}"), None).ok();
    let (app_web, _) = build_unified_router(platform, forwarder).await;
    let app_esp32 = app_web.clone();

    let listener_web = tokio::net::TcpListener::bind(format!("0.0.0.0:{web_port}")).await?;
    let listener_esp32 = tokio::net::TcpListener::bind(format!("0.0.0.0:{m2_port}")).await?;

    println!("==========================================================");
    println!("Smart Soil IoT - Server Utama Terpadu (M1 - M6)");
    println!("Database ORM      : {db_label}");
    println!("Web Dashboard     : http://localhost:{web_port}");
    println!("Login & Register  : Aktif (/api/auth/login, /api/auth/register)");
    println!("ESP32 M1 Endpoint : POST http://0.0.0.0:{m2_port}/api/v1/m2/snapshot");
    println!("Data Awal Sensor  : 0 pembacaan (menunggu data asli ESP32 Modul 1)");
    println!("==========================================================");

    let srv_web = axum::serve(listener_web, app_web);
    let srv_esp32 = axum::serve(listener_esp32, app_esp32);
    let _ = tokio::join!(srv_web, srv_esp32);
    Ok(())
}

/* ==================== JEMBATAN ENDPOINT M4, M5, & M6 UNTUK WEB TERPADU ==================== */

#[derive(Deserialize)]
struct RangeQuery {
    hours: Option<i64>,
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
}

fn resolve_range(q: &RangeQuery) -> (DateTime<Utc>, DateTime<Utc>) {
    let to = q.to.unwrap_or_else(Utc::now);
    let hours = q.hours.unwrap_or(24).clamp(1, 24 * 366);
    let from = q.from.unwrap_or_else(|| to - Duration::hours(hours));
    (from, to)
}

#[derive(Serialize)]
struct SqiDto {
    score: f64,
    category: &'static str,
}

fn sqi_category_str(c: SqiCategory) -> &'static str {
    match c {
        SqiCategory::Excellent => "Excellent",
        SqiCategory::Good => "Good",
        SqiCategory::Moderate => "Moderate",
        SqiCategory::Critical => "Critical",
    }
}

#[derive(Serialize)]
struct ParamForecastDto {
    parameter: Parameter,
    horizon_hours: f32,
    baseline_value: f32,
    predicted_value: f32,
    lower_bound: f32,
    upper_bound: f32,
    slope_per_hour: f32,
    direction: TrendDirection,
    confidence: f32,
}

#[derive(Serialize)]
struct HorizonDto {
    horizon_hours: f32,
    target_ts: DateTime<Utc>,
    parameters: Vec<ParamForecastDto>,
    predicted_sqi: Option<SqiDto>,
    predicted_risks: Vec<RiskScore>,
    dominant_risk: Option<RiskScore>,
    confidence: f32,
}

#[derive(Serialize)]
struct ThresholdEtaDto {
    kind: RiskKind,
    threshold_value: f32,
    estimated_hours: f32,
}

#[derive(Serialize)]
struct ForecastReportDto {
    reference_ts: DateTime<Utc>,
    sample_count: usize,
    horizons: Vec<HorizonDto>,
    threshold_etas: Vec<ThresholdEtaDto>,
}

impl From<SoilForecastReport> for ForecastReportDto {
    fn from(r: SoilForecastReport) -> Self {
        Self {
            reference_ts: r.reference_ts,
            sample_count: r.sample_count,
            horizons: r
                .horizons
                .into_iter()
                .map(|h| HorizonDto {
                    horizon_hours: h.horizon_hours,
                    target_ts: h.target_ts,
                    parameters: h
                        .parameters
                        .into_iter()
                        .map(|p| ParamForecastDto {
                            parameter: p.parameter,
                            horizon_hours: p.horizon_hours,
                            baseline_value: p.baseline_value,
                            predicted_value: p.predicted_value,
                            lower_bound: p.lower_bound,
                            upper_bound: p.upper_bound,
                            slope_per_hour: p.slope_per_hour,
                            direction: p.direction,
                            confidence: p.confidence.value(),
                        })
                        .collect(),
                    predicted_sqi: h.predicted_sqi.map(|s| SqiDto {
                        score: s.score,
                        category: sqi_category_str(s.category),
                    }),
                    predicted_risks: h.predicted_risks,
                    dominant_risk: h.dominant_risk,
                    confidence: h.confidence.value(),
                })
                .collect(),
            threshold_etas: r
                .threshold_etas
                .into_iter()
                .map(|e| ThresholdEtaDto {
                    kind: e.kind,
                    threshold_value: e.threshold_value,
                    estimated_hours: e.estimated_hours,
                })
                .collect(),
        }
    }
}

#[derive(Serialize)]
struct IrrigationDto {
    water_volume_liters_per_m2: f32,
    recommended_duration_minutes: u32,
    moisture_deficit_pct: f32,
    reason: String,
}

#[derive(Serialize)]
struct AmendmentDto {
    action_label: &'static str,
    grams_per_m2: f32,
    target_ph: f32,
    rationale: String,
}

#[derive(Serialize)]
struct PrescriptionDto {
    sample_count: usize,
    current_moisture_pct: f32,
    mean_ph: f32,
    irrigation: Option<IrrigationDto>,
    amendment: Option<AmendmentDto>,
    confidence: f32,
    provenance: Provenance,
}

fn prescription_to_dto(p: Prescription) -> PrescriptionDto {
    PrescriptionDto {
        sample_count: p.sample_count,
        current_moisture_pct: p.current_moisture_pct,
        mean_ph: p.mean_ph,
        irrigation: p.irrigation.map(|i| IrrigationDto {
            water_volume_liters_per_m2: i.water_volume_liters_per_m2,
            recommended_duration_minutes: i.recommended_duration_minutes,
            moisture_deficit_pct: i.moisture_deficit_pct,
            reason: i.reason,
        }),
        amendment: p.amendment.map(|a| match a {
            AmendmentAction::ApplyAgriculturalLime {
                grams_per_m2,
                target_ph,
                rationale,
            } => AmendmentDto {
                action_label: "Tabur Kapur Dolomit",
                grams_per_m2,
                target_ph,
                rationale,
            },
            AmendmentAction::ApplyElementalSulfur {
                grams_per_m2,
                target_ph,
                rationale,
            } => AmendmentDto {
                action_label: "Tabur Belerang Elemental",
                grams_per_m2,
                target_ph,
                rationale,
            },
        }),
        confidence: p.confidence.value(),
        provenance: p.provenance,
    }
}

fn plant_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

async fn forecast_plot(
    State(platform): State<Arc<OrmPlatform>>,
    Path(plot_id): Path<PlotId>,
    Query(q): Query<RangeQuery>,
) -> Result<Json<ForecastReportDto>, StatusCode> {
    let (from, to) = resolve_range(&q);
    let report = forecast_from_source(platform.as_ref(), &plot_id, from, to)
        .await
        .map_err(|err| {
            eprintln!("[forecast_plot] gagal menghitung prakiraan {plot_id}: {err}");
            StatusCode::BAD_REQUEST
        })?;
    Ok(Json(ForecastReportDto::from(report)))
}

async fn forecast_device(
    State(platform): State<Arc<OrmPlatform>>,
    Path(device_id): Path<DeviceId>,
    Query(q): Query<RangeQuery>,
) -> Result<Json<ForecastReportDto>, StatusCode> {
    let dev = platform
        .device(&device_id)
        .await
        .map_err(|err| {
            eprintln!("[forecast_device] gagal membaca perangkat {device_id}: {err}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .ok_or(StatusCode::NOT_FOUND)?;
    let plot_id = dev.plot_id.ok_or(StatusCode::NOT_FOUND)?;
    forecast_plot(State(platform), Path(plot_id), Query(q)).await
}

async fn prescription_plot(
    State(platform): State<Arc<OrmPlatform>>,
    Path(plot_id): Path<PlotId>,
    Query(q): Query<RangeQuery>,
) -> Result<Json<PrescriptionDto>, StatusCode> {
    let (from, to) = resolve_range(&q);
    let cfg = DecisionConfig {
        amendment: AmendmentConfig::peatland(),
        ..Default::default()
    };
    let rx = prescribe_from_source(platform.as_ref(), &plot_id, from, to, &cfg)
        .await
        .map_err(|err| {
            eprintln!("[prescription_plot] gagal menghitung preskripsi {plot_id}: {err}");
            StatusCode::BAD_REQUEST
        })?;
    Ok(Json(prescription_to_dto(rx)))
}

async fn prescription_device(
    State(platform): State<Arc<OrmPlatform>>,
    Path(device_id): Path<DeviceId>,
    Query(q): Query<RangeQuery>,
) -> Result<Json<PrescriptionDto>, StatusCode> {
    let dev = platform
        .device(&device_id)
        .await
        .map_err(|err| {
            eprintln!("[prescription_device] gagal membaca perangkat {device_id}: {err}");
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .ok_or(StatusCode::NOT_FOUND)?;
    let plot_id = dev.plot_id.ok_or(StatusCode::NOT_FOUND)?;
    prescription_plot(State(platform), Path(plot_id), Query(q)).await
}

#[derive(Clone)]
struct ExpertRecoState {
    platform: Arc<OrmPlatform>,
    catalog: Arc<dyn PlantCatalog>,
    rules: Arc<dyn RuleRepository>,
}

#[derive(Deserialize)]
struct RecoQuery {
    stage: Option<GrowthStage>,
    hours: Option<i64>,
}

#[derive(Serialize)]
struct PlotRecoDto {
    plot_id: PlotId,
    plot_name: String,
    area_ha: Option<f64>,
    plant_id: Option<String>,
    plant_name: Option<String>,
    stage: GrowthStage,
    sample_count: usize,
    risks: Vec<RiskScore>,
    recommendation: Option<Recommendation>,
    message: Option<String>,
}

async fn expert_recommendations(
    State(st): State<ExpertRecoState>,
    Query(q): Query<RecoQuery>,
) -> Result<Json<Vec<PlotRecoDto>>, StatusCode> {
    let stage = q.stage.unwrap_or(GrowthStage::Vegetative);
    let hours = q.hours.unwrap_or(24).clamp(1, 24 * 366);
    let to = Utc::now();
    let from = to - Duration::hours(hours);

    let plots = st
        .platform
        .list_plots()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let catalog_plants = st
        .catalog
        .list_plants()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let analyzer = ThresholdAnalyzer;
    let evaluator = KnowledgeBaseRuleEvaluator::new(st.rules.clone());

    let mut out = Vec::with_capacity(plots.len());
    for plot in plots {
        let mut resolved_plant_id = plot
            .plant
            .as_deref()
            .map(plant_slug)
            .filter(|s| !s.is_empty());

        if resolved_plant_id.is_none() {
            for p in &catalog_plants {
                if let Ok(assigned) = st.catalog.plots_by_plant(&p.plant_id).await {
                    if assigned.contains(&plot.plot_id) {
                        resolved_plant_id = Some(p.plant_id.0.clone());
                        break;
                    }
                }
            }
        }

        let plant_name = resolved_plant_id.as_deref().map(|pid| {
            catalog_plants
                .iter()
                .find(|p| p.plant_id.0 == pid)
                .map(|p| p.display_name.clone())
                .or_else(|| plot.plant.clone())
                .unwrap_or_else(|| pid.to_string())
        });

        let window = match st.platform.window(&plot.plot_id, from, to).await {
            Ok(w) => w,
            Err(_) => {
                out.push(PlotRecoDto {
                    plot_id: plot.plot_id,
                    plot_name: plot.name,
                    area_ha: plot.area_ha,
                    plant_id: resolved_plant_id,
                    plant_name,
                    stage,
                    sample_count: 0,
                    risks: vec![],
                    recommendation: None,
                    message: Some("Gagal membaca data sensor petak.".into()),
                });
                continue;
            }
        };

        let sample_count = window.readings.len();
        if sample_count == 0 {
            out.push(PlotRecoDto {
                plot_id: plot.plot_id,
                plot_name: plot.name,
                area_ha: plot.area_ha,
                plant_id: resolved_plant_id,
                plant_name,
                stage,
                sample_count: 0,
                risks: vec![],
                recommendation: None,
                message: Some("Menunggu data sensor asli dari ESP32 Modul 1.".into()),
            });
            continue;
        }

        match analyzer.analyze(&window).await {
            Ok(analysis) => {
                let (recommendation, message) = match &resolved_plant_id {
                    Some(pid) => match evaluator
                        .evaluate(&PlantId::new(pid.clone()), stage, &analysis)
                        .await
                    {
                        Ok(rec) => (Some(rec), None),
                        Err(e) => (None, Some(format!("Evaluasi pakar gagal: {e}"))),
                    },
                    None => (
                        None,
                        Some(
                            "Tanaman petak belum ditentukan; tandai petak di Filter Petak.".into(),
                        ),
                    ),
                };
                out.push(PlotRecoDto {
                    plot_id: plot.plot_id,
                    plot_name: plot.name,
                    area_ha: plot.area_ha,
                    plant_id: resolved_plant_id,
                    plant_name,
                    stage,
                    sample_count: analysis.sample_count,
                    risks: analysis.risks,
                    recommendation,
                    message,
                });
            }
            Err(e) => {
                out.push(PlotRecoDto {
                    plot_id: plot.plot_id,
                    plot_name: plot.name,
                    area_ha: plot.area_ha,
                    plant_id: resolved_plant_id,
                    plant_name,
                    stage,
                    sample_count,
                    risks: vec![],
                    recommendation: None,
                    message: Some(format!("Analisis belum tersedia: {e}")),
                });
            }
        }
    }

    Ok(Json(out))
}

async fn seed_expert_knowledge(catalog: &dyn PlantCatalog, rules: &dyn RuleRepository) {
    let nanas = PlantId::new("nanas");
    let padi = PlantId::new("padi-gambut");

    let _ = catalog
        .add_plant(PlantProfile {
            plant_id: nanas.clone(),
            display_name: "Nanas".into(),
            applicable_stages: vec![GrowthStage::Flowering, GrowthStage::Fruiting],
            notes: Some("Peka genangan air; butuh drainase baik".into()),
        })
        .await;
    let _ = catalog
        .add_plant(PlantProfile {
            plant_id: padi.clone(),
            display_name: "Padi Gambut".into(),
            applicable_stages: vec![],
            notes: Some("Toleran kelembapan tinggi".into()),
        })
        .await;

    let nanas_rules = rules.list_rules(&nanas).await.unwrap_or_default();
    if !nanas_rules.iter().any(|r| r.rule_id == "R-NANAS-DRY-1") {
        let _ = rules
            .upsert_rule(TreatmentRule {
                rule_id: "R-NANAS-DRY-1".into(),
                plant_id: nanas,
                stage: Some(GrowthStage::Flowering),
                condition: RuleCondition {
                    risk_kind: RiskKind::Dryness,
                    min_level: RiskLevel::High,
                },
                action: "Siram nanas 2x sehari selama fase berbunga".into(),
                priority: Priority::Urgent,
                rationale: "Nanas sensitif kekeringan saat berbunga; risiko gagal bakal buah"
                    .into(),
                version: String::new(),
                authored_by: UserId::new(),
                updated_at: Utc::now(),
            })
            .await;
    }

    let padi_rules = rules.list_rules(&padi).await.unwrap_or_default();
    if !padi_rules.iter().any(|r| r.rule_id == "R-PADI-WET-1") {
        let _ = rules
            .upsert_rule(TreatmentRule {
                rule_id: "R-PADI-WET-1".into(),
                plant_id: padi,
                stage: None,
                condition: RuleCondition {
                    risk_kind: RiskKind::Waterlogging,
                    min_level: RiskLevel::Medium,
                },
                action: "Buka saluran drainase tersier untuk menurunkan tinggi muka air".into(),
                priority: Priority::Normal,
                rationale: "Genangan berkepanjangan menurunkan aerasi akar padi gambut".into(),
                version: String::new(),
                authored_by: UserId::new(),
                updated_at: Utc::now(),
            })
            .await;
    }
}

/// M6 plugin routes (`/api/v1/plugins/*`) backed by plugins loaded at runtime from the plugin
/// directory (`M6_PLUGIN_DIR`, else the `m6_plugin` default). Stored-reading runs read the M3
/// platform through [`ReadingSource`]; the M5 knowledge-base evaluator is installed as a static
/// plugin so runs still produce recommendations.
async fn plugin_router(platform: Arc<OrmPlatform>, rules: Arc<dyn RuleRepository>) -> Router {
    let root = PluginRoot::resolve(None);
    if let Some(reason) = &root.fallback_reason {
        println!("Plugin M6         : fallback ({reason})");
    }
    let loaded = tokio::task::spawn_blocking(move || {
        let mut manager = PluginManager::open(
            root,
            NativeLoader::with_source_builds(SourceBuilder::default()),
        )?;
        manager
            .registry_mut()
            .install(&KnowledgeBaseRuleEvaluator::new(rules))?;
        let report = manager.load_all()?;
        Ok::<_, ContractError>((manager, report))
    })
    .await;

    match loaded {
        Ok(Ok((manager, report))) => {
            println!(
                "Plugin M6         : {} dimuat dari {}",
                report.loaded.len(),
                manager.root().display()
            );
            for (id, reason) in &report.failed {
                println!("Plugin M6 gagal   : {id}: {reason}");
            }
            let readings: Arc<dyn ReadingSource> = platform;
            m6_plugin::api::router_with_readings(
                Arc::new(std::sync::RwLock::new(manager)),
                Some(readings),
            )
        }
        Ok(Err(error)) => {
            println!("Plugin M6         : tidak aktif ({error})");
            Router::new()
        }
        Err(error) => {
            println!("Plugin M6         : tidak aktif ({error})");
            Router::new()
        }
    }
}
