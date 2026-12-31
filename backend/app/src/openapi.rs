use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use shared_kernel::PageMeta;
use shared_kernel::http::{ErrorBody, ErrorDetail};
use utoipa::openapi::path::{ParameterBuilder, ParameterIn};
use utoipa::openapi::security::{ApiKey, ApiKeyValue, Http, HttpAuthScheme, SecurityScheme};
use utoipa::openapi::{
    Content, KnownFormat, ObjectBuilder, Ref, RefOr, Required, Response, ResponseBuilder,
    SchemaFormat, Type,
};
use utoipa::{Modify, OpenApi};

pub const COMPANY_HEADER_PARAMETER: &str = "XCompanyId";
const TIMEOUT_RESPONSE: &str = "Timeout";
const UPLOADS: &str = "/uploads";
const TIMEOUT_OR_BUSY_RESPONSE: &str = "TimeoutOrBusy";
const UPLOAD_WAITING_RESPONSE: &str = "UploadWaitingTooLong";
const OWN_429_WAITING: &str = "; or this caller's uploads kept the server waiting for more than 5 minutes in 10 (`too_many_requests`)";
const OWN_503_TIMEOUT: &str = "; or the request took longer than its time limit and was canceled (`timeout`, with the kernel's `ErrorBody`)";
const OUTSIDE_THE_MIDDLEWARE: [&str; 1] = ["/health"];

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Management API",
        description = "API for managing grain storage and trading. After `idempotency_key_reused` or `idempotency_record_removed`, check the record before sending the request again with a new `Idempotency-Key`. A replay answers no `negative_balances`: an integration that sends `confirm_negative_balance` up front and loses the first answer must read the balance."
    ),
    paths(
        crate::router::health,
        crate::router::permissions,
        crate::router::assistant_employees,
        crate::router::assistant_companies,
        crate::router::uploads::list,
        crate::router::uploads::open,
        crate::router::uploads::find,
        crate::router::uploads::cancel,
        crate::router::uploads::put_part
    ),
    components(schemas(ErrorBody, ErrorDetail, PageMeta)),
    modifiers(&Conventions),
    tags((name = "app", description = "The binary's own routes"))
)]
struct ApiDoc;

struct Conventions;

impl Modify for Conventions {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        openapi.info.license = None;

        let components = openapi.components.get_or_insert_with(Default::default);

        components.add_security_scheme(
            "session",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new("session"))),
        );
        components.add_security_scheme(
            "integration_key",
            SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
        );
        components.parameters.insert(
            COMPANY_HEADER_PARAMETER.to_string(),
            ParameterBuilder::new()
                .name("X-Company-Id")
                .parameter_in(ParameterIn::Header)
                .required(Required::False)
                .description(Some(
                    "The active company of a user. Ignored for integration keys, which carry their own company.",
                ))
                .schema(Some(
                    ObjectBuilder::new()
                        .schema_type(Type::String)
                        .format(Some(SchemaFormat::KnownFormat(KnownFormat::Uuid))),
                ))
                .build()
                .into(),
        );
        for (path, item) in &mut openapi.paths.paths {
            if !path.starts_with(UPLOADS) {
                continue;
            }
            let operations = [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.delete,
            ];
            for operation in operations.into_iter().flatten() {
                operation.parameters.get_or_insert_default().insert(
                    0,
                    RefOr::Ref(Ref::new(format!(
                        "#/components/parameters/{COMPANY_HEADER_PARAMETER}"
                    ))),
                );
            }
        }
    }
}

fn module_docs() -> Vec<utoipa::openapi::OpenApi> {
    vec![
        party::ApiDoc::openapi(),
        auth::ApiDoc::openapi(),
        audit::ApiDoc::openapi(),
        inventory::ApiDoc::openapi(),
        weighing::ApiDoc::openapi(),
        finance::ApiDoc::openapi(),
        finance::DocumentsApiDoc::openapi(),
        finance::StatementsApiDoc::openapi(),
        finance::FiscalNoteTitlesApiDoc::openapi(),
        fiscal::ApiDoc::openapi(),
        tasks::ApiDoc::openapi(),
        staff::ApiDoc::openapi(),
        procurement::ApiDoc::openapi(),
        drying::ApiDoc::openapi(),
        farming::ApiDoc::openapi(),
        payroll::ApiDoc::openapi(),
        data_export::ApiDoc::openapi(),
        monitoring::ApiDoc::openapi(),
        printable_forms::ApiDoc::openapi(),
        dashboard::ApiDoc::openapi(),
    ]
}

pub fn spec() -> utoipa::openapi::OpenApi {
    let mut spec = ApiDoc::openapi();
    for doc in module_docs() {
        spec.merge(doc);
    }
    if let Some(tags) = &mut spec.tags {
        let mut names = BTreeSet::new();
        tags.retain(|tag| names.insert(tag.name.clone()));
    }
    document_the_timeout(&mut spec);
    spec
}

fn unavailable_response(description: &str) -> Response {
    ResponseBuilder::new()
        .description(description)
        .content(
            "application/json",
            Content::new(Some(Ref::from_schema_name("ErrorBody"))),
        )
        .build()
}

fn document_the_timeout(spec: &mut utoipa::openapi::OpenApi) {
    let responses = &mut spec
        .components
        .get_or_insert_with(Default::default)
        .responses;
    responses.insert(
        TIMEOUT_RESPONSE.to_string(),
        RefOr::T(unavailable_response(
            "The request took longer than its time limit and was canceled (`timeout`)",
        )),
    );
    responses.insert(
        TIMEOUT_OR_BUSY_RESPONSE.to_string(),
        RefOr::T(unavailable_response(
            "The request took longer than its time limit and was canceled (`timeout`), or the server already takes the most uploads it handles at once (`busy`)",
        )),
    );
    responses.insert(
        UPLOAD_WAITING_RESPONSE.to_string(),
        RefOr::T(unavailable_response(
            "This caller's uploads kept the server waiting for more than 5 minutes in 10 (`too_many_requests`)",
        )),
    );

    for (path, item) in spec.paths.paths.iter_mut() {
        if OUTSIDE_THE_MIDDLEWARE.contains(&path.as_str()) {
            continue;
        }
        let uploads = [
            (&mut item.post, axum::http::Method::POST),
            (&mut item.put, axum::http::Method::PUT),
        ];
        for upload in uploads.into_iter().filter_map(|(operation, method)| {
            operation
                .as_mut()
                .filter(|_| crate::middleware::is_upload(&method, path))
        }) {
            upload.responses.responses.insert(
                "503".to_string(),
                RefOr::Ref(Ref::from_response_name(TIMEOUT_OR_BUSY_RESPONSE)),
            );
        }
        if let Some(upload) = item.post.as_mut()
            && crate::middleware::is_file_upload(&axum::http::Method::POST, path)
        {
            match upload.responses.responses.get_mut("429") {
                Some(RefOr::T(own)) => own.description.push_str(OWN_429_WAITING),
                Some(RefOr::Ref(_)) => {}
                None => {
                    upload.responses.responses.insert(
                        "429".to_string(),
                        RefOr::Ref(Ref::from_response_name(UPLOAD_WAITING_RESPONSE)),
                    );
                }
            }
        }
        let operations = [
            &mut item.get,
            &mut item.put,
            &mut item.post,
            &mut item.delete,
            &mut item.options,
            &mut item.head,
            &mut item.patch,
            &mut item.trace,
            &mut item.query,
        ]
        .into_iter()
        .flatten()
        .chain(item.additional_operations.values_mut());
        for operation in operations {
            let responses = &mut operation.responses.responses;
            match responses.get_mut("503") {
                Some(RefOr::T(own)) => own.description.push_str(OWN_503_TIMEOUT),
                Some(RefOr::Ref(_)) => {}
                None => {
                    responses.insert(
                        "503".to_string(),
                        RefOr::Ref(Ref::from_response_name(TIMEOUT_RESPONSE)),
                    );
                }
            }
        }
    }
}

pub fn spec_json() -> Result<String, serde_json::Error> {
    let mut json = spec().to_pretty_json()?;
    json.push('\n');
    Ok(json)
}

pub fn export_path() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .unwrap_or(manifest_dir)
        .join("openapi.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_modules_define_different_schemas_under_one_name() {
        let mut owners = std::collections::BTreeMap::new();
        let mut clashes = Vec::new();
        for (index, doc) in std::iter::once(ApiDoc::openapi())
            .chain(module_docs())
            .enumerate()
        {
            let schemas = doc.components.into_iter().flat_map(|c| c.schemas);
            for (name, schema) in schemas {
                let schema = serde_json::to_value(schema).unwrap();
                match owners.get(&name) {
                    Some((first, other)) if *other != schema => {
                        clashes.push(format!("{name} (documents {first} and {index})"));
                    }
                    Some(_) => {}
                    None => {
                        owners.insert(name, (index, schema));
                    }
                }
            }
        }

        assert!(clashes.is_empty(), "schema name collisions: {clashes:?}");
    }

    #[test]
    fn declares_the_security_schemes() {
        let spec = serde_json::to_value(spec()).unwrap();
        let schemes = &spec["components"]["securitySchemes"];

        assert_eq!(
            schemes["session"],
            serde_json::json!({ "type": "apiKey", "in": "cookie", "name": "session" })
        );
        assert_eq!(
            schemes["integration_key"],
            serde_json::json!({ "type": "http", "scheme": "bearer" })
        );
    }

    #[test]
    fn declares_the_company_header() {
        let spec = serde_json::to_value(spec()).unwrap();
        let parameter = &spec["components"]["parameters"][COMPANY_HEADER_PARAMETER];

        assert_eq!(parameter["name"], "X-Company-Id");
        assert_eq!(parameter["in"], "header");
        assert_eq!(parameter["schema"]["format"], "uuid");
    }

    #[test]
    fn documents_the_health_route_and_the_shared_schemas() {
        let spec = serde_json::to_value(spec()).unwrap();

        assert!(spec["paths"]["/health"]["get"].is_object());
        assert!(spec["components"]["schemas"]["ErrorBody"].is_object());
        assert!(spec["components"]["schemas"]["PageMeta"].is_object());
        assert_eq!(spec["info"]["title"], "Management API");
    }

    #[test]
    fn every_operation_has_a_tag_and_every_error_response_uses_the_error_body() {
        let spec = serde_json::to_value(spec()).unwrap();
        let paths = spec["paths"].as_object().unwrap();

        assert!(!paths.is_empty());
        for (path, methods) in paths {
            for (method, operation) in methods.as_object().unwrap() {
                let tags = operation["tags"].as_array().unwrap();
                assert!(!tags.is_empty(), "{method} {path} has no tag");

                for (status, response) in operation["responses"].as_object().unwrap() {
                    let response = resolved(&spec, response);
                    let is_error = status
                        .parse::<u16>()
                        .map(|status| status >= 400)
                        .unwrap_or(false);
                    if is_error && !matches!(path.as_str(), "/oauth/token" | "/oauth/revoke") {
                        let schema = &response["content"]["application/json"]["schema"]["$ref"];
                        // The documents' 409 bodies carry `error` (an `ErrorDetail`) plus the
                        // fields the screen needs to resend (ADR 0016): `duplicates`, `existing_document`.
                        let extends_the_error = matches!(
                            schema.as_str(),
                            Some(
                                "#/components/schemas/PossibleDuplicateBody"
                                    | "#/components/schemas/ExistingDocumentBody"
                            )
                        ) && status == "409"
                            && path.starts_with("/documents");
                        let extends_the_payroll_error = matches!(
                            (
                                schema.as_str(),
                                status.as_str(),
                                path.as_str(),
                                method.as_str()
                            ),
                            (
                                Some("#/components/schemas/RunExistsBody"),
                                "409",
                                "/payroll/runs",
                                "post"
                            ) | (
                                Some("#/components/schemas/ImportProblemsBody"),
                                "422",
                                "/payroll/imports/{id}/commit",
                                "post"
                            )
                        );
                        let extends_the_service_ticket_error = schema.as_str()
                            == Some("#/components/schemas/TicketErrorBody")
                            && status == "422"
                            && method == "post"
                            && matches!(
                                path.as_str(),
                                "/service-contracts/{id}/tickets" | "/service-statements"
                            );
                        if !extends_the_error
                            && !extends_the_payroll_error
                            && !extends_the_service_ticket_error
                        {
                            assert_eq!(
                                schema, "#/components/schemas/ErrorBody",
                                "{method} {path} {status}"
                            );
                        }
                    }
                }
            }
        }
    }

    fn resolved<'a>(
        spec: &'a serde_json::Value,
        response: &'a serde_json::Value,
    ) -> &'a serde_json::Value {
        match response["$ref"]
            .as_str()
            .and_then(|reference| reference.strip_prefix("#/components/responses/"))
        {
            Some(name) => &spec["components"]["responses"][name],
            None => response,
        }
    }

    #[test]
    fn the_health_route_documents_its_success_and_its_failure() {
        let spec = serde_json::to_value(spec()).unwrap();
        let responses = &spec["paths"]["/health"]["get"]["responses"];

        assert_eq!(
            responses["200"]["content"]["application/json"]["schema"]["$ref"],
            "#/components/schemas/HealthBody"
        );
        assert!(responses["500"].is_object());
        assert_eq!(spec["paths"]["/health"]["get"]["tags"][0], "app");
    }

    #[test]
    fn the_timeout_is_one_shared_response_and_health_does_not_have_it() {
        let spec = serde_json::to_value(spec()).unwrap();
        let timeout = &spec["components"]["responses"]["Timeout"];

        assert_eq!(
            timeout["content"]["application/json"]["schema"]["$ref"],
            "#/components/schemas/ErrorBody"
        );
        assert!(
            timeout["description"]
                .as_str()
                .unwrap()
                .contains("`timeout`")
        );
        assert!(spec["paths"]["/health"]["get"]["responses"]["503"].is_null());
        assert_eq!(
            spec["paths"]["/permissions"]["get"]["responses"]["503"]["$ref"],
            "#/components/responses/Timeout"
        );
    }

    #[test]
    fn the_uploads_document_their_503_as_a_timeout_or_busy() {
        let spec = serde_json::to_value(spec()).unwrap();
        let busy = &spec["components"]["responses"]["TimeoutOrBusy"];

        assert!(busy["description"].as_str().unwrap().contains("`busy`"));
        assert_eq!(
            busy["content"]["application/json"]["schema"]["$ref"],
            "#/components/schemas/ErrorBody"
        );
        for path in [
            "/invoices",
            "/fiscal-profile/certificate",
            "/payroll/imports",
            "/payroll/runs/{id}/documents",
        ] {
            assert_eq!(
                spec["paths"][path]["post"]["responses"]["503"]["$ref"],
                "#/components/responses/TimeoutOrBusy",
                "{path}"
            );
        }
        assert_eq!(
            spec["paths"]["/uploads/{id}/parts/{n}"]["put"]["responses"]["503"]["$ref"],
            "#/components/responses/TimeoutOrBusy"
        );
        assert_eq!(
            spec["paths"]["/invoices"]["get"]["responses"]["503"]["$ref"],
            "#/components/responses/Timeout"
        );
    }

    #[test]
    fn the_error_detail_documents_field_as_optional() {
        let spec = serde_json::to_value(spec()).unwrap();
        let detail = &spec["components"]["schemas"]["ErrorDetail"];
        let required: Vec<&str> = detail["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|name| name.as_str().unwrap())
            .collect();

        assert_eq!(required, ["code", "message"]);
        assert!(detail["properties"]["field"].is_object());
    }

    #[test]
    fn the_error_detail_documents_the_period_close_fields() {
        let spec = serde_json::to_value(spec()).unwrap();
        let properties = &spec["components"]["schemas"]["ErrorDetail"]["properties"];

        for field in [
            "scope",
            "month",
            "account_id",
            "differences",
            "difference_cents",
        ] {
            assert!(properties[field].is_object(), "{field}");
        }
        assert_eq!(
            spec["components"]["schemas"]["PeriodScope"]["enum"],
            serde_json::json!(["account", "month", "intercompany"])
        );
    }

    #[test]
    fn the_account_carries_its_four_close_fields() {
        let spec = serde_json::to_value(spec()).unwrap();
        let properties = &spec["components"]["schemas"]["AccountData"]["properties"];

        for field in [
            "statement_mode",
            "first_close_month",
            "last_closed_month",
            "close_settings_version",
        ] {
            assert!(properties[field].is_object(), "{field}");
        }
    }

    #[test]
    fn the_match_result_documents_its_data_as_nullable() {
        let spec = serde_json::to_value(spec()).unwrap();
        let data = &spec["components"]["schemas"]["StatementMatchResultBody"]["properties"]["data"];

        let kinds: Vec<&str> = data["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|variant| variant["type"].as_str())
            .collect();
        assert!(kinds.contains(&"null"), "{data}");
    }

    #[test]
    fn the_statement_close_and_reconciliation_routes_are_documented_with_their_statuses() {
        let spec = serde_json::to_value(spec()).unwrap();
        let paths = &spec["paths"];

        for (path, method, statuses) in [
            (
                "/accounts/{id}/statements/{month}",
                "post",
                ["200", "201", "422", "503"],
            ),
            (
                "/accounts/{id}/statements/{month}/balance",
                "put",
                ["200", "409", "422", "503"],
            ),
            (
                "/accounts/{id}/reconciliations/{month}",
                "get",
                ["200", "404", "422", "503"],
            ),
            (
                "/accounts/{id}/reconciliations/{month}/lines/{line_id}/transaction",
                "post",
                ["201", "409", "422", "503"],
            ),
            (
                "/accounts/{id}/reconciliations/{month}/matches",
                "post",
                ["201", "409", "422", "503"],
            ),
            (
                "/accounts/{id}/reconciliations/{month}/matches/{match_id}",
                "delete",
                ["200", "409", "422", "503"],
            ),
            (
                "/accounts/{id}/close-settings",
                "patch",
                ["200", "409", "422", "503"],
            ),
            (
                "/accounts/{id}/period-closes",
                "post",
                ["201", "409", "422", "503"],
            ),
            (
                "/accounts/{id}/period-closes/{month}/reopen",
                "post",
                ["200", "409", "422", "503"],
            ),
        ] {
            let responses = &paths[path][method]["responses"];
            assert!(responses.is_object(), "{method} {path}");
            for status in statuses {
                assert!(responses[status].is_object(), "{method} {path} {status}");
            }
        }
    }

    #[test]
    fn the_optional_origin_filter_of_the_employee_payments_is_not_required() {
        let spec = serde_json::to_value(spec()).unwrap();
        let parameters = spec["paths"]["/employee-payments"]["get"]["parameters"]
            .as_array()
            .unwrap();

        let origin = parameters
            .iter()
            .find(|parameter| parameter["name"] == "origin")
            .expect("the origin filter is documented");

        assert_eq!(origin["required"], false);
    }

    #[test]
    fn the_exported_spec_is_pretty_printed_and_ends_with_a_newline() {
        let json = spec_json().unwrap();

        assert!(json.ends_with("}\n"));
        assert!(json.contains("\n  \"openapi\""));
    }

    #[test]
    fn the_export_path_is_the_backend_openapi_file() {
        let path = export_path();

        assert_eq!(path.file_name().unwrap(), "openapi.json");
        assert!(
            path.parent()
                .unwrap()
                .join("app")
                .join("Cargo.toml")
                .is_file()
        );
        assert!(path.parent().unwrap().join("Cargo.toml").is_file());
    }

    #[test]
    fn the_committed_spec_is_up_to_date() {
        let committed = std::fs::read_to_string(export_path()).unwrap_or_default();

        let generated = spec_json().unwrap();
        let different = committed
            .lines()
            .map(Some)
            .chain(std::iter::repeat(None))
            .zip(generated.lines().map(Some).chain(std::iter::repeat(None)))
            .take(committed.lines().count().max(generated.lines().count()) + 1)
            .enumerate()
            .find(|(_, (committed, generated))| committed != generated);

        assert!(
            committed == generated,
            "backend/openapi.json is out of date: run `cargo run -p app -- export-openapi`; \
             first difference (index, (committed, generated)): {different:?}"
        );
    }

    #[test]
    fn every_operation_documents_the_responses_its_inputs_and_security_can_cause() {
        let spec = serde_json::to_value(spec()).unwrap();

        for (path, methods) in spec["paths"].as_object().unwrap() {
            for (method, operation) in methods.as_object().unwrap() {
                let responses = operation["responses"].as_object().unwrap();
                let has = |status: &str| responses.contains_key(status);
                let parameters = operation["parameters"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let company_header = format!("#/components/parameters/{COMPANY_HEADER_PARAMETER}");
                let takes_input = operation["requestBody"].is_object()
                    || parameters.iter().any(|parameter| {
                        matches!(parameter["in"].as_str(), Some("path") | Some("query"))
                            || parameter["$ref"] == company_header.as_str()
                    });
                let is_paged = parameters
                    .iter()
                    .any(|parameter| parameter["name"] == "per_page");

                assert!(has("500"), "{method} {path} has no 500");
                if !OUTSIDE_THE_MIDDLEWARE.contains(&path.as_str()) {
                    let expected = if method
                        .to_uppercase()
                        .parse()
                        .is_ok_and(|method| crate::middleware::is_upload(&method, path))
                    {
                        "#/components/responses/TimeoutOrBusy"
                    } else {
                        "#/components/responses/Timeout"
                    };
                    let own = responses["503"]["description"]
                        .as_str()
                        .is_some_and(|description| description.ends_with(OWN_503_TIMEOUT));
                    assert!(
                        own || responses["503"]["$ref"] == expected,
                        "{method} {path} has no 503"
                    );
                }
                if operation["security"].is_array() {
                    assert!(has("401"), "{method} {path} has no 401");
                }
                if takes_input && path != "/oauth/introspect" {
                    assert!(has("400"), "{method} {path} has no 400");
                }
                if is_paged {
                    assert!(has("422"), "{method} {path} has no 422 for the page");
                }
            }
        }
    }

    #[test]
    fn the_rate_limited_routes_document_429_and_the_open_writes_document_401_and_403() {
        let spec = serde_json::to_value(spec()).unwrap();
        let has = |path: &str, method: &str, status: &str| {
            spec["paths"][path][method]["responses"]
                .as_object()
                .is_some_and(|responses| responses.contains_key(status))
        };

        for (path, methods) in spec["paths"].as_object().unwrap() {
            if path == "/auth" || path.starts_with("/auth/") {
                for method in methods.as_object().unwrap().keys() {
                    assert!(has(path, method, "429"), "{method} {path} has no 429");
                }
            }
        }
        assert!(has("/users", "post", "429"));
        assert!(has("/me/contact-changes", "post", "429"));
        assert!(has("/company/purge", "post", "429"));
        assert!(has("/companies/{id}/purge", "post", "429"));
        assert!(has("/members", "post", "429"));
        assert!(has("/oauth/token", "post", "429"));
        assert!(has("/oauth/revoke", "post", "429"));
        assert!(has("/fiscal-profile/certificate", "post", "429"));
        for (path, method) in [
            ("/purchase-requests", "post"),
            ("/purchase-requests/{id}/quotes", "post"),
            ("/purchase-requests/{id}/quotes/{quote_id}", "patch"),
            ("/purchase-requests/{id}/mark", "post"),
            ("/purchase-requests/{id}/unmark", "post"),
            ("/observations", "post"),
            ("/printable-forms/issued", "post"),
            ("/invoices", "post"),
            ("/payroll/imports", "post"),
            ("/payroll/runs/{id}/documents", "post"),
            ("/tasks/{id}/files", "post"),
            ("/accounts/{id}/statements/{month}", "post"),
        ] {
            assert!(has(path, method, "429"), "{method} {path} has no 429");
        }
        assert!(!has("/purchase-requests/{id}/choose", "post", "429"));
        assert!(!has("/company/purge/cancel", "post", "429"));
        assert!(!has("/companies/{id}/purge/cancel", "post", "429"));
        for path in ["/users", "/auth/codes", "/auth/sessions"] {
            assert!(has(path, "post", "401"), "POST {path} has no 401");
            assert!(has(path, "post", "403"), "POST {path} has no 403");
        }
    }

    #[test]
    fn every_route_of_a_module_sits_under_its_tag() {
        let spec = serde_json::to_value(spec()).unwrap();
        let party_paths = [
            "/users",
            "/me",
            "/me/purge",
            "/me/contact-changes",
            "/companies",
            "/company",
            "/members",
            "/members/{id}",
            "/members/{id}/purge",
            "/partners",
            "/partners/{id}",
            "/partners/{id}/purge",
        ];

        for path in party_paths {
            for (method, operation) in spec["paths"][path].as_object().unwrap() {
                assert_eq!(
                    operation["tags"],
                    serde_json::json!(["party"]),
                    "{method} {path}"
                );
            }
        }
        let inventory_paths = [
            "/products",
            "/products/{id}",
            "/products/{id}/purge",
            "/harvests",
            "/harvests/{id}",
            "/harvests/{id}/purge",
            "/harvests/{id}/costs",
            "/movements",
            "/movements/{id}",
            "/movements/{id}/reverse",
            "/stock-balances",
        ];
        for path in inventory_paths {
            for (method, operation) in spec["paths"][path].as_object().unwrap() {
                assert_eq!(
                    operation["tags"],
                    serde_json::json!(["inventory"]),
                    "{method} {path}"
                );
            }
        }
    }

    #[test]
    fn the_merged_spec_keeps_the_apps_own_schemas_and_adds_the_modules() {
        let spec = serde_json::to_value(spec()).unwrap();
        let schemas = spec["components"]["schemas"].as_object().unwrap();

        for name in [
            "ErrorBody",
            "PageMeta",
            "HealthBody",
            "CompanyBody",
            "PartnerListBody",
            "MemberDetailsBody",
        ] {
            assert!(schemas.contains_key(name), "{name}");
        }
        assert!(spec["paths"]["/health"]["get"].is_object());
        assert!(spec["paths"]["/permissions"]["get"].is_object());
        assert!(spec["paths"]["/tickets"]["post"].is_object());
        assert!(spec["paths"]["/sales"]["get"].is_object());
        assert!(spec["paths"]["/invoices"]["get"].is_object());
        assert!(spec["paths"]["/company-exports"]["get"].is_object());
        let mut tags: Vec<&str> = spec["tags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tag| tag["name"].as_str().unwrap())
            .collect();
        tags.sort_unstable();
        assert_eq!(
            tags,
            [
                "app",
                "audit",
                "auth",
                "data_export",
                "drying",
                "farming",
                "finance",
                "fiscal",
                "inventory",
                "monitoring",
                "party",
                "payroll",
                "printable_forms",
                "procurement",
                "staff",
                "tasks",
                "weighing"
            ]
        );
    }

    fn shared_operation_ids(spec: &serde_json::Value) -> Vec<String> {
        let mut seen = std::collections::BTreeMap::new();
        let mut shared = Vec::new();
        for (path, methods) in spec["paths"].as_object().into_iter().flatten() {
            for (method, operation) in methods.as_object().into_iter().flatten() {
                let id = operation["operationId"].as_str().unwrap_or_default();
                if let Some(other) = seen.insert(id.to_string(), format!("{method} {path}")) {
                    shared.push(format!("{id}: {other} and {method} {path}"));
                }
            }
        }
        shared
    }

    #[test]
    fn no_two_operations_share_an_operation_id() {
        let spec = serde_json::to_value(spec()).unwrap();

        assert_eq!(shared_operation_ids(&spec), Vec::<String>::new());
    }

    #[test]
    fn the_operation_id_check_catches_two_operations_with_the_same_id() {
        let spec = serde_json::json!({
            "paths": {
                "/partners": { "get": { "operationId": "list" } },
                "/members": { "get": { "operationId": "list" } },
                "/companies": { "get": { "operationId": "party_company_list" } }
            }
        });

        assert_eq!(
            shared_operation_ids(&spec),
            ["list: get /members and get /partners"]
        );
    }

    #[test]
    fn every_operation_id_is_snake_case_and_starts_with_its_module() {
        let spec = serde_json::to_value(spec()).unwrap();

        for (path, methods) in spec["paths"].as_object().unwrap() {
            for (method, operation) in methods.as_object().unwrap() {
                let id = operation["operationId"]
                    .as_str()
                    .unwrap_or_else(|| panic!("{method} {path} has no operationId"));
                let module = operation["tags"][0].as_str().unwrap();

                assert!(
                    id.starts_with(&format!("{module}_")),
                    "{method} {path}: {id} does not start with {module}_"
                );
                assert!(
                    id.bytes().all(|byte| byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || byte == b'_'),
                    "{method} {path}: {id} is not snake_case"
                );
            }
        }
    }

    #[test]
    fn every_parameter_reference_resolves_to_a_component() {
        let spec = serde_json::to_value(spec()).unwrap();
        let components = &spec["components"]["parameters"];
        let mut references = 0;

        for (path, methods) in spec["paths"].as_object().unwrap() {
            for (method, operation) in methods.as_object().unwrap() {
                for parameter in operation["parameters"].as_array().into_iter().flatten() {
                    if let Some(reference) = parameter["$ref"].as_str() {
                        let name = reference
                            .strip_prefix("#/components/parameters/")
                            .unwrap_or_else(|| panic!("{method} {path}: {reference}"));
                        assert!(components[name].is_object(), "{method} {path}: {reference}");
                        references += 1;
                    }
                }
            }
        }

        assert!(references > 0);
    }

    #[test]
    fn the_company_routes_use_the_single_company_header_definition() {
        let spec = serde_json::to_value(spec()).unwrap();
        let header = format!("#/components/parameters/{COMPANY_HEADER_PARAMETER}");

        assert_eq!(
            spec["paths"]["/partners/{id}"]["patch"]["parameters"][0]["$ref"],
            header.as_str()
        );
        assert!(spec["paths"]["/me"]["get"]["parameters"].is_null());
        assert_eq!(spec.to_string().matches("\"X-Company-Id\"").count(), 1);
    }
}
