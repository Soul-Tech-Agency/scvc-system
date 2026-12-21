use chrono::Utc;
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::label_ids;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::partner_contract::{READ, UPDATE, find_contract, require_any};
use crate::application::usecases::{Labels, Ports, Repositories, load_labels, rule};
use crate::enterprise::entities::partner_contract::{PartnerContract, closed_rule};
use crate::enterprise::entities::withdrawal::Withdrawal;

const WITHDRAWAL_UPDATE: &str = "withdrawal:update";
const ACTION: &str = "finance.withdrawal.partner_contract_link";

pub struct LinkPartnerContractRequest {
    pub withdrawal_id: Uuid,
    pub partner_contract_id: Uuid,
    pub current_partner_contract_id: Option<Uuid>,
}

pub struct UnlinkPartnerContractRequest {
    pub withdrawal_id: Uuid,
    pub partner_contract_id: Uuid,
}

pub struct PartnerContractLinkResponse {
    pub data: Withdrawal,
    pub labels: Labels,
}

fn stale() -> UseCaseError {
    UseCaseError::Repository(RepositoryError::Conflict("finance.withdrawals".to_string()))
}

fn authorize(actor: &Actor) -> Result<(), UseCaseError> {
    require_any(actor, &[UPDATE, WITHDRAWAL_UPDATE])
}

async fn find_withdrawal(
    repositories: &Repositories,
    actor: &Actor,
    id: Uuid,
) -> Result<Withdrawal, UseCaseError> {
    repositories
        .withdrawals
        .find(actor.company_id(), id)
        .await?
        .ok_or(UseCaseError::NotFound("withdrawal"))
}

async fn respond(
    repositories: &Repositories,
    ports: &Ports,
    actor: &Actor,
    id: Uuid,
) -> Result<PartnerContractLinkResponse, UseCaseError> {
    let data = find_withdrawal(repositories, actor, id).await?;
    let labels = load_labels(
        repositories,
        ports,
        actor.company_id(),
        label_ids(std::iter::once(&data)),
    )
    .await?;
    Ok(PartnerContractLinkResponse { data, labels })
}

/// The audit record of a link change (ADR 0019, Decision 9 and D2-2). The contract's id and number
/// are personal fields read only with `partner_contract:read`: a member who reads the audit
/// without it sees that the link changed, not which contract, and the assistant never sees them.
pub fn link_action(
    actor: &Actor,
    withdrawal: &Withdrawal,
    before: Option<(Uuid, &str)>,
    after: Option<(Uuid, &str)>,
    reason: &'static str,
) -> ActionPerformed {
    let side = |link: Option<(Uuid, &str)>| {
        json!({
            "partner_contract_id": link.map(|(id, _)| id),
            "partner_contract_number": link.map(|(_, number)| number),
        })
    };
    let mut after = side(after);
    after["reason"] = json!(reason);
    ActionPerformed::new(actor, ACTION, "withdrawal", withdrawal.id())
        .before(side(before))
        .after(after)
        .personal_fields(["/partner_contract_id", "/partner_contract_number"])
        .read_permission(READ)
        .subject_ids([withdrawal.producer_id()])
}

/// Commits the link change. The withdrawal's version and each touched contract's version are
/// bumped by the same writes (contracts in ascending id), so a concurrent link, unlink, close,
/// remove or reversal makes the commit answer 409 instead of leaving the figures inconsistent.
async fn commit(
    repositories: &Repositories,
    actor: &Actor,
    after: Withdrawal,
    mut touched: Vec<PartnerContract>,
    from: Option<&PartnerContract>,
    to: Option<&PartnerContract>,
) -> Result<(), UseCaseError> {
    touched.sort_by_key(|contract| contract.id());
    touched.dedup_by_key(|contract| contract.id());
    let mut changes = Changes::default();
    changes
        .partner_contracts
        .extend(touched.into_iter().map(Stored::Changed));
    let number = |contract: Option<&PartnerContract>| {
        contract.map(|contract| (contract.id(), contract.number().as_str().to_string()))
    };
    let (from, to) = (number(from), number(to));
    changes.actions.push(link_action(
        actor,
        &after,
        from.as_ref().map(|(id, number)| (*id, number.as_str())),
        to.as_ref().map(|(id, number)| (*id, number.as_str())),
        "member",
    ));
    changes.withdrawals.push(Stored::Changed(after));
    repositories.unit_of_work.commit(changes).await?;
    Ok(())
}

pub struct LinkPartnerContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl LinkPartnerContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: LinkPartnerContractRequest,
    ) -> Result<PartnerContractLinkResponse, UseCaseError> {
        authorize(actor)?;
        let by = actor.caller().require_user()?;
        let stored = find_withdrawal(&self.repositories, actor, request.withdrawal_id).await?;
        let linked = stored.partner_contract_id();
        if linked == Some(request.partner_contract_id) {
            return respond(&self.repositories, &self.ports, actor, stored.id()).await;
        }
        if linked != request.current_partner_contract_id {
            return Err(stale());
        }

        let contract = find_contract(
            &self.repositories,
            actor.company_id(),
            request.partner_contract_id,
        )
        .await?;
        if stored.producer_id() != contract.seller_id() {
            return Err(rule(
                "partner_contract_seller_mismatch",
                "Esta carga não é do vendedor deste contrato.",
            ));
        }
        if stored.product_id() != contract.product_id() {
            return Err(rule(
                "partner_contract_product_mismatch",
                "Produto diferente do contrato.",
            ));
        }
        if !contract.is_open() {
            return Err(closed_rule().into());
        }
        if self
            .ports
            .stock
            .is_reversed(actor.company_id(), stored.movement_id())
            .await?
        {
            return Err(rule(
                "withdrawal_reversed",
                "Esta carga foi estornada e não pode ser ligada.",
            ));
        }
        let mut touched = vec![contract.clone()];
        let mut previous_contract = None;
        if let Some(previous) = linked {
            let previous = find_contract(&self.repositories, actor.company_id(), previous).await?;
            if !previous.is_open() {
                return Err(closed_rule().into());
            }
            touched.push(previous.clone());
            previous_contract = Some(previous);
        }

        let mut withdrawal = stored.clone();
        withdrawal.link_to(request.partner_contract_id, by, Utc::now());
        commit(
            &self.repositories,
            actor,
            withdrawal,
            touched,
            previous_contract.as_ref(),
            Some(&contract),
        )
        .await?;
        respond(&self.repositories, &self.ports, actor, stored.id()).await
    }
}

pub struct UnlinkPartnerContractUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UnlinkPartnerContractUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UnlinkPartnerContractRequest,
    ) -> Result<PartnerContractLinkResponse, UseCaseError> {
        authorize(actor)?;
        let stored = find_withdrawal(&self.repositories, actor, request.withdrawal_id).await?;
        let Some(linked) = stored.partner_contract_id() else {
            return respond(&self.repositories, &self.ports, actor, stored.id()).await;
        };
        if linked != request.partner_contract_id {
            return Err(stale());
        }
        let contract = find_contract(&self.repositories, actor.company_id(), linked).await?;
        if !contract.is_open() {
            return Err(closed_rule().into());
        }

        let mut withdrawal = stored.clone();
        withdrawal.unlink();
        commit(
            &self.repositories,
            actor,
            withdrawal,
            vec![contract.clone()],
            Some(&contract),
            None,
        )
        .await?;
        respond(&self.repositories, &self.ports, actor, stored.id()).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::partner_contract::close::{
        ClosePartnerContractRequest, ClosePartnerContractUseCase,
    };
    use crate::application::usecases::partner_contract::fixtures::{ready, registered};

    fn link(kit: &Kit) -> LinkPartnerContractUseCase {
        LinkPartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn unlink(kit: &Kit) -> UnlinkPartnerContractUseCase {
        UnlinkPartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
    }

    fn put(withdrawal: Uuid, to: Uuid, current: Option<Uuid>) -> LinkPartnerContractRequest {
        LinkPartnerContractRequest {
            withdrawal_id: withdrawal,
            partner_contract_id: to,
            current_partner_contract_id: current,
        }
    }

    fn delete(withdrawal: Uuid, from: Uuid) -> UnlinkPartnerContractRequest {
        UnlinkPartnerContractRequest {
            withdrawal_id: withdrawal,
            partner_contract_id: from,
        }
    }

    fn audits(kit: &Kit) -> usize {
        kit.store
            .state()
            .actions
            .iter()
            .filter(|action| action.action == ACTION)
            .count()
    }

    fn is_stale(error: &UseCaseError) -> bool {
        matches!(
            error,
            UseCaseError::Repository(RepositoryError::Conflict(_))
        )
    }

    fn linked_to(kit: &Kit, withdrawal: Uuid) -> Option<Uuid> {
        kit.store
            .state()
            .withdrawals
            .iter()
            .find(|stored| stored.id() == withdrawal)
            .and_then(|stored| stored.partner_contract_id())
    }

    fn member(kit: &Kit) -> Actor {
        kit.member(&["partner_contract:update"])
    }

    #[tokio::test]
    async fn links_a_withdrawal_that_was_not_linked_and_audits_it() {
        let kit = ready();
        let (contract, withdrawal) = (
            registered(&kit).await,
            kit.withdrawal(300, "2026-03-10T15:00:00Z"),
        );

        let answered = link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), contract.id(), None))
            .await
            .unwrap();

        assert_eq!(answered.data.partner_contract_id(), Some(contract.id()));
        assert_eq!(
            answered.labels.partner_contract_number(contract.id()),
            Some(contract.number().as_str())
        );
        assert_eq!(linked_to(&kit, withdrawal.id()), Some(contract.id()));
        assert_eq!(audits(&kit), 1);
    }

    #[tokio::test]
    async fn linking_a_fee_exempt_shareholder_withdrawal_keeps_it_priced_at_zero_with_no_title() {
        let kit = ready();
        let (contract, withdrawal) = (
            registered(&kit).await,
            kit.withdrawal(300, "2026-03-10T15:00:00Z"),
        );
        kit.store.seed(|state| {
            let slot = state
                .withdrawals
                .iter_mut()
                .find(|stored| stored.id() == withdrawal.id())
                .unwrap();
            slot.exempt_as_shareholder().unwrap();
        });

        let answered = link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), contract.id(), None))
            .await
            .unwrap();

        assert_eq!(answered.data.partner_contract_id(), Some(contract.id()));
        assert_eq!(
            answered.data.fee_exemption(),
            Some(crate::enterprise::value_objects::fee_exemption::FeeExemption::Shareholder)
        );
        assert_eq!(answered.data.charge().unwrap().value(), 0);
        assert!(kit.store.titles().is_empty());
    }

    #[tokio::test]
    async fn the_audit_names_the_contracts_but_only_partner_contract_read_may_see_them() {
        let kit = ready();
        let (a, b) = (registered(&kit).await, registered(&kit).await);
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), a.id(), None))
            .await
            .unwrap();
        link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), b.id(), Some(a.id())))
            .await
            .unwrap();
        unlink(&kit)
            .handle(&member(&kit), delete(withdrawal.id(), b.id()))
            .await
            .unwrap();

        let state = kit.store.state();
        let records: Vec<_> = state
            .actions
            .iter()
            .filter(|action| action.action == ACTION)
            .collect();
        assert_eq!(records.len(), 3);
        for record in &records {
            assert_eq!(
                record.read_permission.as_deref(),
                Some("partner_contract:read")
            );
            assert_eq!(
                record.personal_fields,
                ["/partner_contract_id", "/partner_contract_number"]
            );
            assert_eq!(record.after.as_ref().unwrap()["reason"], "member");
        }
        let replaced = records[1];
        assert_eq!(
            replaced.before.as_ref().unwrap()["partner_contract_number"],
            a.number().as_str()
        );
        assert_eq!(
            replaced.after.as_ref().unwrap()["partner_contract_number"],
            b.number().as_str()
        );
        assert_eq!(
            records[2].after.as_ref().unwrap()["partner_contract_id"],
            serde_json::Value::Null
        );
    }

    #[tokio::test]
    async fn replaces_a_with_b_when_the_client_saw_a_and_bumps_both_contracts() {
        let kit = ready();
        let (a, b) = (registered(&kit).await, registered(&kit).await);
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), a.id(), None))
            .await
            .unwrap();

        link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), b.id(), Some(a.id())))
            .await
            .unwrap();

        assert_eq!(linked_to(&kit, withdrawal.id()), Some(b.id()));
        let state = kit.store.state();
        let version = |id: Uuid| {
            state
                .partner_contracts
                .iter()
                .find(|contract| contract.id() == id)
                .unwrap()
                .version()
        };
        assert_eq!((version(a.id()), version(b.id())), (2, 1));
    }

    #[tokio::test]
    async fn a_stale_current_link_answers_a_conflict_and_changes_nothing() {
        let kit = ready();
        let (a, b) = (registered(&kit).await, registered(&kit).await);
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), a.id(), None))
            .await
            .unwrap();
        let audited = audits(&kit);

        let refused = link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), b.id(), None))
            .await;

        assert!(is_stale(&refused.err().unwrap()));
        assert_eq!(linked_to(&kit, withdrawal.id()), Some(a.id()));
        assert_eq!(audits(&kit), audited);
    }

    #[tokio::test]
    async fn repeating_the_link_already_made_answers_ok_without_a_new_audit() {
        let kit = ready();
        let contract = registered(&kit).await;
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), contract.id(), None))
            .await
            .unwrap();

        let again = link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), contract.id(), None))
            .await
            .unwrap();

        assert_eq!(again.data.partner_contract_id(), Some(contract.id()));
        assert_eq!(audits(&kit), 1);
    }

    #[tokio::test]
    async fn unlinks_with_the_id_of_the_link_it_removes() {
        let kit = ready();
        let contract = registered(&kit).await;
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), contract.id(), None))
            .await
            .unwrap();

        let answered = unlink(&kit)
            .handle(&member(&kit), delete(withdrawal.id(), contract.id()))
            .await
            .unwrap();

        assert_eq!(answered.data.partner_contract_id(), None);
        assert_eq!(linked_to(&kit, withdrawal.id()), None);
        assert_eq!(audits(&kit), 2);
    }

    #[tokio::test]
    async fn unlinking_with_another_contracts_id_answers_a_conflict() {
        let kit = ready();
        let (a, b) = (registered(&kit).await, registered(&kit).await);
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), a.id(), None))
            .await
            .unwrap();

        let refused = unlink(&kit)
            .handle(&member(&kit), delete(withdrawal.id(), b.id()))
            .await;

        assert!(is_stale(&refused.err().unwrap()));
        assert_eq!(linked_to(&kit, withdrawal.id()), Some(a.id()));
    }

    #[tokio::test]
    async fn unlinking_a_withdrawal_that_is_not_linked_is_ok_and_audits_nothing() {
        let kit = ready();
        let contract = registered(&kit).await;
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");

        unlink(&kit)
            .handle(&member(&kit), delete(withdrawal.id(), contract.id()))
            .await
            .unwrap();

        assert_eq!(audits(&kit), 0);
    }

    #[tokio::test]
    async fn a_closed_contract_takes_no_link_and_gives_none_up() {
        let kit = ready();
        let (a, b) = (registered(&kit).await, registered(&kit).await);
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), a.id(), None))
            .await
            .unwrap();
        for (id, version) in [(a.id(), 1), (b.id(), 0)] {
            ClosePartnerContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&member(&kit), ClosePartnerContractRequest { id, version })
                .await
                .unwrap();
        }

        let into_closed = link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), b.id(), Some(a.id())))
            .await;
        let out_of_closed = unlink(&kit)
            .handle(&member(&kit), delete(withdrawal.id(), a.id()))
            .await;

        for refused in [into_closed, out_of_closed] {
            assert!(matches!(
                refused.err().unwrap(),
                UseCaseError::Domain(shared_kernel::DomainError::Rule {
                    code: "partner_contract_closed",
                    ..
                })
            ));
        }
        assert_eq!(linked_to(&kit, withdrawal.id()), Some(a.id()));
    }

    #[tokio::test]
    async fn refuses_another_seller_another_product_and_a_reversed_load() {
        let kit = ready();
        let contract = registered(&kit).await;
        let other_seller =
            Withdrawal::new(crate::enterprise::entities::withdrawal::WithdrawalDraft {
                company_id: kit.company_id,
                movement_id: Uuid::now_v7(),
                ticket_id: None,
                producer_id: Uuid::now_v7(),
                product_id: kit.soybean.id,
                quantity: 600,
                occurred_at: Utc::now(),
                harvest_id: None,
            })
            .unwrap();
        let other_product =
            Withdrawal::new(crate::enterprise::entities::withdrawal::WithdrawalDraft {
                company_id: kit.company_id,
                movement_id: Uuid::now_v7(),
                ticket_id: None,
                producer_id: kit.producer,
                product_id: Uuid::now_v7(),
                quantity: 600,
                occurred_at: Utc::now(),
                harvest_id: None,
            })
            .unwrap();
        let reversed = kit.withdrawal(300, "2026-03-10T15:00:00Z");
        kit.stock.reverse(kit.company_id, reversed.movement_id());
        kit.store.seed(|state| {
            state.withdrawals.push(other_seller.clone());
            state.withdrawals.push(other_product.clone());
        });

        for (withdrawal, code) in [
            (&other_seller, "partner_contract_seller_mismatch"),
            (&other_product, "partner_contract_product_mismatch"),
            (&reversed, "withdrawal_reversed"),
        ] {
            let refused = link(&kit)
                .handle(&member(&kit), put(withdrawal.id(), contract.id(), None))
                .await;
            assert!(
                matches!(
                    refused.as_ref().err(),
                    Some(UseCaseError::Domain(shared_kernel::DomainError::Rule { code: found, .. }))
                        if *found == code
                ),
                "{code}"
            );
            assert_eq!(linked_to(&kit, withdrawal.id()), None);
        }
    }

    #[tokio::test]
    async fn needs_a_permission_a_user_and_no_assistant() {
        let kit = ready();
        let contract = registered(&kit).await;
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");

        let without = link(&kit)
            .handle(
                &kit.member(&["withdrawal:read"]),
                put(withdrawal.id(), contract.id(), None),
            )
            .await;
        let key = crate::application::usecases::partner_contract::fixtures::key(
            &kit,
            &["partner_contract:update"],
        );
        let integration = link(&kit)
            .handle(&key, put(withdrawal.id(), contract.id(), None))
            .await;
        let clerk = link(&kit)
            .handle(
                &kit.member(&["withdrawal:update"]),
                put(withdrawal.id(), contract.id(), None),
            )
            .await;

        assert!(matches!(without.err().unwrap(), UseCaseError::Forbidden(_)));
        assert!(matches!(
            integration.err().unwrap(),
            UseCaseError::Forbidden(_)
        ));
        assert!(clerk.is_ok());
    }

    #[tokio::test]
    async fn another_company_s_contract_is_not_found() {
        let kit = ready();
        let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");

        let refused = link(&kit)
            .handle(&member(&kit), put(withdrawal.id(), Uuid::now_v7(), None))
            .await;

        assert!(matches!(
            refused.err().unwrap(),
            UseCaseError::NotFound("partner_contract")
        ));
    }
}
