use esp_hal::Blocking;
use esp_hal::analog::adc::{Adc, AdcPin};
use esp_hal::peripherals::{ADC1, GPIO33};

use crate::config::{ADC_VREF, TDS_DEFAULT_TEMP_C, TDS_K_VALUE, TDS_SAMPLE_COUNT};
use crate::filter::median_u16;

#[derive(Clone, Copy)]
pub struct TdsEcReading {
    pub raw_12bit: u16,
    pub voltage: f32,
    pub ec_ms_cm: f32,
    pub tds_ppm: f32,
    pub temp_compensated: bool,
}

/// Konversi murni median sampel ADC ke EC (mS/cm) dan TDS (ppm) dengan kompensasi suhu.
pub fn raw_to_tds_ec(
    raw_median: u16,
    temp_c: Option<f32>,
    vref: f32,
    k_value: f32,
) -> TdsEcReading {
    let voltage = (raw_median as f32) * (vref / 4095.0);
    let (effective_temp, temp_compensated) = match temp_c {
        Some(t) if t.is_finite() && (0.0..=60.0).contains(&t) => (t, true),
        _ => (TDS_DEFAULT_TEMP_C, false),
    };

    let comp_coeff = 1.0 + 0.02 * (effective_temp - 25.0);
    let comp_v = voltage / comp_coeff;

    let ec_us_cm = if raw_median == 0 {
        0.0
    } else {
        let ec = (133.42 * comp_v * comp_v * comp_v - 255.86 * comp_v * comp_v + 857.39 * comp_v)
            * k_value;
        if ec.is_finite() && ec > 0.0 { ec } else { 0.0 }
    };

    TdsEcReading {
        raw_12bit: raw_median,
        voltage,
        ec_ms_cm: ec_us_cm / 1_000.0,
        tds_ppm: ec_us_cm * 0.5,
        temp_compensated,
    }
}

pub struct TdsEcSensor<'d> {
    pin: AdcPin<GPIO33<'d>, ADC1<'d>>,
    samples: [u16; TDS_SAMPLE_COUNT],
    write_idx: usize,
    count: usize,
}

impl<'d> TdsEcSensor<'d> {
    pub fn new(pin: AdcPin<GPIO33<'d>, ADC1<'d>>) -> Self {
        Self {
            pin,
            samples: [0; TDS_SAMPLE_COUNT],
            write_idx: 0,
            count: 0,
        }
    }

    pub fn reset_samples(&mut self) {
        self.write_idx = 0;
        self.count = 0;
    }

    /// Ambil 1 sampel ADC (dipanggil rutin tiap ~100ms selama fase pengukuran)
    pub fn sample_once(&mut self, adc: &mut Adc<'d, ADC1<'d>, Blocking>) {
        let val = loop {
            if let Ok(v) = adc.read_oneshot(&mut self.pin) {
                break v;
            }
        };
        self.samples[self.write_idx] = val;
        self.write_idx = (self.write_idx + 1) % TDS_SAMPLE_COUNT;
        if self.count < TDS_SAMPLE_COUNT {
            self.count += 1;
        }
    }

    pub fn compute(
        &mut self,
        adc: &mut Adc<'d, ADC1<'d>, Blocking>,
        temp_c: Option<f32>,
    ) -> TdsEcReading {
        if self.count == 0 {
            self.sample_once(adc);
        }

        let raw_median = median_u16::<TDS_SAMPLE_COUNT>(&self.samples[..self.count]).unwrap_or(0);
        raw_to_tds_ec(raw_median, temp_c, ADC_VREF, TDS_K_VALUE)
    }
}
