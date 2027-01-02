use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    response::IntoResponse,
    routing::get,
};
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, SqliteConnection, prelude::FromRow, types::Uuid};

use crate::{
    extractor::{Base64Path, BaseUrl},
    models::{
        ApiResponse,
        AppError::{self, BadRequest},
        DbConnections,
    },
    routes::uploads::{self, Upload},
    state::AppState,
    typst_generator::TypstGenerator,
    utils,
};

mod admission_order;
mod examination;
mod lab_results;
mod primary_claim;
mod resume;
mod service_proof;
mod service_statement;

pub fn register_routes() -> Router<AppState> {
    Router::new()
        .route("/{inpatient_id}", get(handle_get))
        .route("/{inpatient_id}/merge", get(handle_merge))
        .nest(
            "/{inpatient_id}/admission-order",
            admission_order::register_routes(),
        )
        .nest(
            "/{inpatient_id}/examination",
            examination::register_routes(),
        )
        .nest(
            "/{inpatient_id}/lab-results",
            lab_results::register_routes(),
        )
        .nest(
            "/{inpatient_id}/primary-claim",
            primary_claim::register_routes(),
        )
        .nest("/{inpatient_id}/resume", resume::register_routes())
        .nest(
            "/{inpatient_id}/service-proof",
            service_proof::register_routes(),
        )
        .nest(
            "/{inpatient_id}/service-statement",
            service_statement::register_routes(),
        )
        .layer(DefaultBodyLimit::max(13 * 10 * 1024 * 1024 + 1024 * 1024))
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(rename_all = "snake_case")]
pub enum ClaimType {
    PrimaryClaim,
    ServiceStatement,
    ServiceProof,
    LabResult,
    Resume,
    Examination,
    AdmissionOrder,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
#[serde(rename_all = "snake_case")]
pub struct Claim {
    pub id: Uuid,
    pub no_rawat: String,
    #[sqlx(rename = "type")]
    #[serde(rename = "type")]
    pub claim_type: ClaimType,
    pub upload_id: Uuid,
}

impl Claim {
    pub async fn create(
        conn: &mut SqliteConnection,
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

    pub async fn find(
        conn: &mut SqliteConnection,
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

struct ClaimData {
    claim: Claim,
    upload: Upload,
}

impl ClaimData {
    fn encoded_id(&self) -> String {
        utils::b64_encode(&self.claim.no_rawat)
    }

    async fn get_data_bytes(&self) -> Result<Bytes, AppError> {
        uploads::read_upload_bytes(&self.upload)
            .await
            .map_err(|e| AppError::Internal(format!("cannot read file: {e}")))
    }

    async fn get_data(&self) -> Result<Vec<u8>, AppError> {
        uploads::read_upload(&self.upload)
            .await
            .map_err(|e| AppError::Internal(format!("cannot read file: {e}")))
    }
}

pub trait ClaimDocument<'a, 'c>: Sized {
    async fn of(conn: &'a mut DbConnections<'c>, inpatient_id: &str) -> Result<Self, AppError>;
    fn url(&self, base_url: &str) -> String;
    async fn completed(&mut self) -> bool;
    async fn file_name(&mut self) -> String;
    async fn pdf(&mut self, generator: &TypstGenerator) -> Result<Vec<u8>, AppError>;
}

#[derive(Debug, Serialize)]
struct ClaimResult {
    name: String,
    url: String,
    #[serde(skip)]
    pdf: Option<Vec<u8>>,
}

#[derive(Debug, Serialize, Default)]
struct ClaimWrapper {
    primary_claim: Option<ClaimResult>,
    service_statement: Option<ClaimResult>,
    service_proof: Option<ClaimResult>,
    admission_order: Option<ClaimResult>,
    resume: Option<ClaimResult>,
    examination: Option<ClaimResult>,
    lab_results: Vec<ClaimResult>,
    is_completed: bool,
}

impl ClaimWrapper {
    fn into_pdfs(self) -> Vec<Vec<u8>> {
        let Self {
            primary_claim,
            service_statement,
            admission_order,
            service_proof,
            resume,
            examination,
            lab_results,
            ..
        } = self;

        [
            primary_claim,
            service_statement,
            admission_order,
            service_proof,
            resume,
            examination,
        ]
        .into_iter()
        .flatten()
        .chain(lab_results)
        .filter_map(|c| c.pdf)
        .collect()
    }
}

async fn read_claims(
    state: &AppState,
    base_url: &str,
    inpatient_id: &str,
    include_pdf: bool,
) -> Result<ClaimWrapper, AppError> {
    let mut completed = true;
    let mut result = ClaimWrapper::default();

    let sqlite = &mut state.db_app.acquire().await?;
    let mysql = &mut state.db.acquire().await?;
    let conn = &mut DbConnections { sqlite, mysql };

    if let Ok(mut claim) = primary_claim::PrimaryClaim::of(conn, &inpatient_id).await
        && claim.completed().await
    {
        let name = claim.file_name().await;
        let url = claim.url(base_url);
        let pdf = if include_pdf {
            Some(claim.pdf(&state.typst).await?)
        } else {
            None
        };
        result.primary_claim = Some(ClaimResult { name, url, pdf });
    } else {
        completed = false;
    }

    if let Ok(mut claim) = service_statement::ServiceStatement::of(conn, &inpatient_id).await
        && claim.completed().await
    {
        let name = claim.file_name().await;
        let url = claim.url(base_url);
        let pdf = if include_pdf {
            Some(claim.pdf(&state.typst).await?)
        } else {
            None
        };
        result.service_statement = Some(ClaimResult { name, url, pdf });
    } else {
        completed = false;
    }

    if let Ok(mut claim) = admission_order::AdmissionOrder::of(conn, &inpatient_id).await
        && claim.completed().await
    {
        let name = claim.file_name().await;
        let url = claim.url(base_url);
        let pdf = if include_pdf {
            Some(claim.pdf(&state.typst).await?)
        } else {
            None
        };
        result.admission_order = Some(ClaimResult { name, url, pdf });
    } else {
        completed = false;
    }

    if let Ok(mut claim) = service_proof::ServiceProof::of(conn, &inpatient_id).await
        && claim.completed().await
    {
        let name = claim.file_name().await;
        let url = claim.url(base_url);
        let pdf = if include_pdf {
            Some(claim.pdf(&state.typst).await?)
        } else {
            None
        };
        result.service_proof = Some(ClaimResult { name, url, pdf });
    } else {
        completed = false;
    }

    if let Ok(mut claim) = resume::Resume::of(conn, &inpatient_id).await
        && claim.completed().await
    {
        let name = claim.file_name().await;
        let url = claim.url(base_url);
        let pdf = if include_pdf {
            Some(claim.pdf(&state.typst).await?)
        } else {
            None
        };
        result.resume = Some(ClaimResult { name, url, pdf });
    } else {
        completed = false;
    }

    if let Ok(mut claim) = examination::Examination::of(conn, &inpatient_id).await
        && claim.completed().await
    {
        let name = claim.file_name().await;
        let url = claim.url(base_url);
        let pdf = if include_pdf {
            Some(claim.pdf(&state.typst).await?)
        } else {
            None
        };
        result.examination = Some(ClaimResult { name, url, pdf });
    } else {
        completed = false;
    }

    let lab = lab_results::LabResults::new(&inpatient_id);
    for claim in lab.list_all(&state.db_app, base_url).await? {
        let pdf = if include_pdf {
            Some(claim.get_pdf().await?)
        } else {
            None
        };
        result.lab_results.push(ClaimResult {
            name: claim.file_name,
            url: claim.url,
            pdf,
        });
    }

    result.is_completed = completed;

    Ok(result)
}

async fn handle_get(
    State(state): State<AppState>,
    base_url: BaseUrl,
    Base64Path(inpatient_id): Base64Path,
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

    let claims = read_claims(&state, &base_url.as_url(), &inpatient_id, false).await?;

    Ok(ApiResponse::ok(claims, None, None))
}

async fn handle_merge(
    State(state): State<AppState>,
    base_url: BaseUrl,
    Base64Path(inpatient_id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let claims = read_claims(&state, &base_url.as_url(), &inpatient_id, false).await?;
    if claims.is_completed {
        let claims = read_claims(&state, &base_url.as_url(), &inpatient_id, true).await?;
        let _pdfs = claims.into_pdfs();
        Ok("")
    } else {
        Err(BadRequest(
            "some of the required claim documents is not completed yet".into(),
        ))
    }
}
// #[derive(Debug, Serialize, FromRow)]
// struct ClaimOld {
//     no_rawat: String,
//     fkpp: Option<Uuid>,
//     surat_pernyataan: Option<Uuid>,
//     bukti_pelayanan: Option<Uuid>,
// }
//
// impl ClaimOld {
//     fn empty(no_rawat: String) -> Self {
//         Self {
//             no_rawat,
//             fkpp: None,
//             surat_pernyataan: None,
//             bukti_pelayanan: None,
//         }
//     }
// }
//
// #[derive(Debug, Serialize)]
// #[serde(untagged)]
// enum FileResult {
//     Generated { name: String, url: String },
//     Uploaded { id: Uuid, name: String, url: String },
// }
//
// impl FileResult {
//     fn from_upload(upload: Upload, url: String) -> Self {
//         Self::Uploaded {
//             id: upload.id,
//             name: upload.original_name,
//             url,
//         }
//     }
// }
//
// #[derive(Debug, Serialize, Default)]
// struct Response {
//     fkpp: Option<FileResult>,
//     surat_pernyataan: Option<FileResult>,
//     bukti_pelayanan: Option<FileResult>,
//     surat_perintah_ranap: Option<FileResult>,
//     resume_medis: Option<FileResult>,
//     catatan_pemeriksaan: Option<FileResult>,
//     hasil_lab: Vec<FileResult>,
// }
//
// #[derive(Debug, Serialize, FromRow)]
// struct Patient {
//     no_rawat: String,
//     nm_pasien: Option<String>,
//     no_rkm_medis: String,
// }
//
// async fn fetch_claim(pool: &Pool<Sqlite>, id: &str) -> Result<Option<ClaimOld>, sqlx::Error> {
//     sqlx::query_as::<sqlx::Sqlite, ClaimOld>("select * from claims where no_rawat = ?")
//         .bind(id)
//         .fetch_optional(pool)
//         .await
// }
//
// async fn select_or_create_claim(
//     tx: &mut Transaction<'_, Sqlite>,
//     id: &str,
// ) -> anyhow::Result<ClaimOld> {
//     sqlx::query("insert into claims (no_rawat) values (?) on conflict (no_rawat) do nothing")
//         .bind(id)
//         .execute(&mut **tx)
//         .await?;
//
//     sqlx::query_as::<Sqlite, ClaimOld>("select * from claims where no_rawat = ?")
//         .bind(id)
//         .fetch_one(&mut **tx)
//         .await
//         .map_err(Into::into)
// }
//
// async fn build_claim_response(
//     state: &AppState,
//     base_url: String,
//     claim: &ClaimOld,
//     patient: &Patient,
// ) -> Result<Response, AppError> {
//     let no_rawat_b64 = utils::b64_encode(&patient.no_rawat);
//
//     let resume_url = sqlx::query_scalar!(
//         "select exists(select 1 from resume_pasien_ranap where no_rawat = ?) as \"exists: bool\"",
//         &patient.no_rawat
//     )
//     .fetch_one(&state.db)
//     .await?
//     .then_some(format!("{}/api/resume/{}/pdf", &base_url, &no_rawat_b64));
//
//     let examinations_url = sqlx::query_scalar!(
//         "select exists(select 1 from pemeriksaan_ranap where no_rawat = ?) as \"exists: bool\"",
//         &patient.no_rawat
//     )
//     .fetch_one(&state.db)
//     .await?
//     .then_some(format!(
//         "{}/api/examinations/{}/pdf",
//         &base_url, &no_rawat_b64
//     ));
//
//     let lab_results = sqlx::query_scalar::<sqlx::Sqlite, Uuid>(
//         "select upload_id from lab_results where no_rawat = ?",
//     )
//     .bind(&patient.no_rawat)
//     .fetch_all(&state.db_app)
//     .await?;
//
//     let map_upload = async |data: Option<Uuid>| -> Option<Upload> {
//         OptionFuture::from(data.map(async |id| uploads::find_upload(&state.db_app, &id).await))
//             .await
//             .and_then(Result::ok)
//     };
//
//     let get_upload_url = |upload: &Upload| format!("{}/api/uploads/{}", &base_url, &upload.id);
//
//     let fkpp = map_upload(claim.fkpp).await.map(|upload| {
//         let url = get_upload_url(&upload);
//         FileResult::from_upload(upload, url)
//     });
//
//     let surat_pernyataan = map_upload(claim.surat_pernyataan).await.map(|upload| {
//         let url = get_upload_url(&upload);
//         FileResult::from_upload(upload, url)
//     });
//
//     let bukti_pelayanan = map_upload(claim.bukti_pelayanan).await.map(|upload| {
//         let url = get_upload_url(&upload);
//         FileResult::from_upload(upload, url)
//     });
//
//     let surat_perintah_ranap = Some(FileResult::Generated {
//         name: format!(
//             "Surat Perintah Rawat Inap - [{}] {}.pdf",
//             patient.no_rkm_medis,
//             patient.nm_pasien.as_deref().unwrap_or_default()
//         ),
//         url: format!("{}/api/warrants/{}/pdf", &base_url, &no_rawat_b64),
//     });
//
//     let resume_medis = resume_url.map(|url| FileResult::Generated {
//         name: format!(
//             "Resume Medis - [{}] {}.pdf",
//             patient.no_rkm_medis,
//             patient.nm_pasien.as_deref().unwrap_or_default()
//         ),
//         url,
//     });
//
//     let catatan_pemeriksaan = examinations_url.map(|url| FileResult::Generated {
//         name: format!(
//             "Catatan Pemeriksaan - [{}] {}.pdf",
//             patient.no_rkm_medis,
//             patient.nm_pasien.as_deref().unwrap_or_default()
//         ),
//         url,
//     });
//
//     let hasil_lab_tasks = lab_results
//         .iter()
//         .map(|id| uploads::find_upload(&state.db_app, id));
//
//     let hasil_lab = join_all(hasil_lab_tasks)
//         .await
//         .into_iter()
//         .filter_map(Result::ok)
//         .map(|upload| {
//             let url = get_upload_url(&upload);
//             FileResult::from_upload(upload, url)
//         })
//         .collect::<Vec<_>>();
//
//     let response = Response {
//         fkpp,
//         surat_pernyataan,
//         bukti_pelayanan,
//         surat_perintah_ranap,
//         resume_medis,
//         catatan_pemeriksaan,
//         hasil_lab,
//     };
//
//     Ok(response)
// }
//
// async fn handle_get(
//     State(state): State<AppState>,
//     base_url: BaseUrl,
//     Base64Path(id): Base64Path,
// ) -> Result<impl IntoResponse, AppError> {
//     let patient = sqlx::query_as!(
//         Patient,
//         "select
//         rp.no_rawat,
//         p.nm_pasien,
//         p.no_rkm_medis
//         from reg_periksa rp
//         inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
//         where rp.no_rawat = ? and status_lanjut = 'Ranap'",
//         id
//     )
//     .fetch_one(&state.db)
//     .await?;
//
//     let claim = fetch_claim(&state.db_app, &id)
//         .await?
//         .unwrap_or_else(|| ClaimOld::empty(id.clone()));
//
//     let response = build_claim_response(&state, base_url.as_url(), &claim, &patient).await?;
//     Ok(ApiResponse::ok(response, None, None))
// }
//
// async fn handle_upload(
//     State(state): State<AppState>,
//     base_url: BaseUrl,
//     Base64Path(id): Base64Path,
//     mut multipart: Multipart,
// ) -> Result<impl IntoResponse, AppError> {
//     let patient = sqlx::query_as!(
//         Patient,
//         "select
//         rp.no_rawat,
//         p.nm_pasien,
//         p.no_rkm_medis
//         from reg_periksa rp
//         inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
//         where rp.no_rawat = ? and status_lanjut = 'Ranap'",
//         id
//     )
//     .fetch_one(&state.db)
//     .await?;
//
//     struct FileInfo {
//         name: String,
//         data: Bytes,
//     }
//
//     let mut fkpp = None;
//     let mut surat_pernyataan = None;
//     let mut bukti_pelayanan = None;
//     let mut hasil_lab: Vec<FileInfo> = Vec::new();
//
//     while let Some(field) = multipart
//         .next_field()
//         .await
//         .map_err(|_| AppError::BadRequest("bad upload request".into()))?
//     {
//         let name = field.name().unwrap_or_default().to_owned();
//
//         if !matches!(
//             name.as_str(),
//             "fkpp" | "surat_pernyataan" | "bukti_pelayanan" | "hasil_lab"
//         ) {
//             continue;
//         }
//
//         let file_name = field.file_name().unwrap_or_default().to_owned();
//         let file_data = field
//             .bytes()
//             .await
//             .map_err(|_| AppError::BadRequest("cannot read uploaded file".into()))?;
//
//         if file_name.is_empty() || file_data.is_empty() {
//             continue;
//         }
//
//         if file_data.len() > state.config.max_upload_size {
//             return Err(AppError::BadRequest(format!(
//                 "{name} is larger than the configured size limit"
//             )));
//         }
//
//         if !file_data.starts_with(b"%PDF-") {
//             return Err(AppError::BadRequest(format!("{name} is not a pdf file")));
//         }
//
//         match name.as_str() {
//             "fkpp" => {
//                 fkpp = Some(FileInfo {
//                     name: file_name,
//                     data: file_data,
//                 })
//             }
//             "surat_pernyataan" => {
//                 surat_pernyataan = Some(FileInfo {
//                     name: file_name,
//                     data: file_data,
//                 })
//             }
//             "bukti_pelayanan" => {
//                 bukti_pelayanan = Some(FileInfo {
//                     name: file_name,
//                     data: file_data,
//                 })
//             }
//             _ => {
//                 if hasil_lab.len() >= 10 {
//                     return Err(AppError::BadRequest(
//                         "hasil_lab file should be less or equal than 10".into(),
//                     ));
//                 }
//
//                 hasil_lab.push(FileInfo {
//                     name: file_name,
//                     data: file_data,
//                 })
//             }
//         }
//     }
//
//     if fkpp.is_none()
//         && surat_pernyataan.is_none()
//         && bukti_pelayanan.is_none()
//         && hasil_lab.is_empty()
//     {
//         return Err(AppError::BadRequest(
//             "at least one of the field must be populated".into(),
//         ));
//     }
//
//     let db_app = state.db_app.clone();
//     let no_rawat = id.clone();
//
//     let response = tokio::spawn(async move {
//         let mut guard = TempFileGuard::new();
//         let mut tx = db_app.begin().await?;
//
//         let claim = select_or_create_claim(&mut tx, &id)
//             .await
//             .map_err(|e| AppError::Internal(format!("cannot find nor create claim: {e}")))?;
//
//         let mut qb: QueryBuilder<Sqlite> = QueryBuilder::new("update claims set ");
//         let mut separated = qb.separated(", ");
//         let mut has_updates = false;
//         let mut delete_upload_ids: Vec<Uuid> = Vec::new();
//
//         if let Some(data) = fkpp {
//             if let Some(upload_id) = claim.fkpp {
//                 delete_upload_ids.push(upload_id);
//             }
//
//             let upload =
//                 uploads::create_upload(&mut *tx, &mut guard, "pdf".into(), data.data, data.name)
//                     .await
//                     .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;
//
//             separated.push("fkpp = ").push_bind_unseparated(upload.id);
//             has_updates = true;
//         }
//
//         if let Some(data) = surat_pernyataan {
//             if let Some(upload_id) = claim.surat_pernyataan {
//                 delete_upload_ids.push(upload_id);
//             }
//
//             let upload =
//                 uploads::create_upload(&mut *tx, &mut guard, "pdf".into(), data.data, data.name)
//                     .await
//                     .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;
//
//             separated
//                 .push("surat_pernyataan = ")
//                 .push_bind_unseparated(upload.id);
//             has_updates = true;
//         }
//
//         if let Some(data) = bukti_pelayanan {
//             if let Some(upload_id) = claim.bukti_pelayanan {
//                 delete_upload_ids.push(upload_id);
//             }
//
//             let upload =
//                 uploads::create_upload(&mut *tx, &mut guard, "pdf".into(), data.data, data.name)
//                     .await
//                     .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;
//
//             separated
//                 .push("bukti_pelayanan = ")
//                 .push_bind_unseparated(upload.id);
//             has_updates = true;
//         }
//
//         if !hasil_lab.is_empty() {
//             let old_ids = sqlx::query_scalar::<Sqlite, Uuid>(
//                 "delete from lab_results where no_rawat = ? returning upload_id",
//             )
//             .bind(&id)
//             .fetch_all(&mut *tx)
//             .await?;
//
//             delete_upload_ids.extend(old_ids);
//
//             for data in hasil_lab {
//                 let upload = uploads::create_upload(
//                     &mut *tx,
//                     &mut guard,
//                     "pdf".into(),
//                     data.data,
//                     data.name,
//                 )
//                 .await
//                 .map_err(|e| AppError::Internal(format!("cannot create upload: {e}")))?;
//
//                 sqlx::query("insert into lab_results (no_rawat, upload_id) values (?, ?)")
//                     .bind(&id)
//                     .bind(&upload.id)
//                     .execute(&mut *tx)
//                     .await?;
//             }
//         }
//
//         let updated_claim = if has_updates {
//             qb.push(" where no_rawat = ").push_bind(&no_rawat);
//             qb.push(" returning *");
//             qb.build_query_as::<ClaimOld>().fetch_one(&mut *tx).await?
//         } else {
//             claim
//         };
//
//         tx.commit().await?;
//         guard.disarm();
//
//         let conn = &mut state.db_app.acquire().await?;
//         for upload_id in delete_upload_ids {
//             if let Err(e) = uploads::delete_upload(&mut *conn, &upload_id).await {
//                 warn!("failed to delete upload {upload_id}: {e:#}");
//             }
//         }
//
//         let response =
//             build_claim_response(&state, base_url.as_url(), &updated_claim, &patient).await?;
//
//         Ok::<Response, AppError>(response)
//     })
//     .await
//     .map_err(|e| AppError::Internal(format!("upload task panicked: {e}")))??;
//
//     Ok(ApiResponse::ok(response, None, None))
// }
