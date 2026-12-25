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
    state::AppState,
};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/{id}/pdf", get(handle_pdf))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
struct Patient {
    name: String,
    age: String,
    gender: String,
    date_of_birth: String,
    address: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
struct Meta {
    doctor: String,
    in_date: String,
    diagnose: String,
}

#[derive(Debug, Serialize)]
struct Input {
    patient: Patient,
    hospital: Hospital,
    meta: Meta,
}

async fn handle_pdf(
    State(state): State<AppState>,
    Base64Path(id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let data = sqlx::query!(
        "select
        p.nm_pasien,
        p.jk,
        rp.umurdaftar,
        rp.sttsumur,
        p.alamat,
        p.tgl_lahir,
        ki.tgl_masuk,
        ki.diagnosa_awal,
        d.nm_dokter
        from reg_periksa rp
        inner join kamar_inap ki on rp.no_rawat = ki.no_rawat
        inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
        inner join dokter d on rp.kd_dokter = d.kd_dokter
        where rp.no_rawat = ?",
        id
    )
    .fetch_one(&state.db)
    .await?;

    let hospital = Hospital::get(&state.db).await?;

    let umur = format!(
        "{} {}",
        data.umurdaftar
            .map_or_else(|| "-".to_string(), |n| n.to_string()),
        data.sttsumur.unwrap_or("".into()),
    );

    let input = Input {
        hospital,
        patient: Patient {
            name: data
                .nm_pasien
                .as_ref()
                .unwrap_or(&"(Tidak dikenal)".into())
                .to_string(),
            age: umur,
            gender: match data.jk.as_deref() {
                Some("L") => "Laki-laki".into(),
                Some("P") => "Perempuan".into(),
                _ => "-".into(),
            },
            date_of_birth: match data.tgl_lahir {
                Some(date) => {
                    let format = format_description!("[day]/[month]/[year]");
                    date.format(&format).unwrap_or("-".into())
                }
                None => "-".into(),
            },
            address: data.alamat.unwrap_or("-".into()),
        },
        meta: Meta {
            doctor: data.nm_dokter.unwrap_or("Dokter".into()),
            in_date: {
                let format = format_description!("[day]/[month]/[year]");
                data.tgl_masuk.format(&format).unwrap_or("-".into())
            },
            diagnose: data.diagnosa_awal.unwrap_or("-".into()),
        },
    };

    let pdf = state.typst.pdf("warrant.typ", Some(input))?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );

    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "inline; filename=\"Surat Perintah Rawat Inap - {}.pdf\"",
            data.nm_pasien.unwrap_or("Pasien".into())
        ))?,
    );

    Ok((StatusCode::OK, headers, pdf))
}
