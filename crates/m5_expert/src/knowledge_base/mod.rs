//! Basis aturan perlakuan per tanaman: dashboard pakar fitur "tambah data rekomendasi
//! perlakuan tanaman", dengan versi otomatis dan mesin evaluasi yang mendahulukan aturan
//! pakar sebelum aturan dasar [`crate::BasicRuleEvaluator`].
//!
//! Dipecah jadi dua: [`repository`] (implementasi `RuleRepository` di memori untuk tes
//! dan demo) dan [`evaluator`] (mesin pemilihan aturan + fallback ke aturan dasar).
//! Penyimpanan permanen ada di `OrmPlatform` M3 (Supabase) yang dipakai `soil_server`.

mod evaluator;
mod repository;

pub use evaluator::{KnowledgeBaseRuleEvaluator, ID, VERSION};
pub use repository::InMemoryRuleRepository;
