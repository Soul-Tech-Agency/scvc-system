use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::Document;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use tracing::Instrument;
use uuid::Uuid;
use zeroize::Zeroizing;

use super::{PERSONAL_FIELDS, invoice_json};
use crate::application::gateways::certificate_cipher::{CertificateCipher, SecretField};
use crate::application::gateways::nfe_gateway::{
    FreightMode, NfeCarrier, NfeDocument, NfeEmitter, NfeGateway, NfeInstallment, NfeItem,
    NfeParty, NfeRecipient, NfeTransport, SefazReply,
};
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::finance_directory::{FinanceDirectory, FreightTerms, SaleInfo};
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::product_catalog::ProductCatalog;
use crate::application::ports::ticket_directory::TicketDirectory;
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::repositories::traits::fiscal_profile_repository::FiscalProfileRepository;
use crate::application::repositories::traits::invoice_repository::{
    ACTIVE_SALE_CONFLICT, InvoiceRepository, NewFile,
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
use crate::enterprise::entities::tax_rule::{TaxRule, missing_rule};
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::invoice::{
    FileKind, InvoiceOperation, IssueStatus, SefazStep,
};
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::sealed_secret::CertificateSecret;
use crate::enterprise::value_objects::state_registration::StateRegistration;
use crate::enterprise::value_objects::unit_price::price_per_kilogram;

pub const HOMOLOGATION_RECIPIENT: &str =
    "NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL";

const ALREADY_INVOICED: &str = "Esta venda já tem uma nota emitida em processamento ou autorizada.";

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
    pub recipient_document: Document,
    pub rule: TaxRule,
    pub document: NfeDocument,
}

fn recipient_incomplete(missing: &str) -> UseCaseError {
    rule(
        "recipient_incomplete",
        &format!(
            "O cadastro do cliente está incompleto: {missing}. Complete-o antes de emitir a nota."
        ),
    )
}

pub fn sale_conflict(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(name) if name == ACTIVE_SALE_CONFLICT => {
            rule("sale_already_invoiced", ALREADY_INVOICED)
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

pub struct PrepareInput {
    pub profile: FiscalProfile,
    pub sale: SaleInfo,
    pub number: i64,
    pub environment: NfeEnvironment,
    pub additional_info: Option<String>,
    pub stored_rule: Option<Uuid>,
    pub now: DateTime<Utc>,
}

pub async fn prepare(
    deps: &IssuingDeps,
    actor: &Actor,
    input: PrepareInput,
) -> Result<Prepared, UseCaseError> {
    let company_id = actor.company_id();
    let PrepareInput {
        profile,
        sale,
        number,
        environment,
        additional_info,
        stored_rule,
        now,
    } = input;
    let issuer_document = company_document(deps.companies.as_ref(), company_id).await?;

    let buyer_id = sale
        .buyer_id
        .ok_or_else(|| recipient_incomplete("a venda não tem comprador"))?;
    let buyer = partners(deps.partners.as_ref(), company_id, vec![buyer_id])
        .await?
        .remove(&buyer_id)
        .ok_or_else(|| recipient_incomplete("o comprador não foi encontrado"))?;
    let buyer_address = buyer
        .address
        .clone()
        .ok_or_else(|| recipient_incomplete("falta o endereço"))?;
    let registration = StateRegistration::read(buyer.state_registration.as_deref())
        .map_err(|_| recipient_incomplete("a inscrição estadual não é numérica nem ISENTO"))?;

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
    let chosen = match stored_rule {
        Some(rule_id) => deps
            .tax_rules
            .find_many(company_id, &[rule_id])
            .await?
            .into_iter()
            .next()
            .ok_or(UseCaseError::NotFound("tax_rule"))?,
        None => {
            ensure_defaults(deps.tax_profiles.as_ref(), actor).await?;
            let tax_profile = match deps.partner_tax_profiles.find(company_id, buyer_id).await? {
                Some(set) => deps
                    .tax_profiles
                    .find_by_id(company_id, set.profile_id())
                    .await?
                    .ok_or(UseCaseError::NotFound("tax_profile"))?,
                None => {
                    let key = derived_key(&buyer).ok_or_else(|| {
                        recipient_incomplete("a inscrição estadual não é numérica nem ISENTO")
                    })?;
                    deps.tax_profiles
                        .system(company_id, key)
                        .await?
                        .ok_or(UseCaseError::NotFound("tax_profile"))?
                }
            };
            let rules = deps
                .tax_rules
                .of_scope(
                    company_id,
                    FiscalOperation::Sale,
                    tax_profile.id(),
                    destination,
                )
                .await?;
            TaxRule::choose(&rules, tax.ncm()).cloned().ok_or_else(|| {
                missing_rule(FiscalOperation::Sale, tax_profile.name(), destination)
            })?
        }
    };

    let transport = match &sale.freight {
        None => NfeTransport {
            mode: FreightMode::NoFreight,
            carrier: None,
            plates: Vec::new(),
        },
        Some(freight) => {
            let carrier = partners(deps.partners.as_ref(), company_id, vec![freight.carrier_id])
                .await?
                .remove(&freight.carrier_id)
                .map(|carrier| NfeCarrier {
                    document: carrier.document,
                    name: carrier.name,
                    state_registration: StateRegistration::read(
                        carrier.state_registration.as_deref(),
                    )
                    .ok()
                    .flatten(),
                    address: carrier.address,
                });
            let plates = match sale.ticket_id {
                Some(ticket_id) => deps
                    .tickets
                    .find(company_id, &[ticket_id])
                    .await?
                    .into_iter()
                    .next()
                    .map(|ticket| ticket.plates)
                    .unwrap_or_default(),
                None => Vec::new(),
            };
            NfeTransport {
                mode: match freight.terms {
                    FreightTerms::Cif => FreightMode::ByIssuer,
                    FreightTerms::Fob => FreightMode::ByRecipient,
                },
                carrier,
                plates,
            }
        }
    };

    let recipient_name = match environment {
        NfeEnvironment::Homologation => HOMOLOGATION_RECIPIENT.to_string(),
        NfeEnvironment::Production => buyer.name.clone(),
    };
    let additional_info = [chosen.additional_info(), additional_info.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    let document = NfeDocument {
        environment,
        series: profile.series(),
        number,
        issued_at: now,
        nature: chosen.nature().to_string(),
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
                document: buyer.document.clone(),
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
                cfop: chosen.cfop().as_str().to_string(),
                quantity_grams: item.quantity,
                unit_price: price_per_kilogram(item.price_per_sack),
                value: item.value,
                taxes: chosen.taxes().clone(),
            })
            .collect(),
        transport,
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
        recipient_document: buyer.document,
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

pub async fn sign_and_send(
    deps: &IssuingDeps,
    actor: &Actor,
    action_name: &str,
    mut invoice: Invoice,
    profile: &FiscalProfile,
    document: &NfeDocument,
) -> Result<Invoice, UseCaseError> {
    let certificate = certificate(deps, profile).await?;
    let signed = deps
        .gateway
        .sign(&certificate, document.environment, document)
        .await?;
    let previous = invoice.status();
    let before = invoice_json(&invoice);
    invoice.sign(signed.access_key)?;
    let action = action(actor, action_name, Some(before), &invoice);
    deps.invoices
        .save(
            &invoice,
            previous,
            &[NewFile {
                kind: FileKind::SignedXml,
                bytes: signed.xml.clone().into_bytes(),
            }],
            &action,
        )
        .await?;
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
    profile: FiscalProfile,
    document: NfeDocument,
) -> Result<Invoice, UseCaseError> {
    let (deps, actor) = (Arc::clone(deps), actor.clone());
    detached(async move {
        sign_and_send(&deps, &actor, action_name, invoice, &profile, &document).await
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
