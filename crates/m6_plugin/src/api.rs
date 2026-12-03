//! HTTP management interface: a JSON API and a browser page for the plugin system.
//!
//! | Method | Path | Action |
//! |---|---|---|
//! | GET | `/plugins` | Management page |
//! | GET | `/api/v1/plugins` | [`Overview`] |
//! | POST | `/api/v1/plugins/scan` | Rescan and load new plugins |
//! | POST | `/api/v1/plugins/run` | Run enabled plugins on a [`RunRequest`] |
//! | POST | `/api/v1/plugins/{id}/{action}` | `enable`, `disable`, `load`, `unload`, `reload`, `rollback` |
//! | POST | `/api/v1/plugins/{id}/versions/{version}` | Activate and pin a version |
//!
//! The router is self-contained so the orchestrator can merge it into any server.

use std::sync::{Arc, RwLock};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;
use soil_contracts::{
    AnalysisResult, ContractError, GrowthStage, PlantId, ReadingWindow, Recommendation,
};

use crate::manager::{Overview, PluginManager};
use crate::version::Version;

const PAGE: &str = include_str!("../web/plugins.html");

/// Manager shared between the platform and the management interface.
pub type SharedManager = Arc<RwLock<PluginManager>>;

/// Builds the management router.
pub fn router(manager: SharedManager) -> Router {
    Router::new()
        .route("/plugins", get(page))
        .route("/api/v1/plugins", get(overview))
        .route("/api/v1/plugins/scan", post(scan))
        .route("/api/v1/plugins/run", post(run))
        .route("/api/v1/plugins/{id}/{action}", post(action))
        .route("/api/v1/plugins/{id}/versions/{version}", post(activate))
        .with_state(manager)
}

/// API error rendered as `{"error": "..."}`.
#[derive(Debug)]
pub struct ApiError(StatusCode, String);

impl From<ContractError> for ApiError {
    fn from(error: ContractError) -> Self {
        let status = match &error {
            ContractError::NotFound(_) => StatusCode::NOT_FOUND,
            ContractError::Validation(_) => StatusCode::BAD_REQUEST,
            ContractError::Unauthorized => StatusCode::FORBIDDEN,
            ContractError::Plugin(_) => StatusCode::CONFLICT,
            ContractError::Storage(_) | ContractError::Internal(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        ApiError(status, error.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;

fn poisoned() -> ApiError {
    ApiError(
        StatusCode::INTERNAL_SERVER_ERROR,
        "plugin manager lock poisoned".into(),
    )
}

async fn with_manager<T: Send + 'static>(
    manager: SharedManager,
    work: impl FnOnce(&mut PluginManager) -> soil_contracts::Result<T> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(move || {
        let mut guard = manager.write().map_err(|_| poisoned())?;
        work(&mut guard).map_err(ApiError::from)
    })
    .await
    .map_err(|error| ApiError(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
}

async fn page() -> Html<&'static str> {
    Html(PAGE)
}

async fn overview(State(manager): State<SharedManager>) -> ApiResult<Overview> {
    let guard = manager.read().map_err(|_| poisoned())?;
    Ok(Json(guard.overview()))
}

async fn scan(State(manager): State<SharedManager>) -> ApiResult<serde_json::Value> {
    let report = with_manager(manager, |m| m.load_all()).await?;
    Ok(Json(json!(report)))
}

async fn action(
    State(manager): State<SharedManager>,
    Path((id, action)): Path<(String, String)>,
) -> ApiResult<serde_json::Value> {
    let result = with_manager(
        manager,
        move |m| -> soil_contracts::Result<Option<Version>> {
            match action.as_str() {
                "enable" => m.set_enabled(&id, true).map(|_| None),
                "disable" => m.set_enabled(&id, false).map(|_| None),
                "load" => m.load(&id).map(Some),
                "unload" => m.unload(&id).map(|_| None),
                "reload" => m.reload(&id).map(Some),
                "rollback" => m.rollback(&id).map(Some),
                other => Err(ContractError::NotFound(format!("action {other}"))),
            }
        },
    )
    .await?;
    Ok(Json(
        json!({ "ok": true, "version": result.map(|v| v.to_string()) }),
    ))
}

async fn activate(
    State(manager): State<SharedManager>,
    Path((id, version)): Path<(String, String)>,
) -> ApiResult<serde_json::Value> {
    let version: Version = version.parse().map_err(ApiError::from)?;
    with_manager(manager, move |m| m.upgrade(&id, version)).await?;
    Ok(Json(json!({ "ok": true, "version": version.to_string() })))
}

/// Input of `POST /api/v1/plugins/run`.
#[derive(Debug, Clone, Deserialize)]
pub struct RunRequest {
    /// Readings to analyse.
    pub window: ReadingWindow,
    /// Plant for rule evaluation.
    pub plant: PlantId,
    /// Growth stage for rule evaluation.
    pub stage: GrowthStage,
}

/// Result of one plugin call.
#[derive(Debug, Clone, Serialize)]
pub struct RunOutcome<T> {
    /// Plugin that produced the result.
    pub plugin: String,
    /// Analytics plugin whose result was evaluated, for rule evaluations.
    pub input: Option<String>,
    /// Output on success.
    pub result: Option<T>,
    /// Error on failure.
    pub error: Option<String>,
}

impl<T> RunOutcome<T> {
    fn new(plugin: String, input: Option<String>, result: soil_contracts::Result<T>) -> Self {
        match result {
            Ok(value) => Self {
                plugin,
                input,
                result: Some(value),
                error: None,
            },
            Err(error) => Self {
                plugin,
                input,
                result: None,
                error: Some(error.to_string()),
            },
        }
    }
}

/// Output of `POST /api/v1/plugins/run`.
#[derive(Debug, Clone, Serialize)]
pub struct RunResponse {
    /// One entry per enabled analyzer.
    pub analyses: Vec<RunOutcome<AnalysisResult>>,
    /// One entry per enabled evaluator and successful analysis.
    pub recommendations: Vec<RunOutcome<Recommendation>>,
}

async fn run(
    State(manager): State<SharedManager>,
    Json(request): Json<RunRequest>,
) -> ApiResult<RunResponse> {
    let (analyzers, evaluators) = {
        let guard = manager.read().map_err(|_| poisoned())?;
        (guard.registry().analyzers(), guard.registry().evaluators())
    };

    let mut analyses = Vec::new();
    for analyzer in &analyzers {
        let result = analyzer.analyze(&request.window).await;
        analyses.push(RunOutcome::new(analyzer.meta().id, None, result));
    }

    let mut recommendations = Vec::new();
    for analysis in analyses
        .iter()
        .filter_map(|a| a.result.as_ref().map(|r| (&a.plugin, r)))
    {
        for evaluator in &evaluators {
            let result = evaluator
                .evaluate(&request.plant, request.stage, analysis.1)
                .await;
            recommendations.push(RunOutcome::new(
                evaluator.meta().id,
                Some(analysis.0.clone()),
                result,
            ));
        }
    }

    Ok(Json(RunResponse {
        analyses,
        recommendations,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Dummy, FakeLoader, TempDir};
    use std::net::SocketAddr;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    async fn spawn(manager: SharedManager) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, router(manager)).await.unwrap();
        });
        addr
    }

    async fn call(addr: SocketAddr, method: &str, path: &str, body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        let request = format!(
            "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut raw = String::new();
        stream.read_to_string(&mut raw).await.unwrap();
        let status = raw[9..12].parse().unwrap();
        let body = raw.split("\r\n\r\n").nth(1).unwrap_or_default().to_string();
        (status, body)
    }

    fn manager(root: &TempDir) -> SharedManager {
        root.write(
            "p.dyn/plugin.toml",
            "id = \"p.dyn\"\nname = \"Dyn\"\nversion = \"1.0.0\"\nkind = \"analytics\"\nrequires_contracts_major = 0\nlibrary = \"fake\"\n",
        );
        let mut manager = PluginManager::new(root.path(), FakeLoader::default()).unwrap();
        manager
            .registry_mut()
            .install(&Dummy::evaluator("p.static"))
            .unwrap();
        Arc::new(RwLock::new(manager))
    }

    #[tokio::test]
    async fn page_and_overview_are_served() {
        let root = TempDir::new("api-page");
        let addr = spawn(manager(&root)).await;

        let (status, body) = call(addr, "GET", "/plugins", "").await;
        assert_eq!(status, 200);
        assert!(body.contains("<html"));

        let (status, body) = call(addr, "POST", "/api/v1/plugins/scan", "").await;
        assert_eq!(status, 200, "{body}");
        assert!(body.contains("p.dyn@1.0.0"));

        let (status, body) = call(addr, "GET", "/api/v1/plugins", "").await;
        assert_eq!(status, 200);
        let overview: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(overview["plugins"].as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn actions_change_state_and_map_errors() {
        let root = TempDir::new("api-actions");
        let shared = manager(&root);
        let addr = spawn(shared.clone()).await;

        let (status, _) = call(addr, "POST", "/api/v1/plugins/p.static/disable", "").await;
        assert_eq!(status, 200);
        assert!(shared.read().unwrap().registry().evaluators().is_empty());

        let (status, _) = call(addr, "POST", "/api/v1/plugins/nope/enable", "").await;
        assert_eq!(status, 404);
        let (status, _) = call(addr, "POST", "/api/v1/plugins/p.static/explode", "").await;
        assert_eq!(status, 404);
        let (status, _) = call(addr, "POST", "/api/v1/plugins/p.dyn/versions/bad", "").await;
        assert_eq!(status, 400);
        let (status, _) = call(addr, "POST", "/api/v1/plugins/p.dyn/rollback", "").await;
        assert_eq!(status, 409);
    }

    #[tokio::test]
    async fn run_reports_each_plugin() {
        let root = TempDir::new("api-run");
        let shared = manager(&root);
        shared.write().unwrap().load_all().unwrap();
        let addr = spawn(shared).await;
        let body = json!({
            "window": crate::test_support::window(),
            "plant": "nanas",
            "stage": "vegetative",
        })
        .to_string();
        let (status, body) = call(addr, "POST", "/api/v1/plugins/run", &body).await;
        assert_eq!(status, 200, "{body}");
        let response: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(response["analyses"][0]["plugin"], "p.dyn");
        assert!(response["analyses"][0]["error"].is_string());
    }
}
