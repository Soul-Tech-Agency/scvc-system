use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::{Address, Document};
use shared_kernel::{
    Actor, Detailed, DetailedStatus, DomainError, PageRequest, RepositoryError, UseCaseError,
};
use tracing::Instrument;
use uuid::Uuid;
use zeroize::Zeroizing;

use super::{PERSONAL_FIELDS, invoice_json};
use crate::application::gateways::certificate_cipher::{CertificateCipher, SecretField};
use crate::application::gateways::nfe_gateway::{
    FreightMode, NfeCarrier, NfeDocument, NfeEmitter, NfeGateway, NfeInstallment, NfeItem,
    NfeParty, NfeRecipient, NfeTransport, NfeVehicle, SefazReply,
};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::finance_directory::{FinanceDirectory, FreightTerms, SaleInfo};
use crate::application::ports::partner_directory::{
    PartnerDirectory, PartnerDocument, PartnerInfo,
};
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::repositories::traits::fiscal_profile_repository::FiscalProfileRepository;
use crate::application::repositories::traits::invoice_repository::{
    ACTIVE_SALE_CONFLICT, InvoiceFilter, InvoiceRepository, NewFile, RULE_CHANGED_CONFLICT,
};
use crate::application::repositories::traits::partner_tax_profile_repository::PartnerTaxProfileRepository;
use crate::application::repositories::traits::product_tax_repository::ProductTaxRepository;
use crate::application::repositories::traits::tax_rule_repository::TaxRuleRepository;
use crate::application::usecases::partner_tax_profile::{derived_key, partners};
use crate::application::usecases::profile::company_document;
use crate::application::usecases::rule;
use crate::application::usecases::tax_profile::ensure_defaults;
use crate::enterprise::entities::certificate::brasilia_date;
use crate::enterprise::entities::fiscal_profile::{FiscalProfile, incomplete};
use crate::enterprise::entities::invoice::{Invoice, SefazAnswer};
use crate::enterprise::entities::tax_rule::{RULE_CHANGED, TaxRule, TaxRuleVersion, missing_rule};
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceDirection, InvoiceOperation, IssueStatus, OperationKind, SefazStep,
};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::payment_means::PaymentMeans;
use crate::enterprise::value_objects::sealed_secret::CertificateSecret;
use crate::enterprise::value_objects::state_registration::StateRegistration;
use crate::enterprise::value_objects::text::formatted_document;
use crate::enterprise::value_objects::unit_price::{exact_price_per_kilogram, price_per_kilogram};
use crate::enterprise::value_objects::vehicle::{
    NoteVehicle, VehicleRole, VehicleUf, plate_invalid, plate_key, uf_missing,
};

pub const HOMOLOGATION_RECIPIENT: &str =
    "NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL";

const ALREADY_INVOICED: &str = "Esta venda já tem uma nota emitida em processamento ou autorizada.";

const SALE_CHANGED: &str = "A venda mudou enquanto a nota era montada. Monte a nota de novo.";

const SALE_CHANGED_UNSENT: &str = "A venda mudou antes do envio, e a nota não foi enviada à SEFAZ. Confira a venda e envie a nota de novo.";

/// The sale as the note being sent was built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadSale {
    id: Uuid,
    version: i64,
}

impl From<&SaleInfo> for ReadSale {
    fn from(sale: &SaleInfo) -> Self {
        Self {
            id: sale.id,
            version: sale.version,
        }
    }
}

pub struct IssuingDeps {
    pub profiles: Arc<dyn FiscalProfileRepository>,
    pub invoices: Arc<dyn InvoiceRepository>,
    pub product_taxes: Arc<dyn ProductTaxRepository>,
    pub tax_profiles: Arc<dyn CustomerTaxProfileRepository>,
    pub partner_tax_profiles: Arc<dyn PartnerTaxProfileRepository>,
    pub tax_rules: Arc<dyn TaxRuleRepository>,
    pub finance: Arc<dyn FinanceDirectory>,
    pub partners: Arc<dyn PartnerDirectory>,
    pub catalog: Arc<dyn ProductCatalog>,
    pub tickets: Arc<dyn TicketDirectory>,
    pub companies: Arc<dyn CompanyDirectory>,
    pub gateway: Arc<dyn NfeGateway>,
    pub cipher: Arc<dyn CertificateCipher>,
}

pub struct Prepared {
    pub profile: FiscalProfile,
    pub issuer_document: Document,
    pub recipient: PartnerDocument,
    pub buyer_id: Uuid,
    pub buyer_name: String,
    pub rule: TaxRule,
    pub document: NfeDocument,
}

const CUSTOMER: &str = "do cliente";

fn recipient_incomplete(whose: &str, missing: &str) -> UseCaseError {
    rule(
        "recipient_incomplete",
        &format!(
            "O cadastro {whose} está incompleto: {missing}. Complete-o antes de emitir a nota."
        ),
    )
}

/// The NF-e guardrail of ADR 0026 (D5): a note needs the CPF/CNPJ of its
/// recipient and of its carrier. Every issuer reuses these two refusals.
pub fn recipient_without_document(name: &str) -> UseCaseError {
    rule(
        "recipient_incomplete",
        &format!("Não é possível emitir NF-e: o destinatário {name} está sem CPF/CNPJ."),
    )
}

pub fn carrier_without_document(name: &str) -> UseCaseError {
    rule(
        "carrier_incomplete",
        &format!("Não é possível emitir NF-e: o transportador {name} está sem CPF/CNPJ."),
    )
}

fn carrier_with_several_documents(name: &str) -> UseCaseError {
    rule(
        "carrier_incomplete",
        &format!("O transportador {name} tem mais de um CNPJ, e a nota leva um só."),
    )
}

/// Which of the buyer's documents the note goes to (#139).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecipientSource {
    /// The one chosen for a new note, only needed when the buyer has several.
    Chosen(Option<Uuid>),
    /// The one a rejected note went to, with its number of now when it was corrected; none when more
    /// than one of the buyer's had that number.
    Retried(Option<Document>),
    /// The one of a note whose answer was lost: the one in use with that number, else the corrected
    /// one that had it, else that of a branch removed since.
    Stored(Option<Document>),
}

pub fn active_documents(documents: &[PartnerDocument], partner_id: Uuid) -> Vec<&PartnerDocument> {
    documents
        .iter()
        .filter(|document| document.partner_id == partner_id && !document.removed)
        .collect()
}

/// The buyer's documents that have or had the number a note went to.
fn documents_sent_to<'a>(
    documents: &'a [PartnerDocument],
    buyer_id: Uuid,
    sent: Option<&Document>,
) -> impl Iterator<Item = &'a PartnerDocument> {
    documents
        .iter()
        .filter(move |document| document.partner_id == buyer_id && Some(&document.document) == sent)
}

/// The buyer's document a note went to: the one still in use before a removed one.
pub fn document_sent_to<'a>(
    documents: &'a [PartnerDocument],
    buyer_id: Uuid,
    sent: Option<&Document>,
) -> Option<&'a PartnerDocument> {
    documents_sent_to(documents, buyer_id, sent).min_by_key(|document| document.removed)
}

fn recipient_of(
    source: &RecipientSource,
    buyer: &PartnerInfo,
    documents: &[PartnerDocument],
) -> Result<PartnerDocument, UseCaseError> {
    let active = active_documents(documents, buyer.id);
    let only = match active.as_slice() {
        [only] => Some(*only),
        _ => None,
    };
    let in_use = |id: Uuid| active.iter().copied().find(|document| document.id == id);
    let found = match source {
        RecipientSource::Chosen(Some(id)) => in_use(*id),
        RecipientSource::Chosen(None) => only,
        RecipientSource::Retried(sent) => {
            let mut ids =
                documents_sent_to(documents, buyer.id, sent.as_ref()).map(|document| document.id);
            ids.next()
                .filter(|first| ids.all(|id| id == *first))
                .and_then(in_use)
                .or(only)
        }
        RecipientSource::Stored(sent) => documents_sent_to(documents, buyer.id, sent.as_ref())
            .min_by_key(|document| (document.removed, in_use(document.id).is_none()))
            .and_then(|document| {
                in_use(document.id).or(document.unit_name.is_some().then_some(document))
            })
            .or(only),
    };
    found.cloned().ok_or_else(|| match source {
        RecipientSource::Chosen(Some(_)) => Detailed::new(
            DetailedStatus::NotFound,
            "not_found",
            "Este CNPJ não está mais no cadastro. Escolha outro.",
        )
        .with_field("recipient_document_id")
        .into(),
        _ if active.is_empty() => recipient_without_document(&buyer.name),
        RecipientSource::Chosen(None) => rule(
            "recipient_document_required",
            "Escolha o CNPJ do comprador para esta nota.",
        )
        .on_field("recipient_document_id"),
        RecipientSource::Retried(_) | RecipientSource::Stored(_) => rule(
            "recipient_document_removed",
            "O CNPJ desta nota mudou no cadastro do cliente. Emita uma nota nova e escolha o CNPJ.",
        ),
    })
}

pub fn sale_conflict(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(name) if name == ACTIVE_SALE_CONFLICT => {
            rule("sale_already_invoiced", ALREADY_INVOICED)
        }
        RepositoryError::Conflict(name) if name == RULE_CHANGED_CONFLICT => {
            UseCaseError::Conflict {
                code: "conflict",
                message: RULE_CHANGED.to_string(),
            }
        }
        other => other.into(),
    }
}

pub async fn already_invoiced(
    deps: &IssuingDeps,
    company_id: Uuid,
    sale_id: Uuid,
    except: Option<Uuid>,
) -> Result<(), UseCaseError> {
    let blocking = deps
        .invoices
        .issued_for(company_id, InvoiceOperation::Sale(sale_id))
        .await?
        .into_iter()
        .any(|invoice| {
            Some(invoice.id()) != except
                && matches!(
                    invoice.status(),
                    Some(IssueStatus::Processing | IssueStatus::Authorized)
                )
        });
    if blocking {
        return Err(rule("sale_already_invoiced", ALREADY_INVOICED));
    }
    Ok(())
}

/// A sale whose note was issued outside the system takes another only when the caller confirms it.
pub async fn second_note_confirmed(
    deps: &IssuingDeps,
    company_id: Uuid,
    sale_id: Uuid,
    confirmed: bool,
) -> Result<(), UseCaseError> {
    if confirmed {
        return Ok(());
    }
    let outside = InvoiceFilter {
        direction: Some(InvoiceDirection::Received),
        operation: Some(OperationKind::Sale),
        operation_id: Some(sale_id),
        ..InvoiceFilter::default()
    };
    let notes = deps
        .invoices
        .list(company_id, &outside, &PageRequest::new(None, None)?)
        .await?
        .items;
    let numbers: Vec<&str> = notes.iter().map(Invoice::number).collect();
    let which = match numbers.split_last() {
        None => return Ok(()),
        Some((number, [])) => format!("a nota {number}, emitida"),
        Some((last, others)) => format!("as notas {} e {last}, emitidas", others.join(", ")),
    };
    Err(rule(
        "sale_has_outside_note",
        &format!("Esta venda já tem {which} fora do sistema. Confirme para emitir outra."),
    ))
}

pub async fn ready_profile(
    deps: &IssuingDeps,
    company_id: Uuid,
    now: DateTime<Utc>,
) -> Result<FiscalProfile, UseCaseError> {
    let profile = deps
        .profiles
        .find(company_id)
        .await?
        .ok_or_else(incomplete)?;
    profile.ready_certificate(now)?;
    Ok(profile)
}

pub async fn priced_sale(
    deps: &IssuingDeps,
    company_id: Uuid,
    sale_id: Uuid,
) -> Result<SaleInfo, UseCaseError> {
    let sale = deps
        .finance
        .sales(company_id, &[sale_id])
        .await?
        .into_iter()
        .next()
        .ok_or(UseCaseError::NotFound("sale"))?;
    if !sale.is_priced() {
        return Err(rule(
            "sale_not_priced",
            &format!(
                "A nota só é emitida para uma venda com todo o preço definido. Esta venda está {}.",
                sale.status_label()
            ),
        ));
    }
    Ok(sale)
}

/// Reads the sale again just before its note becomes `processing`: a priced sale can be split
/// meanwhile (ADR 0037 D11). Sending a note moves the sale's version too, always after that note was
/// saved, so a sale that moved is first checked for a live note: a second request at the same time
/// hears that the note exists, not that the sale changed.
pub async fn sale_unchanged(
    deps: &IssuingDeps,
    company_id: Uuid,
    read: &SaleInfo,
) -> Result<(), UseCaseError> {
    let sales = deps.finance.sales(company_id, &[read.id]).await?;
    if sales.first() == Some(read) {
        return Ok(());
    }
    already_invoiced(deps, company_id, read.id, None).await?;
    Err(UseCaseError::Conflict {
        code: "sale_changed",
        message: SALE_CHANGED.to_string(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrepareMode {
    Issue,
    Preview,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedVehicle {
    pub plate: String,
    pub uf: String,
}

const MAX_VEHICLES: usize = 20;
const MAX_PLATE_LENGTH: usize = 20;
pub const TOO_MANY_VEHICLES: &str = "Informe no máximo 20 placas.";
pub const PLATE_TOO_LONG: &str = "Uma placa informada passa de 20 caracteres.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VehicleSource {
    Typed(Vec<TypedVehicle>),
    Stored(Vec<NoteVehicle>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VehicleInput {
    pub plate: String,
    pub uf: String,
}

pub fn typed_vehicles(input: Vec<VehicleInput>) -> Result<Vec<TypedVehicle>, UseCaseError> {
    if input.len() > MAX_VEHICLES {
        return Err(vehicles_invalid(TOO_MANY_VEHICLES));
    }
    input
        .into_iter()
        .map(|vehicle| {
            if vehicle.plate.chars().count() > MAX_PLATE_LENGTH {
                return Err(vehicles_invalid(PLATE_TOO_LONG));
            }
            Ok(TypedVehicle {
                plate: vehicle.plate,
                uf: vehicle.uf,
            })
        })
        .collect()
}

fn vehicles_invalid(message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field: "vehicles",
        message: message.to_string(),
    })
}

pub fn check_plates(vehicles: &[NfeVehicle]) -> Result<(), UseCaseError> {
    match vehicles
        .iter()
        .find_map(|vehicle| plate_invalid(&vehicle.plate))
    {
        Some(refusal) => Err(UseCaseError::from(refusal).on_field("vehicles")),
        None => Ok(()),
    }
}

pub fn note_vehicles(vehicles: &[NfeVehicle]) -> Result<Vec<NoteVehicle>, UseCaseError> {
    vehicles
        .iter()
        .map(|vehicle| {
            let uf = vehicle.uf.clone().ok_or_else(|| {
                UseCaseError::from(uf_missing(&vehicle.plate)).on_field("vehicles")
            })?;
            Ok(NoteVehicle {
                role: vehicle.role,
                plate: vehicle.plate.clone(),
                uf,
            })
        })
        .collect()
}

async fn ticket_vehicles(
    deps: &IssuingDeps,
    company_id: Uuid,
    ticket_id: Option<Uuid>,
    typed: &[TypedVehicle],
) -> Result<Vec<NfeVehicle>, UseCaseError> {
    let Some(ticket_id) = ticket_id else {
        return Ok(Vec::new());
    };
    let Some(found) = deps.tickets.vehicles(company_id, ticket_id).await? else {
        return Ok(Vec::new());
    };
    let uf_of = |plate: &str| -> Result<Option<VehicleUf>, UseCaseError> {
        let key = plate_key(plate);
        typed
            .iter()
            .find(|vehicle| plate_key(&vehicle.plate) == key)
            .map(|vehicle| VehicleUf::new(plate, &vehicle.uf))
            .transpose()
            .map_err(UseCaseError::from)
    };
    found
        .tractor_plate
        .into_iter()
        .map(|plate| (VehicleRole::Tractor, plate))
        .chain(
            found
                .trailer_plates
                .into_iter()
                .map(|plate| (VehicleRole::Trailer, plate)),
        )
        .map(|(role, plate)| {
            Ok(NfeVehicle {
                role,
                uf: uf_of(&plate)?,
                plate,
            })
        })
        .collect()
}

const PAYMENT_MEANS_MISSING: &str =
    "Falta preencher o meio de pagamento das parcelas. Preencha no Perfil fiscal.";

fn filled_settings(
    rule_name: &str,
    version: &TaxRuleVersion,
    profile: &FiscalProfile,
) -> Result<PaymentMeans, UseCaseError> {
    let taxes_missing = (!version.pending_taxes().is_empty()).then(|| {
        format!(
            "Falta preencher os impostos na regra fiscal {rule_name}. Preencha em Fiscal > Regras fiscais."
        )
    });
    match (taxes_missing, profile.payment_means()) {
        (None, Some(means)) => Ok(means),
        (taxes, means) => Err(rule(
            "nfe_data_pending",
            &[
                taxes,
                means.is_none().then(|| PAYMENT_MEANS_MISSING.to_string()),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n"),
        )),
    }
}

pub struct PrepareInput {
    pub mode: PrepareMode,
    pub profile: FiscalProfile,
    pub sale: SaleInfo,
    pub recipient: RecipientSource,
    pub series: i32,
    pub number: i64,
    pub environment: NfeEnvironment,
    pub additional_info: Option<String>,
    pub stored_version: Option<Uuid>,
    pub vehicles: VehicleSource,
    pub now: DateTime<Utc>,
}

pub async fn prepare(
    deps: &IssuingDeps,
    actor: &Actor,
    input: PrepareInput,
) -> Result<Prepared, UseCaseError> {
    let company_id = actor.company_id();
    let PrepareInput {
        mode,
        profile,
        sale,
        recipient,
        series,
        number,
        environment,
        additional_info,
        stored_version,
        vehicles,
        now,
    } = input;
    let issuer_document = company_document(deps.companies.as_ref(), company_id).await?;

    let buyer_id = sale
        .buyer_id
        .ok_or_else(|| recipient_incomplete(CUSTOMER, "a venda não tem comprador"))?;
    let carrier_id = sale.freight.as_ref().map(|freight| freight.carrier_id);
    let partner_ids: Vec<Uuid> = std::iter::once(buyer_id).chain(carrier_id).collect();
    let mut found = partners(deps.partners.as_ref(), company_id, partner_ids.clone()).await?;
    let buyer = found
        .get(&buyer_id)
        .cloned()
        .ok_or_else(|| recipient_incomplete(CUSTOMER, "o comprador não foi encontrado"))?;
    let documents = deps.partners.documents(company_id, &partner_ids).await?;
    let recipient = recipient_of(&recipient, &buyer, &documents)?;
    let carrier = match carrier_id.and_then(|id| found.remove(&id)) {
        Some(carrier) => {
            let document = carrier.document.clone().ok_or_else(|| {
                if active_documents(&documents, carrier.id).len() > 1 {
                    carrier_with_several_documents(&carrier.name)
                } else {
                    carrier_without_document(&carrier.name)
                }
            })?;
            Some((carrier, document))
        }
        None => None,
    };
    let whose = match &recipient.unit_name {
        _ if active_documents(&documents, buyer_id).len() < 2 => CUSTOMER.to_string(),
        Some(name) => format!("da unidade {name}"),
        None => format!(
            "do CNPJ {}",
            formatted_document(recipient.document.as_str())
        ),
    };
    let buyer = PartnerInfo {
        document: Some(recipient.document.clone()),
        state_registration: recipient.state_registration.clone(),
        address: recipient.address.clone(),
        ..buyer
    };
    let buyer_address = buyer
        .address
        .clone()
        .ok_or_else(|| recipient_incomplete(&whose, "falta o endereço"))?;
    let unreadable =
        || recipient_incomplete(&whose, "a inscrição estadual não é numérica nem ISENTO");
    let registration =
        StateRegistration::read(buyer.state_registration.as_deref()).map_err(|_| unreadable())?;

    let tax = deps
        .product_taxes
        .find(company_id, sale.product_id)
        .await?
        .ok_or_else(|| {
            rule(
                "product_without_ncm",
                "O produto da venda não tem NCM. Informe os dados fiscais do produto.",
            )
        })?;
    let product = deps
        .catalog
        .find(company_id, &[sale.product_id])
        .await?
        .into_iter()
        .next()
        .ok_or(UseCaseError::NotFound("product"))?;

    let destination = Destination::between(profile.address().state(), buyer_address.state());
    let on = today(now);
    let chosen = match stored_version {
        Some(version_id) => deps
            .tax_rules
            .find_with_version(company_id, version_id)
            .await?
            .ok_or(UseCaseError::NotFound("tax_rule"))?,
        None => {
            if mode == PrepareMode::Issue {
                ensure_defaults(deps.tax_profiles.as_ref(), actor).await?;
            }
            let tax_profile = match deps.partner_tax_profiles.find(company_id, buyer_id).await? {
                Some(set) => deps
                    .tax_profiles
                    .find_by_id(company_id, set.profile_id())
                    .await?
                    .ok_or(UseCaseError::NotFound("tax_profile"))?,
                None => {
                    let key = derived_key(&buyer).ok_or_else(unreadable)?;
                    match deps.tax_profiles.system(company_id, key).await? {
                        Some(profile) => profile,
                        None if mode == PrepareMode::Preview => {
                            return Err(missing_rule(
                                FiscalOperation::Sale,
                                key.default_name(),
                                destination,
                            )
                            .into());
                        }
                        None => return Err(UseCaseError::NotFound("tax_profile")),
                    }
                }
            };
            let rules = deps
                .tax_rules
                .of_scope(
                    company_id,
                    FiscalOperation::Sale,
                    tax_profile.id(),
                    destination,
                    on,
                )
                .await?;
            TaxRule::choose(&rules, tax.ncm()).cloned().ok_or_else(|| {
                missing_rule(FiscalOperation::Sale, tax_profile.name(), destination)
            })?
        }
    };

    let version = chosen
        .version()
        .cloned()
        .ok_or(UseCaseError::NotFound("tax_rule_version"))?;
    let payment_means = filled_settings(chosen.name(), &version, &profile)?;

    let transport = match &sale.freight {
        None => NfeTransport {
            mode: FreightMode::NoFreight,
            carrier: None,
            vehicles: Vec::new(),
        },
        Some(freight) => {
            let carrier = carrier.map(|(carrier, document)| NfeCarrier {
                document,
                name: carrier.name,
                state_registration: StateRegistration::read(carrier.state_registration.as_deref())
                    .ok()
                    .flatten(),
                address: carrier.address,
            });
            let vehicles = match vehicles {
                VehicleSource::Typed(typed) => {
                    ticket_vehicles(deps, company_id, sale.ticket_id, &typed).await?
                }
                VehicleSource::Stored(stored) => stored
                    .into_iter()
                    .map(|vehicle| NfeVehicle {
                        role: vehicle.role,
                        plate: vehicle.plate,
                        uf: Some(vehicle.uf),
                    })
                    .collect(),
            };
            NfeTransport {
                mode: match freight.terms {
                    FreightTerms::Cif => FreightMode::ByIssuer,
                    FreightTerms::Fob => FreightMode::ByRecipient,
                },
                carrier,
                vehicles,
            }
        }
    };

    let recipient_name = match environment {
        NfeEnvironment::Homologation => HOMOLOGATION_RECIPIENT.to_string(),
        NfeEnvironment::Production => buyer.name.clone(),
    };
    let additional_info = [version.additional_info(), additional_info.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    let document = NfeDocument {
        environment,
        series,
        number,
        issued_at: now,
        nature: version.nature().to_string(),
        destination,
        emitter: NfeEmitter {
            document: issuer_document.clone(),
            legal_name: profile.legal_name().to_string(),
            trade_name: profile.trade_name().map(str::to_string),
            state_registration: profile.state_registration().to_string(),
            tax_regime: profile.tax_regime(),
            address: profile.address().clone(),
        },
        recipient: NfeRecipient {
            registration_indicator: StateRegistration::recipient_indicator(registration.as_ref()),
            party: NfeParty {
                document: recipient.document.clone(),
                name: recipient_name,
                state_registration: registration,
                address: buyer_address,
            },
        },
        items: sale
            .items
            .iter()
            .map(|item| NfeItem {
                product_code: product.id.to_string(),
                description: product.name.clone(),
                ncm: tax.ncm().as_str().to_string(),
                unit: tax.unit().as_str().to_string(),
                cfop: version.cfop().as_str().to_string(),
                quantity_grams: item.quantity,
                unit_price: price_per_kilogram(item.price_per_sack),
                unit_price_decimal: exact_price_per_kilogram(item.price_per_sack),
                value: item.value,
                taxes: version.taxes().clone(),
            })
            .collect(),
        transport,
        payment_means,
        installments: sale
            .installments
            .iter()
            .enumerate()
            .map(|(index, installment)| NfeInstallment {
                number: format!("{:03}", index + 1),
                due_on: installment.due_on,
                amount: installment.amount,
            })
            .collect(),
        total: sale.value,
        additional_info: (!additional_info.is_empty()).then_some(additional_info),
    };

    Ok(Prepared {
        profile,
        issuer_document,
        recipient,
        buyer_id,
        buyer_name: buyer.name,
        rule: chosen,
        document,
    })
}

pub fn today(now: DateTime<Utc>) -> chrono::NaiveDate {
    brasilia_date(now)
}

pub async fn certificate(
    deps: &IssuingDeps,
    profile: &FiscalProfile,
) -> Result<CertificateSecret, UseCaseError> {
    let sealed = profile.certificate().ok_or_else(incomplete)?;
    let company_id = profile.company_id();
    let mut pfx = Zeroizing::new(
        deps.cipher
            .open(company_id, SecretField::Pfx, sealed.pfx())
            .await?,
    );
    let password = Zeroizing::new(
        deps.cipher
            .open(company_id, SecretField::Password, sealed.password())
            .await?,
    );
    let password = std::str::from_utf8(&password).map_err(|_| UseCaseError::Gateway {
        service: "certificate_key",
        source: "the certificate password is not text".into(),
    })?;
    Ok(CertificateSecret::new(
        std::mem::take(&mut *pfx),
        password.to_owned(),
    ))
}

fn action(
    actor: &Actor,
    name: &str,
    before: Option<serde_json::Value>,
    invoice: &Invoice,
) -> ActionPerformed {
    let action = ActionPerformed::new(actor, name, "invoice", invoice.id())
        .after(invoice_json(invoice))
        .personal_fields(PERSONAL_FIELDS);
    match before {
        Some(before) => action.before(before),
        None => action,
    }
}

pub async fn record_reply(
    deps: &IssuingDeps,
    actor: &Actor,
    action_name: &str,
    mut invoice: Invoice,
    reply: SefazReply,
    step: SefazStep,
) -> Result<Invoice, UseCaseError> {
    let previous = invoice.status();
    let before = invoice_json(&invoice);
    invoice.record_answer(SefazAnswer {
        step,
        result: reply.result,
        code: reply.code,
        message: reply.message,
        reference: reply.reference,
        answered_at: reply.answered_at,
    })?;
    let mut files = Vec::new();
    if let (IssueStatus::Authorized, Some(xml)) = (reply.result, reply.authorized_xml) {
        match deps.gateway.danfe(&xml).await {
            Ok(pdf) => files.push(NewFile {
                kind: FileKind::Danfe,
                bytes: pdf,
            }),
            Err(error) => tracing::warn!(
                invoice_id = %invoice.id(),
                error = %error,
                "the DANFE could not be rendered"
            ),
        }
        files.push(NewFile {
            kind: FileKind::AuthorizedXml,
            bytes: xml.into_bytes(),
        });
    }
    let action = action(actor, action_name, Some(before), &invoice);
    deps.invoices
        .save(&invoice, previous, &files, &action)
        .await?;
    Ok(invoice)
}

pub async fn transmit(
    deps: &IssuingDeps,
    actor: &Actor,
    action_name: &str,
    invoice: Invoice,
    certificate: &CertificateSecret,
    signed_xml: &str,
) -> Result<Invoice, UseCaseError> {
    let environment = invoice
        .issue()
        .map(|issue| issue.environment)
        .unwrap_or(NfeEnvironment::Homologation);
    match deps
        .gateway
        .transmit(certificate, environment, signed_xml)
        .await
    {
        Ok(reply) => {
            record_reply(
                deps,
                actor,
                action_name,
                invoice,
                reply,
                SefazStep::Transmission,
            )
            .await
        }
        Err(error) => {
            tracing::warn!(
                invoice_id = %invoice.id(),
                error = %error,
                "SEFAZ did not answer the transmission; the note stays processing"
            );
            Ok(invoice)
        }
    }
}

/// Signs and sends a `processing` note. The sale is claimed at the version the note was built from
/// just before: a split that didn't see the note then loses to it, and a sale already changed
/// leaves the note `rejected` here, unsent, to be sent again with its own number (ADR 0037 D11).
/// Both saves are refused when the note is no longer as read here, and nothing is sent: the check
/// and a stalled sender may hold the same note.
pub async fn sign_and_send(
    deps: &IssuingDeps,
    actor: &Actor,
    action_name: &str,
    read: Invoice,
    sale: ReadSale,
    profile: &FiscalProfile,
    document: &NfeDocument,
) -> Result<Invoice, UseCaseError> {
    let certificate = certificate(deps, profile).await?;
    let signed = deps
        .gateway
        .sign(&certificate, document.environment, document)
        .await?;
    let claimed = deps
        .finance
        .claim_sale(read.company_id(), sale.id, sale.version)
        .await?;
    let mut invoice = read.clone();
    let mut files = Vec::new();
    if claimed {
        invoice.sign(signed.access_key)?;
        files.push(NewFile {
            kind: FileKind::SignedXml,
            bytes: signed.xml.clone().into_bytes(),
        });
    } else {
        invoice.record_answer(SefazAnswer {
            step: SefazStep::Transmission,
            result: IssueStatus::Rejected,
            code: "sale_changed".to_string(),
            message: SALE_CHANGED_UNSENT.to_string(),
            reference: None,
            answered_at: Utc::now(),
        })?;
    }
    let action = action(actor, action_name, Some(invoice_json(&read)), &invoice);
    deps.invoices
        .save_unsent(&read, &invoice, &files, &action)
        .await?;
    if !claimed {
        return Ok(invoice);
    }
    transmit(deps, actor, action_name, invoice, &certificate, &signed.xml).await
}

pub async fn detached<T>(
    work: impl Future<Output = Result<T, UseCaseError>> + Send + 'static,
) -> Result<T, UseCaseError>
where
    T: Send + 'static,
{
    tokio::spawn(work.in_current_span())
        .await
        .map_err(|error| UseCaseError::Repository(RepositoryError::Unexpected(Box::new(error))))?
}

pub async fn sign_and_send_detached(
    deps: &Arc<IssuingDeps>,
    actor: &Actor,
    action_name: &'static str,
    invoice: Invoice,
    sale: ReadSale,
    profile: FiscalProfile,
    document: NfeDocument,
) -> Result<Invoice, UseCaseError> {
    let (deps, actor) = (Arc::clone(deps), actor.clone());
    detached(async move {
        sign_and_send(
            &deps,
            &actor,
            action_name,
            invoice,
            sale,
            &profile,
            &document,
        )
        .await
    })
    .await
}

pub fn registered_action(actor: &Actor, name: &str, invoice: &Invoice) -> ActionPerformed {
    action(actor, name, None, invoice)
}

pub fn changed_action(
    actor: &Actor,
    name: &str,
    before: serde_json::Value,
    invoice: &Invoice,
) -> ActionPerformed {
    action(actor, name, Some(before), invoice)
}

pub const PREVIEW_CHANGED: &str = "A nota mudou depois da prévia. Gere uma nova prévia.";

fn address_json(address: &Address) -> Value {
    json!({
        "street": address.street(),
        "number": address.number(),
        "complement": address.complement(),
        "district": address.district(),
        "city": address.city(),
        "city_code": address.city_code(),
        "state": address.state(),
        "zip": address.zip(),
    })
}

fn registration_json(registration: Option<&StateRegistration>) -> Value {
    match registration {
        Some(StateRegistration::Numeric(digits)) => json!(digits),
        Some(StateRegistration::Exempt) => json!("ISENTO"),
        None => Value::Null,
    }
}

fn freight_mode(mode: FreightMode) -> &'static str {
    match mode {
        FreightMode::ByIssuer => "by_issuer",
        FreightMode::ByRecipient => "by_recipient",
        FreightMode::NoFreight => "no_freight",
    }
}

pub fn preview_document(document: &NfeDocument) -> Value {
    let emitter = &document.emitter;
    let recipient = &document.recipient;
    json!({
        "environment": document.environment.as_str(),
        "series": document.series,
        "nature": document.nature,
        "destination": document.destination.as_str(),
        "emitter": {
            "document": emitter.document.as_str(),
            "legal_name": emitter.legal_name,
            "trade_name": emitter.trade_name,
            "state_registration": emitter.state_registration,
            "tax_regime": emitter.tax_regime.as_str(),
            "address": address_json(&emitter.address),
        },
        "recipient": {
            "document": recipient.party.document.as_str(),
            "name": recipient.party.name,
            "state_registration": registration_json(recipient.party.state_registration.as_ref()),
            "registration_indicator": recipient.registration_indicator,
            "address": address_json(&recipient.party.address),
        },
        "items": document.items.iter().map(|item| json!({
            "product_code": item.product_code,
            "description": item.description,
            "ncm": item.ncm,
            "unit": item.unit,
            "cfop": item.cfop,
            "quantity_grams": item.quantity_grams,
            "unit_price": item.unit_price,
            "unit_price_decimal": item.unit_price_decimal,
            "value": item.value,
            "taxes": item.taxes,
        })).collect::<Vec<_>>(),
        "transport": {
            "mode": freight_mode(document.transport.mode),
            "carrier": document.transport.carrier.as_ref().map(|carrier| json!({
                "document": carrier.document.as_str(),
                "name": carrier.name,
                "state_registration": registration_json(carrier.state_registration.as_ref()),
                "address": carrier.address.as_ref().map(address_json),
            })),
            "vehicles": document.transport.vehicles.iter().map(|vehicle| json!({
                "role": vehicle.role.as_str(),
                "plate": vehicle.plate,
                "uf": vehicle.uf.as_ref().map(VehicleUf::as_str),
            })).collect::<Vec<_>>(),
        },
        "payment_means": document.payment_means.as_str(),
        "installments": document.installments.iter().map(|installment| json!({
            "number": installment.number,
            "due_on": installment.due_on,
            "amount": installment.amount,
        })).collect::<Vec<_>>(),
        "total": document.total,
        "additional_info": document.additional_info,
    })
}

fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let fields: Vec<String> = keys
                .into_iter()
                .map(|key| format!("{}:{}", Value::String(key.clone()), canonical(&map[key])))
                .collect();
            format!("{{{}}}", fields.join(","))
        }
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", items.join(","))
        }
        scalar => scalar.to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewOperation {
    Issue,
    Retry,
}

impl PreviewOperation {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Issue => "issue",
            Self::Retry => "retry",
        }
    }
}

pub struct Fingerprinted<'a> {
    pub company_id: Uuid,
    pub operation: PreviewOperation,
    pub sale_id: Uuid,
    pub invoice_id: Option<Uuid>,
    pub tax_rule_id: Uuid,
    pub document: &'a Value,
}

pub fn fingerprint(input: Fingerprinted<'_>) -> String {
    hash_of(&json!({
        "company_id": input.company_id,
        "operation": input.operation.as_str(),
        "sale_id": input.sale_id,
        "invoice_id": input.invoice_id,
        "tax_rule_id": input.tax_rule_id,
        "document": input.document,
    }))
}

pub fn hash_of(value: &Value) -> String {
    Sha256::digest(canonical(value).as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn read_fingerprint(value: Option<String>) -> Result<Option<String>, UseCaseError> {
    match value {
        None => Ok(None),
        Some(hash)
            if hash.len() == 64
                && hash
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) =>
        {
            Ok(Some(hash))
        }
        Some(_) => Err(UseCaseError::Domain(DomainError::Invalid {
            field: "document_sha256",
            message: "Informe o document_sha256 da prévia da nota (64 caracteres hexadecimais)."
                .to_string(),
        })),
    }
}

pub fn same_as_preview(
    expected: Option<&str>,
    input: Fingerprinted<'_>,
) -> Result<(), UseCaseError> {
    match expected {
        Some(expected) if fingerprint(input) != expected => Err(UseCaseError::Conflict {
            code: "invoice_preview_changed",
            message: PREVIEW_CHANGED.to_string(),
        }),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use tokio::sync::Notify;

    use super::*;

    #[tokio::test]
    async fn the_detached_work_hands_back_its_value_and_its_error_unchanged() {
        let value = detached(async { Ok(7) }).await;
        let error = detached::<()>(async { Err(UseCaseError::NotFound("invoice")) }).await;

        assert_eq!(value.unwrap(), 7);
        assert!(matches!(error, Err(UseCaseError::NotFound("invoice"))));
    }

    #[tokio::test]
    async fn a_panic_in_the_detached_work_is_an_unexpected_error_and_not_a_crash() {
        let result = detached::<()>(async {
            if std::hint::black_box(true) {
                panic!("the work stopped");
            }
            Ok(())
        })
        .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Repository(RepositoryError::Unexpected(_)))
        ));
    }

    #[tokio::test]
    async fn the_detached_work_finishes_after_the_side_waiting_for_it_is_dropped() {
        let gate = Arc::new(Notify::new());
        let finished = Arc::new(AtomicBool::new(false));
        let (opened, done) = (gate.clone(), finished.clone());
        let waiting = tokio::spawn(detached(async move {
            opened.notified().await;
            done.store(true, Ordering::SeqCst);
            Ok(())
        }));
        tokio::task::yield_now().await;
        waiting.abort();
        assert!(waiting.await.unwrap_err().is_cancelled());

        gate.notify_one();
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }

        assert!(finished.load(Ordering::SeqCst));
    }
}
