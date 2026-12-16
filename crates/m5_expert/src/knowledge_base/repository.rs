//! Implementasi `RuleRepository` di memori: basis aturan perlakuan per tanaman
//! yang bisa ditulis pakar lewat dashboard, dengan versi otomatis dan riwayat.
//!
//! Dipakai untuk tes dan demo. Server utama (`soil_server`) memakai `OrmPlatform` M3
//! yang menyimpan aturan di database Supabase, lewat trait `RuleRepository` yang sama.

use std::collections::HashMap;
use std::sync::RwLock;

use async_trait::async_trait;
use chrono::Utc;
use soil_contracts::{ContractError, PlantId, Result, RuleRepository, TreatmentRule};

/// Setiap `upsert_rule` dengan `rule_id` yang sudah ada disimpan sebagai entri baru
/// di riwayat; `version` dihitung otomatis (`v1`, `v2`, ...) sehingga pakar tidak
/// perlu (dan tidak bisa) menimpa versi lama.
#[derive(Default)]
pub struct InMemoryRuleRepository {
    /// rule_id -> riwayat versi, versi terbaru di akhir vektor.
    history: RwLock<HashMap<String, Vec<TreatmentRule>>>,
}

impl InMemoryRuleRepository {
    pub fn new() -> Self {
        Self::default()
    }

    /// Riwayat lengkap satu aturan, dari versi pertama ke terbaru. Dipakai untuk
    /// penelusuran (traceability), bukan bagian dari trait kontrak.
    pub fn history_of(&self, rule_id: &str) -> Result<Vec<TreatmentRule>> {
        let guard = self
            .history
            .read()
            .map_err(|_| ContractError::Storage("lock basis aturan rusak".into()))?;
        Ok(guard.get(rule_id).cloned().unwrap_or_default())
    }
}

#[async_trait]
impl RuleRepository for InMemoryRuleRepository {
    async fn list_rules(&self, plant_id: &PlantId) -> Result<Vec<TreatmentRule>> {
        let guard = self
            .history
            .read()
            .map_err(|_| ContractError::Storage("lock basis aturan rusak".into()))?;

        Ok(guard
            .values()
            .filter_map(|versions| versions.last())
            .filter(|rule| &rule.plant_id == plant_id)
            .cloned()
            .collect())
    }

    async fn upsert_rule(&self, rule: TreatmentRule) -> Result<()> {
        push_version(
            self.history
                .write()
                .map_err(|_| ContractError::Storage("lock basis aturan rusak".into()))?
                .entry(rule.rule_id.clone())
                .or_default(),
            rule,
        );
        Ok(())
    }
}

/// Menambah `rule` sebagai versi berikutnya di riwayat: `version` = `v<n+1>`,
/// `updated_at` = sekarang. Nilai `rule` dari klien tidak diubah; dibentuk aturan baru
/// dengan struct update syntax.
fn push_version(versions: &mut Vec<TreatmentRule>, rule: TreatmentRule) {
    versions.push(TreatmentRule {
        version: format!("v{}", versions.len() + 1),
        updated_at: Utc::now(),
        ..rule
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use soil_contracts::{GrowthStage, Priority, RiskKind, RiskLevel, RuleCondition, UserId};

    fn rule(rule_id: &str, plant: &str, stage: Option<GrowthStage>, action: &str) -> TreatmentRule {
        TreatmentRule {
            rule_id: rule_id.into(),
            plant_id: PlantId::new(plant),
            stage,
            condition: RuleCondition {
                risk_kind: RiskKind::Dryness,
                min_level: RiskLevel::High,
            },
            action: action.into(),
            priority: Priority::Urgent,
            rationale: "kekeringan tinggi khas fase berbunga nanas".into(),
            version: "unset".into(),
            authored_by: UserId::new(),
            updated_at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn upsert_rule_assigns_incrementing_version() {
        let repo = InMemoryRuleRepository::new();
        repo.upsert_rule(rule("R-NANAS-01", "nanas", None, "a"))
            .await
            .unwrap();
        repo.upsert_rule(rule("R-NANAS-01", "nanas", None, "b"))
            .await
            .unwrap();

        let history = repo.history_of("R-NANAS-01").unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].version, "v1");
        assert_eq!(history[1].version, "v2");

        let latest = repo.list_rules(&PlantId::new("nanas")).await.unwrap();
        assert_eq!(latest.len(), 1);
        assert_eq!(latest[0].version, "v2");
        assert_eq!(latest[0].action, "b");
    }
}
