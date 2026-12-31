use std::fmt::format;

use axum::{
    Router,
    body::Bytes,
    extract::{Multipart, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use sqlx::{Sqlite, SqliteConnection};

use crate::{
    extractor::Base64Path,
    models::{ApiResponse, AppError},
    routes::{
        claims::{Claim, ClaimType},
        uploads::{self, Upload},
    },
    state::AppState,
    utils::{self, TempFileGuard},
};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/", get(handle_get).post(handle_post).delete(handle_delete))
}

pub struct BaseClaim {
    pub claim: Claim,
    pub upload: Upload,
}

pub trait ClaimDocument: Sized {
    async fn find(conn: &mut SqliteConnection, inpatient_id: &str) -> Result<Self, AppError>;
    async fn upsert(
        conn: &mut SqliteConnection,
        inpatient_id: &str,
        upload: Upload,
    ) -> Result<Self, AppError>;

    async fn delete(&self, conn: &mut SqliteConnection) -> Result<(), AppError>;
    async fn read_file(&self) -> Result<Bytes, AppError>;
    fn url(&self, base_url: String) -> String;
}

pub struct PrimaryClaim {
    pub claim: Claim,
    pub upload: Upload,
}

impl ClaimDocument for PrimaryClaim {
    async fn find(conn: &mut SqliteConnection, inpatient_id: &str) -> Result<Self, AppError> {
        let claim =
            sqlx::query_as::<Sqlite, Claim>("select * from claims where type = ? and no_rawat = ?")
                .bind(ClaimType::PrimaryClaim)
                .bind(inpatient_id)
                .fetch_one(&mut *conn)
                .await?;

        let upload = uploads::find_upload(&mut *conn, &claim.upload_id).await?;

        Ok(Self { claim, upload })
    }

    async fn upsert(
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

        let claim =
            Claim::create(&mut *conn, inpatient_id, ClaimType::PrimaryClaim, upload.id).await?;

        Ok(Self { claim, upload })
    }

    async fn read_file(&self) -> Result<Bytes, AppError> {
        uploads::read_file(&self.upload.name)
            .await
            .map_err(|e| AppError::Internal(format!("cannot read file: {e}")))
    }

    fn url(&self, base_url: String) -> String {
        format!("{}/claims/{}/primary-claim", base_url, self.claim.no_rawat)
    }

    async fn delete(&self, conn: &mut SqliteConnection) -> Result<(), AppError> {
        uploads::delete_upload(&mut *conn, &self.upload.id)
            .await
            .map_err(|e| AppError::Internal(format!("cannot delete file: {e}")))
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

    let claim = PrimaryClaim::upsert(&mut *tx, &inpatient_id, upload).await?;

    tx.commit().await?;
    guard.disarm();

    Ok(ApiResponse::ok(
        claim.claim,
        None,
        "primary claim created successfully".to_string(),
    ))
}

async fn handle_delete(
    State(state): State<AppState>,
    Base64Path(inpatient_id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let conn = &mut state.db_app.acquire().await?;
    let claim = PrimaryClaim::find(&mut *conn, &inpatient_id).await?;
    Ok(ApiResponse::ok(
        claim.claim,
        None,
        Some("claim deleted successfully".into()),
    ))
}
