use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Multipart, State},
    response::IntoResponse,
    routing::{get, post},
};
use futures::future::{OptionFuture, join_all};
use serde::Serialize;
use sqlx::{QueryBuilder, Sqlite, Transaction, prelude::FromRow, types::Uuid};
use tracing::warn;

use crate::{
    extractor::{Base64Path, BaseUrl},
    models::{ApiResponse, AppError},
    routes::uploads::{self, Upload},
    state::AppState,
    utils::{self, TempFileGuard},
};

pub fn register_routes() -> Router<AppState> {
    Router::new()
        .route("/{id}", get(handle_get))
        .route("/{id}", post(handle_upload))
        .layer(DefaultBodyLimit::max(13 * 10 * 1024 * 1024 + 1024 * 1024))
}

#[derive(Debug, Serialize, FromRow)]
struct Claim {
    no_rawat: String,
    fkpp: Option<Uuid>,
    surat_pernyataan: Option<Uuid>,
    bukti_pelayanan: Option<Uuid>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum FileResult {
    Generated {
        name: String,
        url: String,
    },
    Uploaded {
        #[serde(flatten)]
        upload: Upload,
        url: String,
    },
}

#[derive(Debug, Serialize)]
struct Response {
    fkpp: Option<FileResult>,
    surat_pernyataan: Option<FileResult>,
    bukti_pelayanan: Option<FileResult>,
    surat_perintah_ranap: Option<FileResult>,
    resume_medis: Option<FileResult>,
    catatan_pemeriksaan: Option<FileResult>,
    hasil_lab: Vec<FileResult>,
}

async fn select_or_create_claim(
    tx: &mut Transaction<'_, Sqlite>,
    id: &str,
) -> anyhow::Result<Claim> {
    sqlx::query("insert into claims (no_rawat) values (?) on conflict (no_rawat) do nothing")
        .bind(id)
        .execute(&mut **tx)
        .await?;

    let claims = sqlx::query_as::<sqlx::Sqlite, Claim>("select * from claims where no_rawat = ?")
        .bind(id)
        .fetch_one(&mut **tx)
        .await?;

    Ok(claims)
}

async fn handle_get(
    State(state): State<AppState>,
    base_url: BaseUrl,
    Base64Path(id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let patient_data = sqlx::query!(
        "select
        p.nm_pasien,
        p.no_rkm_medis
        from reg_periksa rp
        inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
        where rp.no_rawat = ? and status_lanjut = 'Ranap'",
        id
    )
    .fetch_one(&state.db)
    .await?;

    let mut tx = state.db_app.begin().await?;

    let lab_results = sqlx::query_scalar::<sqlx::Sqlite, Uuid>(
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

    let map_upload = async |data: Option<Uuid>| -> Option<Upload> {
        OptionFuture::from(data.map(async |id| uploads::find_upload(&state.db_app, &id).await))
            .await
            .and_then(Result::ok)
    };

    let get_upload_url =
        |upload: &Upload| format!("{}/api/uploads/{}", &base_url.as_url(), &upload.id);

    let fkpp = map_upload(claim.fkpp).await.map(|upload| {
        let url = get_upload_url(&upload);
        FileResult::Uploaded { upload, url }
    });

    let surat_pernyataan = map_upload(claim.surat_pernyataan).await.map(|upload| {
        let url = get_upload_url(&upload);
        FileResult::Uploaded { upload, url }
    });

    let bukti_pelayanan = map_upload(claim.bukti_pelayanan).await.map(|upload| {
        let url = get_upload_url(&upload);
        FileResult::Uploaded { upload, url }
    });

    let surat_perintah_ranap = Some(FileResult::Generated {
        name: format!(
            "Surat Perintah Rawat Inap - [{}] {}.pdf",
            patient_data.no_rkm_medis,
            patient_data.nm_pasien.as_deref().unwrap_or_default()
        ),
        url: format!("{}/api/warrants/{}/pdf", &base_url.as_url(), &no_rawat_b64),
    });

    let resume_medis = resume_url.map(|url| FileResult::Generated {
        name: format!(
            "Resume Medis - [{}] {}.pdf",
            patient_data.no_rkm_medis,
            patient_data.nm_pasien.as_deref().unwrap_or_default()
        ),
        url,
    });

    let catatan_pemeriksaan = examinations_url.map(|url| FileResult::Generated {
        name: format!(
            "Catatan Pemeriksaan - [{}] {}.pdf",
            patient_data.no_rkm_medis,
            patient_data.nm_pasien.as_deref().unwrap_or_default()
        ),
        url,
    });

    let hasil_lab_tasks = lab_results
        .iter()
        .map(|id| uploads::find_upload(&state.db_app, id));

    let hasil_lab = join_all(hasil_lab_tasks)
        .await
        .into_iter()
        .filter_map(Result::ok)
        .map(|upload| {
            let url = get_upload_url(&upload);
            FileResult::Uploaded { upload, url }
        })
        .collect::<Vec<_>>();

    let response = Response {
        fkpp,
        surat_pernyataan,
        bukti_pelayanan,
        surat_perintah_ranap,
        resume_medis,
        catatan_pemeriksaan,
        hasil_lab,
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
    let patient_data = sqlx::query!(
        "select
        p.nm_pasien,
        p.no_rkm_medis
        from reg_periksa rp
        inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
        where rp.no_rawat = ? and status_lanjut = 'Ranap'",
        id
    )
    .fetch_one(&state.db)
    .await?;

    struct FileInfo {
        name: String,
        data: Bytes,
    }

    let mut fkpp = None;
    let mut surat_pernyataan = None;
    let mut bukti_pelayanan = None;
    let mut hasil_lab: Vec<FileInfo> = Vec::new();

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
            "fkpp" => {
                fkpp = Some(FileInfo {
                    name: file_name,
                    data: file_data,
                })
            }
            "surat_pernyataan" => {
                surat_pernyataan = Some(FileInfo {
                    name: file_name,
                    data: file_data,
                })
            }
            "bukti_pelayanan" => {
                bukti_pelayanan = Some(FileInfo {
                    name: file_name,
                    data: file_data,
                })
            }
            _ => {
                if hasil_lab.len() >= 10 {
                    return Err(AppError::BadRequest(
                        "hasil_lab file should be less or equal than 10".into(),
                    ));
                }

                hasil_lab.push(FileInfo {
                    name: file_name,
                    data: file_data,
                })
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

            let upload = uploads::create_upload(&mut tx, &mut guard, "pdf".into(), data.data, data.name)
                .await
                .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;

            separated.push("fkpp = ").push_bind_unseparated(upload.id);
            has_updates = true;
        }

        if let Some(data) = surat_pernyataan {
            if let Some(upload_id) = claim.surat_pernyataan {
                delete_upload_ids.push(upload_id);
            }

            let upload = uploads::create_upload(&mut tx, &mut guard, "pdf".into(), data.data, data.name)
                .await
                .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;

            separated
                .push("surat_pernyataan = ")
                .push_bind_unseparated(upload.id);
            has_updates = true;
        }

        if let Some(data) = bukti_pelayanan {
            if let Some(upload_id) = claim.bukti_pelayanan {
                delete_upload_ids.push(upload_id);
            }

            let upload = uploads::create_upload(&mut tx, &mut guard, "pdf".into(), data.data, data.name)
                .await
                .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;

            separated
                .push("bukti_pelayanan = ")
                .push_bind_unseparated(upload.id);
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
                let upload = uploads::create_upload(&mut tx, &mut guard, "pdf".into(), data.data, data.name)
                    .await
                    .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;

                sqlx::query("insert into lab_results (no_rawat, upload_id) values (?, ?)")
                    .bind(&id)
                    .bind(&upload.id)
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

        let map_upload = async |data: Option<Uuid>| -> Option<Upload> {
            OptionFuture::from(data.map(async |id| uploads::find_upload(&state.db_app, &id).await))
                .await
                .and_then(Result::ok)
        };

        let get_upload_url =
            |upload: &Upload| format!("{}/api/uploads/{}", &base_url.as_url(), &upload.id);

        let fkpp = map_upload(updated_claim.fkpp)
            .await
            .map(|upload| {
                let url = get_upload_url(&upload);
                FileResult::Uploaded { upload, url }
            });

        let surat_pernyataan = map_upload(updated_claim.surat_pernyataan)
            .await
            .map(|upload| {
                let url = get_upload_url(&upload);
                FileResult::Uploaded { upload, url }
            });

        let bukti_pelayanan = map_upload(updated_claim.bukti_pelayanan)
            .await
            .map(|upload| {
                let url = get_upload_url(&upload);
                FileResult::Uploaded { upload, url }
            });

        let surat_perintah_ranap = Some(FileResult::Generated {
            name: format!(
                "Surat Perintah Rawat Inap - [{}] {}.pdf",
                patient_data.no_rkm_medis,
                patient_data.nm_pasien.as_deref().unwrap_or_default()
            ),
            url: format!("{}/api/warrants/{}/pdf", &base_url.as_url(), &no_rawat_b64),
        });

        let resume_medis = resume_url.map(|url| FileResult::Generated {
            name: format!(
                "Resume Medis - [{}] {}.pdf",
                patient_data.no_rkm_medis,
                patient_data.nm_pasien.as_deref().unwrap_or_default()
            ),
            url,
        });

        let catatan_pemeriksaan = examinations_url.map(|url| FileResult::Generated {
            name: format!(
                "Catatan Pemeriksaan - [{}] {}.pdf",
                patient_data.no_rkm_medis,
                patient_data.nm_pasien.as_deref().unwrap_or_default()
            ),
            url,
        });

        let hasil_lab_tasks = lab_results
            .iter()
            .map(|id| uploads::find_upload(&state.db_app, id));

        let hasil_lab = join_all(hasil_lab_tasks)
            .await
            .into_iter()
            .filter_map(Result::ok)
            .map(|upload| {
                let url = get_upload_url(&upload);
                FileResult::Uploaded { upload, url }
            })
            .collect::<Vec<_>>();

        let response = Response {
            fkpp,
            surat_pernyataan,
            bukti_pelayanan,
            surat_perintah_ranap,
            resume_medis,
            catatan_pemeriksaan,
            hasil_lab,
        };

        Ok::<Response, AppError>(response)
    })
    .await
    .map_err(|e| AppError::Internal(format!("upload task panicked: {e}")))??;

    Ok(ApiResponse::ok(response, None, None))
}
