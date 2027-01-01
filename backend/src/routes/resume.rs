use axum::{Router, extract::State, response::IntoResponse, routing::get};
use serde::{Deserialize, Serialize};
use time::PrimitiveDateTime;

use crate::{
    extractor::Base64Path,
    models::{ApiResponse, AppError},
    state::AppState,
};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/", get(handle_get))
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
#[serde(rename_all = "kebab-case")]
pub struct ResumeData {
    pub no_rawat: String,
    pub kd_dokter: String,
    pub diagnosa_awal: String,
    pub alasan: String,
    pub keluhan_utama: String,
    pub pemeriksaan_fisik: String,
    pub jalannya_penyakit: String,
    pub pemeriksaan_penunjang: String,
    pub hasil_laborat: String,
    pub tindakan_dan_operasi: String,
    pub obat_di_rs: String,
    pub diagnosa_utama: String,
    pub kd_diagnosa_utama: String,
    pub diagnosa_sekunder: String,
    pub kd_diagnosa_sekunder: String,
    pub diagnosa_sekunder2: String,
    pub kd_diagnosa_sekunder2: String,
    pub diagnosa_sekunder3: String,
    pub kd_diagnosa_sekunder3: String,
    pub diagnosa_sekunder4: String,
    pub kd_diagnosa_sekunder4: String,
    pub prosedur_utama: String,
    pub kd_prosedur_utama: String,
    pub prosedur_sekunder: String,
    pub kd_prosedur_sekunder: String,
    pub prosedur_sekunder2: String,
    pub kd_prosedur_sekunder2: String,
    pub prosedur_sekunder3: String,
    pub kd_prosedur_sekunder3: String,
    pub alergi: String,
    pub diet: String,
    pub lab_belum: String,
    pub edukasi: String,
    pub cara_keluar: String,
    pub ket_keluar: Option<String>,
    pub keadaan: String,
    pub ket_keadaan: Option<String>,
    pub dilanjutkan: String,
    pub ket_dilanjutkan: Option<String>,
    pub kontrol: Option<PrimitiveDateTime>,
    pub obat_pulang: String,
    pub nm_dokter: Option<String>,
}

async fn handle_get(
    State(state): State<AppState>,
    Base64Path(id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let query = sqlx::query_as!(
        ResumeData,
        "select
        rpr.*,
        d.nm_dokter
        from resume_pasien_ranap rpr join dokter d on rpr.kd_dokter = d.kd_dokter
        where no_rawat = ?",
        id
    )
    .fetch_one(&state.db)
    .await?;

    let data = serde_json::to_value(query)?;
    Ok(ApiResponse::ok(data, None, None))
}
