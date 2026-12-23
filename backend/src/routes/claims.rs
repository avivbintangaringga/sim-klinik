use axum::{Json, Router, extract::State, response::IntoResponse, routing::get};
use serde::Serialize;
use sqlx::{prelude::FromRow, types::Uuid};

use crate::{extractor::Base64Path, models::AppError, state::AppState};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/{id}", get(handle_get))
}

#[derive(Debug, Serialize, FromRow)]
struct Claim {
    no_rawat: String,
    fkpp: Option<Uuid>,
    surat_pernyataan: Option<Uuid>,
    bukti_pelayanan: Option<Uuid>,
}

#[derive(Debug, Serialize)]
struct Response {
    #[serde(flatten)]
    claim: Claim,
    hasil_lab: Vec<Uuid>,
}

async fn handle_get(
    State(state): State<AppState>,
    Base64Path(id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let no_rawat_exists = sqlx::query_scalar!(
        "select exists(select 1 from kamar_inap where no_rawat = ?) as \"exists: bool\"",
        id
    )
    .fetch_one(&state.db)
    .await?;

    if !no_rawat_exists {
        return Err(AppError::NotFound);
    }

    let data = sqlx::query_as::<sqlx::Sqlite, Claim>("select * from claims where no_rawat = ?")
        .bind(&id)
        .fetch_one(&state.db_app)
        .await;

    let claim = match data {
        Ok(claim) => claim,
        Err(sqlx::Error::RowNotFound) => {
            sqlx::query_as::<sqlx::Sqlite, Claim>(
                "insert into claims (no_rawat) values (?) returning *",
            )
            .bind(&id)
            .fetch_one(&state.db_app)
            .await?
        }
        _ => {
            return Err(AppError::Internal(
                "cannot get nor create claim data".into(),
            ));
        }
    };

    let hasil_lab = sqlx::query_scalar::<sqlx::Sqlite, Uuid>(
        "select upload_id from lab_results where no_rawat = ?",
    )
    .bind(id)
    .fetch_all(&state.db_app)
    .await?;

    let response = Response { claim, hasil_lab };

    let json = serde_json::json!(response);
    Ok(Json(json))
}
