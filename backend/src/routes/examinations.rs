use std::time::Instant;

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use indoc::formatdoc;
use serde::{Deserialize, Serialize};
use sqlx::{Error, MySql, Pool};
use time::{Date, Time, macros::format_description};
use tracing::{info, trace, warn};
use typst::foundations::Dict;
use typst_layout::PagedDocument;

use crate::{
    extractor::Base64Path,
    models::{ApiResponse, AppError},
    state::AppState,
};

pub fn register_routes() -> Router<AppState> {
    Router::new()
        .route("/{id}", get(handle_get))
        .route("/{id}/pdf", get(handle_pdf))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "enum")]
pub enum Consciousness {
    #[sqlx(rename = "Compos Mentis")]
    #[serde(rename = "Compos Mentis")]
    ComposMentis,
    Somnolence,
    Sopor,
    Coma,
    Alert,
    Confusion,
    Voice,
    Pain,
    Unresponsive,
    Apatis,
    Delirium,
    Meninggal,
}

impl From<String> for Consciousness {
    fn from(value: String) -> Self {
        match value.as_str() {
            "Compos Mentis" => Self::ComposMentis,
            "Somnolence" => Self::Somnolence,
            "Sopor" => Self::Sopor,
            "Coma" => Self::Coma,
            "Alert" => Self::Alert,
            "Confusion" => Self::Confusion,
            "Voice" => Self::Voice,
            "Pain" => Self::Pain,
            "Unresponsive" => Self::Unresponsive,
            "Apatis" => Self::Apatis,
            "Delirium" => Self::Delirium,
            "Meninggal" => Self::Meninggal,
            _ => Self::ComposMentis,
        }
    }
}

#[derive(Serialize)]
struct Examination {
    no_rawat: String,
    tgl_perawatan: Date,
    jam_rawat: Time,
    suhu_tubuh: Option<String>,
    tensi: String,
    nadi: Option<String>,
    respirasi: Option<String>,
    tinggi: Option<String>,
    berat: Option<String>,
    spo2: String,
    gcs: Option<String>,
    kesadaran: Consciousness,
    keluhan: Option<String>,
    pemeriksaan: Option<String>,
    alergi: Option<String>,
    penilaian: String,
    rtl: String,
    instruksi: String,
    evaluasi: String,
    nip: String,
    nm_dokter: Option<String>,
}

#[derive(Debug, Serialize)]
struct Hospital {
    name: String,
    logo: String,
    address: String,
    email: String,
    phone: String,
}

impl Hospital {
    async fn get(db: &Pool<MySql>) -> Result<Hospital, Error> {
        let query = sqlx::query!("select * from setting").fetch_one(db).await?;

        Ok(Hospital {
            name: query.nama_instansi,
            logo: "logo.png".into(),
            address: query.alamat_instansi.unwrap_or_default(),
            email: query.email,
            phone: query.kontak,
        })
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
struct Patient {
    name: String,
    age: String,
    gender: String,
    date_of_birth: String,
    mr_no: String,
    job: String,
    address: String,
}

#[derive(Debug, Serialize)]
struct Meta {
    room: String,
}

#[derive(Debug, Serialize)]
struct ExaminationRow {
    datetime: String,
    examination: String,
    medication: String,
    doctor: String,
}

#[derive(Debug, Serialize)]
struct Input {
    patient: Patient,
    meta: Meta,
    examinations: Vec<ExaminationRow>,
    hospital: Hospital,
}

async fn handle_get(
    State(state): State<AppState>,
    Base64Path(id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let data = sqlx::query_as!(
        Examination,
        "select
        pr.*,
        d.nm_dokter
        from pemeriksaan_ranap pr
        inner join dokter d on pr.nip = d.kd_dokter
        where pr.no_rawat = ?",
        id
    )
    .fetch_all(&state.db)
    .await?;

    let json = serde_json::to_value(data).ok();
    Ok(ApiResponse::ok(json, None, None))
}

async fn handle_pdf(
    State(state): State<AppState>,
    Base64Path(id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let data = sqlx::query_as!(
        Examination,
        "select pr.*,
        d.nm_dokter
        from pemeriksaan_ranap pr
        inner join dokter d on pr.nip = d.kd_dokter
        where pr.no_rawat = ?",
        id
    )
    .fetch_all(&state.db)
    .await?;

    let hospital_data = Hospital::get(&state.db).await?;

    let patient_data = sqlx::query!(
        "select
        p.nm_pasien,
        p.jk,
        p.umur,
        p.pekerjaan,
        p.alamat,
        p.tgl_lahir,
        p.no_rkm_medis,
        ki.kd_kamar
        from reg_periksa rp
        inner join kamar_inap ki on rp.no_rawat = ki.no_rawat
        inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
        where rp.no_rawat = ?",
        id
    )
    .fetch_one(&state.db)
    .await?;

    let mut examination_rows: Vec<ExaminationRow> = Vec::new();
    for d in data {
        let examination = formatdoc!(
            "
            Subjek:
            {}

            Objek:
            {}

            Asesmen:
            {}",
            d.keluhan.unwrap_or("-".into()),
            d.pemeriksaan.unwrap_or("-".into()),
            d.penilaian
        )
        .trim()
        .to_string();

        let medication = formatdoc!(
            "
            Plan:
            {}",
            d.rtl
        )
        .trim()
        .to_string();

        examination_rows.push(ExaminationRow {
            datetime: format!("{} {}", d.tgl_perawatan, d.jam_rawat).into(),
            examination: examination,
            medication: medication,
            doctor: d.nm_dokter.unwrap_or("-".into()),
        });
    }

    let input = Input {
        patient: Patient {
            name: patient_data.nm_pasien.unwrap_or("(Tidak dikenal)".into()),
            age: patient_data.umur,
            gender: match patient_data.jk.as_deref() {
                Some("L") => "Laki-laki".into(),
                Some("P") => "Perempuan".into(),
                _ => "-".into(),
            },
            date_of_birth: match patient_data.tgl_lahir {
                Some(date) => {
                    let format = format_description!("[year]-[month]-[day]");
                    date.format(&format).unwrap_or("-".into())
                }
                None => "-".into(),
            },
            mr_no: patient_data.no_rkm_medis,
            job: patient_data.pekerjaan.unwrap_or("-".into()),
            address: patient_data.alamat.unwrap_or("-".into()),
        },
        meta: Meta {
            room: patient_data.kd_kamar,
        },
        examinations: examination_rows,
        hospital: hospital_data,
    };
    let input_value = serde_json::to_value(&input)?;
    let input_dict: Dict = serde_json::from_value(input_value)?;

    let start = Instant::now();
    let compile_result = state
        .typst
        .compile_with_input("examination.typ", input_dict);

    for warning in compile_result.warnings {
        warn!(
            "pdf compilation for id: {} has warning: {}",
            id, warning.message
        )
    }

    let doc: PagedDocument = compile_result.output?;
    let pdf = typst_pdf::pdf(&doc, &Default::default())?;
    let elapsed = start.elapsed();
    trace!("pdf compile and generation finished in {elapsed:.2?}");

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );

    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "inline; filename=\"Catatan Pemeriksaan - {}.pdf\"",
            &input.patient.name
        ))?,
    );

    Ok((StatusCode::OK, headers, pdf))
}
