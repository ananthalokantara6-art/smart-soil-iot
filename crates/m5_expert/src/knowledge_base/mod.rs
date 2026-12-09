//! Basis aturan perlakuan per tanaman: dashboard pakar fitur "tambah data rekomendasi
//! perlakuan tanaman", dengan versi otomatis dan mesin evaluasi yang menggantikan
//! `if/else` tetap di [`crate::BasicRuleEvaluator`] begitu pakar sudah mengisi aturan
//! untuk tanaman tertentu.
//!
//! Dipecah jadi dua: [`repository`] (penyimpanan & versi aturan) dan [`evaluator`]
//! (mesin pemilihan aturan + fallback ke aturan dasar).

mod evaluator;
mod repository;

pub use evaluator::{KnowledgeBaseRuleEvaluator, ID, VERSION};
pub use repository::InMemoryRuleRepository;
