use esp_println::{print, println};

use crate::sensors::{
    moisture::MoistureReading, npk::NpkReading, ph_dms::PhReading, tds_ec::TdsEcReading,
    temperature::TemperatureReading,
};

pub struct Snapshot {
    pub cycle: u32,
    pub moisture: MoistureReading,
    pub temperature: Option<TemperatureReading>,
    pub npk: Option<NpkReading>,
    pub ph: PhReading,
    pub tds_ec: TdsEcReading,
}

pub fn emit_progress(cycle: u32, elapsed_s: u32, total_s: u32) {
    println!(
        "{{\"type\":\"progress\",\"cycle\":{},\"elapsed_s\":{},\"total_s\":{}}}",
        cycle, elapsed_s, total_s
    );
}

pub fn emit_snapshot(snap: &Snapshot) {
    if snap.moisture.pct.is_finite() {
        print!(
            "{{\"type\":\"snapshot\",\"cycle\":{},\"soil_moisture\":{{\"status\":\"ok\",\"raw\":{},\"pct\":{:.1}}},",
            snap.cycle, snap.moisture.raw, snap.moisture.pct
        );
    } else {
        print!(
            "{{\"type\":\"snapshot\",\"cycle\":{},\"soil_moisture\":{{\"status\":\"error\",\"raw\":{},\"pct\":null}},",
            snap.cycle, snap.moisture.raw
        );
    }

    match snap.temperature {
        Some(t) if t.celsius.is_finite() => {
            print!(
                "\"temperature\":{{\"status\":\"ok\",\"c\":{:.2}}},",
                t.celsius
            );
        }
        _ => print!("\"temperature\":{{\"status\":\"error\",\"c\":null}},"),
    }

    match snap.npk {
        Some(n) if n.npk_pct.is_finite() => print!(
            "\"npk\":{{\"status\":\"ok\",\"category_code\":{},\"category\":\"{}\",\"npk_pct\":{:.2}}},",
            n.category_code, n.category, n.npk_pct
        ),
        _ => print!(
            "\"npk\":{{\"status\":\"timeout\",\"category_code\":null,\"category\":null,\"npk_pct\":null}},"
        ),
    }

    match snap.ph.value {
        Some(v) if v.is_finite() => print!(
            "\"ph\":{{\"status\":\"ok\",\"raw_12bit\":{},\"adc_10bit\":{},\"value\":{:.1}}},",
            snap.ph.raw_12bit, snap.ph.adc_10bit, v
        ),
        _ => print!(
            "\"ph\":{{\"status\":\"out_of_range\",\"raw_12bit\":{},\"adc_10bit\":{},\"value\":null}},",
            snap.ph.raw_12bit, snap.ph.adc_10bit
        ),
    }

    if snap.tds_ec.voltage.is_finite()
        && snap.tds_ec.ec_ms_cm.is_finite()
        && snap.tds_ec.tds_ppm.is_finite()
    {
        println!(
            "\"tds_ec\":{{\"status\":\"ok\",\"raw_12bit\":{},\"voltage\":{:.3},\"ec_ms_cm\":{:.3},\"tds_ppm\":{:.1},\"temp_compensated\":{}}}}}",
            snap.tds_ec.raw_12bit,
            snap.tds_ec.voltage,
            snap.tds_ec.ec_ms_cm,
            snap.tds_ec.tds_ppm,
            snap.tds_ec.temp_compensated
        );
    } else {
        println!(
            "\"tds_ec\":{{\"status\":\"error\",\"raw_12bit\":{},\"voltage\":null,\"ec_ms_cm\":null,\"tds_ppm\":null,\"temp_compensated\":{}}}}}",
            snap.tds_ec.raw_12bit, snap.tds_ec.temp_compensated
        );
    }
}
