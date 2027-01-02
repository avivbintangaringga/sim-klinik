use axum::{
    Router,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use serde::Serialize;
use sqlx::MySqlConnection;

use crate::{
    extractor::Base64Path,
    models::{AppError, DbConnections, Hospital},
    routes::claims::ClaimDocument,
    state::AppState,
    typst_generator::TypstGenerator,
    utils,
};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/", get(handle_get))
}

pub struct AdmissionOrder<'a, 'c> {
    conn: &'a mut DbConnections<'c>,
    no_rawat: String,
    no_rawat_encoded: String,
    no_rkm_medis: String,
    nm_pasien: String,
}

impl<'a, 'c> ClaimDocument<'a, 'c> for AdmissionOrder<'a, 'c> {
    async fn of(conn: &'a mut DbConnections<'c>, inpatient_id: &str) -> Result<Self, AppError> {
        let patient_data = sqlx::query!(
            "select
            p.nm_pasien,
            p.no_rkm_medis
            from reg_periksa rp
            inner join kamar_inap ki on rp.no_rawat = ki.no_rawat
            inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
            where rp.no_rawat = ?",
            inpatient_id
        )
        .fetch_one(&mut *conn.mysql)
        .await?;

        Ok(Self {
            conn,
            no_rawat: String::from(inpatient_id),
            no_rawat_encoded: utils::b64_encode(inpatient_id),
            no_rkm_medis: patient_data.no_rkm_medis,
            nm_pasien: patient_data.nm_pasien.unwrap_or("-".into()),
        })
    }

    fn url(&self, base_url: &str) -> String {
        format!(
            "{}/api/claims/{}/admission-order",
            base_url, self.no_rawat_encoded
        )
    }

    async fn completed(&mut self) -> bool {
        true
    }

    async fn file_name(&mut self) -> String {
        format!(
            "Surat Perintah Rawat Inap - [{}] {}.pdf",
            self.no_rkm_medis, self.nm_pasien
        )
    }
}

impl<'a, 'c> AdmissionOrder<'a, 'c> {
    pub async fn get_pdf(&mut self, generator: &TypstGenerator) -> Result<Vec<u8>, AppError> {
        let completed = self.completed().await;
        if completed {
            get_pdf(&mut *self.conn.mysql, generator, &self.no_rawat).await
        } else {
            Err(AppError::BadRequest(
                "claim document is not available yet".into(),
            ))
        }
    }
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

async fn get_pdf(
    conn: &mut MySqlConnection,
    generator: &TypstGenerator,
    inpatient_id: &str,
) -> Result<Vec<u8>, AppError> {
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
        inpatient_id
    )
    .fetch_one(&mut *conn)
    .await?;

    let hospital = Hospital::get(&mut *conn).await?;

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
                Some(date) => utils::date_to_str_id(&date),
                None => "-".into(),
            },
            address: data.alamat.unwrap_or("-".into()),
        },
        meta: Meta {
            doctor: data.nm_dokter.unwrap_or("Dokter".into()),
            in_date: utils::date_to_str_id(&data.tgl_masuk),
            diagnose: data.diagnosa_awal.unwrap_or("-".into()),
        },
    };

    generator.pdf("admission-order.typ", Some(input))
}

async fn handle_get(
    State(state): State<AppState>,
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

    let mut conn = state.db.acquire().await?;
    let pdf = get_pdf(&mut conn, &state.typst, &inpatient_id).await?;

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
