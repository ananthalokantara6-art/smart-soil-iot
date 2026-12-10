use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::analysis::{Confidence, Provenance, RiskKind, RiskLevel};
use crate::ids::{PlantId, PlotId, UserId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrowthStage {
    Seedling,
    Vegetative,
    Flowering,
    Fruiting,
    Harvest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Low,
    Normal,
    Urgent,
}

/// Rujukan ke aturan yang menyala, agar rekomendasi dapat ditelusuri (traceable).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleRef {
    pub rule_id: String,
    pub rule_version: String,
}

/// Keluaran M5. Selalu menyertakan penjelasan dan provenance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recommendation {
    pub plot_id: PlotId,
    pub plant_id: PlantId,
    pub stage: GrowthStage,
    /// Tindakan yang disarankan, mis. irigasi, pengapuran, drainase.
    pub action: String,
    pub priority: Priority,
    pub confidence: Confidence,
    /// Penjelasan langkah demi langkah yang bisa dibaca manusia.
    pub explanation: Vec<String>,
    pub fired_rules: Vec<RuleRef>,
    pub provenance: Provenance,
}

/// Entri katalog tanaman yang dikelola pakar lewat dashboard M5 (fitur "tambah tanaman").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlantProfile {
    pub plant_id: PlantId,
    pub display_name: String,
    pub applicable_stages: Vec<GrowthStage>,
    pub notes: Option<String>,
}

/// Kondisi pemicu satu aturan perlakuan: jenis risiko dan ambang minimum yang menyalakannya.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleCondition {
    pub risk_kind: RiskKind,
    pub min_level: RiskLevel,
}

/// Aturan perlakuan per tanaman yang ditulis/diubah pakar lewat dashboard M5
/// (fitur "tambah data rekomendasi perlakuan tanaman"). `version` naik otomatis
/// setiap `RuleRepository::upsert_rule`, sehingga rekomendasi lama tetap bisa
/// ditelusuri ke versi aturan yang berlaku saat itu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TreatmentRule {
    pub rule_id: String,
    pub plant_id: PlantId,
    /// `None` berarti berlaku di semua fase tumbuh.
    pub stage: Option<GrowthStage>,
    pub condition: RuleCondition,
    pub action: String,
    pub priority: Priority,
    pub rationale: String,
    pub version: String,
    pub authored_by: UserId,
    pub updated_at: DateTime<Utc>,
}
