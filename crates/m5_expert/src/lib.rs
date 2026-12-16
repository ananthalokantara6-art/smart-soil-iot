//! M5 - Sistem pakar khusus tanaman.
//!
//! - [`BasicRuleEvaluator`]: aturan dasar generik (dibaca dari file
//!   `rules/basic_rules.json`), dipakai sebagai fallback.
//! - [`catalog`]: katalog tanaman untuk dashboard pakar.
//! - [`knowledge_base`]: aturan perlakuan per tanaman yang ditulis pakar, beserta mesin
//!   evaluasinya ([`knowledge_base::KnowledgeBaseRuleEvaluator`]).
//! - [`api`]: dashboard pakar lewat HTTP.
//!
//! Penyimpanan permanen (database Supabase/PostgreSQL) disediakan `soil_server` lewat
//! `OrmPlatform` M3 yang mengimplementasikan trait `PlantCatalog` dan `RuleRepository`.

pub mod api;
pub mod catalog;
pub mod knowledge_base;

use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use chrono::Utc;
use serde::Deserialize;
use soil_contracts::{
    AnalysisResult, Confidence, ContractError, GrowthStage, PlantId, Plugin, PluginHost,
    PluginKind, PluginMeta, Priority, Provenance, Recommendation, Result, RiskKind, RiskLevel,
    RuleEvaluator, RuleRef,
};

pub const ID: &str = "m5.basic_rules";
pub const VERSION: &str = "0.1.0";

/// Variabel lingkungan untuk memakai file aturan dasar lain, mis.
/// `M5_BASIC_RULES=/etc/smartsoil/basic_rules.json`.
pub const BASIC_RULES_ENV: &str = "M5_BASIC_RULES";

/// Lokasi bawaan file aturan dasar di repo.
const BASIC_RULES_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/rules/basic_rules.json");

/// Salinan file yang sama, ditanam saat compile, hanya dipakai bila file tidak bisa dibaca
/// (mis. binary dijalankan di mesin lain tanpa folder repo).
const EMBEDDED_BASIC_RULES: &str = include_str!("../rules/basic_rules.json");

/// Satu aturan dasar: menyala bila tingkat risiko `risk_kind` >= `min_level`.
#[derive(Debug, Clone, Deserialize)]
pub struct BasicRule {
    pub rule_id: String,
    pub risk_kind: RiskKind,
    pub min_level: RiskLevel,
    pub action: String,
    pub note: String,
}

/// Aturan yang dipakai bila tidak ada aturan dasar yang menyala.
#[derive(Debug, Clone, Deserialize)]
pub struct DefaultRule {
    pub rule_id: String,
    pub action: String,
    pub note: String,
}

/// Isi file `basic_rules.json`. Urutan `rules` = urutan prioritas pengecekan.
#[derive(Debug, Clone, Deserialize)]
pub struct BasicRuleSet {
    pub rules: Vec<BasicRule>,
    pub default: DefaultRule,
}

impl BasicRuleSet {
    pub fn from_json(json: &str) -> Result<Self> {
        serde_json::from_str(json)
            .map_err(|e| ContractError::Validation(format!("file aturan dasar tidak valid: {e}")))
    }
}

/// Aturan dasar, dibaca dari file **sekali** saat pertama dipakai lalu disimpan di memori.
pub fn basic_rules() -> &'static BasicRuleSet {
    static RULES: OnceLock<BasicRuleSet> = OnceLock::new();
    RULES.get_or_init(load_basic_rules)
}

fn load_basic_rules() -> BasicRuleSet {
    let path = std::env::var(BASIC_RULES_ENV).unwrap_or_else(|_| BASIC_RULES_PATH.to_string());
    std::fs::read_to_string(&path)
        .map_err(|e| ContractError::Storage(format!("gagal membaca {path}: {e}")))
        .and_then(|json| BasicRuleSet::from_json(&json))
        .unwrap_or_else(|e| {
            eprintln!("M5: {e}; memakai salinan aturan dasar bawaan");
            BasicRuleSet::from_json(EMBEDDED_BASIC_RULES)
                .expect("rules/basic_rules.json bawaan harus valid")
        })
}

#[derive(Debug, Clone, Default)]
pub struct BasicRuleEvaluator;

/// Nama tanaman -> id: huruf kecil, bagian non-alfanumerik jadi satu tanda `-`.
/// Contoh: `"  Padi Gambut "` -> `"padi-gambut"`.
pub fn plant_slug(name: &str) -> String {
    name.split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

/// M5 consumes the risk scores produced by M4's `Analyzer`; it does not
/// detect or reinterpret sensor anomalies itself.
pub(crate) fn level_of(analysis: &AnalysisResult, kind: RiskKind) -> RiskLevel {
    analysis
        .risks
        .iter()
        .find(|r| r.kind == kind)
        .map(|r| r.level)
        .unwrap_or(RiskLevel::Low)
}

pub(crate) fn min_confidence(analysis: &AnalysisResult) -> Confidence {
    let min = analysis
        .risks
        .iter()
        .map(|r| r.confidence.value())
        .fold(1.0_f32, f32::min);
    Confidence::new(min)
}

fn priority_for(level: RiskLevel) -> Priority {
    if level == RiskLevel::Critical {
        Priority::Urgent
    } else {
        Priority::Normal
    }
}

/// Fungsi murni: memilih aturan dasar pertama yang menyala (urutan file), atau aturan
/// default bila tidak ada, lalu membentuk `Recommendation`. Tidak ada mutasi.
fn recommend(
    rules: &BasicRuleSet,
    plant: &PlantId,
    stage: GrowthStage,
    analysis: &AnalysisResult,
) -> Recommendation {
    let wet = level_of(analysis, RiskKind::Waterlogging);
    let dry = level_of(analysis, RiskKind::Dryness);

    let (rule_id, action, note, priority) = rules
        .rules
        .iter()
        .map(|rule| (rule, level_of(analysis, rule.risk_kind)))
        .find(|(rule, level)| *level >= rule.min_level)
        .map(|(rule, level)| (&rule.rule_id, &rule.action, &rule.note, priority_for(level)))
        .unwrap_or((
            &rules.default.rule_id,
            &rules.default.action,
            &rules.default.note,
            Priority::Low,
        ));

    Recommendation {
        plot_id: analysis.plot_id,
        plant_id: plant.clone(),
        stage,
        action: action.clone(),
        priority,
        confidence: min_confidence(analysis),
        explanation: vec![
            format!(
                "Tanaman {plant}, fase {stage:?}; risiko waterlogging={wet:?}, kekeringan={dry:?}."
            ),
            format!("{rule_id}: {note}"),
        ],
        fired_rules: vec![RuleRef {
            rule_id: rule_id.clone(),
            rule_version: VERSION.into(),
        }],
        provenance: Provenance {
            source: ID.into(),
            version: VERSION.into(),
            method: "forward_chaining_basic_rules_file".into(),
            inputs: vec![
                format!("analysis_source={}", analysis.provenance.source),
                format!("analysis_version={}", analysis.provenance.version),
                format!("samples={}", analysis.sample_count),
            ],
            generated_at: Utc::now(),
        },
    }
}

#[async_trait]
impl RuleEvaluator for BasicRuleEvaluator {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: ID.into(),
            name: "Basic plant rules".into(),
            version: VERSION.into(),
            kind: PluginKind::ExpertRules,
            description: "Aturan dasar risiko tanah menjadi tindakan, dengan penjelasan".into(),
            requires_contracts_major: 0,
        }
    }

    /// `async` karena kontrak `RuleEvaluator` di `soil_contracts` mendefinisikan `evaluate`
    /// sebagai async: implementasi lain (mis. `KnowledgeBaseRuleEvaluator`) menunggu I/O
    /// database. Versi dasar ini sendiri tidak menunggu apa pun; logikanya di fungsi murni `recommend`.
    async fn evaluate(
        &self,
        plant: &PlantId,
        stage: GrowthStage,
        analysis: &AnalysisResult,
    ) -> Result<Recommendation> {
        Ok(recommend(basic_rules(), plant, stage, analysis))
    }
}

impl Plugin for BasicRuleEvaluator {
    fn meta(&self) -> PluginMeta {
        RuleEvaluator::meta(self)
    }

    fn register(&self, host: &mut dyn PluginHost) -> Result<()> {
        host.register_rule_evaluator(Arc::new(self.clone()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soil_contracts::{PlotId, RiskScore};

    fn analysis(wet: RiskLevel, dry: RiskLevel) -> AnalysisResult {
        let now = Utc::now();
        let score = |kind, level| RiskScore {
            kind,
            score: 0.5,
            level,
            confidence: Confidence::new(0.8),
        };
        AnalysisResult {
            plot_id: PlotId::new(),
            window_from: now,
            window_to: now,
            risks: vec![
                score(RiskKind::Waterlogging, wet),
                score(RiskKind::Dryness, dry),
            ],
            anomalies: vec![],
            trends: vec![],
            sample_count: 24,
            provenance: Provenance {
                source: "test".into(),
                version: "0".into(),
                method: "manual".into(),
                inputs: vec![],
                generated_at: now,
            },
        }
    }

    #[tokio::test]
    async fn wet_soil_recommends_drainage() {
        let rec = BasicRuleEvaluator
            .evaluate(
                &PlantId::new("nanas"),
                GrowthStage::Vegetative,
                &analysis(RiskLevel::Critical, RiskLevel::Low),
            )
            .await
            .unwrap();
        assert!(rec.action.contains("drainase"));
        assert_eq!(rec.priority, Priority::Urgent);
        assert_eq!(rec.fired_rules[0].rule_id, "R-WET-01");
    }

    #[tokio::test]
    async fn no_high_risk_uses_default_rule() {
        let rec = BasicRuleEvaluator
            .evaluate(
                &PlantId::new("nanas"),
                GrowthStage::Vegetative,
                &analysis(RiskLevel::Medium, RiskLevel::Low),
            )
            .await
            .unwrap();
        assert_eq!(rec.fired_rules[0].rule_id, "R-OK-01");
        assert_eq!(rec.priority, Priority::Low);
    }

    #[test]
    fn bundled_basic_rules_file_is_valid() {
        let rules = BasicRuleSet::from_json(EMBEDDED_BASIC_RULES).unwrap();
        let ids: Vec<&str> = rules.rules.iter().map(|r| r.rule_id.as_str()).collect();
        assert_eq!(ids, ["R-WET-01", "R-DRY-01"]);
        assert_eq!(rules.default.rule_id, "R-OK-01");
    }

    #[test]
    fn rules_come_from_json_not_code() {
        // Aturan baru (pH) cukup ditambahkan di file, tanpa mengubah kode.
        let rules = BasicRuleSet::from_json(
            r#"{
                "rules": [{ "rule_id": "R-PH-01", "risk_kind": "ph_shift", "min_level": "high",
                            "action": "Beri kapur dolomit", "note": "pH menyimpang jauh." }],
                "default": { "rule_id": "R-OK-01", "action": "Pertahankan", "note": "aman." }
            }"#,
        )
        .unwrap();
        let mut a = analysis(RiskLevel::Low, RiskLevel::Low);
        a.risks.push(RiskScore {
            kind: RiskKind::PhShift,
            score: 0.9,
            level: RiskLevel::Critical,
            confidence: Confidence::new(0.9),
        });

        let rec = recommend(&rules, &PlantId::new("nanas"), GrowthStage::Vegetative, &a);
        assert_eq!(rec.fired_rules[0].rule_id, "R-PH-01");
        assert_eq!(rec.action, "Beri kapur dolomit");
        assert_eq!(rec.priority, Priority::Urgent);
        assert_eq!(rec.explanation[1], "R-PH-01: pH menyimpang jauh.");
    }

    #[test]
    fn invalid_rules_json_is_rejected() {
        assert!(matches!(
            BasicRuleSet::from_json("{ \"rules\": [] }"),
            Err(ContractError::Validation(_))
        ));
    }

    #[tokio::test]
    async fn fired_rules_are_recorded() {
        let rec = BasicRuleEvaluator
            .evaluate(
                &PlantId::new("nanas"),
                GrowthStage::Fruiting,
                &analysis(RiskLevel::Low, RiskLevel::High),
            )
            .await
            .unwrap();
        assert_eq!(rec.fired_rules[0].rule_id, "R-DRY-01");
        assert!(!rec.explanation.is_empty());
        assert_eq!(rec.provenance.source, ID);
        assert!((rec.confidence.value() - 0.8).abs() < 1e-6);
    }

    #[test]
    fn plant_slug_normalizes_names() {
        assert_eq!(plant_slug("Nanas"), "nanas");
        assert_eq!(plant_slug("  Padi Gambut "), "padi-gambut");
        assert_eq!(plant_slug("padi_gambut"), "padi-gambut");
        assert_eq!(plant_slug("padi--gambut!"), "padi-gambut");
        assert_eq!(plant_slug("---"), "");
        assert_eq!(plant_slug(""), "");
    }

    #[test]
    fn level_of_uses_ph_and_ec_risk_scores_from_m4() {
        let mut a = analysis(RiskLevel::Low, RiskLevel::Low);
        a.risks.push(RiskScore {
            kind: RiskKind::PhShift,
            score: 0.9,
            level: RiskLevel::Critical,
            confidence: Confidence::new(0.9),
        });
        a.risks.push(RiskScore {
            kind: RiskKind::EcAnomaly,
            score: 0.7,
            level: RiskLevel::High,
            confidence: Confidence::new(0.9),
        });

        assert_eq!(level_of(&a, RiskKind::PhShift), RiskLevel::Critical);
        assert_eq!(level_of(&a, RiskKind::EcAnomaly), RiskLevel::High);
        assert_eq!(level_of(&a, RiskKind::Waterlogging), RiskLevel::Low);
    }
}
