use uuid::Uuid;

use crate::application::usecases::fixtures::{Kit, date, sacks};
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::entities::contract_advance::{
    AdvanceMoveTarget, ContractAdvance, ContractAdvanceMove, advance_direction,
};
use crate::enterprise::entities::intercompany_payment::{
    AccountSide, ExpenseSide, IntercompanyPayment, IntercompanyPaymentData, PaymentSnapshots,
};
use crate::enterprise::entities::intercompany_refund::{
    IntercompanyRefund, RefundAccountSide, RefundExpenseSide,
};
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
use crate::enterprise::entities::shareholder_bill_mark::ShareholderBillMark;
use crate::enterprise::entities::shareholder_reference_price::ShareholderReferencePrice;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::entities::transaction::Transaction;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct Shareholders {
    pub kit: Kit,
    pub magno: Uuid,
    pub clovis: Uuid,
    pub clerk: Uuid,
    pub account: Uuid,
}

impl Shareholders {
    pub fn new() -> Self {
        let kit = Kit::new();
        let magno = Uuid::now_v7();
        let clovis = Uuid::now_v7();
        let clerk = Uuid::now_v7();
        kit.partners
            .set(kit.company_id, magno, "Magno Antônio Moreira Lemos");
        kit.partners.set(kit.company_id, clovis, "Clovis Lemos");
        kit.members.set(kit.company_id, clerk, "Lauro");
        let mut settings = Settings::defaults(kit.company_id);
        settings.set_shareholders(vec![magno, clovis]);
        kit.store.seed(|state| state.settings.push(settings));
        let account = kit.account("Caixa", 0).id();
        Self {
            kit,
            magno,
            clovis,
            clerk,
            account,
        }
    }

    pub fn title_of(
        &self,
        company_id: Uuid,
        kind: TitleKind,
        partner_id: Option<Uuid>,
        origin: TitleOrigin,
        due_on: &str,
        amount: i64,
    ) -> Title {
        let category = match kind {
            TitleKind::Payable => self.kit.expense(),
            TitleKind::Receivable => self.kit.income(),
        };
        let title = Title::new(TitleDraft {
            company_id,
            kind,
            partner_id,
            description: "Conta do sócio",
            category_id: category.id(),
            origin,
            installments: vec![InstallmentDraft {
                due_on: date(due_on),
                amount,
            }],
        })
        .unwrap();
        self.kit.store_title(&title);
        title
    }

    pub fn title(
        &self,
        kind: TitleKind,
        partner_id: Option<Uuid>,
        origin: TitleOrigin,
        amount: i64,
    ) -> Title {
        self.title_of(
            self.kit.company_id,
            kind,
            partner_id,
            origin,
            "2026-09-30",
            amount,
        )
    }

    /// Money advanced to the partner, or by him, on a new contract of 1.000 sacas.
    pub fn advance(&self, kind: ContractKind, partner_id: Uuid, amount: i64) -> ContractAdvance {
        let contract = Contract::new(
            self.kit.company_id,
            ContractTerms {
                kind,
                partner_id,
                product_id: self.kit.soybean.id,
                harvest_id: self.kit.harvest.id,
                quantity: Some(sacks(1_000)),
                agreed_value: None,
                pricing: Pricing::Fixed(12_000),
                premium: None,
                payment_modality: PaymentModality::OnDelivery,
                payment_term_days: None,
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap();
        let paid = self.entry(advance_direction(kind), amount);
        let advance = ContractAdvance::register(&contract, &paid, None, self.clerk).unwrap();
        self.kit.store.seed(|state| {
            state.contracts.push(contract);
            state.contract_advances.push(advance.clone());
        });
        advance
    }

    /// A part of the advance given back.
    pub fn give_back(&self, advance: &ContractAdvance, amount: i64) {
        let entry = self.entry(CashDirection::In, amount);
        let target = AdvanceMoveTarget::Return {
            transaction_id: entry.id(),
        };
        self.take(advance, target, amount);
    }

    pub fn take(&self, advance: &ContractAdvance, target: AdvanceMoveTarget, amount: i64) {
        let entry = ContractAdvanceMove {
            id: Uuid::now_v7(),
            company_id: advance.company_id,
            advance_id: advance.id,
            target,
            amount,
            moved_on: date("2026-03-01"),
            created_by: self.clerk,
            created_at: shared_kernel::now(),
            reversed: None,
        };
        self.kit
            .store
            .seed(|state| state.contract_advance_moves.push(entry));
    }

    fn entry(&self, direction: CashDirection, amount: i64) -> Transaction {
        let account = {
            let state = self.kit.store.state();
            let found = state.accounts.iter().find(|one| one.id() == self.account);
            found.unwrap().clone()
        };
        self.kit
            .manual_transaction(&account, direction, amount, "2026-02-05")
    }

    pub fn open_payable(&self, partner_id: Uuid, amount: i64) -> Title {
        self.title(
            TitleKind::Payable,
            Some(partner_id),
            TitleOrigin::Manual,
            amount,
        )
    }

    pub fn open_receivable(&self, partner_id: Uuid, amount: i64) -> Title {
        self.title(
            TitleKind::Receivable,
            Some(partner_id),
            TitleOrigin::Manual,
            amount,
        )
    }

    pub fn settle(
        &self,
        title: &Title,
        amount: i64,
        interest: i64,
        discount: i64,
        on: &str,
    ) -> Settlement {
        let settlement = Settlement::new(SettlementDraft {
            company_id: title.company_id(),
            title_id: title.id(),
            installment_number: 1,
            account_id: self.account,
            amount,
            interest,
            discount,
            settled_on: date(on),
        })
        .unwrap();
        let mut paid = self
            .kit
            .store
            .state()
            .titles
            .iter()
            .find(|stored| stored.id() == title.id())
            .cloned()
            .unwrap();
        paid.settle(1, amount).unwrap();
        self.kit.store_title(&paid);
        self.kit
            .store
            .seed(|state| state.settlements.push(settlement.clone()));
        settlement
    }

    pub fn paid_bill(&self, amount: i64) -> Title {
        let bill = self.title(TitleKind::Payable, None, TitleOrigin::Manual, amount);
        self.settle(&bill, amount, 0, 0, "2026-08-10");
        bill
    }

    pub fn mark(&self, title: &Title, partner_id: Uuid) -> ShareholderBillMark {
        let mark = ShareholderBillMark::new(title.company_id(), title.id(), partner_id, self.clerk);
        self.kit
            .store
            .seed(|state| state.shareholder_marks.push(mark.clone()));
        mark
    }

    /// What another company owes for a payment made for it with an account of this one.
    pub fn paid_for(&self, other: Uuid, amount: i64) -> (Title, IntercompanyPayment) {
        let id = Uuid::now_v7();
        let title = self.title(
            TitleKind::Receivable,
            None,
            TitleOrigin::IntercompanyReceivable(id),
            amount,
        );
        let payment = IntercompanyPayment::new(IntercompanyPaymentData {
            id,
            link_id: None,
            expense: Some(ExpenseSide {
                company_id: other,
                settlement_id: Uuid::now_v7(),
                payable_title_id: Uuid::now_v7(),
            }),
            account: Some(AccountSide {
                company_id: self.kit.company_id,
                account_id: self.account,
                transaction_id: Uuid::now_v7(),
                receivable_title_id: title.id(),
            }),
            snapshots: PaymentSnapshots {
                expense_company_name: "Fazenda Exemplo".to_string(),
                account_company_name: "Cerealista Exemplo".to_string(),
                account_name: "Caixa".to_string(),
                description: "Peças".to_string(),
            },
            net_amount: amount,
            settled_on: date("2026-09-01"),
            payroll: Some(false),
            created_by: self.clerk,
            created_at: chrono::Utc::now(),
            reversal: None,
        });
        self.kit
            .store
            .seed(|state| state.intercompany_payments.push(payment.clone()));
        (title, payment)
    }

    /// What another company owes for a refund it kept of something this one bought.
    pub fn refund_kept_by(&self, other: Uuid, amount: i64) -> (Title, IntercompanyRefund) {
        let id = Uuid::now_v7();
        let title = self.title(
            TitleKind::Receivable,
            None,
            TitleOrigin::IntercompanyRefundReceivable(id),
            amount,
        );
        let refund = IntercompanyRefund {
            id,
            payment_id: Uuid::now_v7(),
            amount,
            reduced_amount: 0,
            payroll: false,
            refunded_on: date("2026-09-02"),
            expense: Some(RefundExpenseSide {
                company_id: self.kit.company_id,
                refund_id: Uuid::now_v7(),
                reduction_id: None,
                receivable_id: Some(title.id()),
            }),
            account: Some(RefundAccountSide {
                company_id: other,
                transaction_id: Uuid::now_v7(),
                reduction_id: None,
                payable_id: Some(Uuid::now_v7()),
            }),
            created_by: self.clerk,
            created_at: chrono::Utc::now(),
            reversal: None,
        };
        self.kit
            .store
            .seed(|state| state.intercompany_refunds.push(refund.clone()));
        (title, refund)
    }

    pub fn grain_debt(&self, partner_id: Uuid, balance: i64) {
        self.kit.stock.set(
            self.kit.company_id,
            self.kit.corn.id,
            Some(partner_id),
            Some(self.kit.corn_harvest.id),
            balance,
        );
    }

    pub fn price(&self, partner_id: Uuid, price_per_sack: i64) -> ShareholderReferencePrice {
        let price = ShareholderReferencePrice::new(
            self.kit.company_id,
            partner_id,
            self.kit.corn.id,
            price_per_sack,
            self.clerk,
        )
        .unwrap();
        self.kit
            .store
            .seed(|state| state.shareholder_prices.push(price.clone()));
        price
    }

    pub fn marker(&self) -> shared_kernel::Actor {
        self.kit.member(&[
            "shareholder_account:read",
            "shareholder_account:post",
            "title:read",
        ])
    }
}
