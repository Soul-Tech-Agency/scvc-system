use chrono::Datelike;

use super::origin_guard::testing::not_charge;
use crate::application::usecases::category::report::{
    CategoryReportRequest, CategoryReportUseCase,
};
use crate::application::usecases::expense_report::{ExpenseReportRequest, ExpenseReportUseCase};
use crate::application::usecases::fixtures::Kit;
use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::title_kind::TitleKind;

fn month() -> (chrono::NaiveDate, chrono::NaiveDate) {
    let today = today();
    let from = today.with_day(1).unwrap();
    let to = (from + chrono::Months::new(1)).pred_opt().unwrap();
    (from, to)
}

fn pay_with_money(kit: &Kit, title: &Title, amount: i64) {
    let account = kit.account("Caixa", 0);
    let settlement = Settlement::new(SettlementDraft {
        company_id: kit.company_id,
        title_id: title.id(),
        installment_number: 1,
        account_id: account.id(),
        amount,
        interest: 0,
        discount: 0,
        settled_on: today(),
    })
    .unwrap();
    let stored = kit
        .store
        .titles()
        .into_iter()
        .find(|stored| stored.id() == title.id())
        .unwrap();
    kit.pay(&stored, amount);
    kit.store
        .seed(|state| state.settlements.push(settlement.clone()));
}

#[tokio::test]
async fn the_category_report_shows_a_not_charged_apart_and_never_inside_done() {
    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Receivable, "2026-12-31", 1_000);
    not_charge(&kit, &title, 400).await;
    pay_with_money(&kit, &title, 300);
    let (from, to) = month();

    let report = CategoryReportUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), CategoryReportRequest { from, to })
        .await
        .unwrap();

    let line = report
        .data
        .iter()
        .find(|line| line.category.id() == title.category_id())
        .unwrap();
    assert_eq!((line.done, line.not_charged), (300, 400));
}

#[tokio::test]
async fn the_category_report_shows_a_creditor_forgiveness_apart() {
    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Payable, "2026-12-31", 1_000);
    not_charge(&kit, &title, 1_000).await;
    let (from, to) = month();

    let report = CategoryReportUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), CategoryReportRequest { from, to })
        .await
        .unwrap();

    let line = report
        .data
        .iter()
        .find(|line| line.category.id() == title.category_id())
        .unwrap();
    assert_eq!((line.done, line.not_charged), (0, 1_000));
}

#[tokio::test]
async fn the_expense_report_never_counts_a_creditor_forgiveness_as_paid() {
    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Payable, "2026-12-31", 1_000);
    not_charge(&kit, &title, 400).await;
    pay_with_money(&kit, &title, 300);
    let (from, to) = month();

    let report = ExpenseReportUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle_on(&kit.owner(), ExpenseReportRequest { from, to }, today())
        .await
        .unwrap();

    let line = report
        .categories
        .iter()
        .find(|line| line.category_id == title.category_id())
        .unwrap();
    assert_eq!(line.amounts.paid, 300);
    assert_eq!(line.amounts.offset_paid, 0);
}
