use esp_hal::gpio::{DriveMode, Flex, InputConfig, OutputConfig, Pull};
use esp_hal::peripherals::GPIO4;

use crate::sensors::delay_us;

#[derive(Clone, Copy)]
pub struct TemperatureReading {
    pub celsius: f32,
}

/// Menghitung CRC-8 Maxim/Dallas secara murni menggunakan `fold`.
pub fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0u8, |crc, &byte| {
        (0..8)
            .fold((crc, byte), |(c, b), _| {
                let mix = (c ^ b) & 0x01;
                let next_c = if mix != 0 { (c >> 1) ^ 0x8C } else { c >> 1 };
                (next_c, b >> 1)
            })
            .0
    })
}

/// Validasi dan konversi murni 9-byte scratchpad DS18B20 menjadi suhu Celsius.
pub fn parse_scratchpad(scratchpad: &[u8; 9]) -> Option<TemperatureReading> {
    if *scratchpad == [0u8; 9] || *scratchpad == [0xFF; 9] {
        return None;
    }
    if crc8(&scratchpad[..8]) != scratchpad[8] {
        return None;
    }

    let raw = i16::from_le_bytes([scratchpad[0], scratchpad[1]]);
    let celsius = (raw as f32) / 16.0;
    if celsius.is_finite() && (-55.0..=125.0).contains(&celsius) {
        Some(TemperatureReading { celsius })
    } else {
        None
    }
}

pub struct Ds18b20Sensor<'d> {
    pin: Flex<'d>,
}

impl<'d> Ds18b20Sensor<'d> {
    pub fn new(gpio4: GPIO4<'d>) -> Self {
        let mut pin = Flex::new(gpio4);
        pin.apply_output_config(
            &OutputConfig::default()
                .with_drive_mode(DriveMode::OpenDrain)
                .with_pull(Pull::Up),
        );
        pin.apply_input_config(&InputConfig::default().with_pull(Pull::Up));
        pin.set_high();
        pin.set_output_enable(true);
        pin.set_input_enable(true);

        Self { pin }
    }

    fn reset(&mut self) -> bool {
        self.pin.set_low();
        delay_us(480);
        self.pin.set_high();
        delay_us(70);
        let present = self.pin.is_low();
        delay_us(410);
        present
    }

    fn write_bit(&mut self, bit: bool) {
        if bit {
            self.pin.set_low();
            delay_us(6);
            self.pin.set_high();
            delay_us(64);
        } else {
            self.pin.set_low();
            delay_us(60);
            self.pin.set_high();
            delay_us(10);
        }
    }

    fn read_bit(&mut self) -> bool {
        self.pin.set_low();
        delay_us(6);
        self.pin.set_high();
        delay_us(9);
        let bit = self.pin.is_high();
        delay_us(55);
        bit
    }

    fn write_byte(&mut self, mut byte: u8) {
        for _ in 0..8 {
            self.write_bit((byte & 0x01) != 0);
            byte >>= 1;
        }
    }

    fn read_byte(&mut self) -> u8 {
        let mut byte = 0u8;
        for i in 0..8 {
            if self.read_bit() {
                byte |= 1 << i;
            }
        }
        byte
    }

    /// Memicu konversi suhu (butuh ~750ms di dalam chip DS18B20 sebelum dibaca)
    pub fn start_conversion(&mut self) -> bool {
        if !self.reset() {
            return false;
        }
        self.write_byte(0xCC); // Skip ROM
        self.write_byte(0x44); // Convert T
        true
    }

    /// Membaca scratchpad 9-byte dan memvalidasi CRC-8
    pub fn read_temperature(&mut self) -> Option<TemperatureReading> {
        if !self.reset() {
            return None;
        }
        self.write_byte(0xCC); // Skip ROM
        self.write_byte(0xBE); // Read Scratchpad

        let mut scratchpad = [0u8; 9];
        for slot in scratchpad.iter_mut() {
            *slot = self.read_byte();
        }

        parse_scratchpad(&scratchpad)
    }
}
