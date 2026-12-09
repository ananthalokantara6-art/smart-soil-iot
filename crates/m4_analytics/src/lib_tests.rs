use super::*;
use chrono::{Duration, Utc};
use soil_contracts::{DeviceId, PlotId, QualityFlag, RiskKind, RiskLevel, SoilReading};

fn window(moisture: f32, count: i64, quality: QualityFlag) -> ReadingWindow {
    let plot = PlotId::new();
    let t0 = Utc::now();
    let readings = (0..count)
        .map(|i| SoilReading {
            device_id: DeviceId::new(),
            plot_id: plot,
            ts: t0 + Duration::minutes(i),
            moisture_pct: moisture,
            temperature_c: 27.0,
            npk_pct: 50.0,
            npk_category: soil_contracts::reading::NutrientCategory::Ideal,
            ph: 4.0,
            ec_ms_cm: 0.5,
            quality,
        })
        .collect();
    ReadingWindow {
        plot_id: plot,
        from: t0,
        to: t0 + Duration::minutes(count),
        readings,
    }
}

#[tokio::test]
async fn waterlogged_soil_is_high_risk() {
    let r = ThresholdAnalyzer
        .analyze(&window(92.0, 30, QualityFlag::Good))
        .await
        .unwrap();
    let wet = r
        .risks
        .iter()
        .find(|x| x.kind == RiskKind::Waterlogging)
        .unwrap();
    assert!(wet.level >= RiskLevel::High);
}

#[tokio::test]
async fn dry_soil_is_high_risk() {
    let r = ThresholdAnalyzer
        .analyze(&window(25.0, 30, QualityFlag::Good))
        .await
        .unwrap();
    let dry = r
        .risks
        .iter()
        .find(|x| x.kind == RiskKind::Dryness)
        .unwrap();
    assert!(dry.level >= RiskLevel::High);
}
