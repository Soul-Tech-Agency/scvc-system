pub mod contracts;
pub mod create;
pub mod get;
pub mod list;
pub mod pdf;
pub mod preview;
#[cfg(test)]
pub(crate) mod testing;

use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::Value;
use shared_kernel::{Actor, Detailed, DetailedStatus, PathMessage, UseCaseError};
use uuid::Uuid;

use crate::application::definition::values_json::free_value_inputs;
use crate::application::ports::font_coverage::FontCoverage;
use crate::application::ports::print_sources::{
    CompanyPrintSource, ContractPrintSource, PartnerPrintSource,
};
use crate::application::repositories::template_repository::TemplateRepository;
use crate::application::usecases::image::draw::DocumentImages;
use crate::application::usecases::template::{load_to_issue, not_found, render_failed};
use crate::enterprise::entities::template::TemplateVersion;
use crate::enterprise::services::document_snapshot::{PrintContext, freeze, resolve_variables};
use crate::enterprise::services::free_values::{CheckedFreeValues, check_free_values};
use crate::enterprise::services::record_permissions::{
    missing_record_permission, required_permissions,
};
use crate::enterprise::value_objects::document_definition::{DataSource, PartnerRole};
use crate::enterprise::value_objects::document_values::DocumentValues;
use crate::enterprise::value_objects::layout_revision::LayoutRevision;
use crate::enterprise::value_objects::print_sources::{CompanyPrint, ContractKind, RecordPrint};
use crate::enterprise::value_objects::template_kind::TemplateKind;
use crate::enterprise::value_objects::template_limits::TemplateLimits;

pub const FIX_FIELDS: &str = "Corrija os campos marcados.";
pub const TEMPLATE_ARCHIVED: &str = "Este modelo está arquivado. Reative-o para emitir.";
pub const VERSION_CHANGED: &str = "O modelo foi atualizado. Confira a prévia e emita de novo.";
pub const DOCUMENT_TOO_LONG: &str =
    "O documento passa de 10 páginas. Encurte os campos livres ou o texto do modelo.";
pub const CONTRACT_UNAVAILABLE: &str = "Este contrato não está mais disponível. Escolha outro.";
pub const PARTNER_UNAVAILABLE: &str = "Este parceiro não está mais disponível. Escolha outro.";

#[derive(Clone)]
pub struct IssueSources {
    pub templates: Arc<dyn TemplateRepository>,
    pub companies: Arc<dyn CompanyPrintSource>,
    pub partners: Arc<dyn PartnerPrintSource>,
    pub contracts: Arc<dyn ContractPrintSource>,
    pub fonts: Arc<dyn FontCoverage>,
    pub images: DocumentImages,
}

pub struct Prepared {
    pub version: TemplateVersion,
    pub company: CompanyPrint,
    pub record: RecordPrint,
    pub free: CheckedFreeValues,
}

pub fn fix_fields(details: Vec<PathMessage>) -> UseCaseError {
    let field = details.first().map(|detail| detail.path.clone());
    let mut detailed = Detailed::new(DetailedStatus::UnprocessableEntity, "invalid", FIX_FIELDS)
        .with_details(details);
    if let Some(field) = field {
        detailed = detailed.with_field(field);
    }
    detailed.into()
}

pub fn not_found_template() -> UseCaseError {
    not_found()
}

pub fn template_archived() -> UseCaseError {
    Detailed::new(
        DetailedStatus::UnprocessableEntity,
        "template_archived",
        TEMPLATE_ARCHIVED,
    )
    .into()
}

pub fn version_changed() -> UseCaseError {
    Detailed::new(
        DetailedStatus::Conflict,
        "template_version_changed",
        VERSION_CHANGED,
    )
    .into()
}

pub fn document_too_long(page_count: Option<usize>) -> UseCaseError {
    let mut detailed = Detailed::new(
        DetailedStatus::UnprocessableEntity,
        "document_too_long",
        DOCUMENT_TOO_LONG,
    );
    if let Some(page_count) = page_count.and_then(|count| u32::try_from(count).ok()) {
        detailed = detailed.with_page_count(page_count);
    }
    detailed.into()
}

fn record_unavailable(message: &str) -> UseCaseError {
    Detailed::new(
        DetailedStatus::UnprocessableEntity,
        "record_unavailable",
        message,
    )
    .into()
}

fn choose_record(source: DataSource, role: Option<PartnerRole>) -> String {
    match source {
        DataSource::PurchaseContract | DataSource::SaleContract => {
            "Escolha o contrato.".to_string()
        }
        _ => format!(
            "Escolha o {}.",
            role.unwrap_or(PartnerRole::Partner).label().to_lowercase()
        ),
    }
}

pub fn check_record_permission(
    actor: &Actor,
    version: &TemplateVersion,
) -> Result<(), UseCaseError> {
    let required = required_permissions(&version.definition);
    match missing_record_permission(&required, |permission| actor.has(permission)) {
        Some((permission, message)) => Err(UseCaseError::ForbiddenBecause {
            permission,
            message: message.to_string(),
        }),
        None => Ok(()),
    }
}

impl IssueSources {
    pub async fn usable_version(
        &self,
        actor: &Actor,
        template_id: Uuid,
        template_version: i32,
    ) -> Result<TemplateVersion, UseCaseError> {
        let state = load_to_issue(self.templates.as_ref(), actor, template_id).await?;
        if state.template.kind() != TemplateKind::Document {
            return Err(not_found());
        }
        let version = state.published.ok_or_else(not_found)?;
        if state.template.is_archived() {
            return Err(template_archived());
        }
        if version.number != template_version {
            return Err(version_changed());
        }
        if version.layout_revision != Some(LayoutRevision::of(&version.definition).number()) {
            return Err(render_failed());
        }
        Ok(version)
    }

    pub async fn read_record(
        &self,
        actor: &Actor,
        version: &TemplateVersion,
        record_id: Option<Uuid>,
    ) -> Result<RecordPrint, UseCaseError> {
        let definition = &version.definition;
        let company_id = actor.company_id();
        match (definition.data_source, record_id) {
            (DataSource::None, None) => Ok(RecordPrint::None),
            (DataSource::None, Some(_)) => Err(fix_fields(vec![PathMessage::new(
                "record_id",
                crate::enterprise::services::document_validation::INVALID_VALUE,
            )])),
            (source, None) => Err(fix_fields(vec![PathMessage::new(
                "record_id",
                choose_record(source, definition.partner_role),
            )])),
            (DataSource::Partner, Some(id)) => {
                let partner = self
                    .partners
                    .find(company_id, id)
                    .await?
                    .ok_or_else(not_found)?;
                if partner.removed {
                    return Err(record_unavailable(PARTNER_UNAVAILABLE));
                }
                Ok(RecordPrint::Partner(partner))
            }
            (source, Some(id)) => {
                let kind = if source == DataSource::PurchaseContract {
                    ContractKind::Purchase
                } else {
                    ContractKind::Sale
                };
                let contract = self
                    .contracts
                    .find(company_id, id)
                    .await?
                    .filter(|contract| contract.kind == kind)
                    .ok_or_else(not_found)?;
                if contract.removed {
                    return Err(record_unavailable(CONTRACT_UNAVAILABLE));
                }
                let partner = self.partners.find(company_id, contract.partner_id).await?;
                Ok(RecordPrint::Contract {
                    contract: Box::new(contract),
                    partner,
                })
            }
        }
    }

    pub async fn prepare(
        &self,
        actor: &Actor,
        template_id: Uuid,
        template_version: i32,
        record_id: Option<Uuid>,
        free_values: &Value,
    ) -> Result<Prepared, UseCaseError> {
        let version = self
            .usable_version(actor, template_id, template_version)
            .await?;
        check_record_permission(actor, &version)?;
        let record = self.read_record(actor, &version, record_id).await?;
        let inputs = free_value_inputs(free_values).map_err(fix_fields)?;
        let covers = |text: &str| self.fonts.covers(text);
        let free = check_free_values(
            &version.definition,
            &inputs,
            &TemplateLimits::CURRENT.document,
            &covers,
        )
        .map_err(fix_fields)?;
        let company = self
            .companies
            .find(actor.company_id())
            .await?
            .ok_or_else(not_found)?;
        Ok(Prepared {
            version,
            company,
            record,
            free,
        })
    }
}

impl Prepared {
    pub fn values(
        &self,
        today: NaiveDate,
        number: Option<i64>,
        fonts: &dyn FontCoverage,
    ) -> Result<DocumentValues, UseCaseError> {
        let context = PrintContext {
            company: &self.company,
            record: &self.record,
            today,
            number,
        };
        let covers = |text: &str| fonts.covers(text);
        let variables =
            resolve_variables(&self.version.definition, &context, &covers).map_err(fix_fields)?;
        Ok(freeze(
            &self.version.definition,
            &context,
            variables,
            &self.free,
        ))
    }

    pub fn subject_ids(&self) -> Vec<Uuid> {
        let partner = self.record.partner().map(|partner| partner.id);
        let broker = self
            .record
            .contract()
            .and_then(|contract| contract.brokerage.as_ref())
            .and_then(|brokerage| brokerage.broker_id);
        partner.into_iter().chain(broker).collect()
    }
}

pub fn issued_reader(actor: &Actor) -> Result<Option<Uuid>, UseCaseError> {
    use crate::application::usecases::template::{ISSUE, READ, guard};
    guard(actor)?;
    if actor.has(READ) {
        return Ok(None);
    }
    actor.require(ISSUE)?;
    actor
        .user_id()
        .map(Some)
        .ok_or(UseCaseError::Forbidden(READ))
}
