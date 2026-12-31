use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ApiPath, ApiQuery, ErrorBody, IdempotentJson};
use shared_kernel::value_objects::{Address, AddressFields, PartnerType};
use shared_kernel::{Actor, PageMeta, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PartyState;
use super::common::present;
use super::partner_document::PartnerDocumentData;
use crate::application::usecases::partner::PartnerPhoneInput as PhoneInput;
use crate::application::usecases::partner::get::GetPartnerRequest;
use crate::application::usecases::partner::list::ListPartnersRequest;
use crate::application::usecases::partner::purge::PurgePartnerRequest;
use crate::application::usecases::partner::register::RegisterPartnerRequest;
use crate::application::usecases::partner::remove::RemovePartnerRequest;
use crate::application::usecases::partner::update::UpdatePartnerRequest;
use crate::enterprise::entities::partner::Partner;
use crate::enterprise::value_objects::partner::missing_field::MissingField;
use crate::enterprise::value_objects::partner::person_kind::PersonKind;
use crate::enterprise::value_objects::partner::phones::PartnerPhone;
use crate::enterprise::value_objects::partner::state_registration::StateRegistration;

#[derive(Debug, Deserialize, ToSchema)]
pub struct PartnerAddressInput {
    #[schema(example = "Rua das Flores")]
    street: String,
    #[schema(example = "100")]
    number: String,
    #[serde(default)]
    complement: Option<String>,
    #[schema(example = "Centro")]
    district: String,
    #[schema(example = "Bauru")]
    city: String,
    #[schema(example = "3506003")]
    city_code: String,
    #[schema(example = "SP")]
    state: String,
    #[schema(example = "17010-000")]
    zip: String,
}

impl From<PartnerAddressInput> for AddressFields {
    fn from(input: PartnerAddressInput) -> Self {
        Self {
            street: input.street,
            number: input.number,
            complement: input.complement,
            district: input.district,
            city: input.city,
            city_code: input.city_code,
            state: input.state,
            zip: input.zip,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PartnerPhoneInput {
    #[schema(example = "(14) 98888-7777")]
    phone: String,
    #[serde(default, deserialize_with = "present")]
    #[schema(
        value_type = Option<String>,
        example = "Celular",
        max_length = 30
    )]
    label: Option<Option<String>>,
    is_main: bool,
}

impl From<PartnerPhoneInput> for PhoneInput {
    fn from(input: PartnerPhoneInput) -> Self {
        Self {
            phone: input.phone,
            label: input.label,
            is_main: input.is_main,
        }
    }
}

/// `individual` is a natural person (CPF), `company` a legal entity (CNPJ).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartnerPersonKindData {
    Individual,
    Company,
}

impl From<PartnerPersonKindData> for PersonKind {
    fn from(data: PartnerPersonKindData) -> Self {
        match data {
            PartnerPersonKindData::Individual => Self::Individual,
            PartnerPersonKindData::Company => Self::Company,
        }
    }
}

impl From<PersonKind> for PartnerPersonKindData {
    fn from(kind: PersonKind) -> Self {
        match kind {
            PersonKind::Individual => Self::Individual,
            PersonKind::Company => Self::Company,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MissingFieldData {
    Document,
    Phone,
}

impl From<MissingField> for MissingFieldData {
    fn from(field: MissingField) -> Self {
        match field {
            MissingField::Document => Self::Document,
            MissingField::Phone => Self::Phone,
        }
    }
}

fn phone_inputs(input: Option<Vec<PartnerPhoneInput>>) -> Option<Vec<PhoneInput>> {
    input.map(|phones| phones.into_iter().map(PhoneInput::from).collect())
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterPartnerBody {
    #[schema(example = "João da Silva")]
    name: String,
    #[serde(default)]
    #[schema(example = "(14) 98888-7777")]
    phone: Option<String>,
    #[serde(default)]
    /// Optional; omitted or empty means the partner has no phone.
    #[schema(max_items = 5)]
    phones: Option<Vec<PartnerPhoneInput>>,
    /// CPF or CNPJ; omitted, `null` or blank means the partner has no document.
    #[serde(default)]
    #[schema(example = "529.982.247-25")]
    document: Option<String>,
    /// Required when there is no document; with a document it must agree with it.
    #[serde(default)]
    person_kind: Option<PartnerPersonKindData>,
    types: Vec<PartnerType>,
    #[serde(default)]
    #[schema(example = "ISENTO")]
    state_registration: Option<String>,
    #[serde(default)]
    address: Option<PartnerAddressInput>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdatePartnerBody {
    name: Option<String>,
    phone: Option<String>,
    /// Replaces the whole list; an empty list removes every phone.
    #[schema(max_items = 5)]
    phones: Option<Vec<PartnerPhoneInput>>,
    /// Absent keeps it; `null` or blank clears it; a text sets it.
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    document: Option<Option<String>>,
    /// Checked against the resulting document; kept when the document is cleared.
    person_kind: Option<PartnerPersonKindData>,
    types: Option<Vec<PartnerType>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<String>)]
    state_registration: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[schema(value_type = Option<PartnerAddressInput>)]
    address: Option<Option<PartnerAddressInput>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerAddressData {
    street: String,
    number: String,
    #[schema(required = true)]
    complement: Option<String>,
    district: String,
    city: String,
    city_code: String,
    state: String,
    #[schema(example = "17010000")]
    zip: String,
}

impl From<&Address> for PartnerAddressData {
    fn from(address: &Address) -> Self {
        Self {
            street: address.street().to_string(),
            number: address.number().to_string(),
            complement: address.complement().map(str::to_string),
            district: address.district().to_string(),
            city: address.city().to_string(),
            city_code: address.city_code().to_string(),
            state: address.state().to_string(),
            zip: address.zip().to_string(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerPhoneData {
    #[schema(example = "+5514988887777")]
    phone: String,
    #[schema(required = true, max_length = 30)]
    label: Option<String>,
    is_main: bool,
}

impl From<&PartnerPhone> for PartnerPhoneData {
    fn from(phone: &PartnerPhone) -> Self {
        Self {
            phone: phone.phone().as_str().to_string(),
            label: phone.label().map(|label| label.as_str().to_string()),
            is_main: phone.is_main(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerData {
    id: Uuid,
    name: String,
    /// The principal phone; `null` when the partner has no phone.
    #[schema(required = true, example = "+5514988887777")]
    phone: Option<String>,
    /// Empty when the partner has no phone.
    #[schema(max_items = 5)]
    phones: Vec<PartnerPhoneData>,
    /// `null` when the partner has no document.
    #[schema(required = true, example = "52998224725")]
    document: Option<String>,
    person_kind: PartnerPersonKindData,
    /// `true` when the document or the phone is missing.
    incomplete: bool,
    /// What is missing, in this order; empty when complete.
    missing_fields: Vec<MissingFieldData>,
    types: Vec<PartnerType>,
    #[schema(required = true)]
    state_registration: Option<String>,
    #[schema(required = true)]
    address: Option<PartnerAddressData>,
    created_at: DateTime<Utc>,
    #[schema(required = true)]
    deleted_at: Option<DateTime<Utc>>,
}

impl From<&Partner> for PartnerData {
    fn from(partner: &Partner) -> Self {
        Self {
            id: partner.id(),
            name: partner.name().to_string(),
            phone: partner.phone().map(|phone| phone.as_str().to_string()),
            phones: partner
                .phones()
                .as_slice()
                .iter()
                .map(PartnerPhoneData::from)
                .collect(),
            document: partner
                .document()
                .map(|document| document.as_str().to_string()),
            person_kind: partner.person_kind().into(),
            incomplete: partner.incomplete(),
            missing_fields: partner
                .missing_fields()
                .into_iter()
                .map(MissingFieldData::from)
                .collect(),
            types: partner.types().to_vec(),
            state_registration: partner
                .state_registration()
                .map(StateRegistration::as_str)
                .map(str::to_string),
            address: partner.address().map(PartnerAddressData::from),
            created_at: partner.created_at(),
            deleted_at: partner.deleted_at(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerBody {
    data: PartnerData,
}

impl From<&Partner> for PartnerBody {
    fn from(partner: &Partner) -> Self {
        Self {
            data: PartnerData::from(partner),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerDetailData {
    #[serde(flatten)]
    partner: PartnerData,
    /// The partner's active fiscal documents, all equal (none is principal), by unit name (unnamed last) then document; `document` and `state_registration` above stay as the old single fields.
    documents: Vec<PartnerDocumentData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerDetailBody {
    data: PartnerDetailData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MatchedDocumentData {
    id: Uuid,
    #[schema(required = true)]
    unit_name: Option<String>,
    #[schema(example = "11.222.***/0001-**")]
    masked: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerListItemData {
    #[serde(flatten)]
    partner: PartnerData,
    /// How many active fiscal documents the partner has.
    documents_count: i64,
    /// The document the `search` matched, when it matched one; `null` otherwise.
    #[schema(required = true)]
    matched_document: Option<MatchedDocumentData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PartnerListBody {
    data: Vec<PartnerListItemData>,
    meta: PageMeta,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PartnerListQuery {
    #[param(minimum = 1, example = 1)]
    page: Option<u32>,
    #[param(minimum = 1, maximum = 100, example = 20)]
    per_page: Option<u32>,
    #[serde(rename = "type")]
    #[param(rename = "type")]
    partner_type: Option<PartnerType>,
    #[param(example = "joao")]
    search: Option<String>,
    /// `true` lists only the incomplete partners (no document or no phone), `false` only the complete ones.
    incomplete: Option<bool>,
}

#[utoipa::path(
    post,
    path = "/partners",
    operation_id = "party_partner_register",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    request_body = RegisterPartnerBody,
    params(("Idempotency-Key" = Option<Uuid>, Header, description = "Optional: a UUID per partner, sent again with every retry of the same request. For 7 days, the same key and body answer the partner the first request saved, and save nothing")),
    responses(
        (status = 200, description = "The same `Idempotency-Key` and body again: the partner the first request saved, as it is now; nothing is saved", body = PartnerBody),
        (status = 201, description = "The partner", body = PartnerBody),
        (status = 400, description = "Malformed request or `Idempotency-Key` (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner:create` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another partner of the company has this document (`partner_document_in_use`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`); the `Idempotency-Key` already saved a partner with another body, or one changed since for a caller without `partner:read` (`idempotency_key_reused`), or that partner was removed since (`idempotency_record_removed`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): PartyState,
    actor: Actor,
    IdempotentJson(body, retry): IdempotentJson<RegisterPartnerBody>,
) -> Result<(StatusCode, Json<PartnerBody>), UseCaseError> {
    let response = usecases
        .register_partner
        .handle(
            &actor,
            RegisterPartnerRequest {
                retry,
                name: body.name,
                phone: body.phone,
                phones: phone_inputs(body.phones),
                document: body.document,
                person_kind: body.person_kind.map(PersonKind::from),
                types: body.types,
                state_registration: body.state_registration,
                address: body.address.map(AddressFields::from),
            },
        )
        .await?;

    let status = if response.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, Json(PartnerBody::from(&response.data))))
}

#[utoipa::path(
    get,
    path = "/partners",
    operation_id = "party_partner_list",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        PartnerListQuery,
    ),
    responses(
        (status = 200, description = "The company's partners, newest first; `search` matches the name without accents or case, or the start of the document or of any active fiscal document (`matched_document` says which); `incomplete` keeps only the incomplete (`true`) or complete (`false`) ones", body = PartnerListBody),
        (status = 400, description = "Malformed query (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "The company does not exist (`not_found`)", body = ErrorBody),
        (status = 422, description = "Invalid page (`invalid`, with `field`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn list(
    State(usecases): PartyState,
    actor: Actor,
    ApiQuery(query): ApiQuery<PartnerListQuery>,
) -> Result<Json<PartnerListBody>, UseCaseError> {
    let response = usecases
        .list_partners
        .handle(
            &actor,
            ListPartnersRequest {
                page: query.page,
                per_page: query.per_page,
                partner_type: query.partner_type,
                search: query.search,
                incomplete: query.incomplete,
            },
        )
        .await?;

    Ok(Json(PartnerListBody {
        data: response
            .data
            .iter()
            .map(|partner| {
                let summary = response.documents.get(&partner.id());
                PartnerListItemData {
                    partner: PartnerData::from(partner),
                    documents_count: summary.map_or(0, |summary| summary.count),
                    matched_document: summary.and_then(|summary| summary.matched.as_ref()).map(
                        |document| MatchedDocumentData {
                            id: document.id(),
                            unit_name: document.unit_name().map(str::to_string),
                            masked: document.masked(),
                        },
                    ),
                }
            })
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/partners/{id}",
    operation_id = "party_partner_get",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner's id"),
    ),
    responses(
        (status = 200, description = "The partner with its active fiscal documents", body = PartnerDetailBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner:read` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company (`not_found`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn get(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PartnerDetailBody>, UseCaseError> {
    let response = usecases
        .get_partner
        .handle(&actor, GetPartnerRequest { id })
        .await?;
    Ok(Json(PartnerDetailBody {
        data: PartnerDetailData {
            partner: PartnerData::from(&response.data),
            documents: response
                .documents
                .iter()
                .map(PartnerDocumentData::from)
                .collect(),
        },
    }))
}

#[utoipa::path(
    patch,
    path = "/partners/{id}",
    operation_id = "party_partner_update",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner's id"),
    ),
    request_body(
        content = UpdatePartnerBody,
        description = "Only the fields that change; `null` in `document`, `state_registration` or `address` clears it (a blank `document` too). `phones` replaces the list; in each item, an omitted `label` keeps the label already stored for the same number of the partner (none for a new or changed number), `null` or blank clears it, text sets it"
    ),
    responses(
        (status = 200, description = "The partner with the changes", body = PartnerBody),
        (status = 400, description = "Malformed request (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner:update` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "Another partner of the company has this document (`partner_document_in_use`), or the partner was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "Invalid data (`invalid`, with `field`), or, on a partner with several fiscal documents, a document or IE change (`partner_has_several_documents`) or the carrier type (`carrier_single_document`, on `types`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn update(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
    ApiJson(body): ApiJson<UpdatePartnerBody>,
) -> Result<Json<PartnerBody>, UseCaseError> {
    let response = usecases
        .update_partner
        .handle(
            &actor,
            UpdatePartnerRequest {
                id,
                name: body.name,
                phone: body.phone,
                phones: phone_inputs(body.phones),
                document: body.document,
                person_kind: body.person_kind.map(PersonKind::from),
                types: body.types,
                state_registration: body.state_registration,
                address: body.address.map(|address| address.map(AddressFields::from)),
            },
        )
        .await?;
    Ok(Json(PartnerBody::from(&response.data)))
}

#[utoipa::path(
    delete,
    path = "/partners/{id}",
    operation_id = "party_partner_remove",
    tag = "party",
    security(("session" = []), ("integration_key" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner's id"),
    ),
    responses(
        (status = 200, description = "The partner, removed", body = PartnerBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `partner:delete` (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The partner was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn remove(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PartnerBody>, UseCaseError> {
    let response = usecases
        .remove_partner
        .handle(&actor, RemovePartnerRequest { id })
        .await?;
    Ok(Json(PartnerBody::from(&response.data)))
}

#[utoipa::path(
    post,
    path = "/partners/{id}/purge",
    operation_id = "party_partner_purge",
    tag = "party",
    security(("session" = [])),
    params(
        ("id" = Uuid, Path, description = "The partner's id"),
    ),
    responses(
        (status = 200, description = "The partner as it was before being deleted for good, removed or not", body = PartnerBody),
        (status = 400, description = "Malformed id (`bad_request`) or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Only an owner purges (`forbidden`)", body = ErrorBody),
        (status = 404, description = "No such partner in the company (`not_found`)", body = ErrorBody),
        (status = 409, description = "The partner was changed at the same time (`conflict`)", body = ErrorBody),
        (status = 422, description = "The partner still has a grain balance, an open title or an open contract (`partner_has_open_items`); the message names each one", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn purge(
    State(usecases): PartyState,
    actor: Actor,
    ApiPath(id): ApiPath<Uuid>,
) -> Result<Json<PartnerBody>, UseCaseError> {
    let response = usecases
        .purge_partner
        .handle(&actor, PurgePartnerRequest { id })
        .await?;
    Ok(Json(PartnerBody::from(&response.data)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(json: serde_json::Value) -> UpdatePartnerBody {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn an_absent_address_keeps_it() {
        let body = body(serde_json::json!({ "name": "João" }));

        assert!(body.address.is_none());
        assert!(body.state_registration.is_none());
    }

    #[test]
    fn a_null_address_clears_it() {
        let body = body(serde_json::json!({ "address": null, "state_registration": null }));

        assert!(matches!(body.address, Some(None)));
        assert!(matches!(body.state_registration, Some(None)));
    }

    #[test]
    fn an_address_object_replaces_it() {
        let body = body(serde_json::json!({
            "address": {
                "street": "Rua das Flores",
                "number": "100",
                "district": "Centro",
                "city": "Bauru",
                "city_code": "3506003",
                "state": "SP",
                "zip": "17010-000"
            }
        }));

        let fields = AddressFields::from(body.address.unwrap().unwrap());
        assert_eq!(fields.city_code, "3506003");
        assert_eq!(fields.complement, None);
    }

    #[test]
    fn a_phone_list_is_read_with_optional_labels_and_refuses_unknown_fields() {
        let body = body(serde_json::json!({
            "phones": [
                { "phone": "(14) 98888-7777", "is_main": true },
                { "phone": "(14) 3222-1111", "label": "Fazenda", "is_main": false },
                { "phone": "(14) 3222-2222", "label": null, "is_main": false }
            ]
        }));
        let phones = phone_inputs(body.phones).unwrap();
        assert_eq!(phones.len(), 3);
        assert_eq!(phones[0].label, None);
        assert_eq!(phones[1].label, Some(Some("Fazenda".to_string())));
        assert_eq!(phones[2].label, Some(None));
        assert!(phones[0].is_main);
        assert!(
            serde_json::from_value::<UpdatePartnerBody>(serde_json::json!({
                "phones": [{ "phone": "1", "is_main": true, "whatsapp": true }]
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<UpdatePartnerBody>(serde_json::json!({
                "phones": [{ "phone": "1" }]
            }))
            .is_err()
        );
    }

    #[test]
    fn the_partner_answers_the_main_phone_and_every_phone_main_first() {
        use crate::application::usecases::fixtures::partner;
        use crate::enterprise::value_objects::partner::phones::{PartnerPhones, PhoneLabel};
        use shared_kernel::value_objects::Phone;

        let mut stored = partner(Uuid::now_v7(), "João", "52998224725");
        stored.change_phones(
            PartnerPhones::new(vec![
                PartnerPhone::new(Phone::new("1432221111").unwrap(), None, false),
                PartnerPhone::new(
                    Phone::new("14988887777").unwrap(),
                    PhoneLabel::new("Celular").unwrap(),
                    true,
                ),
            ])
            .unwrap(),
        );

        let json = serde_json::to_value(PartnerData::from(&stored)).unwrap();

        assert_eq!(json["phone"], "+5514988887777");
        assert_eq!(
            json["phones"],
            serde_json::json!([
                { "phone": "+5514988887777", "label": "Celular", "is_main": true },
                { "phone": "+551432221111", "label": null, "is_main": false },
            ])
        );
    }

    #[test]
    fn a_partner_without_a_phone_answers_a_null_phone_and_no_phones() {
        use crate::application::usecases::fixtures::partner;
        use crate::enterprise::value_objects::partner::phones::PartnerPhones;

        let mut stored = partner(Uuid::now_v7(), "João", "52998224725");
        stored.change_phones(PartnerPhones::empty());

        let json = serde_json::to_value(PartnerData::from(&stored)).unwrap();

        assert_eq!(json["phone"], serde_json::Value::Null);
        assert_eq!(json["phones"], serde_json::json!([]));
    }

    #[test]
    fn the_list_query_reads_the_type_filter() {
        let query: PartnerListQuery =
            serde_json::from_value(serde_json::json!({ "type": "carrier", "search": "joao" }))
                .unwrap();

        assert_eq!(query.partner_type, Some(PartnerType::Carrier));
        assert_eq!(query.search.as_deref(), Some("joao"));
    }
}
