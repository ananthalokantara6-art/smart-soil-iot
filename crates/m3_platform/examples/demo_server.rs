//Server demo M3 dengan data palsu, agar dashboard bisa dilihat tanpa M1/M2.

use chrono::{Duration, Utc};
use m3_platform::devices::DeviceMeta;
use m3_platform::plots::{NewPlot, PlotMeta};
use m3_platform::{api, OrmPlatform};
use m4_analytics::ThresholdAnalyzer;
use soil_contracts::mock::FakeSensorGenerator;
use soil_contracts::{Alert, AlertLevel, AlertSink, DeviceId, PlotId, Provenance, QualityFlag};
use std::sync::Arc;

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
        // Variasi harian sederhana supaya grafik tidak datar.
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

#[tokio::main]
async fn main() {
    let platform = match std::env::var("DATABASE_URL") {
        Ok(url) if !url.trim().is_empty() => {
            println!("Menghubungkan ke database ORM: {url}");
            Arc::new(OrmPlatform::connect(&url).await.expect("buka database"))
        }
        _ => {
            println!("DATABASE_URL belum disetel, memakai ORM in-memory (sqlite::memory:)");
            Arc::new(OrmPlatform::open_in_memory().await.expect("buka database"))
        }
    };
    let a = plot("Petak Nanas Gambut Blok A", 1.5, "nanas");
    let b = plot("Petak Padi Rawa Gambut Blok B", 2.2, "padi-gambut");
    let device_a = DeviceId::new();
    let device_b = DeviceId::new();

    for (meta, default_device, seed_no, shift, silent, name, ext_id) in [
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
            45,
            "Node Sensor Gambut Blok B",
            "ESP32-GAMBUT-02",
        ),
    ] {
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
    }
    for al in [
        alert(
            b.plot_id,
            AlertLevel::Critical,
            "Risiko waterlogging tinggi (kelembapan > 80%)",
            180,
        ),
        alert(
            b.plot_id,
            AlertLevel::Warning,
            "Perangkat tidak mengirim data lebih dari 30 menit",
            30,
        ),
        alert(a.plot_id, AlertLevel::Info, "Kalibrasi pH selesai", 600),
    ] {
        platform.raise(al).await.expect("simpan alert");
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000")
        .await
        .expect("port 3000 dipakai program lain?");
    println!("Dashboard demo: http://127.0.0.1:3000");
    let app = api::router_with_analyzer(platform, None, Some(Arc::new(ThresholdAnalyzer)));
    axum::serve(listener, app).await.expect("server berhenti");
}
