use axum::{
    extract::{FromRequestParts, Path, rejection::PathRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};

pub struct Base64Path(pub String);
pub enum Base64Rejection {
    Path(PathRejection),
    InvalidBase64(base64::DecodeError),
    InvalidUtf8(std::string::FromUtf8Error),
}

impl IntoResponse for Base64Rejection {
    fn into_response(self) -> Response {
        match self {
            Self::Path(e) => e.into_response(),
            Self::InvalidBase64(e) => {
                (StatusCode::BAD_REQUEST, format!("invalid base64: {e}")).into_response()
            }
            Self::InvalidUtf8(e) => (
                StatusCode::BAD_REQUEST,
                format!("decoded bytes are not UTF-8: {e}"),
            )
                .into_response(),
        }
    }
}

impl From<PathRejection> for Base64Rejection {
    fn from(e: PathRejection) -> Self {
        Self::Path(e)
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Base64Path {
    type Rejection = Base64Rejection;
    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        let Path(raw) = Path::<String>::from_request_parts(parts, state).await?;
        let bytes = URL_SAFE_NO_PAD
            .decode(raw)
            .map_err(Base64Rejection::InvalidBase64)?;
        let text = String::from_utf8(bytes).map_err(Base64Rejection::InvalidUtf8)?;
        Ok(Self(text))
    }
}
