use super::*;
use chrono::{Duration, TimeZone};
use soil_contracts::{DeviceId, PlotId, QualityFlag, SoilReading};

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap()
}

fn approx_eq(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn evaluate_trend_moisture_rising_falling_and_stable() {
    let start = t0();
    let conf = Confidence::new(0.8);

    let falling = [
        (start, 60.0),
        (start + Duration::hours(1), 58.0),
        (start + Duration::hours(2), 56.0),
    ];
    let t_fall = evaluate_trend(Parameter::Moisture, &falling, conf).unwrap();
    assert_eq!(t_fall.parameter, Parameter::Moisture);
    assert_eq!(t_fall.direction, TrendDirection::Falling);
    assert!(approx_eq(t_fall.slope_per_hour, -2.0));

    let rising = [
        (start, 50.0),
        (start + Duration::hours(1), 51.5),
        (start + Duration::hours(2), 53.0),
    ];
    let t_rise = evaluate_trend(Parameter::Moisture, &rising, conf).unwrap();
    assert_eq!(t_rise.direction, TrendDirection::Rising);
    assert!(approx_eq(t_rise.slope_per_hour, 1.5));

    let stable = [
        (start, 60.0),
        (start + Duration::hours(1), 60.2),
        (start + Duration::hours(2), 60.4),
    ];
    let t_stable = evaluate_trend(Parameter::Moisture, &stable, conf).unwrap();
    assert_eq!(t_stable.direction, TrendDirection::Stable);
    assert!(approx_eq(t_stable.slope_per_hour, 0.2));
}

#[test]
fn evaluate_trend_ph_detects_acidification_alkalization_and_stability() {
    let start = t0();
    let conf = Confidence::new(0.9);

    // Penurunan pH -0.20 per jam -> Falling (ambang 0.05)
    let acidifying = [
        (start, 4.8),
        (start + Duration::minutes(30), 4.7),
        (start + Duration::hours(1), 4.6),
    ];
    let t_fall = evaluate_trend(Parameter::Ph, &acidifying, conf).unwrap();
    assert_eq!(t_fall.parameter, Parameter::Ph);
    assert_eq!(t_fall.direction, TrendDirection::Falling);
    assert!(approx_eq(t_fall.slope_per_hour, -0.2));

    // Kenaikan pH +0.15 per jam -> Rising
    let rising = [
        (start, 4.0),
        (start + Duration::hours(1), 4.15),
        (start + Duration::hours(2), 4.30),
    ];
    let t_rise = evaluate_trend(Parameter::Ph, &rising, conf).unwrap();
    assert_eq!(t_rise.direction, TrendDirection::Rising);
    assert!(approx_eq(t_rise.slope_per_hour, 0.15));

    // Perubahan kecil +0.02 per jam (< 0.05) -> Stable
    let stable = [
        (start, 4.5),
        (start + Duration::hours(1), 4.52),
        (start + Duration::hours(2), 4.54),
    ];
    let t_stable = evaluate_trend(Parameter::Ph, &stable, conf).unwrap();
    assert_eq!(t_stable.direction, TrendDirection::Stable);
    assert!(approx_eq(t_stable.slope_per_hour, 0.02));
}

#[test]
fn evaluate_trend_ec_detects_salinity_rise_drop_and_stability() {
    let start = t0();
    let conf = Confidence::new(0.9);

    // Kenaikan EC +0.30 mS/cm per jam -> Rising (ambang 0.05)
    let rising = [
        (start, 0.50),
        (start + Duration::minutes(30), 0.65),
        (start + Duration::hours(1), 0.80),
    ];
    let t_rise = evaluate_trend(Parameter::Ec, &rising, conf).unwrap();
    assert_eq!(t_rise.parameter, Parameter::Ec);
    assert_eq!(t_rise.direction, TrendDirection::Rising);
    assert!(approx_eq(t_rise.slope_per_hour, 0.30));

    // Penurunan EC -0.10 mS/cm per jam -> Falling
    let falling = [
        (start, 1.20),
        (start + Duration::hours(1), 1.10),
        (start + Duration::hours(2), 1.00),
    ];
    let t_fall = evaluate_trend(Parameter::Ec, &falling, conf).unwrap();
    assert_eq!(t_fall.direction, TrendDirection::Falling);
    assert!(approx_eq(t_fall.slope_per_hour, -0.10));

    // Perubahan kecil -0.02 mS/cm per jam -> Stable
    let stable = [
        (start, 0.60),
        (start + Duration::hours(1), 0.58),
        (start + Duration::hours(2), 0.56),
    ];
    let t_stable = evaluate_trend(Parameter::Ec, &stable, conf).unwrap();
    assert_eq!(t_stable.direction, TrendDirection::Stable);
    assert!(approx_eq(t_stable.slope_per_hour, -0.02));
}

#[test]
fn evaluate_trend_rejects_invalid_or_insufficient_series() {
    let start = t0();
    let conf = Confidence::new(1.0);

    assert_eq!(evaluate_trend(Parameter::Ph, &[], conf), None);
    assert_eq!(evaluate_trend(Parameter::Ec, &[(start, 0.5)], conf), None);
    assert_eq!(
        evaluate_trend(Parameter::Ph, &[(start, 4.0), (start, 4.5)], conf),
        None
    );
    assert_eq!(
        evaluate_trend(
            Parameter::Ec,
            &[(start, f32::NAN), (start + Duration::hours(1), 1.0)],
            conf
        ),
        None
    );
    assert_eq!(
        evaluate_trend(
            Parameter::Ph,
            &[(start, 4.0), (start + Duration::hours(1), f32::INFINITY)],
            conf
        ),
        None
    );
}

#[test]
fn evaluate_multi_parameter_trends_computes_moisture_ph_and_ec_together() {
    let start = t0();
    let (dev, plot) = (DeviceId::new(), PlotId::new());
    // 7 sampel tiap 10 menit (total 1 jam):
    // - moisture turun 6.0 %/jam (Falling)
    // - pH turun 0.30 unit/jam (Falling)
    // - EC naik 0.60 mS/cm/jam (Rising)
    // - suhu konstan 0.0 C/jam (Stable)
    let readings = (0..=6)
        .map(|i| {
            let frac = i as f32 / 6.0;
            SoilReading {
                device_id: dev,
                plot_id: plot,
                ts: start + Duration::minutes(10 * i),
                moisture_pct: 60.0 - 6.0 * frac,
                temperature_c: 27.0,
                npk_pct: 50.0,
                npk_category: soil_contracts::reading::NutrientCategory::Ideal,
                ph: 4.5 - 0.30 * frac,
                ec_ms_cm: 0.5 + 0.60 * frac,
                quality: QualityFlag::Good,
            }
        })
        .collect();
    let window = ReadingWindow {
        plot_id: plot,
        from: start,
        to: start + Duration::hours(1),
        readings,
    };

    let params = [
        Parameter::Moisture,
        Parameter::Ph,
        Parameter::Ec,
        Parameter::Temperature,
    ];
    let trends = evaluate_multi_parameter_trends(&window, &params, Confidence::new(0.8));
    assert_eq!(trends.len(), 4);

    let by_param = |p: Parameter| {
        trends
            .iter()
            .find(|t| t.parameter == p)
            .expect("tren harus ada")
    };

    assert_eq!(
        by_param(Parameter::Moisture).direction,
        TrendDirection::Falling
    );
    assert!(approx_eq(
        by_param(Parameter::Moisture).slope_per_hour,
        -6.0
    ));

    assert_eq!(by_param(Parameter::Ph).direction, TrendDirection::Falling);
    assert!(approx_eq(by_param(Parameter::Ph).slope_per_hour, -0.30));

    assert_eq!(by_param(Parameter::Ec).direction, TrendDirection::Rising);
    assert!(approx_eq(by_param(Parameter::Ec).slope_per_hour, 0.60));

    assert_eq!(
        by_param(Parameter::Temperature).direction,
        TrendDirection::Stable
    );
    assert!(approx_eq(
        by_param(Parameter::Temperature).slope_per_hour,
        0.0
    ));
}

#[test]
fn evaluate_trend_with_respects_custom_thresholds() {
    let start = t0();
    let conf = Confidence::new(1.0);
    let points = [
        (start, 50.0),
        (start + Duration::hours(1), 50.3),
        (start + Duration::hours(2), 50.6),
    ];

    let default_trend = evaluate_trend(Parameter::Moisture, &points, conf).unwrap();
    assert_eq!(default_trend.direction, TrendDirection::Stable);

    let sensitive = TrendThresholds {
        moisture_pct_per_hour: 0.2,
        ..TrendThresholds::default()
    };
    let custom_trend = evaluate_trend_with(Parameter::Moisture, &points, conf, &sensitive).unwrap();
    assert_eq!(custom_trend.direction, TrendDirection::Rising);
}

#[test]
fn evaluate_multi_parameter_trends_handles_unordered_and_non_finite_samples() {
    let start = t0();
    let plot_id = PlotId::new();
    let device_id = DeviceId::new();
    let window = ReadingWindow {
        plot_id,
        from: start,
        to: start + Duration::hours(2),
        readings: vec![
            SoilReading {
                device_id,
                plot_id,
                ts: start + Duration::hours(2),
                moisture_pct: 50.0,
                temperature_c: 26.0,
                npk_pct: 50.0,
                npk_category: soil_contracts::reading::NutrientCategory::Ideal,
                ph: 4.5,
                ec_ms_cm: 0.6,
                quality: QualityFlag::Good,
            },
            SoilReading {
                device_id,
                plot_id,
                ts: start + Duration::hours(1),
                moisture_pct: f32::NAN,
                temperature_c: 26.0,
                npk_pct: 50.0,
                npk_category: soil_contracts::reading::NutrientCategory::Ideal,
                ph: 4.5,
                ec_ms_cm: 0.6,
                quality: QualityFlag::Good,
            },
            SoilReading {
                device_id,
                plot_id,
                ts: start,
                moisture_pct: 60.0,
                temperature_c: 26.0,
                npk_pct: 50.0,
                npk_category: soil_contracts::reading::NutrientCategory::Ideal,
                ph: 4.5,
                ec_ms_cm: 0.6,
                quality: QualityFlag::Good,
            },
        ],
    };

    let trends =
        evaluate_multi_parameter_trends(&window, &[Parameter::Moisture], Confidence::new(1.0));
    assert_eq!(trends.len(), 1);
    assert_eq!(trends[0].direction, TrendDirection::Falling);
    assert!(approx_eq(trends[0].slope_per_hour, -5.0));
}
