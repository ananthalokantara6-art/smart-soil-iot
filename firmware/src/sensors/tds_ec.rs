use esp_hal::Blocking;
use esp_hal::analog::adc::{Adc, AdcPin};
use esp_hal::peripherals::{ADC1, GPIO32};

use crate::config::{
    ADC_VREF, TDS_ADC_OFFSET_V, TDS_ADC_OVERSAMPLING, TDS_DEFAULT_TEMP_C, TDS_K_VALUE,
    TDS_SAMPLE_COUNT, TDS_TRIM_COUNT,
};
use crate::filter::trimmed_mean_u16;

#[derive(Clone, Copy)]
pub struct TdsEcReading {
    pub raw_12bit: u16,
    pub voltage: f32,
    pub ec_ms_cm: f32,
    pub tds_ppm: f32,
    pub temp_compensated: bool,
}

/// Konversi murni hasil filter ADC ke EC (mS/cm) dan TDS (ppm) dengan kompensasi suhu dan offset ADC.
pub fn raw_to_tds_ec(
    raw_filtered: u16,
    temp_c: Option<f32>,
    vref: f32,
    adc_offset_v: f32,
    k_value: f32,
) -> TdsEcReading {
    let voltage = if raw_filtered == 0 {
        0.0
    } else {
        let v = (raw_filtered as f32) * (vref / 4095.0) + adc_offset_v;
        if v.is_finite() && v > 0.0 { v } else { 0.0 }
    };

    let (effective_temp, temp_compensated) = match temp_c {
        Some(t) if t.is_finite() && (0.0..=60.0).contains(&t) => (t, true),
        _ => (TDS_DEFAULT_TEMP_C, false),
    };

    let comp_coeff = 1.0 + 0.02 * (effective_temp - 25.0);
    let comp_v = voltage / comp_coeff;

    let ec_us_cm = if voltage <= 0.0 {
        0.0
    } else {
        let ec = (133.42 * comp_v * comp_v * comp_v - 255.86 * comp_v * comp_v + 857.39 * comp_v)
            * k_value;
        if ec.is_finite() && ec > 0.0 { ec } else { 0.0 }
    };

    TdsEcReading {
        raw_12bit: raw_filtered,
        voltage,
        ec_ms_cm: ec_us_cm / 1_000.0,
        tds_ppm: ec_us_cm * 0.5,
        temp_compensated,
    }
}

pub struct TdsEcSensor<'d> {
    pin: AdcPin<GPIO32<'d>, ADC1<'d>>,
    samples: [u16; TDS_SAMPLE_COUNT],
    write_idx: usize,
    count: usize,
}

impl<'d> TdsEcSensor<'d> {
    pub fn new(pin: AdcPin<GPIO32<'d>, ADC1<'d>>) -> Self {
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

    /// Ambil 1 titik sampel dengan oversampling 16x (dipanggil rutin tiap ~100ms selama fase pengukuran)
    pub fn sample_once(&mut self, adc: &mut Adc<'d, ADC1<'d>, Blocking>) {
        let sum: u32 = (0..TDS_ADC_OVERSAMPLING).fold(0u32, |acc, _| {
            let val = loop {
                if let Ok(v) = adc.read_oneshot(&mut self.pin) {
                    break v;
                }
            };
            acc + val as u32
        });

        self.samples[self.write_idx] = (sum / TDS_ADC_OVERSAMPLING as u32) as u16;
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

        let raw_filtered =
            trimmed_mean_u16::<TDS_SAMPLE_COUNT>(&self.samples[..self.count], TDS_TRIM_COUNT)
                .unwrap_or(0);
        raw_to_tds_ec(raw_filtered, temp_c, ADC_VREF, TDS_ADC_OFFSET_V, TDS_K_VALUE)
    }
}