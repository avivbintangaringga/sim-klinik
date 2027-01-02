use axum::{
    Router,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use indoc::formatdoc;
use serde::Serialize;
use sqlx::MySqlConnection;
use time::macros::format_description;

use crate::{
    extractor::Base64Path,
    models::{AppError, DbConnections, Hospital},
    routes::{claims::ClaimDocument, examinations},
    state::AppState,
    typst_generator::TypstGenerator,
    utils,
};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/", get(handle_get))
}

pub struct Examination<'a, 'c> {
    conn: &'a mut DbConnections<'c>,
    no_rawat: String,
    no_rawat_encoded: String,
    no_rkm_medis: String,
    nm_pasien: String,
}

impl<'a, 'c> ClaimDocument<'a, 'c> for Examination<'a, 'c> {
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
            "{}/api/claims/{}/examination",
            base_url, self.no_rawat_encoded
        )
    }

    async fn completed(&mut self) -> bool {
        sqlx::query_scalar!(
            "
                select exists(
                    select
                    pr.*,
                    d.nm_dokter
                    from pemeriksaan_ranap pr
                    inner join dokter d on pr.nip = d.kd_dokter
                    where pr.no_rawat = ?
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
            "Catatan Pemeriksaan Dokter - [{}] {}.pdf",
            self.no_rkm_medis, self.nm_pasien
        )
    }
}

impl<'a, 'c> Examination<'a, 'c> {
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

async fn get_pdf(
    conn: &mut MySqlConnection,
    generator: &TypstGenerator,
    inpatient_id: &str,
) -> Result<Vec<u8>, AppError> {
    let data = sqlx::query_as!(
        examinations::Examination,
        "select pr.*,
        d.nm_dokter
        from pemeriksaan_ranap pr
        inner join dokter d on pr.nip = d.kd_dokter
        where pr.no_rawat = ?",
        inpatient_id
    )
    .fetch_all(&mut *conn)
    .await?;

    let hospital_data = Hospital::get(&mut *conn).await?;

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
    .fetch_one(&mut *conn)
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

    generator.pdf("examination.typ", Some(&input))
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
            "inline; filename=\"Catatan Pemeriksaan - {}.pdf\"",
            data.nm_pasien.unwrap_or("Pasien".into())
        ))?,
    );

    Ok((StatusCode::OK, headers, pdf))
}
