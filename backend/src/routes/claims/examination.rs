use axum::{
    Router,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use indoc::formatdoc;
use serde::Serialize;
use time::macros::format_description;

use crate::{
    extractor::Base64Path,
    models::{AppError, Hospital},
    routes::examinations::Examination,
    state::AppState,
    utils,
};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/", get(handle_get))
}

pub fn url(base_url: &str, inpatient_id: &str) -> String {
    format!("{}/claims/{}/examination", base_url, inpatient_id)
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
    Base64Path(inpatient_id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let data = sqlx::query_as!(
        Examination,
        "select pr.*,
        d.nm_dokter
        from pemeriksaan_ranap pr
        inner join dokter d on pr.nip = d.kd_dokter
        where pr.no_rawat = ?",
        inpatient_id
    )
    .fetch_all(&state.db)
    .await?;

    let hospital_data = Hospital::get(&state.db).await?;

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
        ki.kd_kamar
        from reg_periksa rp
        inner join kamar_inap ki on rp.no_rawat = ki.no_rawat
        inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
        where rp.no_rawat = ?",
        inpatient_id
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
            datetime: format!("{} {}", utils::date_to_str_id(&d.tgl_perawatan), {
                let format = format_description!("[hour]:[minute]");
                d.jam_rawat.format(&format).unwrap_or_default()
            })
            .into(),
            examination: examination,
            medication: medication,
            doctor: d.nm_dokter.unwrap_or("-".into()),
        });
    }

    let umur = format!(
        "{} {}",
        patient_data
            .umurdaftar
            .map_or_else(|| "-".to_string(), |n| n.to_string()),
        patient_data.sttsumur.unwrap_or("".into()),
    );

    let input = Input {
        patient: Patient {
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
        },
        meta: Meta {
            room: patient_data.kd_kamar,
        },
        examinations: examination_rows,
        hospital: hospital_data,
    };

    let pdf = state.typst.pdf("examination.typ", Some(&input));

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
