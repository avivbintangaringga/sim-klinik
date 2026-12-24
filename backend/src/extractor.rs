use axum::{
    extract::{FromRequestParts, Path, rejection::PathRejection},
    http::{StatusCode, header::HOST},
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

pub struct BaseUrl {
    pub scheme: String,
    pub host: String,
}

impl BaseUrl {
    pub fn as_url(&self) -> String {
        format!("{}://{}", self.scheme, self.host)
    }
}

impl<S: Send + Sync> FromRequestParts<S> for BaseUrl {
    type Rejection = (StatusCode, &'static str);

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        let scheme = parts
            .headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .map(str::trim)
            .or_else(|| parts.uri.scheme_str())
            .unwrap_or("http")
            .to_owned();

        let host = parts
            .headers
            .get("x-forwarded-host")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .map(str::trim)
            .or_else(|| parts.headers.get(HOST).and_then(|v| v.to_str().ok()))
            .or_else(|| parts.uri.authority().map(|a| a.as_str()))
            .ok_or((StatusCode::BAD_REQUEST, "Missing Host header"))?
            .to_owned();

        Ok(Self { scheme, host })
    }
}
