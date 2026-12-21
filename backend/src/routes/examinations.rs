use std::fs;

use axum::{
    Router,
    extract::State,
    http::{StatusCode, header},
    response::{AppendHeaders, IntoResponse},
    routing::get,
};
use indoc::formatdoc;
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::{Date, Time};
use tracing::info;

use crate::{
    extractor::Base64Path,
    models::{ApiResponse, AppError},
    state::AppState,
};

pub fn register_routes() -> Router<AppState> {
    Router::new()
        .route("/{id}", get(handle_get))
        .route("/{id}/pdf", get(handle_pdf))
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
struct Examination {
    no_rawat: String,
    tgl_perawatan: Date,
    jam_rawat: Time,
    suhu_tubuh: Option<String>,
    tensi: String,
    nadi: Option<String>,
    respirasi: Option<String>,
    tinggi: Option<String>,
    berat: Option<String>,
    spo2: String,
    gcs: Option<String>,
    kesadaran: Consciousness,
    keluhan: Option<String>,
    pemeriksaan: Option<String>,
    alergi: Option<String>,
    penilaian: String,
    rtl: String,
    instruksi: String,
    evaluasi: String,
    nip: String,
}

async fn handle_get(
    State(state): State<AppState>,
    Base64Path(id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let data = sqlx::query_as!(
        Examination,
        "select * from pemeriksaan_ranap where no_rawat = ?",
        id
    )
    .fetch_all(&state.db)
    .await?;

    let json = serde_json::to_value(data).ok();
    Ok(ApiResponse::ok(json, None, None))
}

async fn handle_pdf(
    State(state): State<AppState>,
    Base64Path(id): Base64Path,
) -> Result<impl IntoResponse, AppError> {
    let data = sqlx::query_as!(
        Examination,
        "select * from pemeriksaan_ranap where no_rawat = ?",
        id
    )
    .fetch_all(&state.db)
    .await?;

    let patient_data = sqlx::query!(
        "select
        p.nm_pasien,
        p.jk,
        p.no_rkm_medis,
        ki.kd_kamar
        from reg_periksa rp
        inner join kamar_inap ki on rp.no_rawat = ki.no_rawat
        inner join pasien p on rp.no_rkm_medis = p.no_rkm_medis
        where rp.no_rawat = ?",
        id
    )
    .fetch_one(&state.db)
    .await?;

    #[derive(Debug, Serialize)]
    struct ExaminationRow {
        datetime: String,
        examination: String,
        medication: String,
        signature: String,
    }

    #[derive(Debug, Serialize)]
    struct ExaminationParam {
        name: String,
        gender: String,
        mr_no: String,
        room: String,
        logo: String,
        hospital_name: String,
        hospital_address: String,
        hospital_email: String,
        hospital_phone: String,
    }

    let mut examination_rows: Vec<ExaminationRow> = Vec::new();

    let examination_param = ExaminationParam {
        name: patient_data.nm_pasien.unwrap_or("(Nama Pasien)".into()),
        room: patient_data.kd_kamar,
        gender: patient_data.jk.unwrap_or("L".into()),
        mr_no: patient_data.no_rkm_medis,
        logo: "iVBORw0KGgoAAAANSUhEUgAAAGAAAABmCAYAAAA0wZQlAAABQUlEQVR42u3dQQ4BQRBA0Z6OE3BPTsCCE3BPrsBKIiGTIdVTnfH+nkg91RYdlCL9c8MvD1pvj3eje+92OQzNAAy9DUY1/DZNndlg8LnbUA0/dxuq4eciVKPJrXr3525BNfxcBEdQb0eQkgAcPznHkA1wBAEQAAACAEAA/q9Vry/set6HP+dmd7IBAgBAAAAIAAABAABAAAAIAAABACAAADRroVeSLa4Re319UdebNsARBEAAAAgAAAEAIAAABACAAAAQAAACAEAAllvopXzk93B9T1gAAAgAAAEAIAAABACAAAAQAAACAEAAllC3P13c4/WhDQAgAAAEAIAALA1g7H/PFdvrrG2AIwhAcQzlHD8fNwDCfMN3BPX6GWAL5nn3j24AhPbDL6WUSUP2f/Pxg//qM8A2tBn+5A2wEbFDl/TsAQU0Uc2+Y+91AAAAAElFTkSuQmCC".into(),
        hospital_name: "Klinik Sehat Barokah Hebat MBG Lanjut Terus".into(),
        hospital_address: "Jl. Ngapain Kuliah, Yang Penting, Makan".into(),
        hospital_email: "wowox@gombel.id".into(),
        hospital_phone: "086969696969".into(),
    };

    for d in data {
        let examination = formatdoc!(
            "
            S:
            {}

            O:
            {}

            A:
            {}",
            d.keluhan.unwrap_or("-".into()),
            d.pemeriksaan.unwrap_or("-".into()),
            d.penilaian
        )
        .trim()
        .to_string();

        let medication = formatdoc!(
            "
            P:
            {}",
            d.rtl
        )
        .trim()
        .to_string();

        examination_rows.push(ExaminationRow {
            datetime: format!("{} {}", d.tgl_perawatan, d.jam_rawat).into(),
            examination: examination,
            medication: medication,
            signature: format!("Ditandatangani secara digital oleh {} pada {}", "", ""),
        });
    }

    info!("rendering pdf");

    let template =
        fs::read_to_string("resources/reports/rptCatatanPemeriksaan.jrxml").unwrap_or_default();
    let pdf = ferroreport::Renderer::new().render_json(
        &template,
        &json!(examination_rows),
        &json!(examination_param),
    );

    info!("pdf: {:?}", pdf);

    let headers = AppendHeaders([
        (header::CONTENT_TYPE, "application/pdf"),
        (
            header::CONTENT_DISPOSITION,
            "inline; filename=\"document.pdf\"",
        ),
    ]);
    let pdf = pdf.unwrap_or_default();

    Ok((StatusCode::OK, headers, pdf))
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
}
