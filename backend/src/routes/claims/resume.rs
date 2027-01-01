use axum::{
    Router,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use serde::Serialize;
use time::macros::format_description;

use crate::{
    extractor::Base64Path,
    models::{AppError, Hospital},
    routes::resume::Resume,
    state::AppState,
    utils,
};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/", get(handle_get))
}

pub fn url(base_url: &str, inpatient_id: &str) -> String {
    format!("{}/claims/{}/resume", base_url, inpatient_id)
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
#[serde(rename_all = "kebab-case")]
struct Meta {
    room: String,
    doctor: String,
    in_date: String,
    out_date: String,
}

async fn handle_get(
    State(state): State<AppState>,
    Base64Path(id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let hospital = Hospital::get(&state.db).await?;
    let patient_data = sqlx::query!(
        "select
        p.nm_pasien,
        p.jk,
        rp.umurdaftar,
        rp.sttsumur,
        p.pekerjaan,
        p.alamat,
        p.tgl_lahir,
        p.no_rkm_medis,
        ki.kd_kamar,
        ki.tgl_masuk,
        ki.jam_masuk,
        ki.tgl_keluar,
        ki.jam_keluar
        from reg_periksa rp
        inner join kamar_inap ki on rp.no_rawat = ki.no_rawat
        inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
        where rp.no_rawat = ?",
        id
    )
    .fetch_one(&state.db)
    .await?;

    let umur = format!(
        "{} {}",
        patient_data
            .umurdaftar
            .map_or_else(|| "-".to_string(), |n| n.to_string()),
        patient_data.sttsumur.unwrap_or("".into()),
    );

    let patient = Patient {
        name: patient_data.nm_pasien.unwrap_or("(Tidak dikenal)".into()),
        age: umur,
        gender: match patient_data.jk.as_deref() {
            Some("L") => "Laki-laki".into(),
            Some("P") => "Perempuan".into(),
            _ => "-".into(),
        },
        date_of_birth: match patient_data.tgl_lahir {
            Some(date) => utils::date_to_str_id(&date),
            None => "-".into(),
        },
        mr_no: patient_data.no_rkm_medis,
        job: patient_data.pekerjaan.unwrap_or("-".into()),
        address: patient_data.alamat.unwrap_or("-".into()),
    };

    let resume = sqlx::query_as!(
        Resume,
        "select
        rpr.*,
        d.nm_dokter
        from resume_pasien_ranap rpr join dokter d on rpr.kd_dokter = d.kd_dokter
        where no_rawat = ?",
        id
    )
    .fetch_one(&state.db)
    .await?;

    let in_date = format!(
        "{} {}",
        patient_data.tgl_masuk.to_string(),
        patient_data
            .jam_masuk
            .format(format_description!("[hour]:[minute]"))
            .unwrap_or("-".into())
    );

    let tgl_keluar = patient_data
        .tgl_keluar
        .map(|t| t.to_string())
        .unwrap_or("-".into());
    let jam_keluar = patient_data
        .jam_keluar
        .map(|t| {
            t.format(format_description!("[hour]:[minute]"))
                .unwrap_or("-".into())
        })
        .unwrap_or("".into());
    let out_date = format!("{} {}", tgl_keluar, jam_keluar);

    let meta = Meta {
        room: patient_data.kd_kamar,
        doctor: String::from(resume.nm_dokter.as_ref().unwrap_or(&"-".to_string())),
        in_date,
        out_date,
    };

    #[derive(Debug, Serialize)]
    #[serde(rename_all = "kebab-case")]
    struct Input {
        hospital: Hospital,
        patient: Patient,
        resume: Resume,
        meta: Meta,
    }

    let input = Input {
        hospital,
        patient,
        resume,
        meta,
    };
    let pdf = state.typst.pdf("resume.typ", Some(&input));

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );

    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "inline; filename=\"Resume Pasien - {}.pdf\"",
            &input.patient.name
        ))?,
    );

    Ok((StatusCode::OK, headers, pdf))
}
