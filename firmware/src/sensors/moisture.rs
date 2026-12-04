use esp_hal::Blocking;
use esp_hal::analog::adc::{Adc, AdcPin};
use esp_hal::peripherals::{ADC1, GPIO34};

use crate::config::{ADC_AVG_SAMPLES, MOISTURE_DRY_RAW, MOISTURE_WET_RAW};
use crate::filter::median_u16;
use crate::sensors::delay_ms;

#[derive(Clone, Copy)]
pub struct MoistureReading {
    pub raw: u16,
    pub pct: f32,
}

/// Konversi murni nilai mentah ADC ke persentase kelembapan tanah.
pub fn raw_to_moisture(raw: u16, dry_raw: u16, wet_raw: u16) -> MoistureReading {
    let span = (dry_raw as f32) - (wet_raw as f32);
    let pct = if span.abs() > f32::EPSILON {
        (((dry_raw as f32) - (raw as f32)) / span * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    MoistureReading { raw, pct }
}

pub struct MoistureSensor<'d> {
    pin: AdcPin<GPIO34<'d>, ADC1<'d>>,
}

impl<'d> MoistureSensor<'d> {
    pub fn new(pin: AdcPin<GPIO34<'d>, ADC1<'d>>) -> Self {
        Self { pin }
    }

    pub fn read(&mut self, adc: &mut Adc<'d, ADC1<'d>, Blocking>) -> MoistureReading {
        let mut samples = [0u16; ADC_AVG_SAMPLES];
        for slot in samples.iter_mut() {
            *slot = loop {
                if let Ok(v) = adc.read_oneshot(&mut self.pin) {
                    break v;
                }
            };
            delay_ms(2);
        }

        let raw = median_u16::<ADC_AVG_SAMPLES>(&samples).unwrap_or(0);
        raw_to_moisture(raw, MOISTURE_DRY_RAW, MOISTURE_WET_RAW)
    }
}
