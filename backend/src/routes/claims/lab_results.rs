use axum::{
    Router,
    extract::{Multipart, Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use futures::future::join_all;
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, SqliteConnection, SqlitePool};
use uuid::Uuid;

use crate::{
    extractor::{Base64Path, BaseUrl},
    models::{ApiResponse, AppError, DbConnections},
    routes::{
        claims::{Claim, ClaimData, ClaimDocument, ClaimType},
        uploads::{self, Upload},
    },
    state::AppState,
    utils::{self, TempFileGuard},
};

pub fn register_routes() -> Router<AppState> {
    Router::new()
        .route("/", get(handle_list).post(handle_post))
        .route("/{claim_id}", get(handle_get).delete(handle_delete))
}

const CLAIM_TYPE: ClaimType = ClaimType::LabResult;

#[derive(Deserialize)]
struct PathParams {
    inpatient_id: String,
    claim_id: Uuid,
}

pub struct LabResults {
    inpatient_id: String,
    encoded_id: String,
}

#[derive(Debug, Serialize)]
pub struct LabResult {
    pub id: Uuid,
    pub url: String,
    pub file_name: String,
    #[serde(skip)]
    upload: Upload,
}

impl<'a, 'c> ClaimDocument<'a, 'c> for LabResults {
    async fn of(_conn: &'a mut DbConnections<'c>, inpatient_id: &str) -> Result<Self, AppError> {
        Ok(Self {
            inpatient_id: String::from(inpatient_id),
            encoded_id: utils::b64_encode(inpatient_id),
        })
    }

    fn url(&self, base_url: &str) -> String {
        format!("{}/api/claims/{}/lab-results", base_url, &self.encoded_id)
    }

    async fn completed(&mut self) -> bool {
        true
    }

    async fn file_name(&mut self) -> String {
        String::new()
    }
}

impl LabResults {
    pub async fn list_all(
        &self,
        pool: &SqlitePool,
        base_url: &str,
    ) -> Result<Vec<LabResult>, AppError> {
        let data = list(pool, &self.inpatient_id)
            .await?
            .into_iter()
            .map(|cd| LabResult {
                id: cd.claim.id,
                file_name: cd.upload.original_name.clone(),
                url: format!(
                    "{}/api/claims/{}/lab-results/{}",
                    base_url, self.encoded_id, cd.claim.id
                ),
                upload: cd.upload,
            })
            .collect::<Vec<_>>();

        Ok(data)
    }
}

impl LabResult {
    pub async fn get_pdf(&self) -> Result<Vec<u8>, AppError> {
        let data = uploads::read_upload(&self.upload).await?;
        Ok(data)
    }
}

async fn list(pool: &SqlitePool, inpatient_id: &str) -> Result<Vec<ClaimData>, AppError> {
    let claims = sqlx::query_as::<Sqlite, Claim>(
        "select * from claims
        where type = ?
        and no_rawat = ?",
    )
    .bind(CLAIM_TYPE)
    .bind(inpatient_id)
    .fetch_all(pool)
    .await?;

    let tasks = claims.into_iter().map(|claim| async move {
        let upload = uploads::find_upload(pool, &claim.upload_id).await?;
        Ok::<_, AppError>((claim, upload))
    });

    let lab_results = join_all(tasks)
        .await
        .into_iter()
        .filter_map(Result::ok)
        .map(|(claim, upload)| ClaimData { claim, upload })
        .collect::<Vec<_>>();

    Ok(lab_results)
}

async fn find(
    conn: &mut SqliteConnection,
    inpatient_id: &str,
    claim_id: &Uuid,
) -> Result<ClaimData, AppError> {
    let claim = sqlx::query_as::<Sqlite, Claim>(
        "select * from claims
        where type = ?
        and no_rawat = ?
        and id = ?",
    )
    .bind(CLAIM_TYPE)
    .bind(inpatient_id)
    .bind(claim_id)
    .fetch_one(&mut *conn)
    .await?;

    let upload = uploads::find_upload(&mut *conn, &claim.upload_id).await?;
    Ok(ClaimData { claim, upload })
}

async fn insert(
    conn: &mut SqliteConnection,
    inpatient_id: &str,
    upload: Upload,
) -> Result<ClaimData, AppError> {
    let count = sqlx::query_scalar::<Sqlite, i64>("select count(*) from claims where no_rawat = ?")
        .bind(inpatient_id)
        .fetch_one(&mut *conn)
        .await?;

    if count < 10 {
        let claim = Claim::create(&mut *conn, inpatient_id, CLAIM_TYPE, upload.id).await?;
        Ok(ClaimData { claim, upload })
    } else {
        Err(AppError::BadRequest(
            "lab results items should less or equal than 10".into(),
        ))
    }
}

async fn delete(conn: &mut SqliteConnection, upload: &Upload) -> Result<(), AppError> {
    uploads::delete_upload(&mut *conn, &upload.id)
        .await
        .map_err(|e| AppError::Internal(format!("cannot delete file: {e}")))
}

async fn handle_list(
    State(state): State<AppState>,
    Base64Path(inpatient_id): Base64Path,
    base_url: BaseUrl,
) -> Result<impl IntoResponse, AppError> {
    let patient_exists = sqlx::query_scalar!(
        "select exists (select 1
        from reg_periksa rp
        inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
        where rp.no_rawat = ? and status_lanjut = 'Ranap') as \"exists: bool\"",
        &inpatient_id
    )
    .fetch_one(&state.db)
    .await?;

    if !patient_exists {
        return Err(AppError::NotFound);
    }

    let encoded_id = utils::b64_encode(&inpatient_id);

    let lab_results = LabResults {
        inpatient_id,
        encoded_id,
    };

    let data = lab_results
        .list_all(&state.db_app, &base_url.as_url())
        .await?;

    Ok(ApiResponse::ok(data, None, None))
}

async fn handle_get(
    State(state): State<AppState>,
    Path(params): Path<PathParams>,
) -> Result<impl IntoResponse, AppError> {
    let inpatient_id = utils::b64_decode(&params.inpatient_id)
        .map_err(|_| AppError::BadRequest("invalid inpatient id".into()))?;

    let conn = &mut state.db_app.acquire().await?;
    let claim = find(&mut *conn, &inpatient_id, &params.claim_id).await?;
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

    let claim = insert(&mut *tx, &inpatient_id, upload).await?;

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
    Path(params): Path<PathParams>,
) -> Result<impl IntoResponse, AppError> {
    let inpatient_id = utils::b64_decode(&params.inpatient_id)
        .map_err(|_| AppError::BadRequest("invalid inpatient id".into()))?;

    let conn = &mut state.db_app.acquire().await?;
    let claim = find(&mut *conn, &inpatient_id, &params.claim_id).await?;
    delete(&mut *conn, &claim.upload).await?;

    Ok(ApiResponse::ok(
        claim.claim,
        None,
        Some("claim deleted successfully".into()),
    ))
}
