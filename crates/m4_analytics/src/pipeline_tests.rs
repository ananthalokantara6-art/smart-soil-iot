use super::*;
use chrono::Duration;
use soil_contracts::{DeviceId, PlotId, QualityFlag, SoilReading};

fn make_test_window(count: usize) -> ReadingWindow {
    let (dev, plot) = (DeviceId::new(), PlotId::new());
    let t0 = Utc::now();
    let readings = (0..count)
        .map(|i| SoilReading {
            device_id: dev,
            plot_id: plot,
            ts: t0 + Duration::minutes(10 * i as i64),
            moisture_pct: 60.0 + (i as f32 * 0.5),
            temperature_c: 27.0 + (i as f32 * 0.1),
            npk_pct: 50.0,
            npk_category: soil_contracts::reading::NutrientCategory::Ideal,
            ph: 4.5 - (i as f32 * 0.02),
            ec_ms_cm: 0.5 + (i as f32 * 0.01),
            quality: QualityFlag::Good,
        })
        .collect();
    ReadingWindow {
        plot_id: plot,
        from: t0,
        to: t0 + Duration::minutes(10 * count as i64),
        readings,
    }
}

#[test]
fn pipeline_rejects_empty_dataset() {
    let empty = ReadingWindow {
        plot_id: PlotId::new(),
        from: Utc::now(),
        to: Utc::now(),
        readings: vec![],
    };
    assert!(matches!(
        process_soil_pipeline(&empty),
        Err(SoilError::EmptyDataset)
    ));
}

#[test]
fn pipeline_processes_all_parameters_and_smooths_trends() {
    let window = make_test_window(15);
    let result = process_soil_pipeline(&window).unwrap();

    assert_eq!(result.sample_count, 15);
    // Memastikan tren untuk parameter-parameter yang tersedia dihasilkan
    assert!(result
        .trends
        .iter()
        .any(|t| t.parameter == Parameter::Moisture));
    assert!(result.trends.iter().any(|t| t.parameter == Parameter::Ph));
    assert!(result.trends.iter().any(|t| t.parameter == Parameter::Ec));
    assert!(result
        .trends
        .iter()
        .any(|t| t.parameter == Parameter::Temperature));

    // Memastikan provenance mencakup metadata agregasi dan rata-rata tiap parameter
    assert!(result
        .provenance
        .inputs
        .iter()
        .any(|s| s.contains("aggregation=sma_3")));
    assert!(result
        .provenance
        .inputs
        .iter()
        .any(|s| s.contains("mean_ph=")));
    assert!(result
        .provenance
        .inputs
        .iter()
        .any(|s| s.contains("mean_ec_ms_cm=")));
    assert!(result
        .provenance
        .inputs
        .iter()
        .any(|s| s.contains("sqi_score=")));
    assert!(result
        .provenance
        .inputs
        .iter()
        .any(|s| s.contains("sqi_category=")));
    assert!(result
        .provenance
        .inputs
        .iter()
        .any(|s| s.contains("forecast_12h_moisture_pct=")));
    assert!(result
        .provenance
        .inputs
        .iter()
        .any(|s| s.contains("forecast_12h_sqi=")));
}

#[test]
fn smooth_series_handles_short_input_without_panic() {
    let t0 = Utc::now();
    let short = vec![(t0, 50.0), (t0 + Duration::minutes(10), 52.0)];
    let smoothed = smooth_series(&short);
    assert_eq!(smoothed.len(), 2);
    assert_eq!(smoothed[0].1, 50.0);
}
