//! Handler dashboard pakar untuk katalog tanaman (fitur "tambah tanaman").

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use soil_contracts::{GrowthStage, PlantId, PlantProfile};

use super::{bad_request, ApiError, ApiResult, AppState};

pub(super) async fn list_plants(State(s): State<AppState>) -> ApiResult<Vec<PlantProfile>> {
    Ok(Json(s.catalog.list_plants().await?))
}

/// Fitur "tambah tanaman": form dashboard mengirim profil tanaman baru.
#[derive(Deserialize)]
pub(super) struct NewPlantRequest {
    plant_id: String,
    display_name: String,
    #[serde(default)]
    applicable_stages: Vec<GrowthStage>,
    notes: Option<String>,
}

pub(super) async fn add_plant(
    State(s): State<AppState>,
    Json(req): Json<NewPlantRequest>,
) -> Result<(StatusCode, Json<PlantProfile>), ApiError> {
    let plant_id = req.plant_id.trim();
    if plant_id.is_empty() {
        return Err(bad_request("plant_id tidak boleh kosong"));
    }
    if req.display_name.trim().is_empty() {
        return Err(bad_request("display_name tidak boleh kosong"));
    }

    let profile = PlantProfile {
        plant_id: PlantId::new(plant_id),
        display_name: req.display_name,
        applicable_stages: req.applicable_stages,
        notes: req.notes,
    };
    s.catalog.add_plant(profile.clone()).await?;
    Ok((StatusCode::CREATED, Json(profile)))
}
