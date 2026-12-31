use chrono::{DateTime, Utc};
use shared_kernel::DomainError;

use super::*;
use crate::application::usecases::category::report::{
    CategoryReportRequest, CategoryReportUseCase,
};
use crate::application::usecases::fixtures::{Kit, date};
use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

const MARCH: (&str, &str) = ("2026-03-01", "2026-03-31");
const TODAY: &str = "2026-11-07";

pub(crate) struct Books<'a> {
    pub(crate) kit: &'a Kit,
    pub(crate) account: Uuid,
}

impl<'a> Books<'a> {
    pub(crate) fn new(kit: &'a Kit) -> Self {
        kit.categories();
        let account = crate::enterprise::entities::account::Account::new(
            kit.company_id,
            "Caixa",
            crate::enterprise::value_objects::account_kind::AccountKind::Cash,
            None,
            0,
            date("2020-01-01"),
        )
        .unwrap();
        kit.store.seed(|state| state.accounts.push(account.clone()));
        Self {
            kit,
            account: account.id(),
        }
    }

    pub(crate) fn category(&self, name: &str, payroll: bool) -> Category {
        let mut category = Category::new(self.kit.company_id, name, CategoryKind::Expense).unwrap();
        category.mark_payroll(payroll).unwrap();
        self.kit
            .store
            .seed(|state| state.categories.push(category.clone()));
        category
    }

    pub(crate) fn system(&self, name: &str) -> Category {
        self.kit.category(name)
    }

    pub(crate) fn update(&self, category: &Category) {
        self.kit.store.seed(|state| {
            state
                .categories
                .retain(|stored| stored.id() != category.id());
            state.categories.push(category.clone());
        });
    }

    pub(crate) fn payable(
        &self,
        category: &Category,
        payee: Uuid,
        origin: TitleOrigin,
        due: &[(&str, i64)],
    ) -> Title {
        self.payable_to(category, Some(payee), origin, due)
    }

    /// A payable with an optional payee (#73: a payable may have none).
    pub(crate) fn payable_to(
        &self,
        category: &Category,
        payee: Option<Uuid>,
        origin: TitleOrigin,
        due: &[(&str, i64)],
    ) -> Title {
        let title = Title::new(TitleDraft {
            company_id: self.kit.company_id,
            kind: TitleKind::Payable,
            partner_id: payee,
            description: "Conta",
            category_id: category.id(),
            origin,
            installments: due
                .iter()
                .map(|(due_on, amount)| InstallmentDraft {
                    due_on: date(due_on),
                    amount: *amount,
                })
                .collect(),
        })
        .unwrap();
        self.kit.store_title(&title);
        title
    }

    pub(crate) fn pay(
        &self,
        title: &Title,
        amount: i64,
        interest: i64,
        discount: i64,
        on: &str,
    ) -> Settlement {
        let settlement = Settlement::new(SettlementDraft {
            company_id: self.kit.company_id,
            title_id: title.id(),
            installment_number: 1,
            account_id: self.account,
            amount,
            interest,
            discount,
            settled_on: date(on),
        })
        .unwrap();
        self.kit
            .store
            .seed(|state| state.settlements.push(settlement.clone()));
        settlement
    }

    pub(crate) fn offset(&self, title: &Title, amount: i64, on: &str) {
        let settlement = Settlement::offset(
            self.kit.company_id,
            Uuid::now_v7(),
            title.id(),
            1,
            amount,
            date(on),
        )
        .unwrap();
        self.kit
            .store
            .seed(|state| state.settlements.push(settlement));
    }

    /// #140: a "Não cobrar" offset of `purpose` and its settlement on the payable, live or
    /// reversed.
    pub(crate) fn not_charge(
        &self,
        title: &Title,
        purpose: crate::enterprise::value_objects::offset_purpose::OffsetPurpose,
        amount: i64,
        on: &str,
        reversed: bool,
    ) {
        use crate::enterprise::entities::offset::{Offset, OffsetRecord};

        let at = reversed.then(Utc::now);
        let author = Uuid::now_v7();
        let offset = Offset::restore(OffsetRecord {
            id: Uuid::now_v7(),
            company_id: self.kit.company_id,
            purpose,
            contract_id: None,
            sale_id: None,
            amount,
            settled_on: date(on),
            created_at: Utc::now(),
            deleted_at: at,
            reason: Some("Combinado com o credor: perdoado.".to_string()),
            created_by: Some(author),
            reversed_by: reversed.then_some(author),
            reversal_reason: reversed.then(|| "Lançado por engano.".to_string()),
            intercompany_settlement_id: None,
            reason_code: None,
            purchase_id: None,
        })
        .unwrap();
        let mut settlement = Settlement::offset(
            self.kit.company_id,
            offset.id(),
            title.id(),
            1,
            amount,
            date(on),
        )
        .unwrap();
        if reversed {
            settlement.remove("Lançada em duplicidade.");
        }
        self.kit.store.seed(|state| {
            state.offsets.push(offset.clone());
            state.settlements.push(settlement.clone());
        });
    }

    pub(crate) fn forgive(&self, title: &Title, amount: i64, on: &str) {
        self.not_charge(
            title,
            crate::enterprise::value_objects::offset_purpose::OffsetPurpose::CreditorForgave,
            amount,
            on,
            false,
        );
    }

    pub(crate) fn spend(&self, category: &Category, amount: i64, on: &str) -> Transaction {
        let transaction = Transaction::new(TransactionDraft {
            company_id: self.kit.company_id,
            account_id: self.account,
            direction: CashDirection::Out,
            amount,
            occurred_on: date(on),
            description: "Lançamento",
            origin: TransactionOrigin::Manual(category.id()),
        })
        .unwrap();
        self.kit
            .store
            .seed(|state| state.transactions.push(transaction.clone()));
        transaction
    }

    pub(crate) fn remove_settlement(&self, settlement: &Settlement) {
        self.kit.store.seed(|state| {
            for stored in state.settlements.iter_mut() {
                if stored.id() == settlement.id() {
                    stored.remove("Lançada em duplicidade.");
                }
            }
        });
    }

    pub(crate) fn remove_transaction(&self, transaction: &Transaction) {
        self.kit.store.seed(|state| {
            for stored in state.transactions.iter_mut() {
                if stored.id() == transaction.id() {
                    stored.remove();
                }
            }
        });
    }

    pub(crate) fn remove_title(&self, title: &Title) {
        let mut removed = title.clone();
        removed.remove();
        self.kit.store_title(&removed);
    }

    pub(crate) fn payee(&self, name: &str) -> Uuid {
        let id = Uuid::now_v7();
        self.kit.partners.set(self.kit.company_id, id, name);
        id
    }
}

async fn report_on(
    kit: &Kit,
    actor: &Actor,
    (from, to): (&str, &str),
    today: &str,
) -> Result<ExpenseReportResponse, UseCaseError> {
    ExpenseReportUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle_on(
            actor,
            ExpenseReportRequest {
                from: date(from),
                to: date(to),
            },
            date(today),
        )
        .await
}

async fn report(kit: &Kit, actor: &Actor) -> ExpenseReportResponse {
    report_on(kit, actor, MARCH, TODAY).await.unwrap()
}

fn reader(kit: &Kit, extra: &[&str]) -> Actor {
    let mut granted = vec!["finance_report:read"];
    granted.extend_from_slice(extra);
    kit.member(&granted)
}

fn line<'a>(report: &'a ExpenseReportResponse, name: &str) -> Option<&'a ExpenseCategoryLine> {
    report
        .categories
        .iter()
        .find(|line| line.category_name == name)
}

fn identity_holds(report: &ExpenseReportResponse) {
    let mut sum = ExpenseAmounts::default();
    for line in &report.categories {
        sum.add(&line.amounts);
    }
    if let Some(personnel) = &report.personnel {
        sum.add(personnel);
    }
    assert_eq!(sum, report.total, "Σ categories + personnel = total");
}

fn amounts(paid: i64, due: i64, previous_paid: i64, year_before_paid: i64) -> ExpenseAmounts {
    ExpenseAmounts {
        paid,
        due,
        previous_paid,
        year_before_paid,
        offset_paid: 0,
        encontro_paid: 0,
        paid_by_other: 0,
        forgiven: ForgivenAmounts::default(),
    }
}

#[tokio::test]
async fn pago_is_settlements_plus_manual_out_and_due_is_installments_by_category() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let energy = books.system("Energia");
    let fuel = books.system("Combustível");
    let supplier = books.payee("Copel");
    let bill = books.payable(
        &energy,
        supplier,
        TitleOrigin::Manual,
        &[("2026-03-10", 10_000), ("2026-04-10", 5_000)],
    );
    books.pay(&bill, 9_000, 300, 100, "2026-03-12");
    books.spend(&energy, 700, "2026-03-20");
    books.spend(&fuel, 50_000, "2026-03-02");
    books.spend(&fuel, 1_000, "2026-02-02");
    books.spend(&fuel, 2_000, "2025-03-02");
    books.spend(&fuel, 4_000, "2026-04-01");

    let report = report(&kit, &reader(&kit, &[])).await;

    assert_eq!(
        report
            .categories
            .iter()
            .map(|line| line.category_name.as_str())
            .collect::<Vec<_>>(),
        ["Combustível", "Energia"],
        "by paid, descending"
    );
    assert_eq!(
        line(&report, "Energia").unwrap().amounts,
        amounts(9_900, 10_000, 0, 0)
    );
    assert_eq!(
        line(&report, "Combustível").unwrap().amounts,
        amounts(50_000, 0, 1_000, 2_000)
    );
    assert_eq!(report.total, amounts(59_900, 10_000, 1_000, 2_000));
    assert_eq!(report.personnel, None);
    assert_eq!(report.outside, OutsideLines::default());
    identity_holds(&report);
}

#[tokio::test]
async fn categories_tie_on_paid_by_name_and_rows_at_zero_everywhere_are_left_out() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    for name in ["Manutenção", "Energia", "Impostos"] {
        books.spend(&books.system(name), 500, "2026-03-05");
    }
    books.category("Sem uso", false);

    let report = report(&kit, &kit.owner()).await;

    assert_eq!(
        report
            .categories
            .iter()
            .map(|line| line.category_name.as_str())
            .collect::<Vec<_>>(),
        ["Energia", "Impostos", "Manutenção"]
    );
}

#[tokio::test]
async fn the_category_report_agrees_on_every_visible_category_ac_15() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let energy = books.system("Energia");
    let maintenance = books.system("Manutenção");
    let salaries = books.category("Folha", true);
    let payee = books.payee("Oficina");
    let repair = books.payable(
        &maintenance,
        payee,
        TitleOrigin::Manual,
        &[("2026-03-15", 8_000)],
    );
    books.pay(&repair, 8_000, 0, 0, "2026-03-15");
    let swap = books.payable(
        &energy,
        payee,
        TitleOrigin::Manual,
        &[("2026-03-20", 3_000)],
    );
    books.offset(&swap, 3_000, "2026-03-21");
    books.spend(&energy, 1_200, "2026-03-03");
    books.spend(&salaries, 40_000, "2026-03-05");
    let wage = books.payable(
        &maintenance,
        books.payee("Funcionário"),
        TitleOrigin::EmployeePayment(Uuid::now_v7()),
        &[("2026-03-31", 6_000)],
    );
    books.pay(&wage, 6_000, 0, 0, "2026-03-31");

    let expenses = report(&kit, &kit.owner()).await;
    let categories = CategoryReportUseCase::new(kit.repositories.clone())
        .handle(
            &kit.owner(),
            CategoryReportRequest {
                from: date(MARCH.0),
                to: date(MARCH.1),
            },
        )
        .await
        .unwrap()
        .data;

    let old_energy = categories
        .iter()
        .find(|line| line.category.name() == "Energia")
        .unwrap();
    let new_energy = line(&expenses, "Energia").unwrap();
    assert_eq!(
        (new_energy.amounts.paid, new_energy.amounts.due),
        (old_energy.done, old_energy.due)
    );
    let old_maintenance = categories
        .iter()
        .find(|line| line.category.name() == "Manutenção")
        .unwrap();
    assert_eq!(
        line(&expenses, "Manutenção").unwrap().amounts.paid,
        old_maintenance.done - 6_000,
        "the payroll title moves to Pessoal (AC-8)"
    );
    identity_holds(&expenses);

    let visible: i64 = categories
        .iter()
        .filter(|line| {
            line.category.kind() == CategoryKind::Expense
                && !matches!(
                    line.category.system_key(),
                    Some(SystemCategory::GrainPurchase | SystemCategory::WithheldTax)
                )
        })
        .map(|line| line.done)
        .sum();
    let without = report(&kit, &reader(&kit, &[])).await;
    assert_eq!(
        visible - without.total.paid,
        expenses.personnel.unwrap().paid,
        "Q-10 (a): the subtraction gives Pessoal back (D1-1, documented)"
    );
}

#[tokio::test]
async fn a_barter_offset_counts_as_paid_and_in_offset_paid() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let fuel = books.system("Combustível");
    let title = books.payable(
        &fuel,
        books.payee("Cooperativa"),
        TitleOrigin::Manual,
        &[("2026-03-10", 9_000)],
    );
    books.offset(&title, 4_000, "2026-03-10");
    books.pay(&title, 5_000, 0, 0, "2026-03-11");

    let report = report(&kit, &kit.owner()).await;

    let fuel = line(&report, "Combustível").unwrap();
    assert_eq!(
        (fuel.amounts.paid, fuel.amounts.offset_paid),
        (9_000, 4_000)
    );
    assert_eq!(
        (report.total.paid, report.total.offset_paid),
        (9_000, 4_000)
    );
}

#[tokio::test]
async fn a_removed_category_shows_by_name_and_removed_rows_count_nowhere() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let mut old = books.category("Arrendamento antigo", false);
    let energy = books.system("Energia");
    books.spend(&old, 2_500, "2026-03-04");
    old.remove().unwrap();
    books.update(&old);
    let payee = books.payee("Copel");
    let gone = books.payable(
        &energy,
        payee,
        TitleOrigin::Manual,
        &[("2026-03-10", 1_000)],
    );
    books.pay(&gone, 1_000, 0, 0, "2026-03-10");
    books.remove_title(&gone);
    let kept = books.payable(
        &energy,
        payee,
        TitleOrigin::Manual,
        &[("2026-03-11", 2_000)],
    );
    let reversed = books.pay(&kept, 2_000, 0, 0, "2026-03-11");
    books.remove_settlement(&reversed);
    let undone = books.spend(&energy, 300, "2026-03-12");
    books.remove_transaction(&undone);

    let report = report(&kit, &kit.owner()).await;

    let removed = line(&report, "Arrendamento antigo").unwrap();
    assert!(removed.removed);
    assert_eq!(removed.amounts.paid, 2_500);
    assert_eq!(
        line(&report, "Energia").unwrap().amounts,
        amounts(0, 2_000, 0, 0)
    );
    assert_eq!(report.total.paid, 2_500);
}

#[tokio::test]
async fn payroll_goes_to_one_personnel_line_for_whoever_may_see_it() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let maintenance = books.system("Manutenção");
    let salaries = books.category("Salários e encargos", true);
    let wage = books.payable(
        &maintenance,
        books.payee("Funcionário"),
        TitleOrigin::EmployeePayment(Uuid::now_v7()),
        &[("2026-03-31", 6_000)],
    );
    books.pay(&wage, 6_000, 0, 0, "2026-03-31");
    books.spend(&salaries, 4_000, "2026-03-05");
    books.spend(&maintenance, 1_000, "2026-03-05");

    for actor in [
        kit.owner(),
        reader(&kit, &["payroll_summary:read"]),
        reader(&kit, &["payroll:read"]),
    ] {
        let report = report(&kit, &actor).await;
        assert_eq!(report.personnel, Some(amounts(10_000, 6_000, 0, 0)));
        assert_eq!(line(&report, "Manutenção").unwrap().amounts.paid, 1_000);
        assert!(line(&report, "Salários e encargos").is_none());
        assert_eq!(report.total.paid, 11_000);
        identity_holds(&report);
    }

    let hidden = report(&kit, &reader(&kit, &[])).await;
    assert_eq!(hidden.personnel, None, "left out, not zero (AC-9)");
    assert_eq!(hidden.total, amounts(1_000, 0, 0, 0), "Total sem pessoal");
    assert!(line(&hidden, "Salários e encargos").is_none());
    identity_holds(&hidden);
}

#[tokio::test]
async fn without_the_right_no_field_holds_a_payroll_amount_t2() {
    let build = |payroll: bool| {
        let kit = Kit::new();
        let books = Books::new(&kit);
        let energy = books.system("Energia");
        let grain = books.system("Compra de grão");
        let salaries = books.category("Salários", true);
        let worker = books.payee("Funcionária");
        let shop = books.payee("Loja");
        let bill = books.payable(&energy, shop, TitleOrigin::Manual, &[("2026-03-10", 2_000)]);
        books.pay(&bill, 2_000, 0, 0, "2026-03-10");
        books.spend(&energy, 150, "2026-02-10");
        books.spend(&grain, 9_000, "2026-03-03");
        if payroll {
            let wage = books.payable(
                &energy,
                worker,
                TitleOrigin::EmployeePayment(Uuid::now_v7()),
                &[("2026-03-31", 3_000)],
            );
            books.pay(&wage, 1_000, 0, 0, "2026-03-31");
            books.offset(&wage, 2_000, "2026-02-27");
            let in_grain = books.payable(
                &grain,
                shop,
                TitleOrigin::EmployeePayment(Uuid::now_v7()),
                &[("2026-03-05", 700)],
            );
            books.offset(&in_grain, 700, "2026-03-05");
            books.spend(&salaries, 5_000, "2026-03-05");
            books.spend(&salaries, 5_000, "2025-03-05");
            let held = books.payable(&salaries, shop, TitleOrigin::Manual, &[("2026-03-20", 400)]);
            books.pay(&held, 400, 0, 0, "2026-03-20");
        }
        kit
    };
    let with = build(true);
    let without = build(false);

    let blind = |kit: &Kit| reader(kit, &["title:read"]);
    let shown = report(&with, &blind(&with)).await;
    let clean = report(&without, &blind(&without)).await;

    let strip = |mut report: ExpenseReportResponse| {
        for line in report.categories.iter_mut() {
            line.category_id = Uuid::nil();
        }
        if let Some(suppliers) = report.suppliers.as_mut() {
            for supplier in suppliers.top.iter_mut() {
                supplier.payee_id = Uuid::nil();
            }
        }
        report
    };
    assert_eq!(strip(shown.clone()), strip(clean));
    assert_eq!(
        shown.total.offset_paid, 0,
        "LOW-1: no payroll offset in total.offset_paid"
    );
    let suppliers = shown.suppliers.unwrap();
    assert_eq!(suppliers.top.len(), 1);
    assert_eq!(
        suppliers.top[0].paid, 2_000,
        "the shop ranks on its non-payroll title only"
    );
}

#[tokio::test]
async fn the_assistant_reads_the_payroll_only_over_whole_months_that_ended() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let payroll = books.category("Folha", true);
    let maintenance = books.system("Manutenção");
    books.spend(&payroll, 5_000, "2026-03-05");
    let wage = books.payable(
        &maintenance,
        books.payee("João"),
        TitleOrigin::EmployeePayment(Uuid::now_v7()),
        &[("2026-03-05", 700)],
    );
    books.pay(&wage, 700, 0, 0, "2026-03-05");
    books.spend(&maintenance, 300, "2026-03-05");
    let person = reader(&kit, &["payroll_summary:read"]);
    let assistant =
        reader(&kit, &["payroll_summary:read"]).with_assistant_connection(Uuid::now_v7());
    let read = async |actor: &Actor, (from, to): (&str, &str)| {
        let expenses = report_on(&kit, actor, (from, to), TODAY).await.unwrap();
        let by_category = CategoryReportUseCase::new(kit.repositories.clone())
            .handle(
                actor,
                CategoryReportRequest {
                    from: date(from),
                    to: date(to),
                },
            )
            .await
            .unwrap();
        let of = |name: &str| {
            by_category
                .data
                .iter()
                .find(|line| line.category.name() == name)
                .map(|line| (line.due, line.done))
        };
        (
            expenses.personnel.map(|amounts| amounts.paid),
            expenses.total.paid,
            of("Folha"),
            of("Manutenção"),
            (
                expenses.payroll_left_out.len(),
                by_category.payroll_left_out,
            ),
        )
    };
    let day = ("2026-03-05", "2026-03-05");
    let everything = (
        Some(5_700),
        6_000,
        Some((0, 5_000)),
        Some((700, 1_000)),
        (0, false),
    );

    assert_eq!(read(&assistant, MARCH).await, everything);
    assert_eq!(read(&person, day).await, everything);
    assert_eq!(
        read(&assistant, day).await,
        (None, 300, None, Some((0, 300)), (3, true))
    );
}

#[tokio::test]
async fn two_whole_months_keep_the_payroll_and_only_the_comparison_loses_it() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let payroll = books.category("Folha", true);
    let maintenance = books.system("Manutenção");
    books.spend(&payroll, 4_000, "2026-04-05");
    books.spend(&payroll, 5_000, "2026-03-05");
    books.spend(&maintenance, 300, "2026-03-05");
    books.spend(&payroll, 1_000, "2025-05-05");
    let person = reader(&kit, &["payroll_summary:read"]);
    let assistant =
        reader(&kit, &["payroll_summary:read"]).with_assistant_connection(Uuid::now_v7());
    let read = async |actor: &Actor| {
        let shown = report_on(&kit, actor, ("2026-04-01", "2026-05-31"), TODAY)
            .await
            .unwrap();
        identity_holds(&shown);
        let personnel = shown.personnel.unwrap();
        (
            personnel.paid,
            personnel.previous_paid,
            personnel.year_before_paid,
            shown.total.previous_paid,
            shown.payroll_left_out,
        )
    };

    assert_eq!(
        read(&person).await,
        (4_000, 5_000, 1_000, 5_300, Vec::new())
    );
    assert_eq!(
        read(&assistant).await,
        (
            4_000,
            0,
            1_000,
            300,
            vec![DateRange {
                from: date("2026-01-30"),
                to: date("2026-03-31"),
            }]
        )
    );
}

#[tokio::test]
async fn a_removed_payroll_category_is_still_payroll_t1() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let mut salaries = books.category("Salários antigos", true);
    books.spend(&salaries, 3_000, "2026-03-05");
    salaries.remove().unwrap();
    books.update(&salaries);

    let hidden = report(&kit, &reader(&kit, &[])).await;
    assert!(
        hidden.categories.is_empty(),
        "never in the removed category's row"
    );
    assert_eq!(hidden.total, ExpenseAmounts::default());

    let shown = report(&kit, &reader(&kit, &["payroll_summary:read"])).await;
    assert!(shown.categories.is_empty());
    assert_eq!(shown.personnel.unwrap().paid, 3_000);
}

#[tokio::test]
async fn canceled_and_removed_payroll_rows_fall_into_no_category_low_2() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let energy = books.system("Energia");
    let salaries = books.category("Salários", true);
    let canceled = books.payable(
        &energy,
        books.payee("Funcionário"),
        TitleOrigin::EmployeePayment(Uuid::now_v7()),
        &[("2026-03-31", 6_000)],
    );
    let reversed = books.pay(&canceled, 6_000, 0, 0, "2026-03-31");
    books.remove_settlement(&reversed);
    books.remove_title(&canceled);
    let undone = books.spend(&salaries, 900, "2026-03-05");
    books.remove_transaction(&undone);
    books.spend(&salaries, 1_100, "2026-03-06");

    let owner = report(&kit, &kit.owner()).await;
    assert!(owner.categories.is_empty());
    assert_eq!(owner.personnel, Some(amounts(1_100, 0, 0, 0)));

    let blind = report(&kit, &reader(&kit, &[])).await;
    assert!(blind.categories.is_empty());
    assert_eq!(blind.total, ExpenseAmounts::default());
}

#[tokio::test]
async fn payroll_wins_over_outside_and_payroll_payees_are_never_ranked_low_3_4() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let grain = books.system("Compra de grão");
    let energy = books.system("Energia");
    let worker = books.payee("Só folha");
    let both = books.payee("Folha e fornecedor");
    let paid_grain = books.payable(
        &grain,
        both,
        TitleOrigin::EmployeePayment(Uuid::now_v7()),
        &[("2026-03-10", 50_000)],
    );
    books.pay(&paid_grain, 50_000, 0, 0, "2026-03-10");
    let wage = books.payable(
        &energy,
        worker,
        TitleOrigin::EmployeePayment(Uuid::now_v7()),
        &[("2026-03-10", 70_000)],
    );
    books.pay(&wage, 70_000, 0, 0, "2026-03-10");
    let supply = books.payable(&energy, both, TitleOrigin::Manual, &[("2026-03-10", 1_000)]);
    books.pay(&supply, 1_000, 0, 0, "2026-03-10");

    let report = report(&kit, &kit.owner()).await;

    assert_eq!(
        report.outside.grain_purchase, None,
        "a payroll title in Compra de grão is Pessoal"
    );
    assert_eq!(report.personnel.unwrap().paid, 120_000);
    let suppliers = report.suppliers.unwrap();
    assert_eq!(
        suppliers.top,
        [TopSupplier {
            payee_id: both,
            payee_name: Some("Folha e fornecedor".to_string()),
            paid: 1_000,
            previous_paid: 0,
        }]
    );
    assert_eq!((suppliers.none, suppliers.others), (None, None));
}

#[tokio::test]
async fn grain_purchases_and_withheld_taxes_stay_outside_the_total_by_system_key() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let mut grain = books.system("Compra de grão");
    grain.rename("Grãos comprados").unwrap();
    books.update(&grain);
    let withheld = books.system("Impostos retidos");
    let lookalike = books.category("Compra de grão", false);
    let producer = books.payee("Produtor");
    let purchase = books.payable(
        &grain,
        producer,
        TitleOrigin::Manual,
        &[("2026-03-10", 80_000)],
    );
    books.pay(&purchase, 80_000, 0, 0, "2026-03-10");
    books.spend(&withheld, 1_500, "2026-02-10");
    books.spend(&lookalike, 300, "2026-03-10");

    let report = report(&kit, &kit.owner()).await;

    assert_eq!(
        report.outside.grain_purchase,
        Some(amounts(80_000, 80_000, 0, 0))
    );
    assert_eq!(report.outside.withheld_taxes, Some(amounts(0, 0, 1_500, 0)));
    assert_eq!(
        report
            .categories
            .iter()
            .map(|line| line.category_name.as_str())
            .collect::<Vec<_>>(),
        ["Compra de grão"],
        "a user category with the same name is an ordinary one"
    );
    assert_eq!(report.total.paid, 300);
    assert!(
        report.suppliers.unwrap().top.is_empty(),
        "outside is never ranked"
    );

    let farm = Kit::new();
    Books::new(&farm).spend(&farm.category("Energia"), 100, "2026-03-01");
    assert_eq!(
        report_on(&farm, &farm.owner(), MARCH, TODAY)
            .await
            .unwrap()
            .outside,
        OutsideLines::default()
    );
}

#[tokio::test]
async fn suppliers_are_the_top_ten_then_no_payee_then_the_others() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let energy = books.system("Energia");
    let mut payees = Vec::new();
    for n in 1..=12_i64 {
        let payee = books.payee(&format!("Fornecedor {n:02}"));
        let title = books.payable(
            &energy,
            payee,
            TitleOrigin::Manual,
            &[("2026-03-10", 1_000 * n)],
        );
        books.pay(&title, 1_000 * n, 0, 0, "2026-03-10");
        books.pay(&title, 10, 0, 0, "2026-02-10");
        payees.push(payee);
    }
    let tied = books.payee("Aaa empatado");
    let tie = books.payable(
        &energy,
        tied,
        TitleOrigin::Manual,
        &[("2026-03-10", 12_000)],
    );
    books.pay(&tie, 12_000, 0, 0, "2026-03-10");
    let previous_only = books.payee("Só fevereiro");
    let old = books.payable(
        &energy,
        previous_only,
        TitleOrigin::Manual,
        &[("2026-02-10", 77)],
    );
    books.pay(&old, 77, 0, 0, "2026-02-10");
    books.spend(&energy, 500, "2026-03-10");
    books.spend(&energy, 40, "2026-02-10");

    let report = report(&kit, &reader(&kit, &["title:read"])).await;
    let suppliers = report.suppliers.unwrap();

    assert_eq!(suppliers.top.len(), 10);
    assert_eq!(
        suppliers.top[0].payee_name.as_deref(),
        Some("Aaa empatado"),
        "ties by name"
    );
    assert_eq!(suppliers.top[1].payee_id, payees[11]);
    assert_eq!(suppliers.top[1].previous_paid, 10);
    assert_eq!(suppliers.top[9].paid, 4_000);
    assert_eq!(
        suppliers.none,
        Some(NoPayee {
            paid: 500,
            previous_paid: 40
        })
    );
    assert_eq!(
        suppliers.others,
        Some(OtherSuppliers {
            count: 3,
            paid: 1_000 + 2_000 + 3_000,
            previous_paid: 10 * 3 + 77,
        })
    );
    let ranked: i64 = suppliers.top.iter().map(|supplier| supplier.paid).sum();
    assert_eq!(ranked + 500 + 6_000, report.total.paid);

    let none = report_on(&kit, &reader(&kit, &[]), MARCH, TODAY)
        .await
        .unwrap();
    assert_eq!(none.suppliers, None, "AC-12");
}

#[tokio::test]
async fn a_payable_without_a_payee_counts_under_no_payee() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let energy = books.system("Energia");
    let shop = books.payee("Loja");
    let named = books.payable(&energy, shop, TitleOrigin::Manual, &[("2026-03-10", 1_000)]);
    books.pay(&named, 1_000, 0, 0, "2026-03-10");
    let nameless = books.payable_to(&energy, None, TitleOrigin::Manual, &[("2026-03-11", 300)]);
    books.pay(&nameless, 300, 0, 0, "2026-03-11");
    let earlier = books.payable_to(&energy, None, TitleOrigin::Manual, &[("2026-02-11", 20)]);
    books.pay(&earlier, 20, 0, 0, "2026-02-11");
    books.spend(&energy, 50, "2026-03-12");

    let report = report(&kit, &reader(&kit, &["title:read"])).await;
    let suppliers = report.suppliers.unwrap();

    assert_eq!(suppliers.top.len(), 1);
    assert_eq!(suppliers.top[0].payee_id, shop);
    assert_eq!(
        suppliers.none,
        Some(NoPayee {
            paid: 300 + 50,
            previous_paid: 20
        })
    );
    assert_eq!(suppliers.others, None);
    assert_eq!(report.total.paid, 1_000 + 300 + 50);
}

#[tokio::test]
async fn a_period_in_progress_compares_the_same_days() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let energy = books.system("Energia");
    books.spend(&energy, 100, "2026-10-07");
    books.spend(&energy, 900, "2026-10-08");
    books.spend(&energy, 30, "2025-11-07");
    books.spend(&energy, 70, "2025-11-08");
    books.spend(&energy, 5, "2026-11-07");

    let today = date_of("2026-11-08T02:30:00Z".parse::<DateTime<Utc>>().unwrap());
    assert_eq!(today, date("2026-11-07"), "Brasília is still on the 7th");
    let report = report_on(
        &kit,
        &kit.owner(),
        ("2026-11-01", "2026-11-30"),
        &today.to_string(),
    )
    .await
    .unwrap();

    assert_eq!(report.periods.compared_until(), Some(date("2026-11-07")));
    assert_eq!(report.total, amounts(5, 0, 100, 30));
}

#[tokio::test]
async fn a_calendar_year_reads_its_comparison_once() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    books.spend(&books.system("Energia"), 250, "2024-06-01");

    let report = report_on(&kit, &kit.owner(), ("2025-01-01", "2025-12-31"), TODAY)
        .await
        .unwrap();

    assert_eq!(report.periods.previous(), report.periods.year_before());
    assert_eq!(report.total, amounts(0, 0, 250, 250));
}

#[tokio::test]
async fn reading_needs_the_report_permission_and_a_valid_period() {
    let kit = Kit::new();

    assert!(matches!(
        report_on(
            &kit,
            &kit.member(&["title:read", "payroll:read"]),
            MARCH,
            TODAY
        )
        .await,
        Err(UseCaseError::Forbidden("finance_report:read"))
    ));
    for ((from, to), message) in [
        (
            ("2026-03-31", "2026-03-01"),
            "A data final não pode ser antes da inicial.",
        ),
        (
            ("2026-01-01", "2027-01-02"),
            "Escolha um período de até um ano.",
        ),
    ] {
        match report_on(&kit, &kit.owner(), (from, to), TODAY).await {
            Err(UseCaseError::Domain(DomainError::Invalid {
                field,
                message: actual,
            })) => {
                assert_eq!((field, actual.as_str()), ("to", message));
            }
            other => panic!("{from}..{to}: {:?}", other.map(|_| ())),
        }
    }
    assert!(
        report_on(&kit, &kit.owner(), ("2026-01-01", "2027-01-01"), TODAY)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn another_companys_records_never_count() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let energy = books.system("Energia");
    books.spend(&energy, 100, "2026-03-10");
    let other = Transaction::new(TransactionDraft {
        company_id: Uuid::now_v7(),
        account_id: Uuid::now_v7(),
        direction: CashDirection::Out,
        amount: 9_999,
        occurred_on: date("2026-03-10"),
        description: "Outra empresa",
        origin: TransactionOrigin::Manual(energy.id()),
    })
    .unwrap();
    kit.store.seed(|state| state.transactions.push(other));

    assert_eq!(report(&kit, &kit.owner()).await.total.paid, 100);
}

fn forgiven_amounts(forgiven: i64, previous: i64, year_before: i64) -> ForgivenAmounts {
    ForgivenAmounts {
        forgiven,
        previous_forgiven: previous,
        year_before_forgiven: year_before,
    }
}

#[tokio::test]
async fn a_payable_partly_paid_and_partly_forgiven_shows_the_forgiven_part_apart() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let fuel = books.system("Combustível");
    let title = books.payable(
        &fuel,
        books.payee("Cooperativa"),
        TitleOrigin::Manual,
        &[("2026-03-10", 9_000)],
    );
    books.pay(&title, 5_000, 0, 0, "2026-03-11");
    books.forgive(&title, 4_000, "2026-03-12");

    let report = report(&kit, &kit.owner()).await;

    let line = line(&report, "Combustível").unwrap();
    assert_eq!((line.amounts.paid, line.amounts.offset_paid), (5_000, 0));
    assert_eq!(report.total.paid, 5_000);
    let suppliers = report.suppliers.as_ref().unwrap();
    assert_eq!(suppliers.top[0].paid, 5_000);
    let forgiven = report.forgiven.as_ref().unwrap();
    assert_eq!(forgiven.categories.len(), 1);
    assert_eq!(forgiven.categories[0].category_name, "Combustível");
    assert_eq!(
        forgiven.categories[0].amounts,
        forgiven_amounts(4_000, 0, 0)
    );
    assert_eq!(forgiven.total, forgiven_amounts(4_000, 0, 0));
    identity_holds(&report);
}

#[tokio::test]
async fn a_payable_only_forgiven_adds_no_category_row_and_no_supplier() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let fuel = books.system("Combustível");
    let title = books.payable(
        &fuel,
        books.payee("Cooperativa"),
        TitleOrigin::Manual,
        &[("2026-04-10", 9_000)],
    );
    books.forgive(&title, 9_000, "2026-03-12");

    let report = report(&kit, &kit.owner()).await;

    assert!(line(&report, "Combustível").is_none());
    let suppliers = report.suppliers.as_ref().unwrap();
    assert!(suppliers.top.is_empty() && suppliers.others.is_none());
    assert_eq!(report.forgiven.unwrap().categories.len(), 1);
}

#[tokio::test]
async fn forgiveness_compares_with_the_previous_range_and_the_year_before() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let fuel = books.system("Combustível");
    let title = books.payable(
        &fuel,
        books.payee("Cooperativa"),
        TitleOrigin::Manual,
        &[("2025-03-10", 9_000)],
    );
    books.forgive(&title, 300, "2026-02-10");
    books.forgive(&title, 200, "2025-03-10");

    let report = report(&kit, &kit.owner()).await;

    assert_eq!(
        report.forgiven.unwrap().total,
        forgiven_amounts(0, 300, 200)
    );
}

#[tokio::test]
async fn a_period_in_progress_cuts_the_forgiven_comparison_on_the_same_day() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let fuel = books.system("Combustível");
    let title = books.payable(
        &fuel,
        books.payee("Cooperativa"),
        TitleOrigin::Manual,
        &[("2026-10-10", 9_000)],
    );
    books.forgive(&title, 100, "2026-10-07");
    books.forgive(&title, 900, "2026-10-08");
    books.forgive(&title, 5, "2026-11-07");

    let report = report_on(
        &kit,
        &kit.owner(),
        ("2026-11-01", "2026-11-30"),
        "2026-11-07",
    )
    .await
    .unwrap();

    assert_eq!(report.forgiven.unwrap().total, forgiven_amounts(5, 100, 0));
}

#[tokio::test]
async fn a_reversed_forgiveness_is_in_no_figure() {
    use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;

    let kit = Kit::new();
    let books = Books::new(&kit);
    let fuel = books.system("Combustível");
    let title = books.payable(
        &fuel,
        books.payee("Cooperativa"),
        TitleOrigin::Manual,
        &[("2026-06-10", 9_000)],
    );
    books.not_charge(
        &title,
        OffsetPurpose::CreditorForgave,
        4_000,
        "2026-03-12",
        true,
    );

    let report = report(&kit, &kit.owner()).await;

    assert_eq!(report.forgiven, None);
    assert!(line(&report, "Combustível").is_none());
}

#[tokio::test]
async fn forgiven_payroll_follows_the_personnel_gate() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let maintenance = books.system("Manutenção");
    let wage = books.payable(
        &maintenance,
        books.payee("Funcionário"),
        TitleOrigin::EmployeePayment(Uuid::now_v7()),
        &[("2026-03-31", 6_000)],
    );
    books.forgive(&wage, 1_000, "2026-03-31");

    let allowed = report(&kit, &reader(&kit, &["payroll_summary:read"])).await;
    let forgiven = allowed.forgiven.unwrap();
    assert_eq!(forgiven.personnel, Some(forgiven_amounts(1_000, 0, 0)));
    assert_eq!(forgiven.total, forgiven_amounts(1_000, 0, 0));
    assert!(forgiven.categories.is_empty());

    let hidden = report(&kit, &reader(&kit, &[])).await;
    assert_eq!(hidden.forgiven, None);
    assert_eq!(hidden.personnel, None);
}

#[tokio::test]
async fn a_forgiven_grain_purchase_stays_outside_the_forgiven_total() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let grain = books.system("Compra de grão");
    let energy = books.system("Energia");
    let producer = books.payee("Produtor");
    let purchase = books.payable(
        &grain,
        producer,
        TitleOrigin::Manual,
        &[("2026-06-10", 80_000)],
    );
    let bill = books.payable(
        &energy,
        producer,
        TitleOrigin::Manual,
        &[("2026-06-10", 500)],
    );
    books.forgive(&purchase, 30_000, "2026-03-10");
    books.forgive(&bill, 500, "2026-03-10");

    let report = report(&kit, &kit.owner()).await;

    let forgiven = report.forgiven.unwrap();
    assert_eq!(
        forgiven.outside.grain_purchase,
        Some(forgiven_amounts(30_000, 0, 0))
    );
    assert_eq!(forgiven.outside.withheld_taxes, None);
    assert_eq!(forgiven.total, forgiven_amounts(500, 0, 0));
    assert_eq!(report.outside.grain_purchase, None);
}

#[tokio::test]
async fn an_intercompany_not_charged_is_in_no_figure() {
    use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
    use crate::enterprise::value_objects::system_category::SystemCategory;

    let kit = Kit::new();
    let books = Books::new(&kit);
    let intercompany = Category::system(kit.company_id, SystemCategory::IntercompanyPayable);
    kit.store
        .seed(|state| state.categories.push(intercompany.clone()));
    let title = books.payable_to(
        &intercompany,
        None,
        TitleOrigin::Manual,
        &[("2026-03-10", 9_000)],
    );
    books.not_charge(
        &title,
        OffsetPurpose::IntercompanyNotCharged,
        9_000,
        "2026-03-10",
        false,
    );

    let report = report(&kit, &kit.owner()).await;

    assert_eq!(report.forgiven, None);
    assert!(report.categories.is_empty());
    assert_eq!(report.total, ExpenseAmounts::default());
}

#[tokio::test]
async fn nothing_forgiven_answers_no_block() {
    let kit = Kit::new();
    let books = Books::new(&kit);
    let fuel = books.system("Combustível");
    books.spend(&fuel, 100, "2026-03-10");

    let report = report(&kit, &kit.owner()).await;

    assert_eq!(report.forgiven, None);
}
