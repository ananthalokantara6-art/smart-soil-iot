use esp_hal::Blocking;
use esp_hal::analog::adc::{Adc, AdcPin};
use esp_hal::gpio::Output;
use esp_hal::peripherals::{ADC1, GPIO35};

use crate::config::{ADC_AVG_SAMPLES, PH_INTERCEPT, PH_SLOPE};
use crate::filter::median_u16;
use crate::sensors::delay_ms;

#[derive(Clone, Copy)]
pub struct PhReading {
    pub raw_12bit: u16,
    pub adc_10bit: u16,
    pub value: Option<f32>,
}

/// Konversi murni nilai ADC 12-bit ke skala pH terkalibrasi.
pub fn raw_to_ph(raw_12bit: u16, slope: f32, intercept: f32) -> PhReading {
    let adc_10bit = raw_12bit >> 2;
    let raw_ph = slope * (adc_10bit as f32) + intercept;
    let value = if raw_ph.is_finite() && (0.0..=14.0).contains(&raw_ph) {
        Some(raw_ph)
    } else {
        None
    };

    PhReading {
        raw_12bit,
        adc_10bit,
        value,
    }
}

pub struct PhDmsSensor<'d> {
    pin: AdcPin<GPIO35<'d>, ADC1<'d>>,
    dms: Output<'d>,
    led: Output<'d>,
}

impl<'d> PhDmsSensor<'d> {
    pub fn new(
        pin: AdcPin<GPIO35<'d>, ADC1<'d>>,
        mut dms: Output<'d>,
        mut led: Output<'d>,
    ) -> Self {
        dms.set_high(); // Non-aktif (active-LOW)
        led.set_low();
        Self { pin, dms, led }
    }

    /// Aktifkan DMS (LOW) dan nyalakan LED indikator D2
    pub fn start_measurement(&mut self) {
        self.dms.set_low();
        self.led.set_high();
    }

    /// Baca ADC1 D35 lalu langsung matikan DMS (HIGH) dan LED D2
    pub fn read_and_stop(&mut self, adc: &mut Adc<'d, ADC1<'d>, Blocking>) -> PhReading {
        let mut samples = [0u16; ADC_AVG_SAMPLES];
        for slot in samples.iter_mut() {
            *slot = loop {
                if let Ok(v) = adc.read_oneshot(&mut self.pin) {
                    break v;
                }
            };
            delay_ms(2);
        }

        self.dms.set_high();
        self.led.set_low();

        let raw_12bit = median_u16::<ADC_AVG_SAMPLES>(&samples).unwrap_or(0);
        raw_to_ph(raw_12bit, PH_SLOPE, PH_INTERCEPT)
    }
}
