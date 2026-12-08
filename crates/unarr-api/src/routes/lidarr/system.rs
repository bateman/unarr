//! What Lidarr answers about itself where it differs from the shared
//! handlers: its tasks by id, its plugins, and its commands while no
//! command runtime runs for it (milestone 6a).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::Value;

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

/// `GET /system/task/{id}`: an id Lidarr does not have is a 204.
pub async fn task(state: State<AppState>, Path(id): Path<i64>) -> ApiResult<Response> {
    let Json(all) = crate::routes::system::tasks(state).await?;
    Ok(match all.into_iter().find(|t| t["id"] == id) {
        Some(t) => Json(t).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    })
}

/// `GET /system/plugins`: Unarr loads no plugin (decision 9).
pub async fn plugins() -> Json<Vec<Value>> {
    Json(Vec::new())
}

/// `GET /command`: no command has run.
pub async fn commands() -> Json<Vec<Value>> {
    Json(Vec::new())
}

/// `GET /command/{id}`: none is known.
pub async fn command(Path(id): Path<i64>) -> ApiError {
    ApiError::ModelNotFound(format!("CommandModel with ID {id} does not exist"))
}
