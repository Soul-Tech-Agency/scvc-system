use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    components(schemas(shared_kernel::http::ErrorBody)),
    tags((name = "dashboard", description = "Painel inicial: o layout de cada membro e o padrão da empresa"))
)]
pub struct ApiDoc;
