use std::borrow::Cow;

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
    Invalid(Cow<'static, str>),
    BadLogin,
    Unverified,
    BadLink,
    LoggedOut,
    Suspended,
    NotFound,
    TooMany,
    Internal(anyhow::Error),
}

impl Error {
    pub fn invalid(message: impl Into<Cow<'static, str>>) -> Self {
        Error::Invalid(message.into())
    }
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
                "That email and password don't match.".into(),
            ),
            Error::Unverified => (
                StatusCode::FORBIDDEN,
                "unverified",
                "Confirm your email first. We sent you a new link.".into(),
            ),
            Error::BadLink => (
                StatusCode::GONE,
                "bad_link",
                "This link has expired or was already used.".into(),
            ),
            Error::LoggedOut => (
                StatusCode::UNAUTHORIZED,
                "logged_out",
                "Log in first.".into(),
            ),
            Error::Suspended => (
                StatusCode::FORBIDDEN,
                "suspended",
                "This account is suspended because of a report about it.".into(),
            ),
            Error::NotFound => (
                StatusCode::NOT_FOUND,
                "not_found",
                "There's nothing here.".into(),
            ),
            Error::TooMany => (
                StatusCode::TOO_MANY_REQUESTS,
                "too_many",
                "That's a lot of tries. Wait a while, then try again.".into(),
            ),
            Error::Internal(e) => {
                tracing::error!("{e:#}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "Something went wrong on our side. Try again in a moment.".into(),
                )
            }
        };
        (status, Json(json!({ "code": code, "message": message }))).into_response()
    }
}
