use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::FiscalState;
use crate::application::ports::partner_directory::PartnerDocument;
use crate::application::usecases::invoice::recipients::ListRecipientsRequest;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct IssueRecipientsQuery {
    sale_id: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IssueRecipientData {
    id: Uuid,
    /// The branch
    #[schema(required = true, example = "Filial Sul")]
    unit_name: Option<String>,
    #[schema(example = "11222333000343")]
    document: String,
    /// What it still needs before a note: `address`
    #[schema(example = json!(["address"]))]
    missing: Vec<String>,
}

impl From<PartnerDocument> for IssueRecipientData {
    fn from(document: PartnerDocument) -> Self {
        Self {
            id: document.id,
            unit_name: document.unit_name,
            document: document.document.as_str().to_string(),
            missing: document
                .address
                .is_none()
                .then(|| "address".to_string())
                .into_iter()
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IssueRecipientsData {
    documents: Vec<IssueRecipientData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IssueRecipientsBody {
    data: IssueRecipientsData,
}

#[utoipa::path(
    get,
    path = "/invoices/issue/recipients",
    operation_id = "fiscal_invoice_issue_recipients",
    tag = "fiscal",
    security(("session" = []), ("integration_key" = [])),
    params(IssueRecipientsQuery),
    responses(
        (status = 200, description = "The CNPJs (or the CPF) in use of the sale's buyer, by the branch's name. The note goes to one of them: with several, its `id` is the issue's `recipient_document_id`. Empty without a buyer or without a CPF/CNPJ", body = IssueRecipientsBody),
        (status = 400, description = "Missing or malformed `sale_id` (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `invoice:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such sale in the company (`not_found`)", body = ErrorBody),
        (status = 502, description = "finance or party could not be read (`gateway_error`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): FiscalState,
    actor: Actor,
    ApiQuery(query): ApiQuery<IssueRecipientsQuery>,
) -> Result<Json<IssueRecipientsBody>, UseCaseError> {
    let response = usecases
        .list_recipients
        .handle(
            &actor,
            ListRecipientsRequest {
                sale_id: query.sale_id,
            },
        )
        .await?;
    Ok(Json(IssueRecipientsBody {
        data: IssueRecipientsData {
            documents: response.data.into_iter().map(Into::into).collect(),
        },
    }))
}
