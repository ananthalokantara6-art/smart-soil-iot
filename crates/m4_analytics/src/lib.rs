//! M4 - Soil Analytics and Decision Support.

pub mod analytics;
pub mod decision;
pub mod error;
pub mod pipeline;
pub mod presentation;

use std::sync::Arc;

use async_trait::async_trait;
use soil_contracts::{
    AnalysisResult, Analyzer, Plugin, PluginHost, PluginKind, PluginMeta, ReadingWindow, Result,
};

pub const ID: &str = "m4.threshold_risk";
pub const VERSION: &str = "0.1.0";

#[derive(Debug, Clone, Default)]
pub struct ThresholdAnalyzer;

#[async_trait]
impl Analyzer for ThresholdAnalyzer {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: ID.into(),
            name: "Threshold risk analyzer".into(),
            version: VERSION.into(),
            kind: PluginKind::Analytics,
            description: "Analisis tanah terpadu berbasis komputasi fungsional murni".into(),
            requires_contracts_major: 0,
        }
    }

    async fn analyze(&self, window: &ReadingWindow) -> Result<AnalysisResult> {
        pipeline::process_soil_pipeline(window).map_err(Into::into)
    }
}

impl Plugin for ThresholdAnalyzer {
    fn meta(&self) -> PluginMeta {
        Analyzer::meta(self)
    }

    fn register(&self, host: &mut dyn PluginHost) -> Result<()> {
        host.register_analyzer(Arc::new(self.clone()));
        Ok(())
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
