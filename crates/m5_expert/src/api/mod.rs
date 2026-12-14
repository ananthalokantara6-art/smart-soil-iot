//! Dashboard pakar M5 lewat HTTP: tambah tanaman, tambah/ubah aturan perlakuan,
//! dan filter petak berdasarkan tanaman yang ditanam. Dipasang terpisah dari
//! dashboard M3 (data time-series) sesuai batas tanggung jawab modul; lihat
//! `docs/modules/m5-expert.md`.
//!
//! Dipecah per domain: [`plants`] (katalog tanaman), [`plots`] (pemetaan petak),
//! [`rules`] (basis aturan perlakuan). File ini cuma router dan tipe bersama
//! (`AppState`, `ApiError`) yang dipakai ketiga submodul lewat `super::`.

mod plants;
mod plots;
mod rules;

use std::sync::Arc;

use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use soil_contracts::{ContractError, PlantCatalog, RuleRepository};

const DASHBOARD_HTML: &str = include_str!("../../web/index.html");
const DASHBOARD_CSS: &str = include_str!("../../web/style.css");
const DASHBOARD_JS: &str = include_str!("../../web/script.js");

#[derive(Clone)]
struct AppState {
    catalog: Arc<dyn PlantCatalog>,
    rules: Arc<dyn RuleRepository>,
}

/// Router dashboard pakar. Di server utama (`soil_server`), `catalog` dan `rules` adalah
/// `OrmPlatform` M3 (database Supabase); di tes dipakai
/// [`crate::catalog::InMemoryPlantCatalog`] dan [`crate::knowledge_base::InMemoryRuleRepository`].
/// Implementasi apa pun boleh selama mengikuti trait `soil_contracts`.
pub fn router(catalog: Arc<dyn PlantCatalog>, rules: Arc<dyn RuleRepository>) -> Router {
    let state = AppState { catalog, rules };
    Router::new()
        .route("/", get(dashboard))
        .route("/style.css", get(style_css))
        .route("/script.js", get(script_js))
        .route(
            "/api/v1/plants",
            get(plants::list_plants).post(plants::add_plant),
        )
        .route(
            "/api/v1/plots",
            get(plots::plots_by_plant).post(plots::assign_plot),
        )
        .route(
            "/api/v1/rules",
            get(rules::list_rules).post(rules::upsert_rule),
        )
        .with_state(state)
}

#[derive(Debug)]
struct ApiError(ContractError);

impl From<ContractError> for ApiError {
    fn from(e: ContractError) -> Self {
        Self(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match self.0 {
            ContractError::Validation(_) => StatusCode::BAD_REQUEST,
            ContractError::NotFound(_) => StatusCode::NOT_FOUND,
            ContractError::Unauthorized => StatusCode::UNAUTHORIZED,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let body = serde_json::json!({ "error": self.0.to_string() });
        (status, Json(body)).into_response()
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;

fn bad_request(msg: impl Into<String>) -> ApiError {
    ApiError(ContractError::Validation(msg.into()))
}

async fn dashboard() -> Html<&'static str> {
    Html(DASHBOARD_HTML)
}

async fn style_css() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        DASHBOARD_CSS,
    )
}

async fn script_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        DASHBOARD_JS,
    )
}

#[cfg(test)]
mod tests;
