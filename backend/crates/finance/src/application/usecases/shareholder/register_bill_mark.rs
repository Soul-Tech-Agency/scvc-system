use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{
    MARK_PERSONAL_FIELDS, READ, is_current_shareholder, mark_json, not_a_shareholder, require_mark,
};
use crate::application::repositories::traits::shareholder_repository::LIVE_MARK_KEY;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::{Ports, Repositories, conflict, refuse_hidden_pay, rule};
use crate::enterprise::entities::settlement::SettlementKind;
use crate::enterprise::entities::shareholder_bill_mark::ShareholderBillMark;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOriginKind;

pub const NOT_PAYABLE: &str = "Só contas a pagar podem ser marcadas como pagas em nome do sócio.";
pub const SALARY: &str = "Salários não entram no acerto do sócio.";
pub const OWN_PAYABLE: &str = "Esta conta é a pagar ao próprio sócio: ela já entra na posição.";
pub const UNPAID: &str = "Esta conta ainda não foi paga.";
pub const CLOSED: &str = "Contas não são mais marcadas como pagas em nome do sócio. Registre o pagamento feito pelo sócio e abata o valor da dívida dele.";

pub const HAS_ENCONTRO: &str = "Esta conta está em um encontro de contas e não pode ser marcada como paga em nome do sócio. Estorne o encontro antes.";

pub struct RegisterShareholderBillMarkRequest {
    pub title_id: Uuid,
    pub partner_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedMark {
    pub mark: ShareholderBillMark,
    pub partner_name: Option<String>,
    pub marked_by_name: Option<String>,
    pub unmarked_by_name: Option<String>,
}

pub struct RegisterShareholderBillMarkResponse {
    pub data: NamedMark,
}

pub struct RegisterShareholderBillMarkUseCase {
    repositories: Repositories,
    ports: Ports,
    offered: bool,
}

pub async fn named_mark(
    ports: &Ports,
    mark: ShareholderBillMark,
) -> Result<NamedMark, UseCaseError> {
    let company_id = mark.company_id();
    let mut users = vec![mark.marked_by()];
    users.extend(mark.unmarking().map(|unmarking| unmarking.by));
    let members = ports.members.names(company_id, &users).await?;
    let partner_name = ports
        .partners
        .names(company_id, &[mark.partner_id()])
        .await?
        .remove(&mark.partner_id());
    Ok(NamedMark {
        partner_name,
        marked_by_name: members.get(&mark.marked_by()).cloned(),
        unmarked_by_name: mark
            .unmarking()
            .and_then(|unmarking| members.get(&unmarking.by).cloned()),
        mark,
    })
}

impl RegisterShareholderBillMarkUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            offered: false,
        }
    }

    #[cfg(test)]
    pub fn offering_marks(mut self) -> Self {
        self.offered = true;
        self
    }

    async fn already_marked(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<UseCaseError, UseCaseError> {
        let marked = self
            .repositories
            .shareholders
            .live_mark_of_title(company_id, title_id)
            .await?;
        let name = match marked {
            Some(mark) => self
                .ports
                .partners
                .names(company_id, &[mark.partner_id()])
                .await?
                .remove(&mark.partner_id()),
            None => None,
        };
        let message = match name {
            Some(name) => format!("Esta conta já está marcada para {name}."),
            None => "Esta conta já está marcada para um sócio.".to_string(),
        };
        Ok(conflict("shareholder_bill_already_marked", &message))
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterShareholderBillMarkRequest,
    ) -> Result<RegisterShareholderBillMarkResponse, UseCaseError> {
        let user_id = require_mark(actor)?;
        if !self.offered {
            return Err(rule("shareholder_bill_mark_closed", CLOSED));
        }
        let company_id = actor.company_id();
        if !is_current_shareholder(
            &self.repositories,
            &self.ports,
            company_id,
            request.partner_id,
        )
        .await?
        {
            return Err(not_a_shareholder());
        }
        refuse_hidden_pay(&self.repositories, actor, request.title_id, "title").await?;
        let title = self
            .repositories
            .titles
            .find(company_id, request.title_id)
            .await?
            .filter(|title| !title.is_removed())
            .ok_or(UseCaseError::NotFound("title"))?;
        if title.kind() != TitleKind::Payable {
            return Err(rule("shareholder_bill_not_payable", NOT_PAYABLE));
        }
        match title.origin().kind() {
            TitleOriginKind::EmployeePayment => {
                return Err(rule("shareholder_bill_salary", SALARY));
            }
            TitleOriginKind::MonthlyWithholding
            | TitleOriginKind::IntercompanyPayable
            | TitleOriginKind::IntercompanyRefundPayable => {
                return Err(rule("shareholder_bill_not_payable", NOT_PAYABLE));
            }
            _ => {}
        }
        if title.partner_id() == Some(request.partner_id) {
            return Err(rule("shareholder_bill_own_payable", OWN_PAYABLE));
        }
        if self
            .repositories
            .settlements
            .has_live_encontro(company_id, &[title.id()])
            .await?
        {
            return Err(rule("shareholder_bill_has_offset", HAS_ENCONTRO));
        }
        let paid = self
            .repositories
            .settlements
            .of_title(company_id, title.id())
            .await?
            .iter()
            .any(|settlement| {
                settlement.deleted_at().is_none()
                    && matches!(
                        settlement.kind(),
                        SettlementKind::Payment { .. } | SettlementKind::Intercompany { .. }
                    )
            });
        if !paid {
            return Err(rule("shareholder_bill_unpaid", UNPAID));
        }
        if self
            .repositories
            .shareholders
            .live_mark_of_title(company_id, title.id())
            .await?
            .is_some()
        {
            return Err(self.already_marked(company_id, title.id()).await?);
        }
        let mark = ShareholderBillMark::new(company_id, title.id(), request.partner_id, user_id);
        let action = ActionPerformed::new(
            actor,
            "finance.shareholder_bill_mark.create",
            "shareholder_bill_mark",
            mark.id(),
        )
        .after(mark_json(&mark, title.description()))
        .personal_fields(MARK_PERSONAL_FIELDS)
        .subject_ids(std::iter::once(request.partner_id).chain(title.partner_id()))
        .read_permission(READ);
        let mut changes = Changes {
            actions: vec![action],
            ..Changes::default()
        };
        changes
            .shareholder
            .bill_marks
            .push(Stored::New(mark.clone()));
        match self.repositories.unit_of_work.commit(changes).await {
            Err(RepositoryError::Conflict(name)) if name == LIVE_MARK_KEY => {
                return Err(self.already_marked(company_id, title.id()).await?);
            }
            result => result?,
        };
        Ok(RegisterShareholderBillMarkResponse {
            data: named_mark(&self.ports, mark).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::WITHOUT_PAY;
    use crate::application::usecases::shareholder::POST;
    use crate::application::usecases::shareholder::fixtures::Shareholders;
    use crate::enterprise::entities::title::Title;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    async fn mark(
        kit: &Shareholders,
        actor: &Actor,
        title_id: Uuid,
        partner_id: Uuid,
    ) -> Result<NamedMark, UseCaseError> {
        RegisterShareholderBillMarkUseCase::new(kit.kit.repositories.clone(), kit.kit.ports.clone())
            .offering_marks()
            .handle(
                actor,
                RegisterShareholderBillMarkRequest {
                    title_id,
                    partner_id,
                },
            )
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn new_marks_are_refused_and_nothing_is_written() {
        let kit = Shareholders::new();

        let refused = RegisterShareholderBillMarkUseCase::new(
            kit.kit.repositories.clone(),
            kit.kit.ports.clone(),
        )
        .handle(
            &kit.kit.owner(),
            RegisterShareholderBillMarkRequest {
                title_id: Uuid::now_v7(),
                partner_id: Uuid::now_v7(),
            },
        )
        .await
        .map(|response| response.data);

        assert_eq!(code(refused), "shareholder_bill_mark_closed");
        assert!(kit.kit.store.state().shareholder_marks.is_empty());
    }

    fn code<T>(result: Result<T, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
            Err(UseCaseError::Conflict { code, .. }) => code,
            Err(UseCaseError::NotFound(_)) => "not_found",
            Err(UseCaseError::Forbidden(_)) => "forbidden",
            _ => "other",
        }
    }

    fn paid(kit: &Shareholders, origin: TitleOrigin, partner_id: Option<Uuid>) -> Title {
        let title = kit.title(TitleKind::Payable, partner_id, origin, 1_000);
        kit.settle(&title, 1_000, 0, 0, "2026-08-10");
        title
    }

    #[tokio::test]
    async fn a_payroll_bill_does_not_exist_for_who_may_not_see_the_pay() {
        let kit = Shareholders::new();
        let salary = paid(
            &kit,
            TitleOrigin::EmployeePayment(Uuid::now_v7()),
            Some(kit.kit.supplier),
        );
        let granted = [READ, POST, "title:read", WITHOUT_PAY];

        let hidden = mark(&kit, &kit.kit.member(&granted), salary.id(), kit.magno).await;
        let seen = mark(&kit, &kit.marker(), salary.id(), kit.magno).await;

        assert!(matches!(hidden, Err(UseCaseError::NotFound("title"))));
        assert_eq!(code(seen), "shareholder_bill_salary");
    }

    #[tokio::test]
    async fn marks_a_paid_payable_for_the_shareholder_and_changes_nothing_else() {
        let kit = Shareholders::new();
        let bill = paid(&kit, TitleOrigin::Manual, Some(kit.kit.supplier));
        let before = kit.kit.store.state().titles.clone();
        let settlements = kit.kit.store.state().settlements.clone();
        let actor = kit.marker();

        let named = mark(&kit, &actor, bill.id(), kit.magno).await.unwrap();

        assert_eq!(named.mark.title_id(), bill.id());
        assert_eq!(named.mark.partner_id(), kit.magno);
        assert_eq!(
            named.partner_name.as_deref(),
            Some("Magno Antônio Moreira Lemos")
        );
        assert!(named.mark.is_live());
        let state = kit.kit.store.state();
        assert_eq!(state.shareholder_marks, std::slice::from_ref(&named.mark));
        assert_eq!(state.titles, before);
        assert_eq!(state.settlements, settlements);
        assert!(state.transactions.is_empty());
        drop(state);
        let action = &kit.kit.store.actions()[0];
        assert_eq!(action.action, "finance.shareholder_bill_mark.create");
        assert_eq!(
            action.personal_fields,
            ["/partner_id", "/description", "/unmark_reason"]
        );
        assert_eq!(
            action.after.as_ref().unwrap()["description"],
            json!("Conta do sócio")
        );
        assert_eq!(action.subject_ids, [kit.magno, kit.kit.supplier]);
        assert_eq!(
            action.read_permission.as_deref(),
            Some("shareholder_account:read")
        );
    }

    #[tokio::test]
    async fn the_owner_marks_too() {
        let kit = Shareholders::new();
        let bill = kit.paid_bill(1_000);

        assert!(
            mark(&kit, &kit.kit.owner(), bill.id(), kit.magno)
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn needs_read_post_and_title_read_together() {
        let kit = Shareholders::new();
        let bill = kit.paid_bill(1_000);
        for granted in [
            ["shareholder_account:post", "title:read"],
            ["shareholder_account:read", "title:read"],
            ["shareholder_account:read", "shareholder_account:post"],
        ] {
            assert_eq!(
                code(mark(&kit, &kit.kit.member(&granted), bill.id(), kit.magno).await),
                "forbidden"
            );
        }
        assert!(kit.kit.store.state().shareholder_marks.is_empty());
    }

    #[tokio::test]
    async fn refuses_a_partner_who_is_not_a_shareholder() {
        let kit = Shareholders::new();
        let bill = kit.paid_bill(1_000);

        assert_eq!(
            code(mark(&kit, &kit.marker(), bill.id(), kit.kit.producer).await),
            "not_a_shareholder"
        );
    }

    #[tokio::test]
    async fn a_title_of_another_company_or_removed_is_not_found() {
        let kit = Shareholders::new();
        let foreign = kit.title_of(
            Uuid::now_v7(),
            TitleKind::Payable,
            None,
            TitleOrigin::Manual,
            "2026-08-01",
            1_000,
        );
        let mut removed = kit.paid_bill(1_000);
        removed.remove();
        kit.kit.store_title(&removed);

        for title_id in [foreign.id(), removed.id(), Uuid::now_v7()] {
            assert_eq!(
                code(mark(&kit, &kit.marker(), title_id, kit.magno).await),
                "not_found"
            );
        }
    }

    #[tokio::test]
    async fn refuses_what_is_not_a_bill_paid_for_him() {
        let kit = Shareholders::new();
        let receivable = kit.title(
            TitleKind::Receivable,
            Some(kit.kit.buyer),
            TitleOrigin::Manual,
            1_000,
        );
        let salary = paid(
            &kit,
            TitleOrigin::EmployeePayment(Uuid::now_v7()),
            Some(kit.kit.supplier),
        );
        let month_tax = paid(
            &kit,
            TitleOrigin::MonthlyWithholding(Uuid::now_v7()),
            Some(kit.kit.government),
        );
        let intercompany = paid(&kit, TitleOrigin::IntercompanyPayable(Uuid::now_v7()), None);
        let his_own = paid(&kit, TitleOrigin::Manual, Some(kit.magno));
        let unpaid = kit.title(TitleKind::Payable, None, TitleOrigin::Manual, 1_000);

        let cases = [
            (receivable.id(), "shareholder_bill_not_payable"),
            (salary.id(), "shareholder_bill_salary"),
            (month_tax.id(), "shareholder_bill_not_payable"),
            (intercompany.id(), "shareholder_bill_not_payable"),
            (his_own.id(), "shareholder_bill_own_payable"),
            (unpaid.id(), "shareholder_bill_unpaid"),
        ];
        for (title_id, expected) in cases {
            assert_eq!(
                code(mark(&kit, &kit.marker(), title_id, kit.magno).await),
                expected
            );
        }
        assert!(kit.kit.store.state().shareholder_marks.is_empty());
        assert!(kit.kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_bill_paid_only_by_a_reversed_settlement_is_unpaid() {
        let kit = Shareholders::new();
        let bill = kit.paid_bill(1_000);
        kit.kit.store.seed(|state| {
            for settlement in &mut state.settlements {
                settlement.remove("Lançada em duplicidade.");
            }
        });

        assert_eq!(
            code(mark(&kit, &kit.marker(), bill.id(), kit.magno).await),
            "shareholder_bill_unpaid"
        );
    }

    #[tokio::test]
    async fn a_title_marks_one_shareholder_at_most() {
        let kit = Shareholders::new();
        let bill = kit.paid_bill(1_000);
        kit.mark(&bill, kit.clovis);

        let result = mark(&kit, &kit.marker(), bill.id(), kit.magno).await;

        match result {
            Err(UseCaseError::Conflict { code, message }) => {
                assert_eq!(code, "shareholder_bill_already_marked");
                assert_eq!(message, "Esta conta já está marcada para Clovis Lemos.");
            }
            other => panic!("expected a conflict, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_mark_that_loses_the_race_is_the_already_marked_conflict() {
        let kit = Shareholders::new();
        let bill = kit.paid_bill(1_000);
        kit.mark(&bill, kit.clovis);
        let commit = kit.kit.store.clone();
        let mut changes = Changes::default();
        changes
            .shareholder
            .bill_marks
            .push(Stored::New(ShareholderBillMark::new(
                kit.kit.company_id,
                bill.id(),
                kit.magno,
                kit.clerk,
            )));
        changes.actions.push(ActionPerformed::new(
            &kit.kit.owner(),
            "finance.shareholder_bill_mark.create",
            "shareholder_bill_mark",
            bill.id(),
        ));

        assert!(matches!(
            crate::application::repositories::traits::unit_of_work::UnitOfWork::commit(
                commit.as_ref(),
                changes
            )
            .await,
            Err(RepositoryError::Conflict(name)) if name == LIVE_MARK_KEY
        ));
    }
}
