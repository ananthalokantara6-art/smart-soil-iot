use super::*;

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn matches_spec_example_80_liters_192_minutes() {
    // Contoh di dokumen M4: kelembapan 38% -> target 70% = defisit 32%.
    let r = calculate_irrigation(38.0, &IrrigationConfig::default())
        .unwrap()
        .unwrap();
    assert!(close(r.water_volume_liters_per_m2, 80.0));
    assert_eq!(r.recommended_duration_minutes, 192);
    assert!(close(r.moisture_deficit_pct, 32.0));
}

#[test]
fn no_irrigation_when_at_or_above_target() {
    let cfg = IrrigationConfig::default();
    assert_eq!(calculate_irrigation(70.0, &cfg).unwrap(), None);
    assert_eq!(calculate_irrigation(85.0, &cfg).unwrap(), None);
}

#[test]
fn deeper_roots_need_more_water() {
    let shallow = IrrigationConfig {
        root_depth_cm: 10.0,
        ..Default::default()
    };
    let deep = IrrigationConfig {
        root_depth_cm: 40.0,
        ..Default::default()
    };
    let a = calculate_irrigation(50.0, &shallow).unwrap().unwrap();
    let b = calculate_irrigation(50.0, &deep).unwrap().unwrap();
    assert!(close(a.water_volume_liters_per_m2, 20.0));
    assert!(close(b.water_volume_liters_per_m2, 80.0));
}

#[test]
fn duration_rounds_up() {
    // 1% defisit pada akar 25 cm = 2.5 L/m²; emitter 25 L/jam => 6 menit tepat.
    // 1.1% => 2.75 L/m² => 6.6 menit => 7.
    let cfg = IrrigationConfig::default();
    let exact = calculate_irrigation(69.0, &cfg).unwrap().unwrap();
    assert_eq!(exact.recommended_duration_minutes, 6);
    let up = calculate_irrigation(68.9, &cfg).unwrap().unwrap();
    assert_eq!(up.recommended_duration_minutes, 7);
}

#[test]
fn rejects_physically_invalid_input() {
    let cfg = IrrigationConfig::default();
    assert!(calculate_irrigation(-1.0, &cfg).is_err());
    assert!(calculate_irrigation(101.0, &cfg).is_err());
    assert!(calculate_irrigation(f32::NAN, &cfg).is_err());
}

#[test]
fn rejects_invalid_config() {
    let no_flow = IrrigationConfig {
        emitter_flow_lph_per_m2: 0.0,
        ..Default::default()
    };
    assert!(calculate_irrigation(40.0, &no_flow).is_err());
    let no_root = IrrigationConfig {
        root_depth_cm: 0.0,
        ..Default::default()
    };
    assert!(calculate_irrigation(40.0, &no_root).is_err());
}

#[test]
fn water_deficit_is_zero_when_wet_enough() {
    assert_eq!(calculate_water_deficit(80.0, 70.0, 25.0), 0.0);
}
