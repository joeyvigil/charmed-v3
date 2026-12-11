use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

pub type Result<T> = std::result::Result<T, Error>;

/// Messages are shown to people as they are.
#[derive(Debug)]
pub enum Error {
    Invalid(&'static str),
    BadLogin,
    Unverified,
    BadLink,
    LoggedOut,
    NotFound,
    TooMany,
    Internal(anyhow::Error),
}

impl<E: Into<anyhow::Error>> From<E> for Error {
    fn from(e: E) -> Self {
        Error::Internal(e.into())
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Error::Invalid(m) => (StatusCode::UNPROCESSABLE_ENTITY, "invalid", m),
            Error::BadLogin => (
                StatusCode::UNAUTHORIZED,
                "bad_login",
                "That email and password don't match.",
            ),
            Error::Unverified => (
                StatusCode::FORBIDDEN,
                "unverified",
                "Confirm your email first. We sent you a new link.",
            ),
            Error::BadLink => (
                StatusCode::GONE,
                "bad_link",
                "This link has expired or was already used.",
            ),
            Error::LoggedOut => (StatusCode::UNAUTHORIZED, "logged_out", "Log in first."),
            Error::NotFound => (StatusCode::NOT_FOUND, "not_found", "There's nothing here."),
            Error::TooMany => (
                StatusCode::TOO_MANY_REQUESTS,
                "too_many",
                "That's a lot of tries. Wait a while, then try again.",
            ),
            Error::Internal(e) => {
                tracing::error!("{e:#}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "Something went wrong on our side. Try again in a moment.",
                )
            }
        };
        (status, Json(json!({ "code": code, "message": message }))).into_response()
    }
}
