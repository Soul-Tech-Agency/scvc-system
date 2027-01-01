use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::{Attempt, Outcome, RequestKey, once};
use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{CONTRACT_ADVANCE_ACTIVE, ask_above_contract, require_person, unavailable};
use crate::application::repositories::traits::contract_repository::ContractAdvanceLine;
use crate::application::repositories::traits::transaction_repository::AdvanceSearch;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::transaction::transaction_json;
use crate::application::usecases::{
    LabelIds, Labels, Ports, Repositories, attempt_of, load_labels, page, period_lock,
    record_removed, refuse_hidden_pay, rule,
};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_advance::{ContractAdvance, advance_direction};
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::contract_kind::ContractKind;

fn not_linkable(kind: ContractKind) -> UseCaseError {
    let moved = match kind {
        ContractKind::Purchase => "saiu",
        ContractKind::Sale => "entrou",
    };
    rule(
        "transaction_not_linkable",
        &format!(
            "Este lançamento não pode ser ligado. Só vale dinheiro que {moved}, em banco ou caixa, digitado à mão e que ainda não está ligado a um contrato."
        ),
    )
}

/// The cents of a typed value, "20.000,00" or "20000"; `None` for any other text.
fn typed_cents(text: &str) -> Option<i64> {
    let text: String = text
        .trim()
        .trim_start_matches("R$")
        .chars()
        .filter(|character| !matches!(character, '.' | ' '))
        .collect();
    let (reais, cents) = text.split_once(',').unwrap_or((text.as_str(), ""));
    let digits = |part: &str| part.chars().all(|character| character.is_ascii_digit());
    if reais.is_empty() || cents.len() > 2 || !digits(reais) || !digits(cents) {
        return None;
    }
    format!("{reais}{cents:0<2}").parse().ok()
}

async fn contract_of(
    repositories: &Repositories,
    actor: &Actor,
    id: Uuid,
) -> Result<Contract, UseCaseError> {
    repositories
        .contracts
        .find(actor.company_id(), id)
        .await?
        .ok_or(UseCaseError::NotFound("contract"))
}

pub struct ListLinkableEntriesRequest {
    pub contract_id: Uuid,
    pub search: Option<String>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListLinkableEntriesResponse {
    pub data: Vec<Transaction>,
    pub meta: PageMeta,
    pub labels: Labels,
}

/// The entries a person may say were an advance on this contract. None shows a person's pay.
pub struct ListLinkableEntriesUseCase {
    repositories: Repositories,
    ports: Ports,
    active: bool,
}

impl ListLinkableEntriesUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            active: CONTRACT_ADVANCE_ACTIVE,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListLinkableEntriesRequest,
    ) -> Result<ListLinkableEntriesResponse, UseCaseError> {
        require_person(actor, "settlement:create")?;
        actor.require("transaction:read")?;
        if !self.active {
            return Err(unavailable());
        }
        let page = page(request.page, request.per_page)?;
        let contract = contract_of(&self.repositories, actor, request.contract_id).await?;
        let found = self
            .repositories
            .transactions
            .linkable_as_advance(
                actor.company_id(),
                &AdvanceSearch {
                    direction: advance_direction(contract.kind()),
                    amount: request.search.as_deref().and_then(typed_cents),
                    text: request.search,
                    id: None,
                },
                &page,
            )
            .await?;
        let mut ids = LabelIds {
            categories: found
                .items
                .iter()
                .filter_map(|entry| entry.origin().category_id())
                .collect(),
            ..LabelIds::default()
        };
        if actor.has("account:read") {
            ids.accounts = found.items.iter().map(Transaction::account_id).collect();
        }
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;
        Ok(ListLinkableEntriesResponse {
            meta: PageMeta::new(&page, found.total),
            data: found.items,
            labels,
        })
    }
}

pub struct LinkAdvanceRequest {
    pub contract_id: Uuid,
    pub transaction_id: Uuid,
    /// The person saw that it passes what the contract is still worth and goes on anyway.
    pub above_contract_confirmed: bool,
    pub retry: Option<RequestKey>,
}

pub struct LinkAdvanceResponse {
    pub data: ContractAdvanceLine,
    /// The advance an earlier request with the same key saved; this one saved nothing.
    pub replayed: bool,
}

/// An advance that was typed as an ordinary entry before. The entry, the account and the reports
/// stay as they were, so a closed month doesn't refuse it.
pub struct LinkAdvanceUseCase {
    repositories: Repositories,
    active: bool,
}

impl LinkAdvanceUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self {
            repositories,
            active: CONTRACT_ADVANCE_ACTIVE,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: LinkAdvanceRequest,
    ) -> Result<LinkAdvanceResponse, UseCaseError> {
        let user_id = require_person(actor, "settlement:create")?;
        actor.require("transaction:read")?;
        if !self.active {
            return Err(unavailable());
        }
        let attempt = attempt_of(actor, request.retry.as_ref())?;
        let outcome = once(
            attempt.as_ref(),
            |attempt| self.repositories.write_idempotency.find(attempt),
            self.save(actor, user_id, &request, attempt.as_ref()),
        )
        .await?;
        match outcome {
            Outcome::Saved(data) => Ok(LinkAdvanceResponse {
                data,
                replayed: false,
            }),
            Outcome::Replayed(id) => Ok(LinkAdvanceResponse {
                data: self
                    .repositories
                    .contracts
                    .advance(actor.company_id(), id)
                    .await?
                    .ok_or_else(record_removed)?,
                replayed: true,
            }),
        }
    }

    async fn save(
        &self,
        actor: &Actor,
        user_id: Uuid,
        request: &LinkAdvanceRequest,
        attempt: Option<&Attempt>,
    ) -> Result<ContractAdvanceLine, UseCaseError> {
        let contract = contract_of(&self.repositories, actor, request.contract_id).await?;
        contract.check_open()?;
        let transaction = self
            .entry(actor, contract.kind(), request.transaction_id)
            .await?;
        ask_above_contract(
            &self.repositories,
            &contract,
            transaction.amount(),
            request.above_contract_confirmed,
        )
        .await?;
        let advance = ContractAdvance::link(&contract, &transaction, user_id)?;

        let people = self
            .repositories
            .contracts
            .people(actor.company_id(), &[contract.id()])
            .await?;
        let action = ActionPerformed::new(
            actor,
            "finance.contract_advance.link",
            "contract",
            contract.id(),
        )
        .after(json!({
            "advance_id": advance.id,
            "amount": advance.amount,
            "transaction": transaction_json(&transaction),
        }))
        .personal_fields(["/transaction/description"])
        .read_permission("title:read")
        .subject_ids(people);
        let mut changes = Changes::audited(action);
        changes.idempotency = attempt.map(|attempt| (attempt.clone(), advance.id));
        changes.contract_advances.push(Stored::New(advance.clone()));
        changes.linked_entry = Some(transaction.clone());
        changes.touched_contracts.push(contract);
        period_lock::commit(&self.repositories, changes).await?;
        Ok(ContractAdvanceLine {
            advance,
            paid_on: transaction.occurred_on(),
            account_id: transaction.account_id(),
            moves: Vec::new(),
        })
    }

    async fn entry(
        &self,
        actor: &Actor,
        kind: ContractKind,
        id: Uuid,
    ) -> Result<Transaction, UseCaseError> {
        let company_id = actor.company_id();
        refuse_hidden_pay(&self.repositories, actor, id, "transaction").await?;
        let found = self
            .repositories
            .transactions
            .linkable_as_advance(
                company_id,
                &AdvanceSearch {
                    direction: advance_direction(kind),
                    amount: None,
                    text: None,
                    id: Some(id),
                },
                &PageRequest::new(Some(1), Some(1))?,
            )
            .await?;
        if let Some(entry) = found.items.into_iter().next() {
            if entry.planting_id().is_some() {
                return Err(rule(
                    "transaction_not_linkable",
                    "Este lançamento é de um talhão, e adiantamento de contrato não entra no custo de um talhão. Tire o talhão dele em Lançamentos e ligue de novo.",
                ));
            }
            return Ok(entry);
        }
        match self.repositories.transactions.find(company_id, id).await? {
            Some(_) => Err(not_linkable(kind)),
            None => Err(UseCaseError::NotFound("transaction")),
        }
    }
}

#[cfg(test)]
impl ListLinkableEntriesUseCase {
    /// Lets the tests list while a release has the advances off.
    pub fn allowing_advances(mut self) -> Self {
        self.active = true;
        self
    }
}

#[cfg(test)]
impl LinkAdvanceUseCase {
    /// Lets the tests link an entry while a release has the advances off.
    pub fn allowing_advances(mut self) -> Self {
        self.active = true;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::typed_cents;

    #[test]
    fn a_typed_value_is_read_in_cents_and_a_text_is_not() {
        for (text, cents) in [
            ("20.000,00", Some(2_000_000)),
            ("20000", Some(2_000_000)),
            ("R$ 1.234,5", Some(123_450)),
            ("Pix 20", None),
            ("1,234", None),
            ("", None),
            (",50", None),
            ("99999999999999999999", None),
        ] {
            assert_eq!(typed_cents(text), cents, "{text}");
        }
    }
}
