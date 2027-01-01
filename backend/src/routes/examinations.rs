use axum::{Router, extract::State, response::IntoResponse, routing::get};
use serde::{Deserialize, Serialize};
use time::{Date, Time};

use crate::{
    extractor::Base64Path,
    models::{ApiResponse, AppError},
    state::AppState,
};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/{id}", get(handle_get))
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
pub struct Examination {
    pub no_rawat: String,
    pub tgl_perawatan: Date,
    pub jam_rawat: Time,
    pub suhu_tubuh: Option<String>,
    pub tensi: String,
    pub nadi: Option<String>,
    pub respirasi: Option<String>,
    pub tinggi: Option<String>,
    pub berat: Option<String>,
    pub spo2: String,
    pub gcs: Option<String>,
    pub kesadaran: Consciousness,
    pub keluhan: Option<String>,
    pub pemeriksaan: Option<String>,
    pub alergi: Option<String>,
    pub penilaian: String,
    pub rtl: String,
    pub instruksi: String,
    pub evaluasi: String,
    pub nip: String,
    pub nm_dokter: Option<String>,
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

    if data.len() < 1 {
        return Err(AppError::NotFound);
    }

    let json = serde_json::to_value(data).ok();
    Ok(ApiResponse::ok(json, None, None))
}
