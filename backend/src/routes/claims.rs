use axum::{
    Json, Router,
    body::Bytes,
    extract::{Multipart, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use serde::Serialize;
use sqlx::{Execute, Pool, QueryBuilder, Sqlite, prelude::FromRow, types::Uuid};
use tracing::info;

use crate::{
    extractor::Base64Path,
    models::{ApiResponse, AppError},
    routes::uploads::{self, Upload},
    state::AppState,
};

pub fn register_routes() -> Router<AppState> {
    Router::new()
        .route("/{id}", get(handle_get))
        .route("/{id}", post(handle_upload))
}

#[derive(Debug, Serialize, FromRow)]
struct Claim {
    no_rawat: String,
    fkpp: Option<Uuid>,
    surat_pernyataan: Option<Uuid>,
    bukti_pelayanan: Option<Uuid>,
}

#[derive(Debug, Serialize, FromRow)]
struct LabResult {
    id: i64,
    no_rawat: String,
    upload_id: Uuid,
}

#[derive(Debug, Serialize)]
struct Status {
    finished: bool,
    completed: i8,
    required: i8,
}

#[derive(Debug, Serialize)]
struct Response {
    #[serde(flatten)]
    claim: Claim,
    hasil_lab: Vec<Uuid>,
    status: Status,
}

async fn select_or_create_claim(pool: &Pool<Sqlite>, id: &str) -> anyhow::Result<Claim> {
    let data = sqlx::query_as::<sqlx::Sqlite, Claim>("select * from claims where no_rawat = ?")
        .bind(id)
        .fetch_one(pool)
        .await;

    return match data {
        Ok(claim) => Ok(claim),
        Err(sqlx::Error::RowNotFound) => {
            let claim = sqlx::query_as::<sqlx::Sqlite, Claim>(
                "insert into claims (no_rawat) values (?) returning *",
            )
            .bind(id)
            .fetch_one(pool)
            .await?;

            Ok(claim)
        }
        Err(e) => Err(e.into()),
    };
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

    let hasil_lab = sqlx::query_scalar::<sqlx::Sqlite, Uuid>(
        "select upload_id from lab_results where no_rawat = ?",
    )
    .bind(&id)
    .fetch_all(&state.db_app)
    .await?;

    let claim = select_or_create_claim(&state.db_app, &id)
        .await
        .map_err(|e| AppError::Internal(format!("cannot find nor create claim: {e}")))?;

    let response = Response {
        claim,
        hasil_lab,
        status: Status {
            finished: false,
            completed: 5,
            required: 7,
        },
    };

    let json = serde_json::json!(response);
    Ok(Json(json))
}

async fn handle_upload(
    State(state): State<AppState>,
    Base64Path(id): Base64Path,
    mut multipart: Multipart,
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

    let mut fkpp = None;
    let mut surat_pernyataan = None;
    let mut bukti_pelayanan = None;
    let mut hasil_lab: Vec<Bytes> = Vec::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| AppError::BadRequest("bad upload request".into()))?
    {
        let name = field.name().unwrap_or_default().to_owned();
        info!("field name: {name}");

        if !matches!(
            name.as_str(),
            "fkpp" | "surat_pernyataan" | "bukti_pelayanan" | "hasil_lab"
        ) {
            continue;
        }

        let file_name = field.file_name().unwrap_or_default().to_owned();
        let file_data = field
            .bytes()
            .await
            .map_err(|_| AppError::BadRequest("cannot read uploaded file".into()))?;

        if file_name.is_empty() || file_data.is_empty() {
            continue;
        }

        if file_data.len() > state.config.max_upload_size {
            return Err(AppError::BadRequest(format!(
                "{name} is larger than the configured size limit"
            )));
        }

        if !file_data.starts_with(b"%PDF-") {
            return Err(AppError::BadRequest(format!("{name} is not a pdf file")));
        }

        match name.as_str() {
            "fkpp" => fkpp = Some(file_data),
            "surat_pernyataan" => surat_pernyataan = Some(file_data),
            "bukti_pelayanan" => bukti_pelayanan = Some(file_data),
            _ => hasil_lab.push(file_data),
        }
    }

    let claim = select_or_create_claim(&state.db_app, &id)
        .await
        .map_err(|e| AppError::Internal(format!("cannot find nor create claim: {e}")))?;

    let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new("update claims set ");
    let mut separated = qb.separated(", ");
    let mut has_updates = false;
    let mut delete_upload_ids: Vec<Uuid> = Vec::new();

    if let Some(data) = fkpp {
        if let Some(upload_id) = claim.fkpp {
            delete_upload_ids.push(upload_id);
        }

        let uuid = uploads::create_upload(&state.db_app, "pdf".into(), data)
            .await
            .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;

        separated.push("fkpp = ").push_bind_unseparated(uuid);
        has_updates = true;
    }

    if let Some(data) = surat_pernyataan {
        if let Some(upload_id) = claim.surat_pernyataan {
            delete_upload_ids.push(upload_id);
        }

        let uuid = uploads::create_upload(&state.db_app, "pdf".into(), data)
            .await
            .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;

        separated
            .push("surat_pernyataan = ")
            .push_bind_unseparated(uuid);
        has_updates = true;
    }

    if let Some(data) = bukti_pelayanan {
        if let Some(upload_id) = claim.bukti_pelayanan {
            delete_upload_ids.push(upload_id);
        }

        let uuid = uploads::create_upload(&state.db_app, "pdf".into(), data)
            .await
            .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;

        separated
            .push("bukti_pelayanan = ")
            .push_bind_unseparated(uuid);
        has_updates = true;
    }

    if hasil_lab.len() > 0 {
        if hasil_lab.len() <= 10 {
            has_updates = true;
            let lab_results =
                sqlx::query_as::<Sqlite, LabResult>("select * from lab_results where no_rawat = ?")
                    .bind(&id)
                    .fetch_all(&state.db_app)
                    .await?;

            for result in lab_results {
                delete_upload_ids.push(result.upload_id);
            }

            for data in hasil_lab {
                let uuid = uploads::create_upload(&state.db_app, "pdf".into(), data)
                    .await
                    .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;

                sqlx::query("insert into lab_results (no_rawat, upload_id) values (?, ?)")
                    .bind(&id)
                    .bind(&uuid)
                    .execute(&state.db_app)
                    .await?;
            }
        } else {
            return Err(AppError::BadRequest(
                "hasil_lab file count should be less or equal than 10".into(),
            ));
        }
    }

    if !has_updates {
        return Err(AppError::BadRequest(
            "at least one of the field must be populated".into(),
        ));
    }

    qb.push(" where no_rawat = ").push_bind(&id);
    qb.push(" returning *");

    let update = qb
        .build_query_as::<Claim>()
        .fetch_one(&state.db_app)
        .await?;

    for upload_id in delete_upload_ids {
        let _ = uploads::delete_upload(&state.db_app, &upload_id).await;
    }

    Ok(ApiResponse::ok(update, None, None))
}
