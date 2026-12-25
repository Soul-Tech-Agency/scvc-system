#![allow(clippy::result_large_err)]

use std::collections::HashMap;

use axum::extract::multipart::{Multipart, MultipartError};
use axum::http::StatusCode;
use axum::response::Response;
use shared_kernel::http::error_response;

pub const FILE_PART: &str = "file";

pub fn bad_request() -> Response {
    error_response(
        StatusCode::BAD_REQUEST,
        "bad_request",
        "Requisição inválida.",
    )
}

fn too_large() -> Response {
    error_response(
        StatusCode::PAYLOAD_TOO_LARGE,
        "payload_too_large",
        "O arquivo passa do limite deste envio.",
    )
}

fn ended(error: &MultipartError) -> Response {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        too_large()
    } else {
        bad_request()
    }
}

pub struct Form {
    pub file: Vec<u8>,
    pub file_name: Option<String>,
    pub fields: HashMap<String, String>,
}

pub struct FormParts {
    pub file: Option<Vec<u8>>,
    pub file_name: Option<String>,
    pub fields: HashMap<String, String>,
}

pub async fn read_form(multipart: Multipart, text_fields: &[&str]) -> Result<Form, Response> {
    let parts = read_parts(multipart, text_fields).await?;
    Ok(Form {
        file: parts.file.ok_or_else(bad_request)?,
        file_name: parts.file_name,
        fields: parts.fields,
    })
}

pub async fn read_parts(
    mut multipart: Multipart,
    text_fields: &[&str],
) -> Result<FormParts, Response> {
    let mut file = None;
    let mut file_name = None;
    let mut fields = HashMap::new();
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|error| ended(&error))?
    {
        let name = field.name().map(str::to_string).ok_or_else(bad_request)?;
        if name == FILE_PART {
            if file.is_some() {
                return Err(bad_request());
            }
            file_name = field.file_name().map(str::to_string);
            file = Some(field.bytes().await.map_err(|error| ended(&error))?.to_vec());
        } else if text_fields.contains(&name.as_str()) && !fields.contains_key(&name) {
            let value = field.text().await.map_err(|error| ended(&error))?;
            fields.insert(name, value);
        } else {
            return Err(bad_request());
        }
    }
    Ok(FormParts {
        file,
        file_name,
        fields,
    })
}
