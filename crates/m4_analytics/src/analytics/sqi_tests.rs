use super::*;

fn approx_eq(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn ideal_peat_conditions_yield_perfect_excellent_sqi() {
    let sqi = calculate_sqi(60.0, 4.5, 0.5).expect("input valid");
    assert!(approx_eq(sqi.score, 100.0));
    assert_eq!(sqi.category, SqiCategory::Excellent);
    assert!(approx_eq(sqi.sub_scores.moisture_score, 100.0));
    assert!(approx_eq(sqi.sub_scores.ph_score, 100.0));
    assert!(approx_eq(sqi.sub_scores.ec_score, 100.0));
}

#[test]
fn boundary_values_inside_ideal_bands_score_100() {
    let low_edge = calculate_sqi(45.0, 3.5, 0.0).expect("input valid");
    let high_edge = calculate_sqi(75.0, 5.5, 1.0).expect("input valid");
    assert!(approx_eq(low_edge.score, 100.0));
    assert!(approx_eq(high_edge.score, 100.0));
    assert_eq!(low_edge.category, SqiCategory::Excellent);
    assert_eq!(high_edge.category, SqiCategory::Excellent);
}

#[test]
fn classifies_all_four_sqi_categories_accurately() {
    // Excellent: semua ideal -> 100.0
    let excellent = calculate_sqi(60.0, 4.0, 0.5).unwrap();
    assert_eq!(excellent.category, SqiCategory::Excellent);

    // Good: kelembapan 30% (sub=50), pH 3.0 (sub=75), EC 0.5 (sub=100)
    // score = 0.4*50 + 0.35*75 + 0.25*100 = 20 + 26.25 + 25 = 71.25
    let good = calculate_sqi(30.0, 3.0, 0.5).unwrap();
    assert!(approx_eq(good.score, 71.25));
    assert_eq!(good.category, SqiCategory::Good);

    // Moderate: kelembapan 20% (sub=16.6667), pH 2.5 (sub=50), EC 1.5 (sub=75)
    // score = 0.4*(50/3) + 0.35*50 + 0.25*75 = 6.6667 + 17.5 + 18.75 = 42.9167
    let moderate = calculate_sqi(20.0, 2.5, 1.5).unwrap();
    assert!((moderate.score - 42.916_666_666_666_664).abs() < 1e-6);
    assert_eq!(moderate.category, SqiCategory::Moderate);

    // Critical: kelembapan 10% (sub=0), pH 1.5 (sub=0), EC 3.5 (sub=0) -> 0.0
    let critical = calculate_sqi(10.0, 1.5, 3.5).unwrap();
    assert!(approx_eq(critical.score, 0.0));
    assert_eq!(critical.category, SqiCategory::Critical);
}

#[test]
fn classify_sqi_handles_exact_category_thresholds() {
    assert_eq!(classify_sqi(100.0), SqiCategory::Excellent);
    assert_eq!(classify_sqi(80.0), SqiCategory::Excellent);
    assert_eq!(classify_sqi(79.99), SqiCategory::Good);
    assert_eq!(classify_sqi(60.0), SqiCategory::Good);
    assert_eq!(classify_sqi(59.99), SqiCategory::Moderate);
    assert_eq!(classify_sqi(40.0), SqiCategory::Moderate);
    assert_eq!(classify_sqi(39.99), SqiCategory::Critical);
    assert_eq!(classify_sqi(0.0), SqiCategory::Critical);
}

#[test]
fn waterlogging_and_alkaline_conditions_reduce_score() {
    let cfg = SqiConfig::default();
    // Kelembapan 90% => deviasi 15 dari 75 => sub-skor 50
    assert!(approx_eq(calculate_moisture_subscore(90.0, &cfg), 50.0));
    // pH 6.5 => deviasi 1.0 dari 5.5 => sub-skor 50
    assert!(approx_eq(calculate_ph_subscore(6.5, &cfg), 50.0));
    // EC 2.0 => kelebihan 1.0 dari 1.0 => sub-skor 50
    assert!(approx_eq(calculate_ec_subscore(2.0, &cfg), 50.0));

    let sqi = calculate_sqi(90.0, 6.5, 2.0).unwrap();
    assert!(approx_eq(sqi.score, 50.0));
    assert_eq!(sqi.category, SqiCategory::Moderate);
}

#[test]
fn custom_config_and_weights_affect_result() {
    let cfg = SqiConfig {
        ph_ideal_min: 6.0,
        ph_ideal_max: 6.8,
        weights: SqiWeights {
            moisture: 0.50,
            ph: 0.30,
            ec: 0.20,
        },
        ..SqiConfig::default()
    };
    let sqi = calculate_sqi_with(60.0, 6.4, 0.5, &cfg).unwrap();
    assert!(approx_eq(sqi.score, 100.0));
    assert_eq!(sqi.category, SqiCategory::Excellent);
}

#[test]
fn rejects_physically_invalid_inputs() {
    assert!(matches!(
        calculate_sqi(-1.0, 4.5, 0.5),
        Err(SoilError::InvalidPhysicalRange(_))
    ));
    assert!(matches!(
        calculate_sqi(101.0, 4.5, 0.5),
        Err(SoilError::InvalidPhysicalRange(_))
    ));
    assert!(matches!(
        calculate_sqi(60.0, -0.1, 0.5),
        Err(SoilError::InvalidPhysicalRange(_))
    ));
    assert!(matches!(
        calculate_sqi(60.0, 14.5, 0.5),
        Err(SoilError::InvalidPhysicalRange(_))
    ));
    assert!(matches!(
        calculate_sqi(60.0, 4.5, -0.2),
        Err(SoilError::InvalidPhysicalRange(_))
    ));
    assert!(matches!(
        calculate_sqi(f64::NAN, 4.5, 0.5),
        Err(SoilError::InvalidPhysicalRange(_))
    ));
    assert!(matches!(
        calculate_sqi(60.0, f64::INFINITY, 0.5),
        Err(SoilError::InvalidPhysicalRange(_))
    ));
}

#[test]
fn rejects_invalid_weights_and_config() {
    let bad_sum = SqiConfig {
        weights: SqiWeights {
            moisture: 0.5,
            ph: 0.5,
            ec: 0.5,
        },
        ..SqiConfig::default()
    };
    assert!(matches!(
        calculate_sqi_with(60.0, 4.5, 0.5, &bad_sum),
        Err(SoilError::ComputationError(_))
    ));

    let negative_weight = SqiConfig {
        weights: SqiWeights {
            moisture: 1.2,
            ph: -0.2,
            ec: 0.0,
        },
        ..SqiConfig::default()
    };
    assert!(matches!(
        calculate_sqi_with(60.0, 4.5, 0.5, &negative_weight),
        Err(SoilError::ComputationError(_))
    ));

    let zero_tolerance = SqiConfig {
        ph_tolerance: 0.0,
        ..SqiConfig::default()
    };
    assert!(matches!(
        calculate_sqi_with(60.0, 4.5, 0.5, &zero_tolerance),
        Err(SoilError::ComputationError(_))
    ));
}

#[test]
fn calculate_sqi_is_deterministic() {
    let first = calculate_sqi(52.5, 4.2, 0.8).unwrap();
    let second = calculate_sqi(52.5, 4.2, 0.8).unwrap();
    assert_eq!(first, second);
}
