pub mod moisture;
pub mod npk;
pub mod ph_dms;
pub mod tds_ec;
pub mod temperature;

use esp_hal::time::{Duration, Instant};

pub fn delay_ms(ms: u64) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(ms) {}
}

pub fn delay_us(us: u64) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_micros(us) {}
}
