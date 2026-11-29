use crate::patch::ValidationErrors;
use rocket::http::{ContentType, Status};
use rocket::request::Request;
use rocket::response::{self, Responder, Response};
use rocket::serde::json::Json;
use serde::Serialize;
use std::io::Cursor;

#[derive(Debug, Serialize)]
pub struct ApiErrorBody {
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validation: Option<ValidationErrors>,
}

#[derive(Debug)]
pub enum ApiError {
    NotFound(String),
    Validation(ValidationErrors),
    Forbidden(String),
    Conflict(String),
    Internal(String),
    Database(sea_orm::DbErr),
}

impl From<sea_orm::DbErr> for ApiError {
    fn from(error: sea_orm::DbErr) -> Self {
        Self::Database(error)
    }
}

impl From<ValidationErrors> for ApiError {
    fn from(errors: ValidationErrors) -> Self {
        Self::Validation(errors)
    }
}

impl<'r> Responder<'r, 'static> for ApiError {
    fn respond_to(self, request: &'r Request<'_>) -> response::Result<'static> {
        let (status, body) = match self {
            Self::NotFound(message) => (
                Status::NotFound,
                ApiErrorBody {
                    message,
                    validation: None,
                },
            ),
            Self::Validation(errors) => (
                Status::UnprocessableEntity,
                ApiErrorBody {
                    message: "Erreur de validation".to_owned(),
                    validation: Some(errors),
                },
            ),
            Self::Forbidden(message) => (
                Status::Forbidden,
                ApiErrorBody {
                    message,
                    validation: None,
                },
            ),
            Self::Conflict(message) => (
                Status::Conflict,
                ApiErrorBody {
                    message,
                    validation: None,
                },
            ),
            Self::Internal(message) => (
                Status::InternalServerError,
                ApiErrorBody {
                    message,
                    validation: None,
                },
            ),
            Self::Database(_) => (
                Status::InternalServerError,
                ApiErrorBody {
                    message: "Erreur interne".to_owned(),
                    validation: None,
                },
            ),
        };

        let mut response = Json(body).respond_to(request)?;
        response.set_status(status);
        Ok(response)
    }
}

#[derive(Debug)]
pub struct HtmlError {
    pub status: Status,
    pub message: String,
}

/// Optional application renderer for errors produced by generated HTML routes.
pub type HtmlErrorRenderer = fn(Status, &str) -> Option<String>;

static HTML_ERROR_RENDERER: std::sync::OnceLock<HtmlErrorRenderer> = std::sync::OnceLock::new();

/// Installs the application-specific error page renderer.
///
/// The first call wins. Return `None` to fall back to the built-in bare page.
pub fn set_html_error_renderer(renderer: HtmlErrorRenderer) {
    let _ = HTML_ERROR_RENDERER.set(renderer);
}

impl HtmlError {
    pub fn render<T: crate::askama::Template>(
        template: T,
    ) -> Result<rocket::response::content::RawHtml<String>, Self> {
        let html = template.render().map_err(|_| Self {
            status: Status::InternalServerError,
            message: "Erreur de rendu".to_owned(),
        })?;
        Ok(rocket::response::content::RawHtml(html))
    }
}

impl From<ApiError> for HtmlError {
    fn from(error: ApiError) -> Self {
        match error {
            ApiError::NotFound(message) => Self {
                status: Status::NotFound,
                message,
            },
            ApiError::Validation(_) => Self {
                status: Status::UnprocessableEntity,
                message: "Données invalides".to_owned(),
            },
            ApiError::Forbidden(message) => Self {
                status: Status::Forbidden,
                message,
            },
            ApiError::Conflict(message) => Self {
                status: Status::Conflict,
                message,
            },
            ApiError::Internal(message) => Self {
                status: Status::InternalServerError,
                message,
            },
            ApiError::Database(_) => Self {
                status: Status::InternalServerError,
                message: "Erreur interne".to_owned(),
            },
        }
    }
}

impl From<sea_orm::DbErr> for HtmlError {
    fn from(_: sea_orm::DbErr) -> Self {
        Self {
            status: Status::InternalServerError,
            message: "Erreur interne".to_owned(),
        }
    }
}

impl<'r> Responder<'r, 'static> for HtmlError {
    fn respond_to(self, _request: &'r Request<'_>) -> response::Result<'static> {
        let html = HTML_ERROR_RENDERER
            .get()
            .and_then(|renderer| renderer(self.status, &self.message))
            .unwrap_or_else(|| {
                let message = escape_html(&self.message);
                format!(
                    "<!doctype html><html><body><h1>{}</h1><p>{}</p></body></html>",
                    self.status.code, message
                )
            });
        Response::build()
            .status(self.status)
            .header(ContentType::HTML)
            .sized_body(html.len(), Cursor::new(html))
            .ok()
    }
}

impl HtmlError {
    pub fn from_status(status: Status) -> Self {
        Self {
            status,
            message: "".to_string(),
        }
    }
}

pub fn escape_html(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(character),
        }
    }
    escaped
}
