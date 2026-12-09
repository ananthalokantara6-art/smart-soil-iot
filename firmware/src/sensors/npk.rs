use esp_hal::Blocking;
use esp_hal::time::{Duration, Instant};
use esp_hal::uart::Uart;

use crate::config::NPK_TIMEOUT_MS;

#[derive(Clone, Copy)]
pub struct NpkReading {
    pub category_code: u8,
    pub category: &'static str,
    pub npk_pct: f32,
}

/// Parsing murni paket serial NPK `*kode,nilai#` ke skala persentase kontrak `0.0..=100.0`.
pub fn parse_packet(packet: &str) -> Option<NpkReading> {
    let (raw_code, raw_val) = packet.split_once(',')?;
    let code_f: f32 = raw_code.trim().parse().ok()?;
    let value: f32 = raw_val.trim().parse().ok()?;

    if !code_f.is_finite() || !value.is_finite() || !(0.0..=100.0).contains(&value) {
        return None;
    }

    let (category_code, category, base) = if (0.5..1.5).contains(&code_f) {
        (1, "too_little", 0.0)
    } else if (1.5..2.5).contains(&code_f) {
        (2, "ideal", 100.0)
    } else if (2.5..3.5).contains(&code_f) {
        (3, "too_much", 200.0)
    } else {
        return None;
    };

    let npk_pct = ((base + value) / 3.0).clamp(0.0, 100.0);
    Some(NpkReading {
        category_code,
        category,
        npk_pct,
    })
}

pub struct NpkSensor<'d> {
    uart: Uart<'d, Blocking>,
    frame: [u8; 32],
    frame_len: usize,
    in_frame: bool,
    latest: Option<(NpkReading, Instant)>,
}

impl<'d> NpkSensor<'d> {
    pub fn new(uart: Uart<'d, Blocking>) -> Self {
        Self {
            uart,
            frame: [0u8; 32],
            frame_len: 0,
            in_frame: false,
            latest: None,
        }
    }

    /// Kuras semua byte yang tersedia di FIFO UART2 secara non-blocking
    pub fn poll(&mut self) {
        while self.uart.read_ready() {
            let mut byte = [0u8; 1];
            if let Ok(1) = self.uart.read(&mut byte) {
                match byte[0] {
                    b'*' => {
                        self.in_frame = true;
                        self.frame_len = 0;
                    }
                    b'#' if self.in_frame => {
                        self.in_frame = false;
                        if let Ok(text) = core::str::from_utf8(&self.frame[..self.frame_len])
                            && let Some(reading) = parse_packet(text)
                        {
                            self.latest = Some((reading, Instant::now()));
                        }
                        self.frame_len = 0;
                    }
                    b if self.in_frame => {
                        if self.frame_len < self.frame.len() {
                            self.frame[self.frame_len] = b;
                            self.frame_len += 1;
                        } else {
                            self.in_frame = false;
                            self.frame_len = 0;
                        }
                    }
                    _ => {}
                }
            } else {
                break;
            }
        }
    }

    pub fn latest_fresh(&self) -> Option<NpkReading> {
        let (reading, ts) = self.latest?;
        if ts.elapsed() <= Duration::from_millis(NPK_TIMEOUT_MS) {
            Some(reading)
        } else {
            None
        }
    }
}
