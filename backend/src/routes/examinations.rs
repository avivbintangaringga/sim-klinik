use std::fs;

use axum::{
    Router,
    body::{Bytes, HttpBody},
    extract::State,
    handler,
    http::{StatusCode, header},
    response::{AppendHeaders, IntoResponse},
    routing::get,
};
use serde::Serialize;
use tracing::info;

use crate::{extractor::Base64Path, models::ApiResponse, state::AppState};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/{id}/pdf", get(get_pdf))
}

#[derive(Serialize)]
struct Examination {
    no_rawat: String,
    keluhan: Option<String>,
}

async fn get_pdf(State(state): State<AppState>, Base64Path(id): Base64Path) -> impl IntoResponse {
    info!("id: {id}");
    let template =
        fs::read_to_string("resources/reports/rptLaporanResume.jrxml").unwrap_or_default();
    let rows = serde_json::json!(
        [
          {
            "tgl_registrasi": "2026-12-01",
            "no_rawat": "2026/12/01/000123",
            "no_rkm_medis": "000456",
            "nm_pasien": "Budi Santoso",
            "jk": "L",
            "tgl_lahir": "1985-03-14",
            "umurdaftar": 41,
            "sttsumur": "Th",
            "pekerjaan": "Wiraswasta",
            "alamat": "Jl. Kaliurang Km 5 No. 10, Caturtunggal, Depok, Sleman, DI Yogyakarta",
            "kd_dokter": "D0001",
            "nm_dokter": "dr. Ratna Wulandari, Sp.PD",
            "kondisi_pulang": "Membaik",
            "keluhan_utama": "Demam tinggi sejak 4 hari disertai nyeri kepala dan mual.",
            "jalannya_penyakit": "Pasien datang dengan demam hari ke-4. Dilakukan observasi, pemberian cairan IV dan antipiretik. Hari ke-3 perawatan demam turun dan trombosit membaik.",
            "pemeriksaan_penunjang": "Rontgen thorax: tidak tampak kelainan.",
            "hasil_laborat": "Hb 13.2 g/dL, Leukosit 4.100/uL, Trombosit 98.000/uL, NS1 positif.",
            "diagnosa_utama": "Dengue fever",
            "kd_diagnosa_utama": "A90",
            "diagnosa_sekunder": "Dehidrasi ringan",
            "kd_diagnosa_sekunder": "E86",
            "diagnosa_sekunder2": "Hipertensi esensial",
            "kd_diagnosa_sekunder2": "I10",
            "diagnosa_sekunder3": "",
            "kd_diagnosa_sekunder3": "",
            "diagnosa_sekunder4": "",
            "kd_diagnosa_sekunder4": "",
            "prosedur_utama": "Pemasangan infus",
            "kd_prosedur_utama": "99.18",
            "prosedur_sekunder": "Pemeriksaan darah lengkap",
            "kd_prosedur_sekunder": "90.59",
            "prosedur_sekunder2": "",
            "kd_prosedur_sekunder2": "",
            "prosedur_sekunder3": "",
            "kd_prosedur_sekunder3": "",
            "obat_pulang": "Paracetamol 500 mg 3x1 bila demam\nOmeprazole 20 mg 1x1\nKontrol ke poliklinik 3 hari lagi atau segera bila ada perdarahan."
          }
        ]
    );
    let params = serde_json::json!(
        {
          "namars": "RS Contoh Sehat",
          "alamatrs": "Jl. Malioboro No. 1",
          "kotars": "Yogyakarta",
          "propinsirs": "DI Yogyakarta",
          "kontakrs": "Telp. (0274) 123456",
          "emailrs": "info@rscontohsehat.id",
          "logo": "iVBORw0KGgoAAAANSUhEUgAAAGAAAABmCAYAAAA0wZQlAAABQUlEQVR42u3dQQ4BQRBA0Z6OE3BPTsCCE3BPrsBKIiGTIdVTnfH+nkg91RYdlCL9c8MvD1pvj3eje+92OQzNAAy9DUY1/DZNndlg8LnbUA0/dxuq4eciVKPJrXr3525BNfxcBEdQb0eQkgAcPznHkA1wBAEQAAACAEAA/q9Vry/set6HP+dmd7IBAgBAAAAIAAABAABAAAAIAAABACAAADRroVeSLa4Re319UdebNsARBEAAAAgAAAEAIAAABACAAAAQAAACAEAAllvopXzk93B9T1gAAAgAAAEAIAAABACAAAAQAAACAEAAllC3P13c4/WhDQAgAAAEAIAALA1g7H/PFdvrrG2AIwhAcQzlHD8fNwDCfMN3BPX6GWAL5nn3j24AhPbDL6WUSUP2f/Pxg//qM8A2tBn+5A2wEbFDl/TsAQU0Uc2+Y+91AAAAAElFTkSuQmCC",
          "finger": "Ditandatangani secara elektronik oleh dr. Ratna Wulandari, Sp.PD - 2026-12-05",
          "ruang": "Melati 2 / Bed 5",
          "norawat": "2026/12/01/000123",
          "tanggalkeluar": "05-12-2026"
        }
    );
    let pdf = ferroreport::Renderer::new().render_json(&template, &rows, &params);
    let headers = AppendHeaders([
        (header::CONTENT_TYPE, "application/pdf"),
        (
            header::CONTENT_DISPOSITION,
            "inline; filename=\"document.pdf\"",
        ),
    ]);
    let pdf = pdf.unwrap_or_default();

    (StatusCode::OK, headers, pdf)

    //     let rows = sqlx::query_as!(
    //         Examination,
    //         "select no_rawat, keluhan from pemeriksaan_ralan"
    //     )
    //     .fetch_all(&state.db)
    //     .await;
    //
    //     match rows {
    //         Ok(rows) => {
    //             // let json = serde_json::to_value(&rows).ok();
    //             ApiResponse::ok(template, None)
    //         }
    //         Err(e) => ApiResponse {
    //             success: false,
    //             message: "err".into(),
    //             data: None,
    //             status: StatusCode::NOT_FOUND,
    //         },
    //     }
}
