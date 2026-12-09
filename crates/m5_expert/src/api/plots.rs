//! Handler dashboard pakar untuk pemetaan petak -> tanaman (fitur "filter nama
//! tanaman yang ditanam").

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use soil_contracts::{PlantId, PlotId};

use super::{ApiError, ApiResult, AppState};

#[derive(Serialize)]
pub(super) struct PlotAssignment {
    plot_id: PlotId,
    plant_id: PlantId,
}

/// Fitur "filter nama tanaman yang ditanam": petak aktif untuk satu `plant_id`.
#[derive(Deserialize)]
pub(super) struct PlotsByPlantQuery {
    plant_id: String,
}

pub(super) async fn plots_by_plant(
    State(s): State<AppState>,
    Query(q): Query<PlotsByPlantQuery>,
) -> ApiResult<Vec<PlotId>> {
    let plant_id = PlantId::new(q.plant_id);
    Ok(Json(s.catalog.plots_by_plant(&plant_id).await?))
}

/// Menandai petak sebagai sedang menanam suatu tanaman (dibutuhkan agar filter di atas
/// punya data; biasanya dipanggil M3 saat petani mendaftarkan/mengganti tanaman di petaknya).
/// `plot_id` opsional: dikosongkan untuk membuat id petak baru (berguna untuk demo).
#[derive(Deserialize)]
pub(super) struct AssignPlotRequest {
    plot_id: Option<PlotId>,
    plant_id: String,
}

pub(super) async fn assign_plot(
    State(s): State<AppState>,
    Json(req): Json<AssignPlotRequest>,
) -> Result<(StatusCode, Json<PlotAssignment>), ApiError> {
    let plant_id = PlantId::new(req.plant_id);
    let plot_id = req.plot_id.unwrap_or_else(PlotId::new);
    s.catalog.assign_plot(plot_id, plant_id.clone()).await?;
    Ok((
        StatusCode::CREATED,
        Json(PlotAssignment { plot_id, plant_id }),
    ))
}
