use std::collections::BTreeMap;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::PAYROLL_READ;
use shared_kernel::{Actor, PeriodScope, UseCaseError};
use uuid::Uuid;

use super::{
    InstallmentInput, TitleView, capped_installments, check_version, drafts, label_ids, title_json,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::document::{PAYROLL_LINE, sees_payroll};
use crate::application::usecases::paid_by_other::may_be_payroll;
use crate::application::usecases::period_lock;
use crate::application::usecases::purchase_request_expense::{
    named_by, refuse_payroll, title_changed,
};
use crate::application::usecases::{
    Labels, Ports, Repositories, invalid, load_labels, named_category, refuse_hidden_pay,
    require_machine, require_partner, require_planting,
};
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{InstallmentDraft, Title};
use crate::enterprise::value_objects::calendar::first_of_month;
use crate::enterprise::value_objects::period_touch::PeriodTouch;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub const FORGIVEN_MOVED_MESSAGE: &str =
    "Categoria alterada. O valor perdoado pelo credor continua registrado.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleUpdateWarningCode {
    ForgivenMovedToWithheldTax,
    ForgivenMovedToPayroll,
}

impl TitleUpdateWarningCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            TitleUpdateWarningCode::ForgivenMovedToWithheldTax => "forgiven_moved_to_withheld_tax",
            TitleUpdateWarningCode::ForgivenMovedToPayroll => "forgiven_moved_to_payroll",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleUpdateWarning {
    pub code: TitleUpdateWarningCode,
    pub amount: i64,
    pub category_id: Uuid,
    pub category_name: String,
    pub message: String,
}

pub struct UpdateTitleRequest {
    pub id: Uuid,
    pub version: Option<i64>,
    pub description: Option<String>,
    pub category_id: Option<Uuid>,
    pub installments: Option<Vec<InstallmentInput>>,
    pub planting_id: Option<Option<Uuid>>,
    pub machine_id: Option<Option<Uuid>>,
    pub partner_id: Option<Option<Uuid>>,
}

fn changes_installments(title: &Title, drafts: &[InstallmentDraft]) -> bool {
    let mut wanted: Vec<_> = drafts
        .iter()
        .map(|draft| (draft.due_on, draft.amount))
        .collect();
    wanted.sort();
    let current: Vec<_> = title
        .installments()
        .iter()
        .map(|installment| (installment.due_on(), installment.amount()))
        .collect();
    wanted != current
}

pub struct UpdateTitleResponse {
    pub data: TitleView,
    pub labels: Labels,
    pub warnings: Vec<TitleUpdateWarning>,
}

pub struct UpdateTitleUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl UpdateTitleUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateTitleRequest,
    ) -> Result<UpdateTitleResponse, UseCaseError> {
        actor.require("title:update")?;
        refuse_hidden_pay(&self.repositories, actor, request.id, "title").await?;
        capped_installments(request.installments.as_deref().unwrap_or_default())?;

        let stored = self
            .repositories
            .titles
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        check_version(&stored, request.version)?;
        let reversed: BTreeMap<i16, i64> =
            if matches!(stored.origin(), TitleOrigin::MonthlyWithholding(_)) {
                self.repositories
                    .settlements
                    .not_charged_shares(actor.company_id(), &[stored.id()])
                    .await?
                    .into_iter()
                    .map(|share| (share.installment_number, share.reversed))
                    .collect()
            } else {
                BTreeMap::new()
            };
        let payroll = stored.origin().is_intercompany()
            && may_be_payroll(&self.repositories, actor, &stored).await?;
        let hidden = payroll && !sees_payroll(actor);
        let mut title = stored.clone();
        let mut moved_into = None;
        match &request.description {
            Some(description) if !hidden => title.describe(description)?,
            Some(description) if description.trim() != PAYROLL_LINE => {
                return Err(invalid(
                    "description",
                    "Só quem vê a folha de pagamento muda a descrição desta conta.",
                ));
            }
            _ => {}
        }
        if let Some(partner_id) = request.partner_id
            && partner_id != title.partner_id()
        {
            title.set_payee(partner_id)?;
            if let Some(partner_id) = partner_id {
                require_partner(&self.ports, actor.company_id(), partner_id).await?;
            }
        }
        if let Some(category_id) = request.category_id
            && category_id != title.category_id()
        {
            title.check_category_change()?;
            let category = named_category(&self.repositories, actor, category_id).await?;
            title.kind().check_category(category.kind())?;
            if category.is_payroll() {
                refuse_payroll(
                    "category_id",
                    named_by(&self.repositories, &title).await?,
                    &category,
                )?;
            }
            title.categorize(category.id());
            moved_into = Some(category);
        }
        if let Some(planting_id) = request.planting_id
            && planting_id != title.planting_id()
        {
            title.plant(planting_id)?;
            require_planting(
                self.ports.plantings.as_ref(),
                actor.company_id(),
                planting_id,
            )
            .await?;
        }
        if let Some(machine_id) = request.machine_id
            && machine_id != title.machine_id()
        {
            title.name_machine(machine_id)?;
            require_machine(
                self.ports.plantings.as_ref(),
                actor.company_id(),
                machine_id,
            )
            .await?;
        }
        if let Some(installments) = &request.installments {
            let drafts = drafts(installments);
            if matches!(title.origin(), TitleOrigin::Brokerage(_))
                && changes_installments(&title, &drafts)
            {
                return Err(invalid(
                    "installments",
                    "A data desta conta vem do contrato. Mude a data de pagamento do corretor no contrato.",
                ));
            }
            let replaced = title.redate(reversed.values().sum(), drafts);
            crate::application::usecases::not_charged::origin_guard::checked(
                &self.repositories,
                actor.company_id(),
                &[title.id()],
                replaced,
            )
            .await?;
        }

        if title != stored {
            let mut subjects: Vec<Uuid> = stored
                .partner_id()
                .into_iter()
                .chain(title.partner_id())
                .collect();
            subjects.dedup();
            let mut action =
                ActionPerformed::new(actor, "finance.title.update", "title", title.id())
                    .before(title_json(&stored))
                    .after(title_json(&title))
                    .personal_fields(["/description"])
                    .subject_ids(subjects);
            if payroll {
                action = action.read_permission(PAYROLL_READ);
            }
            let mut changes = Changes::audited(action);
            let reclassified = title.category_id() != stored.category_id()
                || title.planting_id() != stored.planting_id();
            if reclassified {
                let settlements = self
                    .repositories
                    .settlements
                    .of_title(actor.company_id(), title.id())
                    .await?;
                let offsets: Vec<Uuid> = settlements
                    .iter()
                    .filter_map(Settlement::offset_id)
                    .collect();
                let by_other = self
                    .repositories
                    .paid_by_other
                    .labels_of(actor.company_id(), &offsets)
                    .await?;
                changes.periods = settlements
                    .iter()
                    .filter(|settlement| settlement.deleted_at().is_none())
                    .filter_map(|settlement| match settlement.account_id() {
                        Some(account_id) => Some(PeriodTouch::account(
                            actor.company_id(),
                            account_id,
                            settlement.settled_on(),
                        )),
                        None if settlement.intercompany_payment_id().is_some()
                            || settlement
                                .offset_id()
                                .is_some_and(|id| by_other.contains_key(&id)) =>
                        {
                            Some(PeriodTouch::month(
                                actor.company_id(),
                                settlement.settled_on(),
                            ))
                        }
                        None => None,
                    })
                    .collect();
            }
            changes
                .periods
                .extend(changed_due_months(&stored, &title, reclassified, &reversed));
            changes.titles.push(Stored::Changed(title.clone()));
            if title.amount() != stored.amount() {
                changes.events.extend(title_changed(actor, &title, true));
            }
            let owner = actor.caller().user_id().is_some() && actor.is_owner();
            match period_lock::commit(&self.repositories, changes).await {
                Err(UseCaseError::PeriodClosed {
                    scope: PeriodScope::Month,
                    month,
                    ..
                }) if reclassified => return Err(period_lock::title_month_closed(month, owner)),
                other => other?,
            };
        }

        let mut title = self
            .repositories
            .titles
            .find(actor.company_id(), title.id())
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        if hidden {
            title.describe(PAYROLL_LINE)?;
        }
        let settlements = self
            .repositories
            .settlements
            .of_title(actor.company_id(), title.id())
            .await?;
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            if actor.has("title:read") {
                super::with_not_charged_history(
                    label_ids(std::iter::once(&title), &settlements),
                    &title,
                )
            } else {
                label_ids(std::iter::once(&title), &settlements)
            },
        )
        .await?;
        let warnings = match moved_into {
            Some(category) => self.forgiven_warnings(actor, &stored, &category).await?,
            None => Vec::new(),
        };
        Ok(UpdateTitleResponse {
            data: TitleView { title, settlements },
            labels,
            warnings,
        })
    }

    async fn forgiven_warnings(
        &self,
        actor: &Actor,
        stored: &Title,
        category: &Category,
    ) -> Result<Vec<TitleUpdateWarning>, UseCaseError> {
        if stored.kind() != TitleKind::Payable {
            return Ok(Vec::new());
        }
        let old = self
            .repositories
            .categories
            .find(actor.company_id(), stored.category_id())
            .await?;
        let withheld =
            |category: &Category| category.system_key() == Some(SystemCategory::WithheldTax);
        let mut codes = Vec::new();
        if withheld(category) && !old.as_ref().is_some_and(withheld) {
            codes.push(TitleUpdateWarningCode::ForgivenMovedToWithheldTax);
        }
        if category.is_payroll() && !old.as_ref().is_some_and(Category::is_payroll) {
            codes.push(TitleUpdateWarningCode::ForgivenMovedToPayroll);
        }
        if codes.is_empty() {
            return Ok(Vec::new());
        }
        let amount = self
            .repositories
            .settlements
            .live_not_charged_amount(actor.company_id(), stored.id())
            .await?;
        if amount <= 0 {
            return Ok(Vec::new());
        }
        Ok(codes
            .into_iter()
            .map(|code| TitleUpdateWarning {
                code,
                amount,
                category_id: category.id(),
                category_name: category.name().to_string(),
                message: FORGIVEN_MOVED_MESSAGE.to_string(),
            })
            .collect())
    }
}

/// The months of the bill's installments that change, before and after, and, with its category,
/// planting or partner, of every installment nothing was paid on: what `reversed` took from a
/// month's guide, by installment, is no payment. Its description changes nothing of a month.
fn changed_due_months(
    stored: &Title,
    title: &Title,
    reclassified: bool,
    reversed: &BTreeMap<i16, i64>,
) -> Vec<PeriodTouch> {
    let whole = reclassified || title.partner_id() != stored.partner_id();
    let by_month = |title: &Title| {
        let mut months: BTreeMap<NaiveDate, Vec<(NaiveDate, i64)>> = BTreeMap::new();
        for installment in title.installments() {
            months
                .entry(first_of_month(installment.due_on()))
                .or_default()
                .push((installment.due_on(), installment.amount()));
        }
        months
    };
    let unpaid = |month: NaiveDate| {
        stored
            .installments()
            .iter()
            .chain(title.installments())
            .filter(|installment| first_of_month(installment.due_on()) == month)
            .any(|installment| {
                installment.settled() == 0
                    || (installment.open() > 0
                        && reversed.get(&installment.number()) == Some(&installment.settled()))
            })
    };
    let (before, after) = (by_month(stored), by_month(title));
    before
        .keys()
        .chain(after.keys())
        .filter(|&month| before.get(month) != after.get(month) || (whole && unpaid(*month)))
        .map(|month| PeriodTouch::month(title.company_id(), *month))
        .collect()
}

#[cfg(test)]
mod tests {
    use shared_kernel::{DomainError, RepositoryError};

    use super::*;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal, date};
    use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    fn request(id: Uuid) -> UpdateTitleRequest {
        UpdateTitleRequest {
            id,
            version: None,
            description: None,
            category_id: None,
            installments: None,
            planting_id: None,
            machine_id: None,
            partner_id: None,
        }
    }

    fn split(first: i64, second: i64) -> Vec<InstallmentInput> {
        vec![
            InstallmentInput {
                due_on: date("2026-04-10"),
                amount: first,
            },
            InstallmentInput {
                due_on: date("2026-05-10"),
                amount: second,
            },
        ]
    }

    #[test]
    fn what_a_reversal_took_is_no_payment_and_what_was_paid_locks_no_due_month() {
        let bill = |origin| {
            let mut bill = Title::new(TitleDraft {
                company_id: Uuid::now_v7(),
                kind: TitleKind::Payable,
                partner_id: Some(Uuid::now_v7()),
                description: "Funrural retido em 03/2026",
                category_id: Uuid::now_v7(),
                origin,
                installments: drafts(&split(600, 400)),
            })
            .unwrap();
            bill.settle(1, 200).unwrap();
            bill
        };
        let locked = |stored: &Title, title: &Title, reclassified, reversed: &[(i16, i64)]| {
            changed_due_months(
                stored,
                title,
                reclassified,
                &reversed.iter().copied().collect(),
            )
            .into_iter()
            .map(|touch| touch.month)
            .collect::<Vec<_>>()
        };
        let (april, may, june) = (date("2026-04-01"), date("2026-05-01"), date("2026-06-01"));

        let guide = bill(TitleOrigin::MonthlyWithholding(Uuid::now_v7()));
        assert_eq!(
            locked(&guide, &guide, true, &[(1, 200)]),
            [april, may, april, may]
        );
        assert_eq!(locked(&guide, &guide, true, &[(1, 199)]), [may, may]);
        assert!(locked(&guide, &guide, false, &[(1, 200)]).is_empty());

        let mut moved = guide.clone();
        moved
            .redate(
                200,
                vec![
                    InstallmentDraft {
                        due_on: date("2026-05-10"),
                        amount: 600,
                    },
                    InstallmentDraft {
                        due_on: date("2026-06-10"),
                        amount: 400,
                    },
                ],
            )
            .unwrap();
        assert_eq!(
            locked(&guide, &moved, false, &[(1, 200)]),
            [april, may, may, june]
        );

        let manual = bill(TitleOrigin::Manual);
        assert_eq!(locked(&manual, &manual, true, &[]), [may, may]);
        assert!(locked(&manual, &manual, false, &[]).is_empty());
    }

    #[tokio::test]
    async fn a_closed_month_locks_its_installments_and_the_classification_of_a_bill() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let change = |installments: Vec<InstallmentInput>| UpdateTitleRequest {
            installments: Some(installments),
            ..request(title.id())
        };
        usecase
            .handle(&kit.owner(), change(split(600, 600)))
            .await
            .unwrap();
        let taxes = kit.category("Impostos");
        kit.store.close_month(kit.company_id, date("2026-04-01"));

        for refused in [
            change(split(500, 600)),
            UpdateTitleRequest {
                category_id: Some(taxes.id()),
                ..request(title.id())
            },
        ] {
            assert!(matches!(
                usecase.handle(&kit.owner(), refused).await,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-04-01")
            ));
        }
        for free in [
            change(split(600, 700)),
            UpdateTitleRequest {
                description: Some("Energia".to_string()),
                ..request(title.id())
            },
        ] {
            usecase.handle(&kit.owner(), free).await.unwrap();
        }
    }

    #[tokio::test]
    async fn the_due_date_of_a_generated_bill_does_not_leave_or_enter_a_closed_month() {
        let kit = Kit::new();
        kit.freight(true);
        let title = kit.store.live_titles()[0].clone();
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let due = |day: &str| UpdateTitleRequest {
            installments: Some(vec![InstallmentInput {
                due_on: date(day),
                amount: 80_000,
            }]),
            ..request(title.id())
        };

        for closed in ["2026-04-01", "2026-05-01"] {
            kit.store.seed(|state| state.month_closes.clear());
            kit.store.close_month(kit.company_id, date(closed));
            assert!(matches!(
                usecase.handle(&kit.owner(), due("2026-05-10")).await,
                Err(UseCaseError::PeriodClosed { month, .. }) if month == date(closed)
            ));
        }
        kit.store.seed(|state| state.month_closes.clear());
        usecase
            .handle(&kit.owner(), due("2026-05-10"))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn changes_the_description_the_category_and_the_installments() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let taxes = kit.category("Impostos");

        let updated = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["title:update"]),
                UpdateTitleRequest {
                    version: Some(0),
                    description: Some("ICMS de março".to_string()),
                    category_id: Some(taxes.id()),
                    installments: Some(split(600, 600)),
                    ..request(title.id())
                },
            )
            .await
            .unwrap()
            .data
            .title;

        assert_eq!(updated.description(), "ICMS de março");
        assert_eq!(updated.category_id(), taxes.id());
        assert_eq!(updated.amount(), 1_200);
        assert_eq!(updated.version(), 1);
    }

    #[tokio::test]
    async fn the_payee_of_a_manual_payable_is_set_later_and_cleared_while_unsettled() {
        let kit = Kit::new();
        let title = kit.payee_less_title("2026-04-10", 1_000);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let owner = kit.owner();

        let set = usecase
            .handle(
                &owner,
                UpdateTitleRequest {
                    partner_id: Some(Some(kit.supplier)),
                    ..request(title.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(set.data.title.partner_id(), Some(kit.supplier));
        assert_eq!(set.labels.partner(kit.supplier), Some("Posto Estrada"));

        let cleared = usecase
            .handle(
                &owner,
                UpdateTitleRequest {
                    partner_id: Some(None),
                    ..request(title.id())
                },
            )
            .await
            .unwrap();
        assert_eq!(cleared.data.title.partner_id(), None);
        let action = kit.store.actions().pop().unwrap();
        assert_eq!(
            action.after.as_ref().unwrap()["partner_id"],
            serde_json::Value::Null
        );
        assert_eq!(action.subject_ids, [kit.supplier]);

        assert!(matches!(
            usecase
                .handle(
                    &owner,
                    UpdateTitleRequest {
                        partner_id: Some(Some(Uuid::now_v7())),
                        ..request(title.id())
                    }
                )
                .await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn changing_the_payee_audits_the_old_and_the_new_partner_and_is_refused_after_a_settlement()
     {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.payee_less_title("2026-04-10", 1_000);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let owner = kit.owner();
        let to = |partner| UpdateTitleRequest {
            partner_id: Some(partner),
            ..request(title.id())
        };

        usecase
            .handle(&owner, to(Some(kit.supplier)))
            .await
            .unwrap();
        assert_eq!(
            kit.store.actions().pop().unwrap().subject_ids,
            [kit.supplier]
        );
        usecase
            .handle(&owner, to(Some(kit.producer)))
            .await
            .unwrap();
        assert_eq!(
            kit.store.actions().pop().unwrap().subject_ids,
            [kit.supplier, kit.producer]
        );
        usecase.handle(&owner, to(None)).await.unwrap();
        assert_eq!(
            kit.store.actions().pop().unwrap().subject_ids,
            [kit.producer]
        );

        // set again from none, then settle: a change is refused, set-from-none was allowed
        usecase
            .handle(&owner, to(Some(kit.supplier)))
            .await
            .unwrap();
        crate::application::usecases::settlement::register::RegisterSettlementUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
        )
        .handle(
            &owner,
            crate::application::usecases::settlement::register::RegisterSettlementRequest {
                card_id: None,
                installments: None,
                retry: None,
                title_id: title.id(),
                version: None,
                installment_number: 1,
                account_id: account.id(),
                amount: 400,
                interest: 0,
                discount: 0,
                settled_on: date("2026-04-12"),
            },
        )
        .await
        .unwrap();
        assert!(matches!(
            usecase.handle(&owner, to(Some(kit.producer))).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "partner_id",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_payee_cannot_be_cleared_once_the_title_has_settlements() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        crate::application::usecases::settlement::register::RegisterSettlementUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
        )
        .handle(
            &kit.owner(),
            crate::application::usecases::settlement::register::RegisterSettlementRequest {
                card_id: None,
                installments: None,
                retry: None,
                title_id: title.id(),
                version: None,
                installment_number: 1,
                account_id: account.id(),
                amount: 400,
                interest: 0,
                discount: 0,
                settled_on: date("2026-04-12"),
            },
        )
        .await
        .unwrap();

        assert!(matches!(
            UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        partner_id: Some(None),
                        ..request(title.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "partner_id",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn only_a_manual_payable_can_change_its_payee() {
        let kit = Kit::new();
        let receivable = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for partner_id in [None, Some(kit.supplier)] {
            assert!(matches!(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateTitleRequest {
                            partner_id: Some(partner_id),
                            ..request(receivable.id())
                        }
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "partner_id",
                    ..
                }))
            ));
        }

        let generated = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.producer),
            description: "Compra de Soja",
            category_id: kit.category("Compra de grão").id(),
            origin: TitleOrigin::Purchase(Uuid::now_v7()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store_title(&generated);
        for partner_id in [None, Some(kit.supplier)] {
            assert!(matches!(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateTitleRequest {
                            partner_id: Some(partner_id),
                            ..request(generated.id())
                        }
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "partner_id",
                    ..
                }))
            ));
        }
    }

    #[tokio::test]
    async fn a_generated_title_keeps_its_total() {
        let kit = Kit::new();
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.producer),
            description: "Compra de Soja",
            category_id: kit.category("Compra de grão").id(),
            origin: TitleOrigin::Purchase(Uuid::now_v7()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store_title(&title);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        installments: Some(split(500, 400)),
                        ..request(title.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_total_fixed",
                ..
            }))
        ));
        assert!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        installments: Some(split(500, 500)),
                        ..request(title.id())
                    }
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_stale_version_conflicts_and_a_settled_title_keeps_its_installments() {
        let kit = Kit::new();
        let mut title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        version: Some(7),
                        ..request(title.id())
                    }
                )
                .await,
            Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
        ));
        title.settle(1, 100).unwrap();
        kit.store_title(&title);
        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        installments: Some(split(500, 500)),
                        ..request(title.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "title_has_settlements",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_new_category_must_match_the_kind_and_updating_needs_permission() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        category_id: Some(kit.income().id()),
                        ..request(title.id())
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "category_kind_mismatch",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&["title:read"]), request(title.id()))
                .await,
            Err(UseCaseError::Forbidden("title:update"))
        ));
    }

    #[tokio::test]
    async fn the_audit_marks_the_description_before_and_after_and_names_the_partner() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);

        UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateTitleRequest {
                    description: Some("ICMS de março".to_string()),
                    ..request(title.id())
                },
            )
            .await
            .unwrap();

        let action = &kit.store.actions()[0];
        assert_typed_text_is_personal(action, &["Conta manual", "ICMS de março"]);
        assert_eq!(action.subject_ids, [kit.supplier]);
    }

    #[tokio::test]
    async fn a_brokers_payable_keeps_its_installments() {
        let kit = Kit::new();
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.broker),
            description: "Comissão de corretagem: contrato de venda de Soja (Soja 2025/26)",
            category_id: kit.expense().id(),
            origin: TitleOrigin::Brokerage(Uuid::now_v7()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-06-30"),
                amount: 5_000,
            }],
        })
        .unwrap();
        kit.store_title(&title);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let installments = |due_on: &str, amounts: &[i64]| {
            Some(
                amounts
                    .iter()
                    .map(|amount| InstallmentInput {
                        due_on: date(due_on),
                        amount: *amount,
                    })
                    .collect::<Vec<_>>(),
            )
        };

        let moved = usecase
            .handle(
                &kit.owner(),
                UpdateTitleRequest {
                    installments: installments("2026-08-01", &[5_000]),
                    ..request(title.id())
                },
            )
            .await;
        let split = usecase
            .handle(
                &kit.owner(),
                UpdateTitleRequest {
                    installments: installments("2026-06-30", &[2_500, 2_500]),
                    ..request(title.id())
                },
            )
            .await;
        let same = usecase
            .handle(
                &kit.owner(),
                UpdateTitleRequest {
                    installments: installments("2026-06-30", &[5_000]),
                    description: Some("Comissão do Valdemar".to_string()),
                    ..request(title.id())
                },
            )
            .await;

        for result in [moved, split] {
            match result {
                Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
                    assert_eq!(field, "installments");
                    assert_eq!(
                        message,
                        "A data desta conta vem do contrato. Mude a data de pagamento do corretor no contrato."
                    );
                }
                other => panic!("expected invalid installments, got {:?}", other.err()),
            }
        }
        assert_eq!(
            same.unwrap().data.title.description(),
            "Comissão do Valdemar"
        );
        assert_eq!(
            kit.store.titles()[0].installments()[0].due_on(),
            date("2026-06-30")
        );
    }

    #[tokio::test]
    async fn a_manual_payable_sets_changes_and_clears_its_planting_even_when_settled() {
        let kit = Kit::new();
        let mut title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        title.settle(1, 1_000).unwrap();
        kit.store_title(&title);
        let first = kit.planting("Talhão A", false);
        let second = kit.planting("Talhão B", false);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let plant = |planting_id| UpdateTitleRequest {
            planting_id: Some(planting_id),
            ..request(title.id())
        };

        let set = usecase
            .handle(&kit.owner(), plant(Some(first)))
            .await
            .unwrap();
        assert_eq!(set.data.title.planting_id(), Some(first));
        assert_eq!(
            set.labels.planting(first).as_deref(),
            Some("Talhão A · Soja 2025/26")
        );
        let changed = usecase
            .handle(&kit.owner(), plant(Some(second)))
            .await
            .unwrap();
        assert_eq!(changed.data.title.planting_id(), Some(second));
        let cleared = usecase.handle(&kit.owner(), plant(None)).await.unwrap();
        assert_eq!(cleared.data.title.planting_id(), None);

        let actions = kit.store.actions();
        assert_eq!(actions.len(), 3);
        assert_eq!(
            actions[2].before.as_ref().unwrap()["planting_id"],
            serde_json::json!(second)
        );
        assert_eq!(
            actions[2].after.as_ref().unwrap()["planting_id"],
            serde_json::Value::Null
        );
    }

    #[tokio::test]
    async fn a_receivable_or_a_generated_title_takes_no_planting_and_the_planting_must_exist() {
        let kit = Kit::new();
        let receivable = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
        let generated = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.supplier),
            description: "Compra",
            category_id: kit.expense().id(),
            origin: TitleOrigin::Purchase(Uuid::now_v7()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store_title(&generated);
        let payable = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let planting = kit.planting("Talhão A", false);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for id in [receivable.id(), generated.id()] {
            assert!(matches!(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateTitleRequest {
                            planting_id: Some(Some(planting)),
                            ..request(id)
                        }
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid {
                    field: "planting_id",
                    ..
                }))
            ));
        }
        for missing in [Uuid::now_v7(), kit.planting("Talhão B", true)] {
            assert!(matches!(
                usecase
                    .handle(
                        &kit.owner(),
                        UpdateTitleRequest {
                            planting_id: Some(Some(missing)),
                            ..request(payable.id())
                        }
                    )
                    .await,
                Err(UseCaseError::NotFound("planting"))
            ));
        }
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_removed_planting_already_named_keeps_its_name_and_other_changes_pass() {
        let kit = Kit::new();
        let planting = kit.planting("Talhão A", false);
        let mut title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        title.plant(Some(planting)).unwrap();
        kit.store_title(&title);
        kit.plantings.set(
            kit.company_id,
            crate::application::ports::planting_directory::PlantingInfo {
                id: planting,
                field_name: "Talhão A".to_string(),
                harvest_id: kit.harvest.id,
                removed: true,
            },
        );

        let response = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateTitleRequest {
                    description: Some("Pulverização aérea".to_string()),
                    planting_id: Some(Some(planting)),
                    ..request(title.id())
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.title.planting_id(), Some(planting));
        assert_eq!(
            response.labels.planting(planting).as_deref(),
            Some("Talhão A · Soja 2025/26")
        );
    }

    #[tokio::test]
    async fn a_manual_payable_takes_changes_and_clears_its_machine() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let first = kit.machine("Trator azul", true);
        let second = kit.machine("Caminhão", true);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        for machine in [Some(first), Some(second), None] {
            let response = usecase
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        machine_id: Some(machine),
                        ..request(title.id())
                    },
                )
                .await
                .unwrap();
            assert_eq!(response.data.title.machine_id(), machine);
        }

        let actions = kit.store.actions();
        let machines: Vec<_> = actions
            .iter()
            .map(|action| {
                (
                    action.before.as_ref().unwrap()["machine_id"].clone(),
                    action.after.as_ref().unwrap()["machine_id"].clone(),
                )
            })
            .collect();
        let null = serde_json::Value::Null;
        assert_eq!(
            machines,
            [
                (null.clone(), serde_json::json!(first)),
                (serde_json::json!(first), serde_json::json!(second)),
                (serde_json::json!(second), null),
            ]
        );
    }

    #[tokio::test]
    async fn a_receivable_or_a_generated_bill_takes_no_machine() {
        let kit = Kit::new();
        let receivable = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
        let generated = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.supplier),
            description: "Diesel",
            category_id: kit.expense().id(),
            origin: TitleOrigin::InputPurchase(Uuid::now_v7()),
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store_title(&generated);
        let machine = kit.machine("Trator azul", true);

        for id in [receivable.id(), generated.id()] {
            assert!(matches!(
                UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                    .handle(
                        &kit.owner(),
                        UpdateTitleRequest {
                            machine_id: Some(Some(machine)),
                            ..request(id)
                        }
                    )
                    .await,
                Err(UseCaseError::Domain(DomainError::Invalid { field: "machine_id", ref message }))
                    if message == "Só uma conta a pagar lançada à mão pode ter uma máquina."
            ));
        }
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn a_machine_turned_off_stays_on_its_bill_and_is_refused_on_another() {
        let kit = Kit::new();
        let machine = kit.machine("Trator velho", false);
        let mut named = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        named.name_machine(Some(machine)).unwrap();
        kit.store_title(&named);
        let other = kit.manual_title(TitleKind::Payable, "2026-04-10", 2_000);
        let usecase = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let change = |id| UpdateTitleRequest {
            description: Some("Óleo do motor".to_string()),
            machine_id: Some(Some(machine)),
            ..request(id)
        };

        let kept = usecase
            .handle(&kit.owner(), change(named.id()))
            .await
            .unwrap();
        let refused = usecase.handle(&kit.owner(), change(other.id())).await;

        assert_eq!(kept.data.title.description(), "Óleo do motor");
        assert_eq!(kept.labels.machine(machine), Some("Trator velho"));
        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Invalid { field: "machine_id", ref message }))
                if message == "Esta máquina está desativada. Escolha outra."
        ));
        assert_eq!(kit.store.actions().len(), 1);
    }

    mod forgiven {
        use super::*;
        use crate::application::usecases::not_charged::origin_guard::testing::not_charge;
        use crate::application::usecases::not_charged::reverse::{
            ReverseOffsetRequest, ReverseOffsetUseCase,
        };
        use crate::enterprise::entities::category::Category;

        fn payroll(kit: &Kit, name: &str) -> Category {
            let category = kit.category(name);
            kit.store.seed(|state| {
                for stored in &mut state.categories {
                    if stored.id() == category.id() {
                        stored.mark_payroll(true).unwrap();
                    }
                }
            });
            kit.category(name)
        }

        async fn move_to(kit: &Kit, title: &Title, category: &Category) -> UpdateTitleResponse {
            UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.member(&["title:update"]),
                    UpdateTitleRequest {
                        category_id: Some(category.id()),
                        ..request(title.id())
                    },
                )
                .await
                .unwrap()
        }

        async fn forgiven_payable(kit: &Kit, forgiven: i64) -> Title {
            let title = kit.manual_title(TitleKind::Payable, "2026-12-31", 1_000);
            not_charge(kit, &title, forgiven).await
        }

        #[tokio::test]
        async fn a_forgiven_payable_moved_into_withheld_taxes_warns_with_the_live_amount() {
            let kit = Kit::new();
            let title = forgiven_payable(&kit, 600).await;
            let taxes = kit.category("Impostos retidos");

            let response = move_to(&kit, &title, &taxes).await;

            assert_eq!(
                response.warnings,
                vec![TitleUpdateWarning {
                    code: TitleUpdateWarningCode::ForgivenMovedToWithheldTax,
                    amount: 600,
                    category_id: taxes.id(),
                    category_name: "Impostos retidos".to_string(),
                    message: FORGIVEN_MOVED_MESSAGE.to_string(),
                }]
            );
            assert_eq!(response.data.title.category_id(), taxes.id());
            assert_eq!(response.data.title.open_amount(), 400);
        }

        #[tokio::test]
        async fn a_forgiven_payable_moved_into_payroll_warns_with_the_live_amount() {
            let kit = Kit::new();
            let title = forgiven_payable(&kit, 1_000).await;
            let wages = payroll(&kit, "Manutenção");

            let response = move_to(&kit, &title, &wages).await;

            assert_eq!(
                response.warnings,
                vec![TitleUpdateWarning {
                    code: TitleUpdateWarningCode::ForgivenMovedToPayroll,
                    amount: 1_000,
                    category_id: wages.id(),
                    category_name: "Manutenção".to_string(),
                    message: FORGIVEN_MOVED_MESSAGE.to_string(),
                }]
            );
        }

        #[tokio::test]
        async fn a_fully_reversed_forgiveness_moves_with_no_warning() {
            let kit = Kit::new();
            let title = forgiven_payable(&kit, 600).await;
            let offset_id = kit.store.state().offsets[0].id();
            let title = ReverseOffsetUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    ReverseOffsetRequest {
                        id: offset_id,
                        reason: "Lançado por engano.".to_string(),
                        version: title.version(),
                    },
                )
                .await
                .unwrap()
                .data
                .title;

            let response = move_to(&kit, &title, &kit.category("Impostos retidos")).await;

            assert!(response.warnings.is_empty());
        }

        #[tokio::test]
        async fn a_move_out_a_move_between_others_or_no_move_gives_no_warning() {
            let kit = Kit::new();
            let title = forgiven_payable(&kit, 600).await;
            let into = move_to(&kit, &title, &kit.category("Impostos retidos")).await;
            assert_eq!(into.warnings.len(), 1);

            let out = move_to(&kit, &into.data.title, &kit.category("Combustível")).await;
            let between = move_to(&kit, &out.data.title, &kit.category("Manutenção")).await;
            let same = move_to(&kit, &between.data.title, &kit.category("Manutenção")).await;
            let described = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    UpdateTitleRequest {
                        description: Some("Peças do trator".to_string()),
                        ..request(title.id())
                    },
                )
                .await
                .unwrap();

            for response in [out, between, same, described] {
                assert!(response.warnings.is_empty());
            }
        }

        #[tokio::test]
        async fn a_move_from_payroll_to_payroll_or_out_of_it_gives_no_warning() {
            let kit = Kit::new();
            let title = forgiven_payable(&kit, 600).await;
            let first = payroll(&kit, "Manutenção");
            let second = payroll(&kit, "Combustível");
            let into = move_to(&kit, &title, &first).await;
            assert_eq!(into.warnings.len(), 1);

            let between = move_to(&kit, &into.data.title, &second).await;
            let out = move_to(&kit, &between.data.title, &kit.expense()).await;

            assert!(between.warnings.is_empty());
            assert!(out.warnings.is_empty());
        }

        #[tokio::test]
        async fn two_live_forgivenesses_of_one_payable_add_up_in_the_warning() {
            let kit = Kit::new();
            let title = forgiven_payable(&kit, 300).await;
            let title = not_charge(&kit, &title, 200).await;

            let response = move_to(&kit, &title, &kit.category("Impostos retidos")).await;

            assert_eq!(response.warnings.len(), 1);
            assert_eq!(response.warnings[0].amount, 500);
        }

        #[tokio::test]
        async fn a_payable_with_no_forgiveness_moves_into_both_categories_with_no_warning() {
            let kit = Kit::new();
            let title = kit.manual_title(TitleKind::Payable, "2026-12-31", 1_000);
            let wages = payroll(&kit, "Manutenção");

            let taxes = move_to(&kit, &title, &kit.category("Impostos retidos")).await;
            let payroll = move_to(&kit, &taxes.data.title, &wages).await;

            assert!(taxes.warnings.is_empty());
            assert!(payroll.warnings.is_empty());
        }

        #[tokio::test]
        async fn the_title_of_another_company_is_not_found_and_warns_nothing() {
            let kit = Kit::new();
            let title = forgiven_payable(&kit, 600).await;
            let taxes = kit.category("Impostos retidos");

            let result = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(
                    &Kit::new().owner(),
                    UpdateTitleRequest {
                        category_id: Some(taxes.id()),
                        ..request(title.id())
                    },
                )
                .await;

            assert!(matches!(result, Err(UseCaseError::NotFound(_))));
        }

        #[tokio::test]
        async fn a_receivable_never_gets_the_warning() {
            let kit = Kit::new();
            let title = kit.manual_title(TitleKind::Receivable, "2026-12-31", 1_000);
            let title = not_charge(&kit, &title, 600).await;

            let response = move_to(&kit, &title, &kit.category("Venda de grão")).await;

            assert!(response.warnings.is_empty());
        }

        #[tokio::test]
        async fn the_warned_move_keeps_the_forgiveness_and_audits_as_any_update() {
            let kit = Kit::new();
            let title = forgiven_payable(&kit, 600).await;
            let actions = kit.store.actions().len();

            let response = move_to(&kit, &title, &kit.category("Impostos retidos")).await;

            assert!(
                kit.store
                    .state()
                    .offsets
                    .iter()
                    .all(|offset| !offset.is_removed())
            );
            let audited = &kit.store.actions()[actions..];
            assert_eq!(audited.len(), 1);
            assert_eq!(audited[0].action, "finance.title.update");
            let after = audited[0].after.clone().unwrap();
            assert_eq!(
                after["category_id"],
                serde_json::json!(response.data.title.category_id())
            );
            assert!(after.get("warnings").is_none());
            assert_eq!(response.data.title.settled(), title.settled());
        }
    }
}
