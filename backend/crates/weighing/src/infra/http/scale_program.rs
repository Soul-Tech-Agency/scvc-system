use axum::Json;
use axum::extract::State;
use axum::http::header::CACHE_CONTROL;
use axum::response::IntoResponse;
use serde::Serialize;
use shared_kernel::Actor;
use shared_kernel::http::ErrorBody;
use utoipa::ToSchema;

use super::WeighingState;
use crate::application::usecases::scale_program::get::{GetScaleProgramRequest, ScaleProgramState};

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScaleProgramStatusData {
    NotConfigured,
    NotPublished,
    Available,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScaleProgramData {
    status: ScaleProgramStatusData,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "1.2.0")]
    version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "scvc-balanca_1.2.0_x64-setup.exe")]
    file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(
        example = "https://github.com/LvDias/scvc-balanca-releases/releases/download/scale-app-v1.2.0/scvc-balanca_1.2.0_x64-setup.exe"
    )]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881")]
    sha256: Option<String>,
}

impl ScaleProgramData {
    fn new(state: &ScaleProgramState) -> Self {
        let status = |status| Self {
            status,
            version: None,
            file: None,
            url: None,
            sha256: None,
        };
        match state {
            ScaleProgramState::NotConfigured => status(ScaleProgramStatusData::NotConfigured),
            ScaleProgramState::NotPublished => status(ScaleProgramStatusData::NotPublished),
            ScaleProgramState::Available(release) => Self {
                status: ScaleProgramStatusData::Available,
                version: Some(release.version().to_string()),
                file: Some(release.file().to_string()),
                url: Some(release.url().to_string()),
                sha256: Some(release.sha256().to_string()),
            },
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ScaleProgramBody {
    data: ScaleProgramData,
}

#[utoipa::path(
    get,
    path = "/scale-program",
    operation_id = "weighing_scale_program_get",
    tag = "weighing",
    security(("session" = [])),
    responses(
        (status = 200, description = "The latest scale program the downloads host publishes, the same for every company: `not_configured` (no download address; the host was not called; no other field), `not_published` (the host has no `download.json` yet; no other field), or `available` with `version`, `file`, `url` (the installer's asset of its version, `<base>/download/scale-app-v<version>/<file>`, to link to; the web never fetches it), and `sha256` (the installer's, lowercase hex)", body = ScaleProgramBody,
            headers(("Cache-Control" = String, description = "`no-store`: a new version shows on the next open"))),
        (status = 400, description = "No active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `scale:read`, or not a user: an integration key never reads it, even with `scale:read` (`forbidden`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
        (status = 502, description = "The downloads host failed, timed out (5 s for the whole chain), redirected more than 3 times or to a target other than `https` on the default port of `github.com`, `release-assets.githubusercontent.com`, or `objects.githubusercontent.com`, gave a final answer other than 200 or 404, or published an invalid `download.json` (`gateway_error`); the reason is only logged", body = ErrorBody),
    )
)]
pub async fn get(State(usecases): WeighingState, actor: Actor) -> impl IntoResponse {
    let response = usecases
        .get_scale_program
        .handle(&actor, GetScaleProgramRequest)
        .await
        .map(|response| {
            Json(ScaleProgramBody {
                data: ScaleProgramData::new(&response.data),
            })
        });
    ([(CACHE_CONTROL, "no-store")], response)
}
