//! `GET /attach-targets`: one read of the targets of an attach link (ADR 0023 Decision 3).
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::Repositories;
use super::document::{hidden_partners, may_attach, sees_payroll};
use super::invalid;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::document_repository::TargetInfo;
use crate::enterprise::entities::contract_attachment::{
    LIMIT as CONTRACT_LIMIT, limit_reached as contract_limit_reached,
};
use crate::enterprise::entities::document::{LinkTarget, limit_reached, settlement_reversed};
use crate::enterprise::value_objects::doc_type::{DocType, TargetKind};

pub const MAX_IDS: usize = 50;

const TITLE_TYPES: [DocType; 6] = [
    DocType::NotaFiscal,
    DocType::Boleto,
    DocType::Cupom,
    DocType::Contrato,
    DocType::Pedido,
    DocType::Outro,
];
const SETTLEMENT_TYPES: [DocType; 3] = [DocType::Comprovante, DocType::Recibo, DocType::Outro];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachKind {
    Title,
    Settlement,
    Contract,
}

impl AttachKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Settlement => "settlement",
            Self::Contract => "contract",
        }
    }

    /// The 403 text of ADR 0023 D2, the same one the screens show; it names the kind, never a target.
    fn forbidden_message(self) -> &'static str {
        match self {
            Self::Title => "Você não tem permissão para anexar arquivos nesta conta.",
            Self::Settlement => "Você não tem permissão para anexar arquivos nesta baixa.",
            Self::Contract => "Você não tem permissão para anexar arquivos neste contrato.",
        }
    }

    fn page_name(self) -> &'static str {
        match self {
            Self::Title => "conta",
            Self::Settlement => "baixa",
            Self::Contract => "contrato",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachTargetsRequest {
    pub kind: AttachKind,
    pub ids: Vec<Uuid>,
    pub doc_type: Option<DocType>,
}

impl AttachTargetsRequest {
    /// The 422 checks, before any right is checked or target read.
    pub fn parse(
        target: Option<&str>,
        ids: Option<&str>,
        doc_type: Option<&str>,
    ) -> Result<Self, UseCaseError> {
        let kind = match target {
            Some("title") => AttachKind::Title,
            Some("settlement") => AttachKind::Settlement,
            Some("contract") => AttachKind::Contract,
            _ => {
                return Err(invalid(
                    "target",
                    "Destino inválido: use title, settlement ou contract.",
                ));
            }
        };
        let raw = ids
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| invalid("ids", "Informe ao menos um destino."))?;
        let mut seen = HashSet::new();
        let mut parsed = Vec::new();
        for part in raw.split(',') {
            let id = Uuid::parse_str(part.trim())
                .map_err(|_| invalid("ids", "Identificador de destino inválido."))?;
            if seen.insert(id) {
                parsed.push(id);
            }
        }
        if parsed.len() > MAX_IDS {
            return Err(invalid("ids", "No máximo 50 destinos por vez."));
        }
        if kind == AttachKind::Contract && parsed.len() != 1 {
            return Err(invalid("ids", "Informe um único contrato."));
        }
        let doc_type = match doc_type {
            None => None,
            Some(_) if kind == AttachKind::Contract => {
                return Err(invalid("type", "Contrato não leva tipo de documento."));
            }
            Some(text) => Some(
                DocType::from_text(text)
                    .ok_or_else(|| invalid("type", "Tipo de documento inválido."))?,
            ),
        };
        Ok(Self {
            kind,
            ids: parsed,
            doc_type,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetState {
    Ok,
    NotFound,
    Reversed,
    Full,
}

impl TargetState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::NotFound => "not_found",
            Self::Reversed => "reversed",
            Self::Full => "full",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetLabelData {
    Title {
        kind: String,
        description: String,
        partner_id: Option<Uuid>,
        partner_name: Option<String>,
    },
    Settlement {
        net: i64,
        settled_on: NaiveDate,
        installment_number: i16,
        title_id: Uuid,
        title_kind: String,
        title_description: String,
        partner_id: Option<Uuid>,
        partner_name: Option<String>,
    },
    Contract {
        kind: String,
        number: Option<String>,
        status: &'static str,
        partner_id: Option<Uuid>,
        partner_name: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachTarget {
    pub id: Uuid,
    pub state: TargetState,
    pub message: Option<String>,
    pub offset: Option<bool>,
    pub documents_count: Option<i64>,
    pub partner_ids: Vec<Uuid>,
    pub label: Option<TargetLabelData>,
}

impl AttachTarget {
    fn not_found(id: Uuid) -> Self {
        Self {
            id,
            state: TargetState::NotFound,
            message: None,
            offset: None,
            documents_count: None,
            partner_ids: Vec::new(),
            label: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachTargets {
    pub kind: AttachKind,
    pub types: Vec<DocType>,
    pub attach_url: Option<String>,
    pub targets: Vec<AttachTarget>,
}

pub struct ListAttachTargetsUseCase {
    repositories: Repositories,
    partners: Arc<dyn PartnerDirectory>,
    app_url: Option<String>,
}

impl ListAttachTargetsUseCase {
    pub fn new(
        repositories: Repositories,
        partners: Arc<dyn PartnerDirectory>,
        app_url: Option<String>,
    ) -> Self {
        Self {
            repositories,
            partners,
            app_url: app_url.map(|url| url.trim_end_matches('/').to_string()),
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AttachTargetsRequest,
    ) -> Result<AttachTargets, UseCaseError> {
        require_right(actor, request.kind)?;
        let company_id = actor.company_id();
        let mut targets = match request.kind {
            AttachKind::Contract => self.contract(actor, request.ids[0]).await?,
            kind => self.links(actor, kind, &request.ids).await?,
        };
        self.fill_partner_names(company_id, &request, &mut targets)
            .await?;
        let all_ok = targets.iter().all(|entry| entry.0.state == TargetState::Ok);
        let types = accepted_types(request.kind, &targets);
        let attach_url = (all_ok)
            .then(|| self.attach_url(company_id, &request, &types))
            .flatten();
        Ok(AttachTargets {
            kind: request.kind,
            types,
            attach_url,
            targets: targets.into_iter().map(|entry| entry.0).collect(),
        })
    }

    async fn links(
        &self,
        actor: &Actor,
        kind: AttachKind,
        ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError> {
        let company_id = actor.company_id();
        let links: Vec<LinkTarget> = ids
            .iter()
            .map(|id| match kind {
                AttachKind::Settlement => LinkTarget::Settlement(*id),
                _ => LinkTarget::Title(*id),
            })
            .collect();
        let documents = &self.repositories.documents;
        let infos = documents.targets(company_id, &links).await?;
        let labels = documents.target_labels(company_id, &links).await?;
        let payroll_ok = sees_payroll(actor);
        let hidden_partners = hidden_partners(self.partners.as_ref(), actor).await?;
        let title_ids: Vec<Uuid> = infos.iter().filter_map(|info| info.title_id).collect();
        let restricted: HashMap<Uuid, bool> = if !payroll_ok {
            documents
                .title_documents(company_id, &title_ids, &hidden_partners, payroll_ok)
                .await?
                .into_iter()
                .map(|(id, found)| (id, found.restricted))
                .collect()
        } else {
            HashMap::new()
        };
        Ok(links
            .iter()
            .map(|link| {
                let id = link.id();
                let info = infos.iter().find(|info| info.target == *link);
                let label = labels.iter().find(|label| label.target == *link);
                match (info, label) {
                    (Some(info), Some(label)) if !(info.payroll && !payroll_ok) => {
                        let hidden = info
                            .title_id
                            .and_then(|title_id| restricted.get(&title_id).copied())
                            .unwrap_or(false);
                        entry_of(kind, info, label, hidden)
                    }
                    _ => (AttachTarget::not_found(id), None),
                }
            })
            .collect())
    }

    async fn contract(&self, actor: &Actor, id: Uuid) -> Result<Vec<Entry>, UseCaseError> {
        let company_id = actor.company_id();
        let contract = self
            .repositories
            .contracts
            .find_many(company_id, &[id])
            .await?
            .into_iter()
            .find(|contract| contract.deleted_at().is_none());
        let Some(contract) = contract else {
            return Ok(vec![(AttachTarget::not_found(id), None)]);
        };
        let kept = self
            .repositories
            .contract_attachments
            .of_contracts(company_id, &[id])
            .await?
            .iter()
            .filter(|attachment| !attachment.is_removed())
            .count() as i64;
        let full = kept >= CONTRACT_LIMIT as i64;
        let mut partner_ids = vec![contract.partner_id()];
        partner_ids.extend_from_slice(contract.additional_buyer_ids());
        let mut seen = HashSet::new();
        partner_ids.retain(|partner| seen.insert(*partner));
        let target = AttachTarget {
            id,
            state: if full {
                TargetState::Full
            } else {
                TargetState::Ok
            },
            message: full.then(contract_limit_message),
            offset: None,
            documents_count: Some(kept),
            partner_ids,
            label: Some(TargetLabelData::Contract {
                kind: contract.kind().as_str().to_string(),
                number: contract.number().map(|number| number.as_str().to_string()),
                status: if contract.closed_at().is_some() {
                    "closed"
                } else {
                    "open"
                },
                partner_id: None,
                partner_name: None,
            }),
        };
        Ok(vec![(target, Some(contract.partner_id()))])
    }

    async fn fill_partner_names(
        &self,
        company_id: Uuid,
        request: &AttachTargetsRequest,
        entries: &mut [Entry],
    ) -> Result<(), UseCaseError> {
        let ids: Vec<Uuid> = entries
            .iter()
            .filter_map(|entry| entry.1)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if ids.is_empty() || request.ids.is_empty() {
            return Ok(());
        }
        let names = self.partners.names(company_id, &ids).await?;
        for (target, partner) in entries.iter_mut() {
            let named = partner.and_then(|id| names.get(&id).map(|name| (id, name.clone())));
            match &mut target.label {
                Some(TargetLabelData::Title {
                    partner_id,
                    partner_name,
                    ..
                })
                | Some(TargetLabelData::Settlement {
                    partner_id,
                    partner_name,
                    ..
                })
                | Some(TargetLabelData::Contract {
                    partner_id,
                    partner_name,
                    ..
                }) => (*partner_id, *partner_name) = named.unzip(),
                None => {}
            }
        }
        Ok(())
    }

    fn attach_url(
        &self,
        company_id: Uuid,
        request: &AttachTargetsRequest,
        types: &[DocType],
    ) -> Option<String> {
        let base = self.app_url.as_ref()?;
        let ids: Vec<String> = request.ids.iter().map(Uuid::to_string).collect();
        let mut url = format!(
            "{base}/anexar?empresa={company_id}&alvo={}&ids={}",
            request.kind.page_name(),
            ids.join(",")
        );
        if let Some(doc_type) = request.doc_type.filter(|doc_type| types.contains(doc_type)) {
            url.push_str("&tipo=");
            url.push_str(doc_type.as_str());
        }
        Some(url)
    }
}

type Entry = (AttachTarget, Option<Uuid>);

fn contract_limit_message() -> String {
    domain_message(contract_limit_reached())
}

fn domain_message(error: shared_kernel::DomainError) -> String {
    match error {
        shared_kernel::DomainError::Rule { message, .. }
        | shared_kernel::DomainError::Invalid { message, .. } => message,
    }
}

/// The attach right of the kind, checked before any target is looked up (so ids cannot be
/// probed): Decision 8 of ADR 0016 for titles and settlements, `contract:update` for contracts.
fn require_right(actor: &Actor, kind: AttachKind) -> Result<(), UseCaseError> {
    let (allowed, permission) = match kind {
        AttachKind::Title => (may_attach(actor, TargetKind::Title), "title:update"),
        AttachKind::Settlement => (
            may_attach(actor, TargetKind::Settlement),
            "settlement:create",
        ),
        AttachKind::Contract => (actor.has("contract:update"), "contract:update"),
    };
    if allowed {
        Ok(())
    } else {
        Err(UseCaseError::ForbiddenBecause {
            permission,
            message: kind.forbidden_message().to_string(),
        })
    }
}

fn entry_of(
    kind: AttachKind,
    info: &TargetInfo,
    label: &crate::application::repositories::traits::document_repository::TargetLabel,
    count_hidden: bool,
) -> Entry {
    let (state, message) = if info.settlement_reversed {
        (
            TargetState::Reversed,
            Some(domain_message(settlement_reversed())),
        )
    } else if info.is_full(false) {
        (TargetState::Full, Some(domain_message(limit_reached())))
    } else {
        (TargetState::Ok, None)
    };
    let data = match (&label.settlement, info.title_id, kind) {
        (Some(settlement), Some(title_id), AttachKind::Settlement) => TargetLabelData::Settlement {
            net: settlement.net,
            settled_on: settlement.settled_on,
            installment_number: settlement.installment_number,
            title_id,
            title_kind: label.title_kind.clone(),
            title_description: label.title_description.clone(),
            partner_id: None,
            partner_name: None,
        },
        _ => TargetLabelData::Title {
            kind: label.title_kind.clone(),
            description: label.title_description.clone(),
            partner_id: None,
            partner_name: None,
        },
    };
    let target = AttachTarget {
        id: info.target.id(),
        state,
        message,
        offset: (kind == AttachKind::Settlement).then_some(info.settlement_offset),
        documents_count: (!count_hidden).then_some(info.visible_links),
        partner_ids: info.partner_id.into_iter().collect(),
        label: Some(data),
    };
    (target, info.partner_id)
}

fn accepted_types(kind: AttachKind, targets: &[Entry]) -> Vec<DocType> {
    let accepting = targets
        .iter()
        .filter(|entry| entry.0.state == TargetState::Ok);
    match kind {
        AttachKind::Contract => Vec::new(),
        AttachKind::Title => TITLE_TYPES.to_vec(),
        AttachKind::Settlement => {
            let offset = accepting.clone().any(|entry| entry.0.offset == Some(true));
            SETTLEMENT_TYPES
                .into_iter()
                .filter(|doc_type| !(offset && doc_type.is_payment_proof()))
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(offset: bool, state: TargetState) -> Entry {
        (
            AttachTarget {
                state,
                offset: Some(offset),
                ..AttachTarget::not_found(Uuid::now_v7())
            },
            None,
        )
    }

    #[test]
    fn an_offset_settlement_takes_no_payment_proof() {
        let types = accepted_types(
            AttachKind::Settlement,
            &[entry(false, TargetState::Ok), entry(true, TargetState::Ok)],
        );
        assert_eq!(types, vec![DocType::Outro]);
    }

    #[test]
    fn payment_settlements_take_proofs_and_contracts_take_none() {
        let plain = accepted_types(AttachKind::Settlement, &[entry(false, TargetState::Ok)]);
        assert_eq!(
            plain,
            vec![DocType::Comprovante, DocType::Recibo, DocType::Outro]
        );
        assert!(accepted_types(AttachKind::Contract, &[]).is_empty());
    }

    #[test]
    fn the_ids_are_parsed_deduplicated_and_bounded() {
        let id = Uuid::now_v7();
        let other = Uuid::now_v7();
        let request =
            AttachTargetsRequest::parse(Some("title"), Some(&format!("{id},{other},{id}")), None)
                .unwrap();
        assert_eq!(request.ids, vec![id, other]);
        assert!(
            AttachTargetsRequest::parse(Some("contract"), Some(&format!("{id},{other}")), None)
                .is_err()
        );
        assert!(AttachTargetsRequest::parse(Some("title"), Some("x"), None).is_err());
    }
}
