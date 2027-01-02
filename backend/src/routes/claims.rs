use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use lopdf::{Document, Object, ObjectId, dictionary};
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

const INHERITED_KEYS: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

fn materialize_inherited(doc: &mut Document, page_id: ObjectId) -> Result<(), lopdf::Error> {
    let mut inherited: Vec<(&'static [u8], Object)> = Vec::new();
    let mut next = match doc.get_dictionary(page_id)?.get(b"Parent") {
        Ok(Object::Reference(id)) => Some(*id),
        _ => None,
    };

    while let Some(parent_id) = next {
        let parent = doc.get_dictionary(parent_id)?;
        let is_pages = matches!(
            parent.get(b"Type"),
            Ok(Object::Name(name)) if name.as_slice() == b"Pages"
        );
        if !is_pages {
            break;
        }

        for key in INHERITED_KEYS {
            if let Ok(value) = parent.get(key)
                && !inherited.iter().any(|(k, _)| *k == key)
            {
                inherited.push((key, value.clone()));
            }
        }

        next = match parent.get(b"Parent") {
            Ok(Object::Reference(id)) => Some(*id),
            _ => None,
        };
    }

    let page = doc.get_dictionary_mut(page_id)?;
    for (key, value) in inherited {
        if page.get(key).is_err() {
            page.set(key, value);
        }
    }

    Ok(())
}

fn merge_pdfs(pdfs: Vec<Vec<u8>>) -> Result<Vec<u8>, AppError> {
    if pdfs.is_empty() {
        return Err(AppError::BadRequest("no documents to merge".into()));
    }
    if pdfs.len() == 1 {
        return Ok(pdfs.into_iter().next().unwrap());
    }

    let mut merged = Document::with_version("1.7");
    let pages_id = merged.new_object_id();
    let catalog_id = merged.new_object_id();
    let mut kids: Vec<Object> = Vec::new();

    for bytes in pdfs {
        let mut doc = Document::load_mem(&bytes)
            .map_err(|e| AppError::Internal(format!("cannot parse pdf: {e}")))?;

        let page_ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
        for page_id in page_ids {
            materialize_inherited(&mut doc, page_id)
                .map_err(|e| AppError::Internal(format!("cannot read pdf page: {e}")))?;
        }

        doc.renumber_objects_with(merged.max_id + 1);
        merged.max_id = doc.max_id;

        for page_id in doc.get_pages().into_values() {
            doc.get_dictionary_mut(page_id)
                .map_err(|e| AppError::Internal(format!("cannot read pdf page: {e}")))?
                .set("Parent", Object::Reference(pages_id));
            kids.push(Object::Reference(page_id));
        }

        merged.objects.extend(doc.objects);
    }

    let count = kids.len() as i64;
    merged.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => Object::Array(kids),
            "Count" => count,
        }),
    );
    merged.objects.insert(
        catalog_id,
        Object::Dictionary(dictionary! {
            "Type" => "Catalog",
            "Pages" => Object::Reference(pages_id),
        }),
    );
    merged.trailer.set("Root", Object::Reference(catalog_id));

    let _ = merged.prune_objects();
    merged.compress();

    let mut out = Vec::new();
    merged
        .save_to(&mut out)
        .map_err(|e| AppError::Internal(format!("cannot write merged pdf: {e}")))?;

    Ok(out)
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
    let data = sqlx::query!(
        "select
        p.nm_pasien
        from reg_periksa rp
        inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
        where rp.no_rawat = ?",
        inpatient_id
    )
    .fetch_one(&state.db)
    .await?;

    let claims = read_claims(&state, &base_url.as_url(), &inpatient_id, false).await?;
    if !claims.is_completed {
        return Err(BadRequest(
            "some of the required claim documents is not completed yet".into(),
        ));
    }

    let claims = read_claims(&state, &base_url.as_url(), &inpatient_id, true).await?;
    let pdfs = claims.into_pdfs();

    let merged = tokio::task::spawn_blocking(move || merge_pdfs(pdfs))
        .await
        .map_err(|e| AppError::Internal(format!("merge task failed: {e}")))??;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "inline; filename=\"Berkas Klaim - {}.pdf\"",
            data.nm_pasien.unwrap_or("Pasien".into())
        ))?,
    );

    Ok((StatusCode::OK, headers, merged))
}
