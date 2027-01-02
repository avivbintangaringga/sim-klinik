use axum::{
    Json,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use sqlx::{MySql, MySqlConnection, Pool, SqliteConnection};
use tracing::error;
use typst::{diag::SourceDiagnostic, ecow::EcoVec};
use typst_as_lib::TypstAsLibError;

pub struct DbConnections<'a> {
    pub sqlite: &'a mut SqliteConnection,
    pub mysql: &'a mut MySqlConnection,
}

#[derive(Debug, Serialize)]
pub struct Metadata {
    pub page: usize,
    pub page_size: usize,
    pub total_items: usize,
    pub total_pages: usize,
    pub has_next: bool,
    pub has_prev: bool,
}

#[derive(Debug, Serialize)]
pub struct ApiResponse<T> {
    pub success: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
    pub meta: Option<Metadata>,
    #[serde(skip)]
    pub status: StatusCode,
}

impl<T: Serialize> ApiResponse<T> {
    pub fn ok<S: Into<Option<String>>>(data: T, meta: Option<Metadata>, message: S) -> Self {
        Self {
            success: true,
            message: message.into().unwrap_or(String::from("ok")),
            data: Some(data),
            meta: meta,
            status: StatusCode::OK,
        }
    }
}

impl<T: Serialize> IntoResponse for ApiResponse<T> {
    fn into_response(self) -> Response {
        (self.status, Json(self)).into_response()
    }
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    status: u16,
    message: String,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Database(err) => {
                if matches!(err, sqlx::Error::RowNotFound) {
                    (StatusCode::NOT_FOUND, "Resource not found".to_string())
                } else {
                    error!(?err, "database query failed");
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Internal server error".to_string(),
                    )
                }
            }
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "the requested item doesn't exists".into(),
            ),
            Self::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg),
            Self::Internal(msg) => {
                error!(error = %msg, "internal error");
                (StatusCode::INTERNAL_SERVER_ERROR, msg)
            }
        };

        let body = Json(ErrorBody {
            status: status.as_u16(),
            message,
        });

        (status, body).into_response()
    }
}

#[derive(Debug)]
pub enum AppError {
    Database(sqlx::Error),
    NotFound,
    BadRequest(String),
    Internal(String),
}

impl From<anyhow::Error> for AppError {
    fn from(value: anyhow::Error) -> Self {
        Self::Internal(value.to_string())
    }
}

impl From<sqlx::Error> for AppError {
    fn from(value: sqlx::Error) -> Self {
        Self::Database(value)
    }
}

impl From<serde_json::Error> for AppError {
    fn from(value: serde_json::Error) -> Self {
        Self::Internal(format!("parsing error: {value}").into())
    }
}

impl From<header::InvalidHeaderValue> for AppError {
    fn from(value: header::InvalidHeaderValue) -> Self {
        Self::Internal(format!("invalid header value: {value}").into())
    }
}

impl From<TypstAsLibError> for AppError {
    fn from(value: TypstAsLibError) -> Self {
        Self::Internal(format!("typst generation error: {value}").into())
    }
}

impl From<EcoVec<SourceDiagnostic>> for AppError {
    fn from(value: EcoVec<SourceDiagnostic>) -> Self {
        let message = value
            .iter()
            .map(|sd| sd.message.to_string())
            .collect::<Vec<String>>()
            .join(", ");
        Self::Internal(format!("pdf generation error: {message}").into())
    }
}

#[derive(Debug, Serialize)]
pub struct Hospital {
    pub name: String,
    pub logo: String,
    pub address: String,
    pub email: String,
    pub phone: String,
    pub region: String,
}

impl Hospital {
    pub async fn get(conn: &mut MySqlConnection) -> Result<Hospital, AppError> {
        let query = sqlx::query!("select * from setting")
            .fetch_one(&mut *conn)
            .await?;

        Ok(Hospital {
            name: query.nama_instansi,
            logo: "logo.png".into(),
            address: query.alamat_instansi.unwrap_or_default(),
            email: query.email,
            phone: query.kontak,
            region: query.kabupaten.unwrap_or("Gunungkidul".into()),
        })
    }
}
