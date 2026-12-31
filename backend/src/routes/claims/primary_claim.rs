use axum::{
    Router,
    body::Bytes,
    extract::{Multipart, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, SqliteConnection, prelude::FromRow};
use uuid::Uuid;

use crate::{
    extractor::Base64Path,
    models::{ApiResponse, AppError},
    routes::uploads::{self, Upload},
    state::AppState,
    utils::{self, TempFileGuard},
};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/", get(handle_get).post(handle_post))
}

#[derive(Debug, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum ClaimType {
    PrimaryClaim,
    ServiceStatement,
    ServiceProof,
    LabResult,
}

#[derive(Debug, Serialize, Deserialize, FromRow)]
#[serde(rename_all = "snake_case")]
pub struct Claim {
    id: Uuid,
    no_rawat: String,
    #[sqlx(rename = "type")]
    #[serde(rename = "type")]
    claim_type: ClaimType,
    upload_id: Uuid,
}

impl Claim {
    pub async fn create<'a>(
        conn: &'a mut SqliteConnection,
        inpatient_id: &str,
        claim_type: ClaimType,
        upload_id: Uuid,
    ) -> anyhow::Result<Self> {
        let id = Uuid::now_v7();

        let claim = sqlx::query_as::<Sqlite, Claim>(
            "insert into claims (id, no_rawat, type, upload_id) values (?, ?, ?, ?) returning *",
        )
        .bind(&id)
        .bind(&inpatient_id)
        .bind(&claim_type)
        .bind(&upload_id)
        .fetch_one(&mut *conn)
        .await?;

        Ok(claim)
    }

    pub async fn find<'a>(
        conn: &'a mut SqliteConnection,
        inpatient_id: &str,
        claim_type: ClaimType,
    ) -> anyhow::Result<Claim> {
        let claim =
            sqlx::query_as::<Sqlite, Claim>("select * from claims where no_rawat = ? and type = ?")
                .bind(inpatient_id)
                .bind(claim_type)
                .fetch_one(&mut *conn)
                .await?;

        Ok(claim)
    }
}

pub struct PrimaryClaim {
    pub claim: Claim,
    pub upload: Upload,
}

impl PrimaryClaim {
    pub async fn find<'a>(
        conn: &mut SqliteConnection,
        inpatient_id: &str,
    ) -> Result<Self, AppError> {
        let claim = sqlx::query_as::<Sqlite, Claim>(
            "select * from claims where type = 'primary_claim' and no_rawat = ?",
        )
        .bind(inpatient_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(|_| AppError::NotFound)?;

        let upload = uploads::find_upload(&mut *conn, &claim.upload_id)
            .await
            .map_err(|e| AppError::Internal(format!("cannot find upload: {e}")))?;

        Ok(Self { claim, upload })
    }

    pub fn get_url(&self, base_url: &str) -> String {
        format!("{}/claims/{}/primary-claim", base_url, self.claim.no_rawat)
    }

    pub async fn read_file(&self) -> anyhow::Result<Bytes> {
        uploads::read_file(&self.upload.name).await
    }

    pub async fn create_or_update<'a>(
        conn: &mut SqliteConnection,
        inpatient_id: &str,
        upload: Upload,
    ) -> Result<Self, AppError> {
        if let Ok(claim) = Claim::find(&mut *conn, inpatient_id, ClaimType::PrimaryClaim).await {
            let updated_claim = sqlx::query_as::<Sqlite, Claim>(
                "update claims set upload_id = ? where id = ? returning *",
            )
            .bind(upload.id)
            .bind(claim.id)
            .fetch_one(&mut *conn)
            .await?;

            let _ = uploads::delete_upload(&mut *conn, &claim.upload_id).await;

            return Ok(Self {
                claim: updated_claim,
                upload,
            });
        }

        let claim = Claim::create(&mut *conn, inpatient_id, ClaimType::PrimaryClaim, upload.id)
            .await
            .map_err(|e| AppError::Internal(format!("cannot create claim: {e}")))?;

        Ok(Self { claim, upload })
    }
}

async fn handle_get(
    State(state): State<AppState>,
    Base64Path(inpatient_id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let conn = &mut state.db_app.acquire().await?;
    let claim = PrimaryClaim::find(&mut *conn, &inpatient_id).await?;
    let file_content = claim
        .read_file()
        .await
        .map_err(|_| AppError::Internal("cannot read file".into()))?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );

    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "inline; filename=\"{}\"",
            &claim.upload.original_name
        ))?,
    );

    Ok((StatusCode::OK, headers, file_content))
}

#[axum::debug_handler]
async fn handle_post(
    State(state): State<AppState>,
    Base64Path(inpatient_id): Base64Path,
    mut multipart: Multipart,
) -> Result<impl IntoResponse, AppError> {
    let mut files = utils::extract_files_from_multipart(&mut multipart)
        .await
        .map_err(|_| AppError::BadRequest("invalid upload files".into()))?;

    let file = files
        .pop()
        .ok_or(AppError::BadRequest("a file is required".into()))?;

    if file.data.len() > state.config.max_upload_size {
        return Err(AppError::BadRequest(
            "file size exceeds the allowed size".into(),
        ));
    }

    if file.ext != "pdf" {
        return Err(AppError::BadRequest("only pdf file is allowed".into()));
    }

    let mut tx = state.db_app.begin().await?;
    let mut guard = TempFileGuard::new();

    let upload = uploads::create_upload(&mut *tx, &mut guard, "pdf".into(), file.data, file.name)
        .await
        .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;

    let claim = PrimaryClaim::create_or_update(&mut *tx, &inpatient_id, upload).await?;

    tx.commit().await?;
    guard.disarm();

    Ok(ApiResponse::ok(
        claim.claim,
        None,
        "primary claim created successfully".to_string(),
    ))
}
