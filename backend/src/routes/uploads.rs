use std::{io::ErrorKind, path};

use axum::{
    Router,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use serde::Serialize;
use sqlx::{Executor, Sqlite, SqliteConnection};
use uuid::Uuid;

use crate::{models::AppError, routes::uploads, state::AppState, utils::TempFileGuard};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/{id}", get(handle_get))
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Upload {
    pub id: Uuid,
    pub name: String,
    pub original_name: String,
}

pub async fn create_upload(
    conn: &mut SqliteConnection,
    guard: &mut TempFileGuard,
    ext: String,
    data: Bytes,
    original_file_name: String,
) -> anyhow::Result<Upload> {
    tokio::fs::create_dir_all("uploads").await?;

    let uuid = Uuid::now_v7();
    let file_name = format!("{uuid}.{ext}").to_owned();
    let file_path = path::Path::new("uploads").join(&file_name);

    guard.push(file_path.clone());
    tokio::fs::write(&file_path, data).await?;

    let result = sqlx::query_as::<Sqlite, Upload>(
        "insert into uploads (id, name, original_name) values (?, ?, ?) returning *",
    )
    .bind(&uuid)
    .bind(&file_name)
    .bind(&original_file_name)
    .fetch_one(&mut *conn)
    .await?;

    Ok(result)
}

pub async fn delete_upload(conn: &mut SqliteConnection, id: &Uuid) -> anyhow::Result<()> {
    let data =
        sqlx::query_as::<sqlx::Sqlite, Upload>("delete from uploads where id = ? returning *")
            .bind(id)
            .fetch_one(&mut *conn)
            .await?;

    let file_path = path::Path::new("uploads").join(&data.name);
    if let Err(e) = tokio::fs::remove_file(&file_path).await {
        if e.kind() != ErrorKind::NotFound {
            return Err(e.into());
        }
    }

    Ok(())
}

pub async fn read_upload_bytes(upload: &Upload) -> anyhow::Result<Bytes> {
    let bytes = read_upload(upload).await?;
    Ok(Bytes::from(bytes))
}

pub async fn read_upload(upload: &Upload) -> anyhow::Result<Vec<u8>> {
    read_file(&upload.name).await
}

async fn read_file(name: &str) -> anyhow::Result<Vec<u8>> {
    let file_path = path::Path::new("uploads").join(name);
    let bytes = tokio::fs::read(file_path).await?;
    Ok(bytes)
}

pub async fn find_upload<'e, E>(executor: E, id: &Uuid) -> anyhow::Result<Upload>
where
    E: Executor<'e, Database = Sqlite>,
{
    let upload = sqlx::query_as::<sqlx::Sqlite, Upload>("select * from uploads where id = ?")
        .bind(id)
        .fetch_one(executor)
        .await?;

    Ok(upload)
}

async fn handle_get(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let uuid = Uuid::try_from(id).map_err(|_| AppError::NotFound)?;

    let data = find_upload(&state.db_app, &uuid)
        .await
        .map_err(|_| AppError::NotFound)?;

    let file_content = uploads::read_file(&data.name)
        .await
        .map_err(|_| AppError::Internal("cannot read file from disk".into()))?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );

    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("inline; filename=\"{}\"", &data.name))?,
    );

    Ok((StatusCode::OK, headers, file_content))
}
