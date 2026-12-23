use std::path;

use anyhow::bail;
use axum::{
    Router,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use serde::Serialize;
use sqlx::{Pool, Sqlite, prelude::FromRow};
use uuid::Uuid;

use crate::{models::AppError, routes::uploads, state::AppState};

pub fn register_routes() -> Router<AppState> {
    Router::new().route("/{id}", get(handle_get))
}

pub async fn create_upload(pool: &Pool<Sqlite>, ext: String, data: Bytes) -> anyhow::Result<Uuid> {
    let uuid = Uuid::now_v7();
    let file_name = format!("{uuid}.{ext}").to_owned();

    let result = sqlx::query("insert into uploads (id, name) values (?, ?)")
        .bind(&uuid)
        .bind(&file_name)
        .execute(pool)
        .await?;

    if result.rows_affected() < 1 {
        bail!("cannot create a row on uploads table");
    }

    tokio::fs::create_dir_all("uploads").await?;
    let file_path = path::Path::new("uploads").join(&file_name);
    tokio::fs::write(&file_path, data).await?;

    Ok(uuid)
}

pub async fn delete_upload(pool: &Pool<Sqlite>, id: &Uuid) -> anyhow::Result<()> {
    let data =
        sqlx::query_as::<sqlx::Sqlite, Upload>("delete from uploads where id = ? returning *")
            .bind(id)
            .fetch_one(pool)
            .await?;

    let file_path = path::Path::new("uploads").join(&data.name);
    // TODO: fix file not removed on request cancelation
    tokio::spawn(async move {
        let _ = tokio::fs::remove_file(&file_path).await;
    });

    Ok(())
}

pub async fn read_file(name: &str) -> anyhow::Result<Bytes> {
    let file_path = path::Path::new("uploads").join(name);
    let bytes = tokio::fs::read(file_path).await?;
    Ok(Bytes::from(bytes))
}

#[derive(Debug, Serialize, FromRow)]
pub struct Upload {
    pub id: Uuid,
    pub name: String,
}

async fn handle_get(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let uuid = Uuid::try_from(id).map_err(|_| AppError::NotFound)?;

    let data = sqlx::query_as::<sqlx::Sqlite, Upload>("select * from uploads where id = ?")
        .bind(uuid)
        .fetch_one(&state.db_app)
        .await?;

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
