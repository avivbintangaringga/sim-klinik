use axum::{extract::State, response::IntoResponse};

use crate::state::AppState;

pub async fn not_found() -> impl IntoResponse {
    "404 Not Found"
}

struct Pegawai {
    nama: String,
    jk: Option<String>,
}

pub async fn index(State(state): State<AppState>) -> impl IntoResponse {
    let pegawai = sqlx::query_as!(Pegawai, "select nama, jk from pegawai where stts_aktif = 1")
        .fetch_all(&state.db)
        .await;

    if let Ok(pegawai) = pegawai {
        for p in pegawai {
            println!(
                "pegawai: {} | {}",
                p.nama,
                p.jk.unwrap_or("???".to_string())
            )
        }
    }

    "HELLO"
}
