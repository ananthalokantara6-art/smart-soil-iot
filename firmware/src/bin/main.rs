//! Titik masuk (*Imperative Shell*) firmware ESP32 untuk 5 sensor tanah gambut Modul 1.
//!
//! Seluruh logika penjadwalan (`cycle::step_cycle`), penyaringan (`filter`), konversi fisika
//! (`sensors::*::raw_to_*` / `parse_*`), dan pemformatan NDJSON (`protocol::Display`) dipisah
//! sebagai **Functional Core** murni. File ini hanya membungkus inisialisasi peripheral
//! `esp-hal` serta mengeksekusi `StepActions` pada loop utama.

#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use esp_backtrace as _;
use esp_hal::Blocking;
use esp_hal::analog::adc::{Adc, AdcConfig, Attenuation};
use esp_hal::clock::CpuClock;
use esp_hal::gpio::{Level, Output, OutputConfig};
use esp_hal::main;
use esp_hal::peripherals::{ADC1, Peripherals};
use esp_hal::time::Instant;
use esp_hal::uart::{Config as UartConfig, Uart};

use esp32_firmware::config::NPK_BAUDRATE;
use esp32_firmware::cycle::{CycleState, StepActions, step_cycle};
use esp32_firmware::protocol::{Snapshot, emit_progress, emit_snapshot};
use esp32_firmware::sensors::{
    moisture::MoistureSensor, npk::NpkSensor, ph_dms::PhDmsSensor, tds_ec::TdsEcSensor,
    temperature::Ds18b20Sensor,
};

esp_bootloader_esp_idf::esp_app_desc!();

/// Bundel seluruh lima sensor tanah Modul 1 beserta peripheral `ADC1` bersama.
///
/// **Mengapa `ADC1` dipegang bersama?**
/// Tiga sensor analog (`Soil Moisture @ D34`, `pH + DMS @ D35`, dan `TDS/EC @ D32`)
/// secara fisik terhubung ke unit `ADC1` yang sama di chip ESP32. Aturan *ownership* Rust
/// mengharuskan satu instance `Adc<ADC1>` dipinjam bergantian saat membaca tiap sensor.
struct SoilSensorRig<'d> {
    /// Unit konverter analog-ke-digital `ADC1` bersama (D34, D35, D32).
    adc1: Adc<'d, ADC1<'d>, Blocking>,
    /// 1. Sensor Soil Moisture kapasitif (`DFRobot SEN0308 @ GPIO34`).
    moisture: MoistureSensor<'d>,
    /// 2. Sensor Suhu Tanah digital (`DS18B20 1-Wire @ GPIO4`).
    temperature: Ds18b20Sensor<'d>,
    /// 3. Sensor NPK Serial komposit (`UART2 9600 bps @ GPIO16 RX2`).
    npk: Option<NpkSensor<'d>>,
    /// 4. Sensor pH Tanah + Modul DMS (`GPIO35 ADC`, `GPIO13 DMS`, `GPIO2 LED`).
    ph_dms: PhDmsSensor<'d>,
    /// 5. Sensor Gravity TDS/EC V1.0 (`DFRobot SEN0244 @ GPIO32`).
    tds_ec: TdsEcSensor<'d>,
}

impl<'d> SoilSensorRig<'d> {
    /// Menginisialisasi peripheral `ADC1` bersama dan kelima modul sensor tanah sesuai peta pin.
    fn init(peripherals: Peripherals) -> Self {
        // Konfigurasi ADC1 bersama (attenuation 11 dB -> rentang penuh hingga ~3.3 V)
        let mut adc1_config = AdcConfig::new();
        let moisture_pin = adc1_config.enable_pin(peripherals.GPIO34, Attenuation::_11dB);
        let ph_pin = adc1_config.enable_pin(peripherals.GPIO35, Attenuation::_11dB);
        let tds_pin = adc1_config.enable_pin(peripherals.GPIO32, Attenuation::_11dB);
        let adc1 = Adc::new(peripherals.ADC1, adc1_config);

        // 1. Soil Moisture (D34)
        let moisture = MoistureSensor::new(moisture_pin);

        // 2. Suhu Tanah DS18B20 (D4 / 1-Wire)
        let temperature = Ds18b20Sensor::new(peripherals.GPIO4);

        // 3. NPK Serial (D16 / UART2 9600 bps)
        let npk = Uart::new(
            peripherals.UART2,
            UartConfig::default().with_baudrate(NPK_BAUDRATE),
        )
        .ok()
        .map(|uart| NpkSensor::new(uart.with_rx(peripherals.GPIO16).with_tx(peripherals.GPIO17)));

        // 4. pH Tanah + Modul DMS (D35 sinyal, D13 kontrol aktif-LOW, D2 LED indikator)
        let dms_out = Output::new(peripherals.GPIO13, Level::High, OutputConfig::default());
        let led_out = Output::new(peripherals.GPIO2, Level::Low, OutputConfig::default());
        let ph_dms = PhDmsSensor::new(ph_pin, dms_out, led_out);

        // 5. Gravity TDS / EC Meter (D32)
        let tds_ec = TdsEcSensor::new(tds_pin);

        Self {
            adc1,
            moisture,
            temperature,
            npk,
            ph_dms,
            tds_ec,
        }
    }

    /// Memulai siklus pengukuran baru: mengaktifkan eksitasi DMS pH dan mereset buffer TDS/EC.
    fn start_measurement(&mut self) {
        self.ph_dms.start_measurement();
        self.tds_ec.reset_samples();
    }

    /// Menguras byte masuk UART2 untuk sensor NPK secara non-blocking.
    fn poll_npk(&mut self) {
        if let Some(sensor) = self.npk.as_mut() {
            sensor.poll();
        }
    }

    /// Mengambil 1 sampel oversampling 16x untuk sensor TDS/EC (`SEN0244 @ D32`).
    fn sample_tds_ec(&mut self) {
        self.tds_ec.sample_once(&mut self.adc1);
    }

    /// Memicu konversi suhu internal pada sensor `DS18B20` (`GPIO4`).
    fn trigger_temperature(&mut self) -> bool {
        self.temperature.start_conversion()
    }

    /// Membaca kelima sensor secara berurutan pada detik ke-10 untuk membentuk satu `Snapshot`:
    /// 1. **pH** (`read_and_stop` — baca ADC D35 lalu langsung matikan DMS masuk cooldown).
    /// 2. **Temperature** (`DS18B20` — baca scratchpad 9-byte & validasi CRC-8).
    /// 3. **Moisture** (`SEN0308` — median 16 sampel ADC D34).
    /// 4. **TDS/EC** (`SEN0244` — trimmed mean 30 sampel + kompensasi suhu dari DS18B20).
    /// 5. **NPK** (`UART2` — ambil paket `*kode,nilai#` terbaru dalam batas timeout 3 detik).
    fn take_snapshot(&mut self, cycle: u32, read_ds18b20: bool) -> Snapshot {
        let ph = self.ph_dms.read_and_stop(&mut self.adc1);
        let temperature = if read_ds18b20 {
            self.temperature.read_temperature()
        } else {
            None
        };
        let moisture = self.moisture.read(&mut self.adc1);
        let tds_ec = self
            .tds_ec
            .compute(&mut self.adc1, temperature.map(|t| t.celsius));
        let npk = self.npk.as_mut().and_then(|sensor| {
            sensor.poll();
            sensor.latest_fresh()
        });

        Snapshot {
            cycle,
            moisture,
            temperature,
            npk,
            ph,
            tds_ec,
        }
    }
}

/// Mengeksekusi seluruh aksi efek samping (`StepActions`) yang diputuskan fungsi murni
/// `step_cycle`, lalu mengembalikan `CycleState` dan pewaktu terbaru.
fn execute_actions(
    rig: &mut SoilSensorRig<'_>,
    next_state: CycleState,
    actions: StepActions,
    phase_started: Instant,
    last_tds_sample: Instant,
) -> (CycleState, Instant, Instant) {
    if actions.sample_tds {
        rig.sample_tds_ec();
    }
    let next_tds_sample = if actions.reset_tds_timer {
        Instant::now()
    } else {
        last_tds_sample
    };

    let state = if actions.trigger_ds18b20 {
        let ready = rig.trigger_temperature();
        next_state.with_ds18b20_ready(ready)
    } else {
        next_state
    };

    if let Some((cycle, elapsed_s, total_s)) = actions.progress {
        emit_progress(cycle, elapsed_s, total_s);
    }

    if actions.take_snapshot {
        let snap = rig.take_snapshot(state.cycle, actions.read_ds18b20);
        emit_snapshot(&snap);
    }

    if actions.start_measurement {
        rig.start_measurement();
    }

    let next_phase_started = if actions.reset_phase_timer {
        Instant::now()
    } else {
        phase_started
    };

    (state, next_phase_started, next_tds_sample)
}

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
#[main]
fn main() -> ! {
    // 80 MHz (default): cukup cepat untuk semua sensor, lebih hemat daya ~30-40 mA saat colok OTG HP
    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::default());
    let peripherals = esp_hal::init(config);

    // Inisialisasi kelima sensor tanah (Moisture, Temperature, NPK, pH+DMS, TDS/EC)
    let mut rig = SoilSensorRig::init(peripherals);

    // Mulai siklus pengukuran #1
    let mut state = CycleState::initial();
    rig.start_measurement();
    emit_progress(state.cycle, 0, state.total_s);

    let mut phase_started = Instant::now();
    let mut last_tds_sample = phase_started;

    // Loop event-driven: Rust no_std tidak menjamin Tail Call Optimization sehingga memakai `loop`
    loop {
        rig.poll_npk();

        let (next_state, actions) = step_cycle(
            state,
            phase_started.elapsed().as_millis(),
            last_tds_sample.elapsed().as_millis(),
        );

        let (updated_state, updated_phase, updated_tds) =
            execute_actions(&mut rig, next_state, actions, phase_started, last_tds_sample);
        state = updated_state;
        phase_started = updated_phase;
        last_tds_sample = updated_tds;
    }
}
