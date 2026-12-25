use uuid::Uuid;

use crate::application::usecases::fixtures::{Kit, date};
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::entities::settlement::{Settlement, SettlementDraft};
use crate::enterprise::entities::shareholder_bill_mark::ShareholderBillMark;
use crate::enterprise::entities::shareholder_reference_price::ShareholderReferencePrice;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct Shareholders {
    pub kit: Kit,
    pub marco: Uuid,
    pub carlos: Uuid,
    pub clerk: Uuid,
    pub account: Uuid,
}

impl Shareholders {
    pub fn new() -> Self {
        let kit = Kit::new();
        let marco = Uuid::now_v7();
        let carlos = Uuid::now_v7();
        let clerk = Uuid::now_v7();
        kit.partners
            .set(kit.company_id, marco, "Marco Antônio Martins Ramos");
        kit.partners.set(kit.company_id, carlos, "Carlos Ramos");
        kit.members.set(kit.company_id, clerk, "Lauro");
        let mut settings = Settings::defaults(kit.company_id);
        settings.set_shareholders(vec![marco, carlos]);
        kit.store.seed(|state| state.settings.push(settings));
        let account = kit.account("Caixa", 0).id();
        Self {
            kit,
            marco,
            carlos,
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
