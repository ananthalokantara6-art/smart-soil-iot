//! M3 - Soil Data Platform and Visualization.
//!
//! Penyimpanan di database SQLite (`store`), REST API (Axum), agregasi time-series,
//! filter alert, metadata perangkat, dan dashboard web.

pub mod aggregate;
pub mod alerts;
pub mod api;
pub mod devices;
pub mod overview;
pub mod plots;
pub mod store;

pub use store::SqlitePlatform;
