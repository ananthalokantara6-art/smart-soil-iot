//! Demonstration plant module: stage-aware rules for pineapple (`nanas`) grown on peat soil.
//!
//! Pineapple tolerates acidic soil but is very sensitive to waterlogging, and needs steady
//! moisture during the seedling and flowering stages.

use async_trait::async_trait;
use chrono::Utc;
use soil_contracts::{
    AnalysisResult, Confidence, ContractError, GrowthStage, PlantId, PluginKind, PluginMeta,
    Priority, Provenance, Recommendation, Result, RiskKind, RiskLevel, RuleEvaluator, RuleRef,
};

const ID: &str = "m6.plant_pineapple";
const VERSION: &str = "0.1.0";
const PLANTS: [&str; 2] = ["nanas", "pineapple"];

/// Rule evaluator for pineapple.
#[derive(Debug, Default)]
pub struct PineappleModule;

fn level(analysis: &AnalysisResult, kind: RiskKind) -> RiskLevel {
    analysis
        .risks
        .iter()
        .find(|r| r.kind == kind)
        .map(|r| r.level)
        .unwrap_or(RiskLevel::Low)
}

fn dryness_threshold(stage: GrowthStage) -> RiskLevel {
    match stage {
        GrowthStage::Seedling | GrowthStage::Flowering => RiskLevel::Medium,
        _ => RiskLevel::High,
    }
}

fn rule(id: &str) -> RuleRef {
    RuleRef {
        rule_id: id.into(),
        rule_version: VERSION.into(),
    }
}

#[async_trait]
impl RuleEvaluator for PineappleModule {
    fn meta(&self) -> PluginMeta {
        PluginMeta {
            id: ID.into(),
            name: "Pineapple plant module".into(),
            version: VERSION.into(),
            kind: PluginKind::PlantModule,
            description: "Stage-aware rules for pineapple on peat soil".into(),
            requires_contracts_major: 0,
        }
    }

    async fn evaluate(
        &self,
        plant: &PlantId,
        stage: GrowthStage,
        analysis: &AnalysisResult,
    ) -> Result<Recommendation> {
        if !PLANTS.contains(&plant.0.as_str()) {
            return Err(ContractError::Validation(format!(
                "{ID} only covers pineapple, not {plant}"
            )));
        }

        let wet = level(analysis, RiskKind::Waterlogging);
        let dry = level(analysis, RiskKind::Dryness);
        let ph = level(analysis, RiskKind::PhShift);
        let dry_limit = dryness_threshold(stage);
        let mut explanation = vec![format!(
            "Pineapple, stage {stage:?}: waterlogging={wet:?}, dryness={dry:?}, pH shift={ph:?}."
        )];

        let (action, priority, fired) = if wet >= RiskLevel::Medium {
            explanation.push(
                "R-PINE-WET: pineapple roots rot quickly in saturated peat; drain the beds.".into(),
            );
            (
                "Open drainage channels and stop irrigation",
                if wet >= RiskLevel::High {
                    Priority::Urgent
                } else {
                    Priority::Normal
                },
                rule("R-PINE-WET"),
            )
        } else if dry >= dry_limit {
            explanation.push(format!(
                "R-PINE-DRY: dryness {dry:?} reaches the {dry_limit:?} limit for stage {stage:?}."
            ));
            (
                "Irrigate lightly and mulch to keep moisture steady",
                if dry >= RiskLevel::High {
                    Priority::Urgent
                } else {
                    Priority::Normal
                },
                rule("R-PINE-DRY"),
            )
        } else if ph >= RiskLevel::High {
            explanation.push(
                "R-PINE-PH: pH moved beyond the 4.5-6.5 pineapple range; lime gently.".into(),
            );
            (
                "Apply a small dose of dolomite lime",
                Priority::Normal,
                rule("R-PINE-PH"),
            )
        } else {
            explanation.push("R-PINE-OK: conditions suit pineapple at this stage.".into());
            (
                "Keep the current management",
                Priority::Low,
                rule("R-PINE-OK"),
            )
        };

        let confidence = analysis
            .risks
            .iter()
            .map(|r| r.confidence.value())
            .fold(1.0_f32, f32::min);

        Ok(Recommendation {
            plot_id: analysis.plot_id,
            plant_id: plant.clone(),
            stage,
            action: action.into(),
            priority,
            confidence: Confidence::new(confidence),
            explanation,
            fired_rules: vec![fired],
            provenance: Provenance {
                source: ID.into(),
                version: VERSION.into(),
                method: "stage_aware_threshold_rules".into(),
                inputs: vec![
                    format!("analysis_source={}", analysis.provenance.source),
                    format!("samples={}", analysis.sample_count),
                ],
                generated_at: Utc::now(),
            },
        })
    }
}

m6_plugin::export_plugin!(rule_evaluator, PineappleModule);
