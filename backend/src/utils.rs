use std::path::PathBuf;

use axum::{body::Bytes, extract::Multipart};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use time::Date;
use tracing::{error, info};

pub struct TempFileGuard {
    paths: Vec<PathBuf>,
}

impl TempFileGuard {
    pub fn new() -> Self {
        Self { paths: Vec::new() }
    }

    pub fn push(&mut self, path: PathBuf) {
        self.paths.push(path);
    }

    pub fn disarm(&mut self) {
        self.paths.clear();
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if !self.paths.is_empty() {
            let paths = std::mem::take(&mut self.paths);
            tokio::spawn(async move {
                for path in paths {
                    info!(?path, "request dropped, deleting orphaned file");
                    if let Err(e) = tokio::fs::remove_file(&path).await {
                        error!(?path, ?e, "failed to remove orphaned file");
                    }
                }
            });
        }
    }
}

pub fn b64_encode(input: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(input)
}

pub fn b64_decode(input: &str) -> anyhow::Result<String> {
    let bytes = URL_SAFE_NO_PAD.decode(input)?;
    Ok(String::from_utf8(bytes)?)
}

pub fn date_to_str_id(date: &Date) -> String {
    let month = match date.month() {
        time::Month::January => "Januari",
        time::Month::February => "Februari",
        time::Month::March => "Maret",
        time::Month::April => "April",
        time::Month::May => "Mei",
        time::Month::June => "Juni",
        time::Month::July => "Juli",
        time::Month::August => "Agustus",
        time::Month::September => "September",
        time::Month::October => "Oktober",
        time::Month::November => "November",
        time::Month::December => "Desember",
    };

    format!("{:02} {} {}", date.day(), month, date.year())
}

pub struct MultipartFile {
    pub name: String,
    pub data: Bytes,
    pub ext: String,
}

pub async fn extract_files_from_multipart(
    multipart: &mut Multipart,
) -> anyhow::Result<Vec<MultipartFile>> {
    let mut result = Vec::new();

    while let Some(field) = multipart.next_field().await? {
        let is_file = field
            .file_name()
            .is_some_and(|name| !name.trim().is_empty());

        if is_file {
            let filename = field.file_name().unwrap_or("file").to_string();
            let bytes = field.bytes().await?;
            let ext = infer::get(&bytes)
                .map(|ft| ft.extension())
                .unwrap_or("bin")
                .to_string();

            result.push(MultipartFile {
                name: filename,
                data: bytes,
                ext,
            });
        } else {
        }
    }

    Ok(result)
}
