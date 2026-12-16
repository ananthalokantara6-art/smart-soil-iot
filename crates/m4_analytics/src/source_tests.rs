use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{Duration, TimeZone, Utc};
use soil_contracts::mock::InMemoryReadingStore;
use soil_contracts::reading::NutrientCategory;
use soil_contracts::{
    Alert, AlertLevel, AlertSink, DeviceId, PlotId, QualityFlag, ReadingSink, RiskKind, RiskLevel,
    SoilReading,
};

use super::{
    alerts_from_analysis, analyze_from_source, forecast_from_source, prescribe_from_source,
    publish_alerts_to_sink,
};
use crate::decision::{AmendmentConfig, DecisionConfig};

#[derive(Default)]
struct TestAlertSink {
    raised: Mutex<Vec<Alert>>,
}

#[async_trait]
impl AlertSink for TestAlertSink {
    async fn raise(&self, alert: Alert) -> soil_contracts::Result<()> {
        self.raised.lock().unwrap().push(alert);
        Ok(())
    }
}

fn sample_reading(
    device_id: DeviceId,
    plot_id: PlotId,
    ts: chrono::DateTime<Utc>,
    moisture_pct: f32,
    ph: f32,
    ec_ms_cm: f32,
) -> SoilReading {
    SoilReading {
        device_id,
        plot_id,
        ts,
        moisture_pct,
        temperature_c: 27.5,
        npk_pct: 50.0,
        npk_category: NutrientCategory::Ideal,
        ph,
        ec_ms_cm,
        quality: QualityFlag::Good,
    }
}

#[tokio::test]
async fn source_adapters_pull_from_reading_source_and_run_full_m4() {
    let store = InMemoryReadingStore::new();
    let (dev, plot) = (DeviceId::new(), PlotId::new());
    let start = Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap();

    // 6 sampel setiap 10 menit: tanah mengering dari 45% ke 35% dan agak masam (pH 3.1)
    for i in 0..6 {
        let reading = sample_reading(
            dev,
            plot,
            start + Duration::minutes(10 * i),
            45.0 - (i as f32) * 2.0,
            3.1,
            0.6,
        );
        store.ingest(reading).await.unwrap();
    }

    let end = start + Duration::hours(1);

    let analysis = analyze_from_source(&store, &plot, start, end)
        .await
        .unwrap();
    assert_eq!(analysis.sample_count, 6);
    assert_eq!(analysis.provenance.source, "m4.threshold_risk");
    assert!(analysis
        .risks
        .iter()
        .any(|r| r.kind == RiskKind::Dryness && r.level >= RiskLevel::Medium));

    let forecast = forecast_from_source(&store, &plot, start, end)
        .await
        .unwrap();
    assert_eq!(forecast.sample_count, 6);
    assert!(!forecast.horizons.is_empty());

    let cfg = DecisionConfig {
        amendment: AmendmentConfig::peatland(),
        ..Default::default()
    };
    let rx = prescribe_from_source(&store, &plot, start, end, &cfg)
        .await
        .unwrap();
    assert_eq!(rx.sample_count, 6);
    assert!(rx.irrigation.is_some());
    assert!(rx.amendment.is_some());
}

#[tokio::test]
async fn publish_alerts_to_sink_emits_warning_and_critical_alerts() {
    let store = InMemoryReadingStore::new();
    let sink = TestAlertSink::default();
    let (dev, plot) = (DeviceId::new(), PlotId::new());
    let start = Utc.with_ymd_and_hms(2026, 6, 2, 0, 0, 0).unwrap();

    for i in 0..6 {
        store
            .ingest(sample_reading(
                dev,
                plot,
                start + Duration::minutes(10 * i),
                92.0,
                4.5,
                0.5,
            ))
            .await
            .unwrap();
    }

    let analysis = analyze_from_source(&store, &plot, start, start + Duration::hours(1))
        .await
        .unwrap();
    let derived = alerts_from_analysis(&analysis);
    assert!(!derived.is_empty());

    let published = publish_alerts_to_sink(&analysis, &sink).await.unwrap();
    assert_eq!(published, derived.len());
    let raised = sink.raised.lock().unwrap();
    assert_eq!(raised.len(), published);
    assert!(raised.iter().any(|a| a.level >= AlertLevel::Warning));
}
