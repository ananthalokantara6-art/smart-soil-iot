//! Firmware ESP32 (`#![no_std]`) untuk Modul 1 Smart Soil IoT (5 sensor tanah gambut).
//!
//! Arsitektur *Functional Core, Imperative Shell*:
//! - `config`: konstanta kalibrasi dan pewaktuan sensor beserta sumber referensinya.
//! - `cycle`: mesin status murni (*pure state machine*) penjadwalan siklus ukur & cooldown.
//! - `filter`: peredaman noise berbasis statistik urutan (`median_u16`, `trimmed_mean_u16`).
//! - `protocol`: serialisasi NDJSON murni melalui `core::fmt::Display` terpisah dari I/O cetak.
//! - `sensors`: pemisahan fungsi konversi/parser murni dari driver perangkat keras `esp-hal`.

#![no_std]

pub mod config;
pub mod cycle;
pub mod filter;
pub mod protocol;
pub mod sensors;
