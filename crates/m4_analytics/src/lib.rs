//! M4 - Soil Analytics and Decision Support.
//!
//! Seluruh pilar utama Modul 4 diekspos langsung di root crate:
//! - **Pipeline analitik terpadu:** [`process_soil_pipeline`], [`ThresholdAnalyzer`]
//! - **Statistik, tren, anomali & risiko:** [`analytics::statistics`], [`evaluate_trend`],
//!   [`evaluate_trend_with`], [`detect_anomalies`], [`evaluate_risks_with`], [`evaluate_risks_full`]
//! - **Indeks Kualitas Tanah (SQI):** [`calculate_sqi`], [`calculate_sqi_with`], [`classify_sqi`]
//! - **Prakiraan kondisi tanah multi-horizon:** [`forecast_soil`], [`forecast_soil_with`]
//! - **Koneksi sumber data & peringatan M3 (`ReadingSource` & `AlertSink`):**
//!   [`analyze_from_source`], [`forecast_from_source`], [`prescribe_from_source`],
//!   [`alerts_from_analysis`], [`publish_alerts_to_sink`]
//! - **Sistem Pendukung Keputusan (DSS):** [`prescribe`], [`calculate_irrigation`],
//!   [`recommend_soil_amendment`]

pub mod analytics;
pub mod decision;
pub mod error;
pub mod pipeline;
pub mod presentation;
pub mod source;

pub use analytics::anomaly::{
    detect_anomalies, evaluate_risks, evaluate_risks_full, evaluate_risks_with,
    is_physically_valid, AcidShockConfig, RiskConfig, RiskInputs, SalinityConfig,
    WaterloggingConfig, RISK_CRITICAL_MIN, RISK_HIGH_MIN, RISK_MEDIUM_MIN,
};
pub use analytics::forecast::{
    forecast_soil, forecast_soil_with, ForecastConfig, HorizonSoilStatus, ParameterForecast,
    SoilForecastReport, ThresholdEta, DEFAULT_HORIZONS_HOURS,
};
pub use analytics::sqi::{
    calculate_sqi, calculate_sqi_with, classify_sqi, SoilQualityIndex, SqiCategory, SqiConfig,
    SqiSubScores, SqiWeights, SQI_EXCELLENT_MIN, SQI_GOOD_MIN, SQI_MODERATE_MIN,
};
pub use analytics::trends::{
    drying_rate_regression, evaluate_multi_parameter_trends, evaluate_trend, evaluate_trend_with,
    slope_per_hour, TrendThresholds,
};
pub use decision::{
    calculate_irrigation, calculate_water_deficit, prescribe, recommend_soil_amendment,
    AmendmentAction, AmendmentConfig, DecisionConfig, IrrigationConfig, IrrigationRecommendation,
    Prescription, SoilTexture,
};
pub use error::{Result as M4Result, SoilError};
pub use pipeline::process_soil_pipeline;
pub use source::{
    alerts_from_analysis, analyze_from_source, forecast_from_source, prescribe_from_source,
    publish_alerts_to_sink,
};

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
