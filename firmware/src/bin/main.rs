#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use esp_backtrace as _;
use esp_hal::analog::adc::{Adc, AdcConfig, Attenuation};
use esp_hal::clock::CpuClock;
use esp_hal::gpio::{Level, Output, OutputConfig};
use esp_hal::main;
use esp_hal::time::Instant;
use esp_hal::uart::{Config as UartConfig, Uart};

use esp32_firmware::config::NPK_BAUDRATE;
use esp32_firmware::cycle::{CycleState, step_cycle};
use esp32_firmware::protocol::{Snapshot, emit_progress, emit_snapshot};
use esp32_firmware::sensors::{
    moisture::MoistureSensor, npk::NpkSensor, ph_dms::PhDmsSensor, tds_ec::TdsEcSensor,
    temperature::Ds18b20Sensor,
};

esp_bootloader_esp_idf::esp_app_desc!();

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
#[main]
fn main() -> ! {
    // 80 MHz (default): cukup cepat untuk semua sensor, lebih hemat daya ~30-40 mA saat colok OTG HP
    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::default());
    let peripherals = esp_hal::init(config);

    // --- 1. Inisialisasi ADC1 bersama (D34 Moisture, D35 pH, D33 TDS/EC) ---
    let mut adc1_config = AdcConfig::new();
    let moisture_pin = adc1_config.enable_pin(peripherals.GPIO34, Attenuation::_11dB);
    let ph_pin = adc1_config.enable_pin(peripherals.GPIO35, Attenuation::_11dB);
    let tds_pin = adc1_config.enable_pin(peripherals.GPIO33, Attenuation::_11dB);
    let mut adc1 = Adc::new(peripherals.ADC1, adc1_config);

    // --- 2. Inisialisasi seluruh modul sensor ---
    let mut moisture = MoistureSensor::new(moisture_pin);
    let mut ds18b20 = Ds18b20Sensor::new(peripherals.GPIO4);

    let mut npk = Uart::new(
        peripherals.UART2,
        UartConfig::default().with_baudrate(NPK_BAUDRATE),
    )
    .ok()
    .map(|uart| NpkSensor::new(uart.with_rx(peripherals.GPIO16).with_tx(peripherals.GPIO17)));

    let dms_out = Output::new(peripherals.GPIO13, Level::High, OutputConfig::default());
    let led_out = Output::new(peripherals.GPIO2, Level::Low, OutputConfig::default());
    let mut ph_dms = PhDmsSensor::new(ph_pin, dms_out, led_out);

    let mut tds_ec = TdsEcSensor::new(tds_pin);

    // --- 3. Mulai siklus Auto-Snapshot #1 ---
    let mut state = CycleState::initial();
    ph_dms.start_measurement();
    tds_ec.reset_samples();
    emit_progress(state.cycle, 0, state.total_s);

    let mut phase_started = Instant::now();
    let mut last_tds_sample = phase_started;

    loop {
        if let Some(sensor) = npk.as_mut() {
            sensor.poll();
        }

        let (next_state, actions) = step_cycle(
            state,
            phase_started.elapsed().as_millis(),
            last_tds_sample.elapsed().as_millis(),
        );

        if actions.sample_tds {
            tds_ec.sample_once(&mut adc1);
        }
        if actions.reset_tds_timer {
            last_tds_sample = Instant::now();
        }

        state = if actions.trigger_ds18b20 {
            let ready = ds18b20.start_conversion();
            next_state.with_ds18b20_ready(ready)
        } else {
            next_state
        };

        if let Some((cycle, elapsed_s, total_s)) = actions.progress {
            emit_progress(cycle, elapsed_s, total_s);
        }

        if actions.take_snapshot {
            let ph_reading = ph_dms.read_and_stop(&mut adc1);
            let temp_reading = if state.can_read_ds18b20() {
                ds18b20.read_temperature()
            } else {
                None
            };
            let moisture_reading = moisture.read(&mut adc1);
            let tds_reading = tds_ec.compute(&mut adc1, temp_reading.map(|t| t.celsius));
            let npk_reading = npk.as_mut().and_then(|sensor| {
                sensor.poll();
                sensor.latest_fresh()
            });

            let snap = Snapshot {
                cycle: state.cycle,
                moisture: moisture_reading,
                temperature: temp_reading,
                npk: npk_reading,
                ph: ph_reading,
                tds_ec: tds_reading,
            };
            emit_snapshot(&snap);
        }

        if actions.start_measurement {
            ph_dms.start_measurement();
            tds_ec.reset_samples();
        }

        if actions.reset_phase_timer {
            phase_started = Instant::now();
        }
    }
}
