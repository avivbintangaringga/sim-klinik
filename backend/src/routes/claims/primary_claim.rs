use axum::{
    Router,
    extract::{Multipart, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use sqlx::{MySqlConnection, Sqlite, SqliteConnection};

use crate::{
    extractor::Base64Path,
    models::{ApiResponse, AppError, DbConnections},
    routes::{
        claims::{Claim, ClaimData, ClaimDocument, ClaimType},
        uploads::{self, Upload},
    },
    state::AppState,
    typst_generator::TypstGenerator,
    utils::{self, TempFileGuard},
};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/", get(handle_get).post(handle_post).delete(handle_delete))
}

const CLAIM_TYPE: ClaimType = ClaimType::PrimaryClaim;

pub struct PrimaryClaim<'a, 'c> {
    conn: &'a mut DbConnections<'c>,
    data: ClaimData,
}

impl<'a, 'c> ClaimDocument<'a, 'c> for PrimaryClaim<'a, 'c> {
    async fn of(conn: &'a mut DbConnections<'c>, inpatient_id: &str) -> Result<Self, AppError> {
        let data = find(&mut *conn.sqlite, &inpatient_id).await?;
        Ok(Self { conn, data })
    }

    fn url(&self, base_url: &str) -> String {
        format!(
            "{}/api/claims/{}/primary-claim",
            base_url,
            &self.data.encoded_id()
        )
    }

    async fn completed(&mut self) -> bool {
        true
    }

    async fn file_name(&mut self) -> String {
        String::from(&self.data.upload.original_name)
    }
}

impl<'a, 'c> PrimaryClaim<'a, 'c> {
    pub async fn get_pdf(&mut self) -> Result<Vec<u8>, AppError> {
        let completed = self.completed().await;
        if completed {
            let data = self.data.get_data().await?;
            Ok(data)
        } else {
            Err(AppError::BadRequest(
                "claim document is not available yet".into(),
            ))
        }
    }
}

async fn find(conn: &mut SqliteConnection, inpatient_id: &str) -> Result<ClaimData, AppError> {
    let claim = sqlx::query_as::<Sqlite, Claim>(
        "select * from claims
        where type = ?
        and no_rawat = ?",
    )
    .bind(CLAIM_TYPE)
    .bind(inpatient_id)
    .fetch_one(&mut *conn)
    .await?;

    let upload = uploads::find_upload(&mut *conn, &claim.upload_id).await?;
    Ok(ClaimData { claim, upload })
}

async fn upsert(
    conn: &mut SqliteConnection,
    inpatient_id: &str,
    upload: Upload,
) -> Result<ClaimData, AppError> {
    let claim = if let Ok(claim) = Claim::find(&mut *conn, inpatient_id, CLAIM_TYPE).await {
        let updated_claim = sqlx::query_as::<Sqlite, Claim>(
            "update claims set upload_id = ? where id = ? returning *",
        )
        .bind(upload.id)
        .bind(claim.id)
        .fetch_one(&mut *conn)
        .await?;

        let _ = uploads::delete_upload(&mut *conn, &claim.upload_id).await;

        updated_claim
    } else {
        Claim::create(&mut *conn, inpatient_id, CLAIM_TYPE, upload.id).await?
    };

    Ok(ClaimData { claim, upload })
}

async fn delete(conn: &mut SqliteConnection, upload: &Upload) -> Result<(), AppError> {
    uploads::delete_upload(&mut *conn, &upload.id)
        .await
        .map_err(|e| AppError::Internal(format!("cannot delete file: {e}")))
}

async fn handle_get(
    State(state): State<AppState>,
    Base64Path(inpatient_id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let conn = &mut state.db_app.acquire().await?;
    let claim = find(&mut *conn, &inpatient_id).await?;
    let file_content = claim
        .get_data_bytes()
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

    let claim = upsert(&mut *tx, &inpatient_id, upload).await?;

    tx.commit().await?;
    guard.disarm();

    Ok(ApiResponse::ok(
        claim.claim,
        None,
        "claim created successfully".to_string(),
    ))
}

async fn handle_delete(
    State(state): State<AppState>,
    Base64Path(inpatient_id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let conn = &mut state.db_app.acquire().await?;
    let claim = find(&mut *conn, &inpatient_id).await?;
    delete(&mut *conn, &claim.upload).await?;

    Ok(ApiResponse::ok(
        claim.claim,
        None,
        Some("claim deleted successfully".into()),
    ))
}
