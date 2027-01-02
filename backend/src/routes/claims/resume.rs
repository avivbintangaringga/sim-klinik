use axum::{
    Router,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use serde::Serialize;
use sqlx::MySqlConnection;
use time::macros::format_description;

use crate::{
    extractor::Base64Path,
    models::{AppError, DbConnections, Hospital},
    routes::{claims::ClaimDocument, resume::ResumeData},
    state::AppState,
    typst_generator::TypstGenerator,
    utils,
};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/", get(handle_get))
}

pub struct Resume<'a, 'c> {
    conn: &'a mut DbConnections<'c>,
    no_rawat: String,
    no_rawat_encoded: String,
    no_rkm_medis: String,
    nm_pasien: String,
}

impl<'a, 'c> ClaimDocument<'a, 'c> for Resume<'a, 'c> {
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
        format!("{}/api/claims/{}/resume", base_url, self.no_rawat_encoded)
    }

    async fn completed(&mut self) -> bool {
        sqlx::query_scalar!(
            "
                select exists(
                    select 1 from resume_pasien_ranap rpr
                    join dokter d on rpr.kd_dokter = d.kd_dokter
                    where no_rawat = ?
                ) as \"exists: bool\"
            ",
            self.no_rawat
        )
        .fetch_one(&mut *self.conn.mysql)
        .await
        .unwrap_or(false)
    }

    async fn file_name(&mut self) -> String {
        format!(
            "Resume Medis - [{}] {}.pdf",
            self.no_rkm_medis, self.nm_pasien
        )
    }
}

impl<'a, 'c> Resume<'a, 'c> {
    pub async fn get_pdf(
        &mut self,
        conn: &mut MySqlConnection,
        generator: &TypstGenerator,
    ) -> Result<Vec<u8>, AppError> {
        let completed = self.completed().await;
        if completed {
            get_pdf(&mut *conn, generator, &self.no_rawat).await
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

#[derive(Debug, Serialize)]
#[serde(rename_all = "kebab-case")]
struct Input {
    hospital: Hospital,
    patient: Patient,
    resume: ResumeData,
    meta: Meta,
}

async fn get_pdf(
    conn: &mut MySqlConnection,
    generator: &TypstGenerator,
    inpatient_id: &str,
) -> Result<Vec<u8>, AppError> {
    let hospital = Hospital::get(conn).await?;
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
        inpatient_id
    )
    .fetch_one(&mut *conn)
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
        ResumeData,
        "select
        rpr.*,
        d.nm_dokter
        from resume_pasien_ranap rpr join dokter d on rpr.kd_dokter = d.kd_dokter
        where no_rawat = ?",
        inpatient_id
    )
    .fetch_one(&mut *conn)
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

    let input = Input {
        hospital,
        patient,
        resume,
        meta,
    };

    generator.pdf("resume.typ", Some(&input))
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
            "inline; filename=\"Resume Pasien - {}.pdf\"",
            data.nm_pasien.unwrap_or("Pasien".into())
        ))?,
    );

    Ok((StatusCode::OK, headers, pdf))
}
