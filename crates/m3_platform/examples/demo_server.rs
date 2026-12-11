// Server demo M3 dengan data contoh + koneksi ORM (Supabase / PostgreSQL / in-memory)
// + integrasi M4 (Analyzer, Prakiraan Multi-Horizon, dan Preskripsi DSS).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::Json;
use chrono::{DateTime, Duration, Utc};
use m3_platform::devices::DeviceMeta;
use m3_platform::plots::{NewPlot, PlotMeta};
use m3_platform::{api, OrmPlatform};
use m4_analytics::analytics::forecast::{forecast_soil, SoilForecastReport};
use m4_analytics::analytics::sqi::SqiCategory;
use m4_analytics::decision::{prescribe, AmendmentAction, DecisionConfig, Prescription};
use m4_analytics::ThresholdAnalyzer;
use m5_expert::catalog::InMemoryPlantCatalog;
use m5_expert::knowledge_base::{InMemoryRuleRepository, KnowledgeBaseRuleEvaluator};
use serde::{Deserialize, Serialize};
use soil_contracts::mock::FakeSensorGenerator;
use soil_contracts::{
    Alert, AlertLevel, AlertSink, Analyzer, DeviceId, GrowthStage, Parameter, PlantCatalog,
    PlantId, PlantProfile, PlotId, Priority, Provenance, QualityFlag, ReadingSource,
    Recommendation, RiskKind, RiskLevel, RiskScore, RuleCondition, RuleEvaluator, RuleRepository,
    TreatmentRule, TrendDirection, UserId,
};
use std::sync::Arc;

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
    let confidence = (p.sample_count as f32 / 30.0).clamp(0.0, 1.0);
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
        confidence,
        provenance: Provenance {
            source: "m4.decision_dss".into(),
            version: m4_analytics::VERSION.into(),
            method: "prescribe".into(),
            inputs: vec![format!("samples={}", p.sample_count)],
            generated_at: Utc::now(),
        },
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

#[derive(Clone)]
struct ExpertRecoState {
    platform: Arc<OrmPlatform>,
    catalog: Arc<InMemoryPlantCatalog>,
    rules: Arc<InMemoryRuleRepository>,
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
                message: Some("Belum ada pembacaan pada rentang waktu ini.".into()),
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

async fn seed_expert(
    platform: &OrmPlatform,
    catalog: &InMemoryPlantCatalog,
    rules: &InMemoryRuleRepository,
) {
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

    if let Ok(plots) = platform.list_plots().await {
        for plot in plots {
            if let Some(plant) = plot.plant.as_deref() {
                let slug = plant_slug(plant);
                if !slug.is_empty() {
                    let _ = catalog.assign_plot(plot.plot_id, PlantId::new(slug)).await;
                }
            }
        }
    }

    let _ = rules
        .upsert_rule(TreatmentRule {
            rule_id: "R-NANAS-DRY-1".into(),
            plant_id: nanas.clone(),
            stage: Some(GrowthStage::Flowering),
            condition: RuleCondition {
                risk_kind: RiskKind::Dryness,
                min_level: RiskLevel::High,
            },
            action: "Siram nanas 2x sehari selama fase berbunga".into(),
            priority: Priority::Urgent,
            rationale: "Nanas sensitif kekeringan saat berbunga; risiko gagal bakal buah".into(),
            version: String::new(),
            authored_by: UserId::new(),
            updated_at: Utc::now(),
        })
        .await;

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

async fn forecast_plot(
    State(platform): State<Arc<OrmPlatform>>,
    Path(plot_id): Path<PlotId>,
    Query(q): Query<RangeQuery>,
) -> Result<Json<ForecastReportDto>, StatusCode> {
    let (from, to) = resolve_range(&q);
    let window = platform
        .window(&plot_id, from, to)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let report = forecast_soil(&window).map_err(|_| StatusCode::BAD_REQUEST)?;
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
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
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
    let window = platform
        .window(&plot_id, from, to)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let rx = prescribe(&window, &DecisionConfig::default()).map_err(|_| StatusCode::BAD_REQUEST)?;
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
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;
    let plot_id = dev.plot_id.ok_or(StatusCode::NOT_FOUND)?;
    prescription_plot(State(platform), Path(plot_id), Query(q)).await
}

fn plot(name: &str, ha: f64, plant: &str) -> PlotMeta {
    PlotMeta::from_new(NewPlot {
        name: name.into(),
        area_ha: Some(ha),
        plant: Some(plant.into()),
    })
    .expect("data demo valid")
}

async fn seed(
    platform: &OrmPlatform,
    device: DeviceId,
    plot_id: PlotId,
    seed: u64,
    moisture_shift: f32,
    silent_minutes: i64,
) {
    let mut generator = FakeSensorGenerator::new(seed);
    let now = Utc::now();
    for i in (silent_minutes / 10..=288).rev() {
        let ts = now - Duration::minutes(i * 10);
        let mut r = generator.reading(device, plot_id, ts);
        r.moisture_pct += moisture_shift + 6.0 * ((i as f32) / 20.0).sin();
        if i > 0 && i % 40 == 0 {
            r.quality = QualityFlag::Suspect;
        }
        if i > 0 && i % 97 == 0 {
            r.quality = QualityFlag::Bad;
        }
        platform
            .ingest_checked(r)
            .await
            .expect("gagal menyimpan data sensor demo");
    }
}

fn alert(plot_id: PlotId, level: AlertLevel, message: &str, minutes_ago: i64) -> Alert {
    let ts = Utc::now() - Duration::minutes(minutes_ago);
    Alert {
        plot_id,
        ts,
        level,
        message: message.into(),
        provenance: Provenance {
            source: "demo".into(),
            version: "0.1".into(),
            method: "data contoh".into(),
            inputs: vec![],
            generated_at: ts,
        },
    }
}

async fn backfill_to_now(
    platform: &OrmPlatform,
    device: DeviceId,
    plot_id: PlotId,
    seed_no: u64,
    shift: f32,
) {
    let now = Utc::now();
    let latest_ts = platform
        .latest_usable_for_device(&device)
        .await
        .ok()
        .flatten()
        .map(|r| r.ts);

    let start_from = match latest_ts {
        Some(ts) if now - ts > Duration::minutes(10) => {
            let max_back = now - Duration::hours(24);
            if ts > max_back {
                ts
            } else {
                max_back
            }
        }
        Some(_) => return,
        None => now - Duration::hours(24),
    };

    let mut generator = FakeSensorGenerator::new(seed_no + 50);
    let mut cursor = start_from + Duration::minutes(10);
    let mut step: u64 = 0;
    while cursor <= now {
        step = step.wrapping_add(1);
        let mut r = generator.reading(device, plot_id, cursor);
        let wave = 6.0 * ((step as f32) / 12.0).sin();
        r.moisture_pct = (r.moisture_pct + shift + wave).clamp(10.0, 98.0);
        if let Err(err) = platform.ingest_checked(r).await {
            eprintln!("Gagal backfill data untuk {device}: {err}");
            break;
        }
        cursor += Duration::minutes(10);
    }
}

fn spawn_live_simulator(
    platform: Arc<OrmPlatform>,
    targets: Vec<(DeviceId, PlotId, u64, f32)>,
    interval_secs: u64,
) {
    if targets.is_empty() {
        return;
    }
    tokio::spawn(async move {
        let mut nodes: Vec<(DeviceId, PlotId, FakeSensorGenerator, f32)> = targets
            .into_iter()
            .map(|(dev, pid, seed_no, shift)| {
                (dev, pid, FakeSensorGenerator::new(seed_no + 100), shift)
            })
            .collect();
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(interval_secs));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        let mut step: u64 = 0;
        loop {
            ticker.tick().await;
            step = step.wrapping_add(1);
            let now = Utc::now();
            for (device, plot_id, generator, shift) in &mut nodes {
                let mut r = generator.reading(*device, *plot_id, now);
                let wave = 6.0 * ((step as f32) / 12.0).sin();
                r.moisture_pct = (r.moisture_pct + *shift + wave).clamp(10.0, 98.0);
                if let Err(err) = platform.ingest_checked(r).await {
                    eprintln!("Gagal menyimpan pembacaan live untuk {device}: {err}");
                }
            }
        }
    });
}

#[tokio::main]
async fn main() {
    let (platform, is_in_memory) = match std::env::var("DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => {
            println!("Menghubungkan ke database ORM (mode live): {url}");
            (
                Arc::new(OrmPlatform::connect(&url).await.expect("buka database")),
                false,
            )
        }
        _ => {
            println!("DATABASE_URL belum disetel, memakai ORM in-memory (sqlite::memory:)");
            (
                Arc::new(OrmPlatform::open_in_memory().await.expect("buka database")),
                true,
            )
        }
    };

    let args: Vec<String> = std::env::args().collect();
    let force_seed = args.iter().any(|arg| arg == "--seed");
    let disable_live = args.iter().any(|arg| arg == "--no-live");
    let live_secs: u64 = std::env::var("DEMO_LIVE_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(5)
        .max(1);

    let mut live_targets: Vec<(DeviceId, PlotId, u64, f32)> = Vec::new();

    if is_in_memory || force_seed {
        let a = plot("Petak Nanas Gambut Blok A", 1.5, "nanas");
        let b = plot("Petak Padi Rawa Gambut Blok B", 2.2, "padi-gambut");
        let device_a = DeviceId::new();
        let device_b = DeviceId::new();
        let mut resolved_plot_a = a.plot_id;
        let mut resolved_plot_b = b.plot_id;

        for (idx, (meta, default_device, seed_no, shift, silent, name, ext_id)) in [
            (
                &a,
                device_a,
                1,
                0.0,
                0,
                "Node Sensor Gambut Blok A",
                "ESP32-GAMBUT-01",
            ),
            (
                &b,
                device_b,
                2,
                22.0,
                0,
                "Node Sensor Gambut Blok B",
                "ESP32-GAMBUT-02",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let existing = platform
                .device_by_external(ext_id)
                .await
                .expect("cek perangkat");
            let (device, plot_meta) = match existing {
                Some(found) => {
                    let mut m = meta.clone();
                    if let Some(pid) = found.plot_id {
                        m.plot_id = pid;
                    }
                    (found.device_id, m)
                }
                None => (default_device, meta.clone()),
            };

            if idx == 0 {
                resolved_plot_a = plot_meta.plot_id;
            } else {
                resolved_plot_b = plot_meta.plot_id;
            }

            platform
                .register_plot(plot_meta.clone())
                .await
                .expect("simpan petak");

            platform
                .register_device(DeviceMeta {
                    device_id: device,
                    external_id: Some(ext_id.into()),
                    name: name.into(),
                    region: Some("Kalimantan".into()),
                    plot_id: Some(plot_meta.plot_id),
                    plant: plot_meta.plant.clone(),
                })
                .await
                .expect("simpan perangkat");

            seed(&platform, device, plot_meta.plot_id, seed_no, shift, silent).await;
            live_targets.push((device, plot_meta.plot_id, seed_no, shift));
        }
        for al in [
            alert(
                resolved_plot_b,
                AlertLevel::Critical,
                "Risiko genangan air tinggi (kelembapan > 80%)",
                180,
            ),
            alert(
                resolved_plot_b,
                AlertLevel::Warning,
                "Kelembapan mendekati batas atas petak gambut",
                30,
            ),
            alert(
                resolved_plot_a,
                AlertLevel::Info,
                "Kalibrasi pH selesai",
                600,
            ),
        ] {
            platform.raise(al).await.expect("simpan alert");
        }
    } else if !disable_live {
        let existing_devices = platform
            .list_devices()
            .await
            .expect("ambil daftar perangkat");
        for (idx, dev) in existing_devices.into_iter().enumerate() {
            if let Some(pid) = dev.plot_id {
                let shift = if idx % 2 == 1 { 22.0 } else { 0.0 };
                let seed_no = (idx as u64) + 1;
                backfill_to_now(&platform, dev.device_id, pid, seed_no, shift).await;
                live_targets.push((dev.device_id, pid, seed_no, shift));
            }
        }
    }

    if !disable_live && !live_targets.is_empty() {
        println!(
            "Simulator live aktif: mengirim pembacaan baru setiap {live_secs} detik untuk {} perangkat (matikan dengan --no-live)",
            live_targets.len()
        );
        spawn_live_simulator(platform.clone(), live_targets, live_secs);
    }

    let expert_catalog = Arc::new(InMemoryPlantCatalog::new());
    let expert_rules = Arc::new(InMemoryRuleRepository::new());
    seed_expert(&platform, &expert_catalog, &expert_rules).await;

    let expert_reco_router = axum::Router::new()
        .route("/api/v1/recommendations", get(expert_recommendations))
        .with_state(ExpertRecoState {
            platform: platform.clone(),
            catalog: expert_catalog.clone(),
            rules: expert_rules.clone(),
        });

    let expert_router =
        m5_expert::api::router(expert_catalog, expert_rules).merge(expert_reco_router);

    let m4_extra_routes = axum::Router::new()
        .route("/api/v1/plots/{id}/forecast", get(forecast_plot))
        .route("/api/v1/devices/{id}/forecast", get(forecast_device))
        .route("/api/v1/plots/{id}/prescription", get(prescription_plot))
        .route(
            "/api/v1/devices/{id}/prescription",
            get(prescription_device),
        )
        .with_state(platform.clone());

    let app = api::router_with_analyzer(platform, None, Some(Arc::new(ThresholdAnalyzer)))
        .merge(m4_extra_routes)
        .nest("/expert", expert_router);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000")
        .await
        .expect("port 3000 dipakai program lain?");
    println!("Dashboard demo: http://127.0.0.1:3000");
    axum::serve(listener, app).await.expect("server berhenti");
}
