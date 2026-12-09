//! Handler dashboard pakar untuk basis aturan perlakuan (fitur "tambah data
//! rekomendasi/perlakuan tanaman").

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use serde::Deserialize;
use soil_contracts::{
    ContractError, GrowthStage, PlantId, Priority, RiskKind, RiskLevel, RuleCondition,
    TreatmentRule, UserId,
};

use super::{bad_request, ApiError, ApiResult, AppState};

#[derive(Deserialize)]
pub(super) struct ListRulesQuery {
    plant_id: String,
}

pub(super) async fn list_rules(
    State(s): State<AppState>,
    Query(q): Query<ListRulesQuery>,
) -> ApiResult<Vec<TreatmentRule>> {
    let plant_id = PlantId::new(q.plant_id);
    Ok(Json(s.rules.list_rules(&plant_id).await?))
}

/// Fitur "tambah data rekomendasi/perlakuan tanaman": form dashboard pakar.
/// `version` dan `updated_at` ditentukan server (naik otomatis), bukan oleh klien.
#[derive(Deserialize)]
pub(super) struct NewRuleRequest {
    rule_id: String,
    plant_id: String,
    stage: Option<GrowthStage>,
    risk_kind: RiskKind,
    min_level: RiskLevel,
    action: String,
    priority: Priority,
    rationale: String,
    /// Dikosongkan jika dashboard belum punya login pakar; server membuat id anonim.
    authored_by: Option<UserId>,
}

pub(super) async fn upsert_rule(
    State(s): State<AppState>,
    Json(req): Json<NewRuleRequest>,
) -> Result<(StatusCode, Json<TreatmentRule>), ApiError> {
    if req.rule_id.trim().is_empty() {
        return Err(bad_request("rule_id tidak boleh kosong"));
    }
    if req.action.trim().is_empty() {
        return Err(bad_request("action tidak boleh kosong"));
    }

    let plant_id = PlantId::new(req.plant_id);
    s.rules
        .upsert_rule(TreatmentRule {
            rule_id: req.rule_id.clone(),
            plant_id: plant_id.clone(),
            stage: req.stage,
            condition: RuleCondition {
                risk_kind: req.risk_kind,
                min_level: req.min_level,
            },
            action: req.action,
            priority: req.priority,
            rationale: req.rationale,
            version: String::new(), // ditentukan ulang oleh RuleRepository::upsert_rule.
            authored_by: req.authored_by.unwrap_or_else(UserId::new),
            updated_at: Utc::now(),
        })
        .await?;

    // RuleRepository::upsert_rule tidak mengembalikan versi barunya; ambil lagi agar
    // dashboard tahu nomor versi yang baru saja disimpan.
    let saved = s
        .rules
        .list_rules(&plant_id)
        .await?
        .into_iter()
        .find(|r| r.rule_id == req.rule_id)
        .ok_or_else(|| ContractError::Internal("aturan tersimpan tapi tidak ditemukan".into()))?;

    Ok((StatusCode::CREATED, Json(saved)))
}
