use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::farm_debts::{FarmDebts, farm_debts};
use super::{LINE_LIMIT, PositionDetail, detail, load_names, require_read};
use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::repositories::traits::shareholder_repository::PartnerLines;
use crate::application::usecases::contract_advance::sees_advances;
use crate::application::usecases::document::{PAYROLL_LINE, sees_payroll};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::value_objects::calendar::today;

pub struct GetShareholderPositionRequest {
    pub partner_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareholderPosition {
    pub partner_id: Uuid,
    pub partner_name: String,
    pub as_of: NaiveDate,
    pub detail: PositionDetail,
    /// Beside the position: in none of its totals.
    pub farms: FarmDebts,
}

pub struct GetShareholderPositionResponse {
    pub data: ShareholderPosition,
}

pub struct GetShareholderPositionUseCase {
    repositories: Repositories,
    ports: Ports,
    owners: Arc<dyn OwnerDirectory>,
}

fn without_payroll(lines: &mut PartnerLines) {
    let titles = [&mut lines.open_payables, &mut lines.open_receivables];
    for line in titles.into_iter().flat_map(|section| &mut section.items) {
        if line.payroll {
            line.description = PAYROLL_LINE.to_string();
            line.category_name = None;
        }
    }
    let returns = [&mut lines.returns_to_him, &mut lines.returns_from_him];
    for line in returns.into_iter().flat_map(|section| &mut section.items) {
        if line.payroll {
            line.description = PAYROLL_LINE.to_string();
        }
    }
    for bill in lines
        .paid_bills
        .items
        .iter_mut()
        .filter(|bill| bill.payroll)
    {
        bill.description = PAYROLL_LINE.to_string();
        bill.payee_id = None;
    }
}

fn without_contracts(lines: &mut PartnerLines) {
    for line in &mut lines.advances.items {
        line.contract_id = None;
        line.contract_number = None;
    }
}

impl GetShareholderPositionUseCase {
    pub fn new(repositories: Repositories, ports: Ports, owners: Arc<dyn OwnerDirectory>) -> Self {
        Self {
            repositories,
            ports,
            owners,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetShareholderPositionRequest,
    ) -> Result<GetShareholderPositionResponse, UseCaseError> {
        require_read(actor)?;
        let company_id = actor.company_id();
        let partner_id = request.partner_id;
        let mut snapshot = self
            .repositories
            .shareholders
            .position(company_id, Some(partner_id), LINE_LIMIT)
            .await?;
        if !snapshot.shareholder_ids.contains(&partner_id) {
            return Err(UseCaseError::NotFound("partner"));
        }
        if !sees_payroll(actor) {
            snapshot.lines.values_mut().for_each(without_payroll);
        }
        if !sees_advances(actor) {
            snapshot.lines.values_mut().for_each(without_contracts);
        }
        let partner_name = self
            .ports
            .partners
            .names(company_id, &[partner_id])
            .await?
            .remove(&partner_id)
            .ok_or(UseCaseError::NotFound("partner"))?;
        let balances = self
            .ports
            .stock
            .negative_grain_balances(company_id, &[partner_id])
            .await?;
        let lines = snapshot.lines_of(partner_id);
        let names = load_names(&self.ports, company_id, &lines, &snapshot, &balances).await?;
        let farms = farm_debts(
            &self.repositories,
            &self.ports,
            self.owners.as_ref(),
            actor,
            partner_id,
        )
        .await?;
        Ok(GetShareholderPositionResponse {
            data: ShareholderPosition {
                partner_id,
                partner_name,
                as_of: today(),
                detail: detail(&snapshot, partner_id, &balances, &names)?,
                farms,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
    use crate::application::usecases::fixtures::date;
    use crate::application::usecases::shareholder::fixtures::Shareholders;
    use crate::enterprise::entities::contract_advance::AdvanceMoveTarget;
    use crate::enterprise::entities::input_purchase::{
        InputPurchase, InputPurchaseDraft, InputPurchaseItem,
    };
    use crate::enterprise::entities::settlement::Settlement;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::title_kind::TitleKind;
    use crate::enterprise::value_objects::title_origin::{TitleOrigin, TitleOriginKind};

    async fn position(
        kit: &Shareholders,
        partner_id: Uuid,
    ) -> Result<ShareholderPosition, UseCaseError> {
        position_as(
            kit,
            &kit.kit.member(&["shareholder_account:read"]),
            partner_id,
        )
        .await
    }

    async fn position_as(
        kit: &Shareholders,
        actor: &Actor,
        partner_id: Uuid,
    ) -> Result<ShareholderPosition, UseCaseError> {
        GetShareholderPositionUseCase::new(
            kit.kit.repositories.clone(),
            kit.kit.ports.clone(),
            Arc::new(FakeOwnerDirectory::default()),
        )
        .handle(actor, GetShareholderPositionRequest { partner_id })
        .await
        .map(|response| response.data)
    }

    #[tokio::test]
    async fn the_example_of_ac_27_is_in_favour_of_the_company() {
        let kit = Shareholders::new();
        kit.open_payable(kit.magno, 15_000_000);
        let bill = kit.paid_bill(4_000_000);
        kit.mark(&bill, kit.magno);
        kit.grain_debt(kit.magno, -194_059_800);
        kit.price(kit.magno, 6_000);

        let position = position(&kit, kit.magno).await.unwrap();
        let detail = &position.detail;

        assert_eq!(position.partner_name, "Magno Antônio Moreira Lemos");
        assert_eq!(detail.open_payables.total, 15_000_000);
        assert_eq!(detail.paid_bills.total, 4_000_000);
        assert_eq!(detail.grain_debts.total, 19_405_980);
        assert_eq!(
            detail.grain_debts.items[0].reference_value,
            Some(19_405_980)
        );
        assert_eq!(detail.grain_debts.items[0].quantity_grams, 194_059_800);
        assert_eq!(
            detail.grain_debts.items[0].product_name.as_deref(),
            Some("Milho")
        );
        assert_eq!(
            detail.grain_debts.items[0].harvest_name.as_deref(),
            Some("Milho 2026")
        );
        assert_eq!(
            detail.grain_debts.items[0]
                .reference_price
                .as_ref()
                .and_then(|price| price.set_by_name.as_deref()),
            Some("Lauro")
        );
        assert_eq!(detail.totals.company_owes, 15_000_000);
        assert_eq!(detail.totals.shareholder_owes, 23_405_980);
        assert_eq!(detail.totals.net, -8_405_980);
        assert!(!detail.totals.grain_value_missing);
    }

    #[tokio::test]
    async fn the_net_is_in_favour_of_the_shareholder_or_zero() {
        let kit = Shareholders::new();
        kit.open_payable(kit.magno, 5_000);
        kit.open_receivable(kit.magno, 2_000);
        kit.open_payable(kit.clovis, 3_000);
        kit.open_receivable(kit.clovis, 3_000);

        assert_eq!(
            position(&kit, kit.magno).await.unwrap().detail.totals.net,
            3_000
        );
        assert_eq!(
            position(&kit, kit.clovis).await.unwrap().detail.totals.net,
            0
        );
    }

    #[tokio::test]
    async fn without_a_price_the_grain_debt_has_no_value_and_the_net_says_so() {
        let kit = Shareholders::new();
        kit.grain_debt(kit.magno, -60_000);

        let detail = position(&kit, kit.magno).await.unwrap().detail;

        assert_eq!(detail.grain_debts.items[0].quantity_grams, 60_000);
        assert_eq!(detail.grain_debts.items[0].reference_price, None);
        assert_eq!(detail.grain_debts.items[0].reference_value, None);
        assert_eq!(detail.grain_debts.total, 0);
        assert!(detail.totals.grain_value_missing);
    }

    #[tokio::test]
    async fn grain_debts_without_a_harvest_or_a_known_product_come_last() {
        let kit = Shareholders::new();
        let unknown = Uuid::now_v7();
        kit.kit
            .stock
            .set(kit.kit.company_id, unknown, Some(kit.magno), None, -1_000);
        kit.kit.stock.set(
            kit.kit.company_id,
            kit.kit.corn.id,
            Some(kit.magno),
            None,
            -2_000,
        );
        kit.grain_debt(kit.magno, -3_000);

        let detail = position(&kit, kit.magno).await.unwrap().detail;

        assert_eq!(
            detail
                .grain_debts
                .items
                .iter()
                .map(|debt| (debt.product_id, debt.harvest_id))
                .collect::<Vec<_>>(),
            [
                (kit.kit.corn.id, Some(kit.kit.corn_harvest.id)),
                (kit.kit.corn.id, None),
                (unknown, None),
            ]
        );
    }

    #[tokio::test]
    async fn the_purchase_line_shows_gross_withheld_and_net() {
        let kit = Shareholders::new();
        let purchase =
            crate::application::repositories::traits::shareholder_repository::PurchaseBreakdown {
                purchase_id: Uuid::now_v7(),
                occurred_on: crate::application::usecases::fixtures::date("2026-09-16"),
                gross_value: 15_248_550,
                withheld: 248_550,
            };
        let line = crate::application::repositories::traits::shareholder_repository::TitleLine {
            title_id: Uuid::now_v7(),
            partner_id: kit.magno,
            description: "Compra".to_string(),
            origin: TitleOriginKind::Purchase,
            category_name: None,
            payroll: false,
            next_due_on: None,
            amount: 15_000_000,
            settled_amount: 0,
            encontro_amount: 0,
            reversed_amount: 0,
            open_amount: 15_000_000,
            purchase: Some(purchase),
        };

        let view = super::super::title_line(line.clone()).unwrap();
        let too_large = super::super::title_line(
            crate::application::repositories::traits::shareholder_repository::TitleLine {
                open_amount: i128::from(i64::MAX) + 1,
                ..line
            },
        );

        let purchase = view.purchase.unwrap();
        assert_eq!(
            (purchase.gross_value, purchase.withheld, purchase.net_value),
            (15_248_550, 248_550, 15_000_000)
        );
        assert!(matches!(
            too_large,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "position",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn the_latest_reference_price_wins() {
        let kit = Shareholders::new();
        kit.grain_debt(kit.magno, -60_000);
        kit.price(kit.magno, 5_000);
        kit.price(kit.magno, 6_000);

        let detail = position(&kit, kit.magno).await.unwrap().detail;

        assert_eq!(detail.grain_debts.items[0].reference_value, Some(6_000));
        assert_eq!(kit.kit.store.state().shareholder_prices.len(), 2);
    }

    #[tokio::test]
    async fn salaries_are_never_what_the_company_owes() {
        let kit = Shareholders::new();
        kit.title(
            TitleKind::Payable,
            Some(kit.magno),
            TitleOrigin::EmployeePayment(Uuid::now_v7()),
            9_000,
        );
        let manual = kit.open_payable(kit.magno, 1_000);

        let detail = position(&kit, kit.magno).await.unwrap().detail;

        assert_eq!(
            detail
                .open_payables
                .items
                .iter()
                .map(|line| line.title_id)
                .collect::<Vec<_>>(),
            [manual.id()]
        );
        assert_eq!(detail.open_payables.total, 1_000);
    }

    #[tokio::test]
    async fn drying_cleaning_and_service_fees_are_left_out_and_a_manual_charge_counts() {
        let kit = Shareholders::new();
        for origin in [
            TitleOrigin::Withdrawal(Uuid::now_v7()),
            TitleOrigin::ServiceStatement(Uuid::now_v7()),
            TitleOrigin::WaiverShortfallCharge(Uuid::now_v7()),
        ] {
            kit.title(TitleKind::Receivable, Some(kit.magno), origin, 7_000);
        }
        let quirera = kit.open_receivable(kit.magno, 2_500);

        let detail = position(&kit, kit.magno).await.unwrap().detail;

        assert_eq!(
            detail
                .open_receivables
                .items
                .iter()
                .map(|line| (line.title_id, line.origin))
                .collect::<Vec<_>>(),
            [(quirera.id(), TitleOriginKind::Manual)]
        );
        assert_eq!(detail.totals.shareholder_owes, 2_500);
    }

    #[tokio::test]
    async fn a_payable_already_paid_to_him_is_left_out_and_a_partial_one_counts_its_open_part() {
        let kit = Shareholders::new();
        let paid = kit.open_payable(kit.magno, 4_000);
        kit.settle(&paid, 4_000, 0, 0, "2026-10-01");
        let partial = kit.open_payable(kit.magno, 10_000);
        kit.settle(&partial, 3_000, 0, 0, "2026-10-01");

        let detail = position(&kit, kit.magno).await.unwrap().detail;

        assert_eq!(detail.open_payables.items.len(), 1);
        let line = &detail.open_payables.items[0];
        assert_eq!(line.title_id, partial.id());
        assert_eq!(
            (line.amount, line.settled_amount, line.open_amount),
            (10_000, 3_000, 7_000)
        );
        assert_eq!(detail.totals.company_owes, 7_000);
    }

    #[tokio::test]
    async fn what_he_was_paid_of_an_undone_purchase_is_his_to_return_only_with_the_switch_on() {
        for undone_left_zero in [false, true] {
            let kit = Shareholders::new();
            let mut purchase = InputPurchase::new(InputPurchaseDraft {
                company_id: kit.kit.company_id,
                supplier_id: kit.magno,
                invoice_number: None,
                purchased_on: date("2026-07-10"),
                category_id: kit.kit.expense().id(),
                items: vec![InputPurchaseItem::new(kit.kit.diesel.id, 1, 10_000).unwrap()],
            })
            .unwrap();
            let bill = kit.title(
                TitleKind::Payable,
                Some(kit.magno),
                TitleOrigin::InputPurchase(purchase.id()),
                10_000,
            );
            kit.settle(&bill, 4_000, 100, 0, "2026-08-10");
            purchase.undo(true);
            kit.kit.store.seed(|state| {
                state.input_purchases.push(purchase);
                state.undone_left_zero = undone_left_zero;
            });

            let detail = position(&kit, kit.magno).await.unwrap().detail;

            let totals = (detail.totals.company_owes, detail.totals.shareholder_owes);
            let lines: Vec<_> = detail
                .returns_from_him
                .items
                .iter()
                .map(|line| (line.title_id, line.amount, line.last_settled_on))
                .collect();
            if undone_left_zero {
                assert_eq!(totals, (0, 4_100));
                assert_eq!(lines, [(bill.id(), 4_100, date("2026-08-10"))]);
            } else {
                assert_eq!(totals, (6_000, 0));
                assert_eq!(lines.len(), 0);
            }
        }
    }

    #[tokio::test]
    async fn a_marked_bill_counts_what_was_paid_with_interest_less_discount() {
        let kit = Shareholders::new();
        let bill = kit.title(TitleKind::Payable, None, TitleOrigin::Manual, 10_000);
        kit.settle(&bill, 6_000, 500, 0, "2026-08-01");
        kit.settle(&bill, 4_000, 0, 200, "2026-08-10");
        kit.mark(&bill, kit.magno);

        let detail = position(&kit, kit.magno).await.unwrap().detail;
        let line = &detail.paid_bills.items[0];

        assert_eq!(line.paid_amount, 10_300);
        assert_eq!(
            line.line.last_settled_on,
            Some(crate::application::usecases::fixtures::date("2026-08-10"))
        );
        assert_eq!(line.payee_name, None);
        assert_eq!(line.marked_by_name.as_deref(), Some("Lauro"));
        assert_eq!(detail.totals.shareholder_owes, 10_300);
    }

    #[tokio::test]
    async fn a_reversed_settlement_lowers_the_marked_bill() {
        let kit = Shareholders::new();
        let bill = kit.title(TitleKind::Payable, None, TitleOrigin::Manual, 10_000);
        kit.settle(&bill, 6_000, 0, 0, "2026-08-01");
        let reversed = kit.settle(&bill, 4_000, 0, 0, "2026-08-10");
        kit.mark(&bill, kit.magno);
        kit.kit.store.seed(|state| {
            if let Some(settlement) = state
                .settlements
                .iter_mut()
                .find(|settlement| settlement.id() == reversed.id())
            {
                settlement.remove("Lançada em duplicidade.");
            }
        });

        let detail = position(&kit, kit.magno).await.unwrap().detail;

        assert_eq!(detail.paid_bills.items[0].paid_amount, 6_000);
        assert_eq!(detail.totals.shareholder_owes, 6_000);
    }

    #[tokio::test]
    async fn a_barter_offset_on_a_marked_bill_is_not_what_the_company_paid() {
        let kit = Shareholders::new();
        let bill = kit.title(TitleKind::Payable, None, TitleOrigin::Manual, 10_000);
        kit.settle(&bill, 6_000, 0, 0, "2026-08-01");
        let offset = Settlement::offset(
            kit.kit.company_id,
            Uuid::now_v7(),
            bill.id(),
            1,
            4_000,
            crate::application::usecases::fixtures::date("2026-08-02"),
        )
        .unwrap();
        kit.kit.store.seed(|state| state.settlements.push(offset));
        kit.mark(&bill, kit.magno);

        let detail = position(&kit, kit.magno).await.unwrap().detail;

        assert_eq!(detail.paid_bills.items[0].paid_amount, 6_000);
    }

    #[tokio::test]
    async fn an_unmarked_bill_and_another_shareholders_bill_are_left_out() {
        let kit = Shareholders::new();
        let unmarked = kit.paid_bill(1_000);
        let mut mark = kit.mark(&unmarked, kit.magno);
        mark.unmark(kit.clerk, "Engano").unwrap();
        kit.kit
            .store
            .seed(|state| state.shareholder_marks = vec![mark]);
        let clovis_bill = kit.paid_bill(2_000);
        kit.mark(&clovis_bill, kit.clovis);

        let detail = position(&kit, kit.magno).await.unwrap().detail;

        assert!(detail.paid_bills.items.is_empty());
        assert_eq!(detail.totals.shareholder_owes, 0);
    }

    #[tokio::test]
    async fn the_lists_stop_at_500_lines_and_the_totals_cover_every_line() {
        let kit = Shareholders::new();
        for _ in 0..501 {
            kit.open_payable(kit.magno, 100);
        }

        let detail = position(&kit, kit.magno).await.unwrap().detail;

        assert_eq!(detail.open_payables.items.len(), 500);
        assert!(detail.open_payables.truncated);
        assert_eq!(detail.open_payables.total, 50_100);
        assert_eq!(detail.totals.company_owes, 50_100);
        assert!(!detail.open_receivables.truncated);
    }

    #[tokio::test]
    async fn a_sum_that_overflows_answers_invalid() {
        let kit = Shareholders::new();
        kit.grain_debt(kit.magno, i64::MIN + 1);
        kit.price(kit.magno, 10_000_000_000_000);

        assert!(matches!(
            position(&kit, kit.magno).await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "position",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn a_partner_who_is_not_a_current_shareholder_is_not_found() {
        let kit = Shareholders::new();
        let other = Shareholders::new();

        for partner_id in [kit.kit.producer, other.magno, Uuid::now_v7()] {
            assert!(matches!(
                position(&kit, partner_id).await,
                Err(UseCaseError::NotFound("partner"))
            ));
        }
        kit.kit.partners.remove(kit.kit.company_id, kit.clovis);
        assert!(matches!(
            position(&kit, kit.clovis).await,
            Err(UseCaseError::NotFound("partner"))
        ));
    }

    #[tokio::test]
    async fn another_companys_titles_never_count() {
        let kit = Shareholders::new();
        kit.title_of(
            Uuid::now_v7(),
            TitleKind::Receivable,
            Some(kit.magno),
            TitleOrigin::Manual,
            "2026-09-30",
            9_000,
        );

        let detail = position(&kit, kit.magno).await.unwrap().detail;

        assert!(detail.open_receivables.items.is_empty());
        assert_eq!(detail.totals.net, 0);
    }

    #[tokio::test]
    async fn requires_shareholder_account_read_and_writes_nothing() {
        let kit = Shareholders::new();

        assert!(matches!(
            position_as(&kit, &kit.kit.member(&["title:read"]), kit.magno).await,
            Err(UseCaseError::Forbidden("shareholder_account:read"))
        ));
        position_as(&kit, &kit.kit.owner(), kit.magno)
            .await
            .unwrap();
        assert_eq!(kit.kit.store.commits(), 0);
        assert!(kit.kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn an_advance_not_deducted_yet_is_his_debt_and_deducting_it_keeps_the_net() {
        let kit = Shareholders::new();
        let bill = kit.open_payable(kit.magno, 4_800_000);
        let advance = kit.advance(ContractKind::Purchase, kit.magno, 2_000_000);

        let before = position(&kit, kit.magno).await.unwrap().detail;

        assert_eq!(before.advances.total, 2_000_000);
        assert_eq!(before.totals.shareholder_owes, 2_000_000);
        assert_eq!(before.totals.net, 2_800_000);

        kit.settle(&bill, 2_000_000, 0, 0, "2026-03-01");
        let target = AdvanceMoveTarget::Deduction {
            offset_id: Uuid::now_v7(),
        };
        kit.take(&advance, target, 2_000_000);

        let after = position(&kit, kit.magno).await.unwrap().detail;
        assert!(after.advances.items.is_empty());
        assert_eq!(after.totals.shareholder_owes, 0);
        assert_eq!(after.totals.net, 2_800_000);
    }

    #[tokio::test]
    async fn what_is_left_on_a_closed_contract_still_counts_named_only_to_who_sees_advances() {
        let kit = Shareholders::new();
        let advance = kit.advance(ContractKind::Purchase, kit.magno, 2_000_000);
        kit.give_back(&advance, 500_000);
        kit.kit.store.seed(|state| state.contracts[0].close());
        let reader = kit
            .kit
            .member(&["shareholder_account:read", "contract:read", "title:read"]);
        let no_titles = kit
            .kit
            .member(&["shareholder_account:read", "contract:read"]);

        let named = position_as(&kit, &reader, kit.magno).await.unwrap().detail;
        let blind = position_as(&kit, &no_titles, kit.magno)
            .await
            .unwrap()
            .detail;

        assert_eq!(named.advances.items.len(), 1);
        let line = &named.advances.items[0];
        assert_eq!(line.contract_id, Some(advance.contract_id));
        assert_eq!((line.closed, line.balance), (true, 1_500_000));
        assert_eq!(blind.advances.items[0].contract_id, None);
        assert_eq!(blind.advances.items[0].contract_number, None);
        assert_eq!(blind.advances.items[0].balance, 1_500_000);
        assert_eq!(blind.totals, named.totals);
    }

    #[tokio::test]
    async fn a_sale_contract_or_another_partners_advance_is_not_his_debt() {
        let kit = Shareholders::new();
        kit.advance(ContractKind::Sale, kit.magno, 1_000);
        kit.advance(ContractKind::Purchase, kit.clovis, 2_000);
        kit.advance(ContractKind::Purchase, kit.kit.producer, 3_000);

        let detail = position(&kit, kit.magno).await.unwrap().detail;

        assert!(detail.advances.items.is_empty());
        assert_eq!(detail.totals.net, 0);
    }
}
