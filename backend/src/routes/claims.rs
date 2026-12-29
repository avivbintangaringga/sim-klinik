use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Multipart, State},
    response::IntoResponse,
    routing::{get, post},
};
use serde::Serialize;
use sqlx::{QueryBuilder, Sqlite, Transaction, prelude::FromRow, types::Uuid};
use tracing::warn;

use crate::{
    extractor::{Base64Path, BaseUrl},
    models::{ApiResponse, AppError},
    routes::uploads::{self},
    state::AppState,
    utils::{self, TempFileGuard},
};

pub fn register_routes() -> Router<AppState> {
    Router::new()
        .route("/{id}", get(handle_get))
        .route("/{id}", post(handle_upload))
        .layer(DefaultBodyLimit::max(13 * 5 * 1024 * 1024 + 1024 * 1024))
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
    fkpp: Option<String>,
    surat_pernyataan: Option<String>,
    bukti_pelayanan: Option<String>,
    surat_perintah_ranap: Option<String>,
    resume_medis: Option<String>,
    catatan_pemeriksaan: Option<String>,
    hasil_lab: Vec<String>,
}

async fn select_or_create_claim(
    tx: &mut Transaction<'_, Sqlite>,
    id: &str,
) -> anyhow::Result<Claim> {
    let data = sqlx::query_as::<sqlx::Sqlite, Claim>("select * from claims where no_rawat = ?")
        .bind(id)
        .fetch_one(&mut **tx)
        .await;

    return match data {
        Ok(claim) => Ok(claim),
        Err(sqlx::Error::RowNotFound) => {
            let claim = sqlx::query_as::<sqlx::Sqlite, Claim>(
                "insert into claims (no_rawat) values (?) returning *",
            )
            .bind(id)
            .fetch_one(&mut **tx)
            .await?;

            Ok(claim)
        }
        Err(e) => Err(e.into()),
    };
}

fn format_upload_url(base_url: &BaseUrl, uuid: &Option<Uuid>) -> Option<String> {
    uuid.map(|v| format!("{}/api/uploads/{}", base_url.as_url(), v))
}

async fn handle_get(
    State(state): State<AppState>,
    base_url: BaseUrl,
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

    let mut tx = state.db_app.begin().await?;

    let hasil_lab = sqlx::query_scalar::<sqlx::Sqlite, Uuid>(
        "select upload_id from lab_results where no_rawat = ?",
    )
    .bind(&id)
    .fetch_all(&mut *tx)
    .await?;

    let claim = select_or_create_claim(&mut tx, &id)
        .await
        .map_err(|e| AppError::Internal(format!("cannot find nor create claim: {e}")))?;

    tx.commit().await?;

    let no_rawat_b64 = utils::b64_encode(&id);

    let resume_url = sqlx::query_scalar!(
        "select exists(select 1 from resume_pasien_ranap where no_rawat = ?) as \"exists: bool\"",
        &id
    )
    .fetch_one(&state.db)
    .await?
    .then_some(format!(
        "{}/api/resume/{}/pdf",
        &base_url.as_url(),
        &no_rawat_b64
    ));

    let examinations_url = sqlx::query_scalar!(
        "select exists(select 1 from pemeriksaan_ranap where no_rawat = ?) as \"exists: bool\"",
        &id
    )
    .fetch_one(&state.db)
    .await?
    .then_some(format!(
        "{}/api/examinations/{}/pdf",
        &base_url.as_url(),
        &no_rawat_b64
    ));

    let response = Response {
        fkpp: format_upload_url(&base_url, &claim.fkpp),
        surat_pernyataan: format_upload_url(&base_url, &claim.surat_pernyataan),
        bukti_pelayanan: format_upload_url(&base_url, &claim.bukti_pelayanan),
        surat_perintah_ranap: Some(format!(
            "{}/api/warrants/{}/pdf",
            &base_url.as_url(),
            &no_rawat_b64
        )),
        resume_medis: resume_url,
        catatan_pemeriksaan: examinations_url,
        hasil_lab: hasil_lab
            .into_iter()
            .filter_map(|v| format_upload_url(&base_url, &Some(v)))
            .collect::<Vec<_>>(),
    };

    let json = serde_json::json!(response);
    Ok(ApiResponse::ok(json, None, None))
}

async fn handle_upload(
    State(state): State<AppState>,
    base_url: BaseUrl,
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
            _ => {
                if hasil_lab.len() >= 10 {
                    return Err(AppError::BadRequest(
                        "hasil_lab file should be less or equal than 10".into(),
                    ));
                }

                hasil_lab.push(file_data)
            }
        }
    }

    if fkpp.is_none()
        && surat_pernyataan.is_none()
        && bukti_pelayanan.is_none()
        && hasil_lab.is_empty()
    {
        return Err(AppError::BadRequest(
            "at least one of the field must be populated".into(),
        ));
    }

    let db = state.db.clone();
    let db_app = state.db_app.clone();
    let no_rawat = id.clone();
    let no_rawat_b64 = utils::b64_encode(&no_rawat);

    let response = tokio::spawn(async move {
        let mut guard = TempFileGuard::new();
        let mut tx = db_app.begin().await?;

        let claim = select_or_create_claim(&mut tx, &no_rawat)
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

            let uuid = uploads::create_upload(&mut tx, &mut guard, "pdf".into(), data)
                .await
                .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;

            separated.push("fkpp = ").push_bind_unseparated(uuid);
            has_updates = true;
        }

        if let Some(data) = surat_pernyataan {
            if let Some(upload_id) = claim.surat_pernyataan {
                delete_upload_ids.push(upload_id);
            }

            let uuid = uploads::create_upload(&mut tx, &mut guard, "pdf".into(), data)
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

            let uuid = uploads::create_upload(&mut tx, &mut guard, "pdf".into(), data)
                .await
                .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;

            separated
                .push("bukti_pelayanan = ")
                .push_bind_unseparated(uuid);
            has_updates = true;
        }

        if !hasil_lab.is_empty() {
            let old_ids = sqlx::query_scalar::<Sqlite, Uuid>(
                "delete from lab_results where no_rawat = ? returning upload_id",
            )
            .bind(&id)
            .fetch_all(&mut *tx)
            .await?;

            delete_upload_ids.extend(old_ids);

            for data in hasil_lab {
                let uuid = uploads::create_upload(&mut tx, &mut guard, "pdf".into(), data)
                    .await
                    .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;

                sqlx::query("insert into lab_results (no_rawat, upload_id) values (?, ?)")
                    .bind(&id)
                    .bind(&uuid)
                    .execute(&mut *tx)
                    .await?;
            }
        }

        let updated_claim = if has_updates {
            qb.push(" where no_rawat = ").push_bind(&no_rawat);
            qb.push(" returning *");
            qb.build_query_as::<Claim>().fetch_one(&mut *tx).await?
        } else {
            claim
        };

        let lab_results = sqlx::query_scalar::<Sqlite, Uuid>(
            "select upload_id from lab_results where no_rawat = ?",
        )
        .bind(&no_rawat)
        .fetch_all(&mut *tx)
        .await?;

        tx.commit().await?;
        guard.disarm();

        for upload_id in delete_upload_ids {
            if let Err(e) = uploads::delete_upload(&db_app, &upload_id).await {
                warn!("failed to delete upload {upload_id}: {e:#}");
            }
        }

        let resume_url = sqlx::query_scalar!(
            "select exists(select 1 from resume_pasien_ranap where no_rawat = ?) as \"exists: bool\"",
            &no_rawat
        )
        .fetch_one(&db)
        .await?
        .then_some(format!("{}/api/resume/{}/pdf", &base_url.as_url(), &no_rawat_b64));

        let examinations_url = sqlx::query_scalar!(
            "select exists(select 1 from pemeriksaan_ranap where no_rawat = ?) as \"exists: bool\"",
            &no_rawat
        )
        .fetch_one(&db)
        .await?
        .then_some(format!("{}/api/examinations/{}/pdf", &base_url.as_url(), &no_rawat_b64));

        let response = Response {
            fkpp: format_upload_url(&base_url, &updated_claim.fkpp),
            surat_pernyataan: format_upload_url(&base_url, &updated_claim.surat_pernyataan),
            bukti_pelayanan: format_upload_url(&base_url, &updated_claim.bukti_pelayanan),
            surat_perintah_ranap: Some(format!("{}/api/warrants/{}/pdf", &base_url.as_url(), &no_rawat_b64)),
            resume_medis: resume_url,
            catatan_pemeriksaan: examinations_url,
            hasil_lab: lab_results
                .into_iter()
                .filter_map(|v| format_upload_url(&base_url, &Some(v)))
                .collect::<Vec<_>>(),
        };

        Ok::<Response, AppError>(response)
    })
    .await
    .map_err(|e| AppError::Internal(format!("upload task panicked: {e}")))??;

    Ok(ApiResponse::ok(response, None, None))
}
