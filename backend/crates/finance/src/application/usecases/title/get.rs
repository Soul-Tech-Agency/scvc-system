use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use std::collections::HashMap;

use super::{TitleView, hide_payroll, label_ids};
use crate::application::ports::partner_directory::PartnerPaymentAccount;
use crate::application::repositories::traits::document_repository::RefundProof;
use crate::application::repositories::traits::purchase_withholding_repository::WaitingGuide;
use crate::application::repositories::traits::title_repository::TitleAuthor;
use crate::application::usecases::commercial::sale_bill_origins;
use crate::application::usecases::contract_advance::{
    BillAdvance, CONTRACT_ADVANCE_ACTIVE, bill_advance, sees_advances,
};
use crate::application::usecases::document::sees_payroll;
use crate::application::usecases::document::summary::{
    SettlementBlock, TitleDocumentsSummary, settlement_blocks, title_summaries,
};
use crate::application::usecases::encontro::{self, TitleEncontro};
use crate::application::usecases::paid_by_other::may_be_payroll;
use crate::application::usecases::partner_credit::{
    CUSTOMER_CREDIT_ACTIVE, NamedPartnerCredit, allow_moves, credits_of_title, require_keeper,
};
use crate::application::usecases::payment_load::{PaymentLoad, loads_to_choose};
use crate::application::usecases::refund_proof::{REFUND_PROOF_ACTIVE, asks_proof};
use crate::application::usecases::shareholder;
use crate::application::usecases::{
    Labels, Ports, Repositories, load_labels, reads_reasons, refuse_hidden_pay,
};
use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::partner_credit::PartnerCredit;
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::shareholder_bill_mark::ShareholderBillMark;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub struct GetTitleRequest {
    pub id: Uuid,
}

pub struct GetTitleResponse {
    pub data: TitleView,
    pub labels: Labels,
    pub partner_payment_account: Option<PartnerPaymentAccount>,
    pub documents: Option<TitleDocumentsSummary>,
    pub settlement_documents: HashMap<Uuid, Option<SettlementBlock>>,
    /// The settlements whose reversal still asks for the proof that the money came back.
    pub refund_proofs_missing: Vec<Uuid>,
    /// The settlements the caller may reverse keeping the money as the customer's credit.
    pub can_keep_as_credit: Vec<Uuid>,
    /// The credits of the customer of a receivable, whatever bill they came from.
    pub customer_credits: Vec<NamedPartnerCredit>,
    /// The loads to choose from when the caller reverses a payment of a fixation's bill.
    pub payment_loads: Vec<PaymentLoad>,
    /// What reversals took from this bill, the oldest first.
    pub reversals: Vec<TitleReversal>,
    /// The payments of this bill that were reversed, and whether the caller is shown why.
    pub reversed_payments: Vec<Settlement>,
    pub reads_reasons: bool,
    pub shareholder_mark: Option<TitleShareholderMark>,
    /// `None` on a payroll title for who lacks `payroll:read`.
    pub author: Option<NamedAuthor>,
    /// #140 A11.10: whether the caller may "Não cobrar" this title now.
    pub can_not_charge: bool,
    /// ADR 0048: whether the caller may record an encontro from this title now.
    pub can_encontro: bool,
    pub encontros: Vec<TitleEncontro>,
    /// On a broker's payable of a sale contract, for who reads sales: what the buyers still owe.
    pub contract_sales_open_amount: Option<i64>,
    /// On a month's withheld-tax payable, its purchases still without the producer's note.
    pub waiting_for_note: Option<WaitingGuide>,
    /// On the bill of a contract's load, for who reads contracts: what can be deducted from it.
    pub contract_advance: Option<BillAdvance>,
}

/// One reversal of the bill, whatever the installments it moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleReversal {
    pub offset: Offset,
    pub purchase: Option<ReversedPurchase>,
}

/// The purchase whose tax left a month's withheld-tax payable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReversedPurchase {
    pub id: Uuid,
    pub purchased_on: NaiveDate,
    pub product_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleShareholderMark {
    pub mark: ShareholderBillMark,
    pub partner_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedAuthor {
    pub author: Option<TitleAuthor>,
    /// `None` also when the member was removed.
    pub name: Option<String>,
}

pub struct GetTitleUseCase {
    repositories: Repositories,
    ports: Ports,
    refund_proof: bool,
    credit_active: bool,
    advances: bool,
}

impl GetTitleUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
            refund_proof: REFUND_PROOF_ACTIVE,
            credit_active: CUSTOMER_CREDIT_ACTIVE,
            advances: CONTRACT_ADVANCE_ACTIVE,
        }
    }

    /// Answers what can be deducted while a release has the advances off.
    #[cfg(test)]
    pub fn allowing_advances(mut self) -> Self {
        self.advances = true;
        self
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTitleRequest,
    ) -> Result<GetTitleResponse, UseCaseError> {
        actor.require("title:read")?;
        refuse_hidden_pay(&self.repositories, actor, request.id, "title").await?;

        let mut title = self
            .repositories
            .titles
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("title"))?;
        hide_payroll(&self.repositories, actor, vec![&mut title]).await?;
        let settlements = self
            .repositories
            .settlements
            .of_title(actor.company_id(), title.id())
            .await?;
        let reversed_payments = self
            .repositories
            .settlements
            .reversed_payments(actor.company_id(), title.id())
            .await?;
        let mut ids = super::with_not_charged_history(
            label_ids(std::iter::once(&title), &settlements),
            &title,
        );
        ids.advance_shares = sees_advances(actor);
        ids.accounts
            .extend(reversed_payments.iter().filter_map(Settlement::account_id));
        let labels = load_labels(&self.repositories, &self.ports, actor.company_id(), ids).await?;
        let partner_payment_account = match title.partner_id() {
            Some(partner_id)
                if title.kind() == TitleKind::Payable
                    && actor.has("partner_payment_account:read") =>
            {
                self.ports
                    .partners
                    .primary_payment_accounts(actor.company_id(), &[partner_id])
                    .await?
                    .remove(&partner_id)
            }
            _ => None,
        };

        let documents = title_summaries(
            &self.repositories,
            self.ports.partners.as_ref(),
            actor,
            &[title.id()],
        )
        .await?
        .remove(&title.id());
        let settlement_ids: Vec<Uuid> = settlements
            .iter()
            .map(|settlement| settlement.id())
            .collect();
        let settlement_documents = settlement_blocks(
            &self.repositories,
            actor,
            &settlement_ids,
            documents.is_some_and(|summary| summary.documents_restricted),
        )
        .await?;

        let mut refund_proofs_missing = Vec::new();
        if self.refund_proof {
            for settlement in settlements
                .iter()
                .filter(|settlement| asks_proof(title.origin(), settlement))
            {
                let proof = self
                    .repositories
                    .documents
                    .refund_proof(actor.company_id(), settlement.id())
                    .await?;
                if !matches!(proof, RefundProof::Attached(_)) {
                    refund_proofs_missing.push(settlement.id());
                }
            }
        }

        let can_keep_as_credit = if self.credit_active && require_keeper(actor).is_ok() {
            settlements
                .iter()
                .filter(|settlement| PartnerCredit::can_keep(&title, settlement))
                .map(|settlement| settlement.id())
                .collect()
        } else {
            Vec::new()
        };
        let mut customer_credits =
            credits_of_title(&self.repositories, &self.ports, actor, &title).await?;
        if self.credit_active && !customer_credits.is_empty() {
            allow_moves(&self.repositories, actor, &title, &mut customer_credits).await?;
        }

        let payment_loads = match title.origin() {
            TitleOrigin::Fixation(id) if actor.has("settlement:delete") => {
                loads_to_choose(&self.repositories, actor.company_id(), id).await?
            }
            _ => Vec::new(),
        };

        let shareholder_mark = if actor.has(shareholder::READ) {
            match self
                .repositories
                .shareholders
                .live_mark_of_title(actor.company_id(), title.id())
                .await?
            {
                Some(mark) => Some(TitleShareholderMark {
                    partner_name: self
                        .ports
                        .partners
                        .names(actor.company_id(), &[mark.partner_id()])
                        .await?
                        .remove(&mark.partner_id()),
                    mark,
                }),
                None => None,
            }
        } else {
            None
        };

        let author =
            if sees_payroll(actor) || !may_be_payroll(&self.repositories, actor, &title).await? {
                Some(self.author(actor.company_id(), title.id()).await?)
            } else {
                None
            };

        let can_not_charge = crate::application::usecases::not_charged::can_not_charge(
            &self.repositories,
            actor,
            &title,
        )
        .await?;

        let can_encontro =
            encontro::can_encontro(&self.repositories, &self.ports, actor, &title).await?;
        let encontros =
            encontro::title_encontros(&self.repositories, &self.ports, actor, &title).await?;

        let contract_sales_open_amount = match title.origin() {
            TitleOrigin::Brokerage(brokerage_id) if actor.has("sale:read") => {
                self.owed_by_buyers(actor.company_id(), brokerage_id)
                    .await?
            }
            _ => None,
        };

        let waiting_for_note = match title.origin() {
            TitleOrigin::MonthlyWithholding(_) => self
                .repositories
                .purchase_withholdings
                .guides_waiting_for_note(actor.company_id(), Some(title.id()))
                .await?
                .pop(),
            _ => None,
        };

        let contract_advance = if self.advances && sees_advances(actor) {
            bill_advance(&self.repositories, &title).await?
        } else {
            None
        };

        let reversals = self.reversals(actor.company_id(), &labels).await?;

        Ok(GetTitleResponse {
            reversals,
            contract_sales_open_amount,
            waiting_for_note,
            contract_advance,
            can_not_charge,
            can_encontro,
            encontros,
            data: TitleView { title, settlements },
            labels,
            partner_payment_account,
            documents,
            settlement_documents,
            refund_proofs_missing,
            can_keep_as_credit,
            customer_credits,
            payment_loads,
            reversed_payments,
            reads_reasons: reads_reasons(actor) && author.is_some(),
            shareholder_mark,
            author,
        })
    }

    async fn reversals(
        &self,
        company_id: Uuid,
        labels: &Labels,
    ) -> Result<Vec<TitleReversal>, UseCaseError> {
        let mut offsets: Vec<&Offset> = labels
            .offsets
            .values()
            .filter(|offset| offset.is_reversal())
            .collect();
        offsets.sort_by_key(|offset| (offset.settled_on(), offset.created_at(), offset.id()));
        let ids: Vec<Uuid> = offsets
            .iter()
            .filter_map(|offset| offset.purchase_id())
            .collect();
        let (purchases, products) = if ids.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            let purchases = self
                .repositories
                .purchases
                .find_many(company_id, &ids)
                .await?;
            let products: Vec<Uuid> = purchases.iter().map(Purchase::product_id).collect();
            (
                purchases,
                self.ports.products.find(company_id, &products).await?,
            )
        };
        Ok(offsets
            .into_iter()
            .map(|offset| TitleReversal {
                offset: offset.clone(),
                purchase: purchases
                    .iter()
                    .find(|purchase| Some(purchase.id()) == offset.purchase_id())
                    .map(|purchase| ReversedPurchase {
                        id: purchase.id(),
                        purchased_on: purchase.purchased_on(),
                        product_name: products
                            .iter()
                            .find(|product| product.id == purchase.product_id())
                            .map(|product| product.name.clone()),
                    }),
            })
            .collect())
    }

    async fn author(&self, company_id: Uuid, title_id: Uuid) -> Result<NamedAuthor, UseCaseError> {
        let author = self
            .repositories
            .titles
            .author(company_id, title_id)
            .await?;
        let name = match author {
            Some(TitleAuthor::User(id) | TitleAuthor::Assistant(id)) => self
                .ports
                .members
                .company_names(company_id, &[id])
                .await?
                .remove(&id),
            Some(TitleAuthor::Integration) | None => None,
        };
        Ok(NamedAuthor { author, name })
    }

    /// `None` for a purchase contract: nobody buys from it.
    async fn owed_by_buyers(
        &self,
        company_id: Uuid,
        brokerage_id: Uuid,
    ) -> Result<Option<i64>, UseCaseError> {
        let brokerages = self
            .repositories
            .brokerages
            .find_many(company_id, &[brokerage_id])
            .await?;
        let Some(brokerage) = brokerages.first() else {
            return Ok(None);
        };
        let contract_id = brokerage.contract_id();
        let contract = self
            .repositories
            .contracts
            .find(company_id, contract_id)
            .await?;
        if contract.is_none_or(|contract| contract.kind() != ContractKind::Sale) {
            return Ok(None);
        }
        let origins = sale_bill_origins(&self.repositories, company_id, contract_id).await?;
        let titles = self
            .repositories
            .titles
            .by_origins(company_id, &origins)
            .await?;
        let ids: Vec<Uuid> = titles.iter().map(Title::id).collect();
        let undone = self
            .repositories
            .titles
            .undone_bills(company_id, &ids)
            .await?;
        Ok(Some(
            titles
                .iter()
                .filter(|title| !undone.contains(&title.id()))
                .map(Title::open_amount)
                .sum(),
        ))
    }
}

#[cfg(test)]
impl GetTitleUseCase {
    /// Lets the tests ask for the proof while a release has it off.
    pub fn asking_refund_proof(mut self) -> Self {
        self.refund_proof = true;
        self
    }

    /// As a release that has the customer's credit off.
    pub fn without_credit(mut self) -> Self {
        self.credit_active = false;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::partner_directory::PartnerPix;
    use crate::application::usecases::document::PAYROLL_LINE;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::application::usecases::settlement::register::{
        RegisterSettlementRequest, RegisterSettlementUseCase,
    };
    use crate::application::usecases::settlement::remove::{
        RemoveSettlementRequest, RemoveSettlementUseCase,
    };
    use crate::enterprise::entities::account::Account;
    use crate::enterprise::entities::intercompany_payment::{
        ExpenseSide, IntercompanyPayment, IntercompanyPaymentData, PaymentSnapshots,
    };
    use crate::enterprise::entities::settlement::IntercompanySettlementDraft;
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
    use crate::enterprise::value_objects::commission_rate::CommissionRate;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    pub fn title(kit: &Kit) -> Title {
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Payable,
            partner_id: Some(kit.supplier),
            description: "Energia",
            category_id: kit.expense().id(),
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store.seed(|state| state.titles.push(title.clone()));
        title
    }

    fn seeded(kit: &Kit, kind: TitleKind, origin: TitleOrigin, amount: i64) -> Title {
        let title = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind,
            partner_id: Some(kit.supplier),
            description: "Contrato",
            category_id: kit.expense().id(),
            origin,
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount,
            }],
        })
        .unwrap();
        kit.store.seed(|state| state.titles.push(title.clone()));
        title
    }

    #[tokio::test]
    async fn the_loads_of_a_fixations_payment_are_shown_only_to_who_reverses_payments() {
        use crate::application::usecases::sale::reallocation::LineRequest;
        use crate::application::usecases::sale::set_allocations::{
            SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
        };

        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let fixation = kit.fixation(&contract, 200, 12_500, "2026-03-01");
        let mut sales = Vec::new();
        for _ in 0..2 {
            let sale = kit.sale(kit.buyer, 100, "2026-03-05T15:00:00Z");
            let request = SetSaleAllocationsRequest {
                id: sale.id(),
                version: sale.version(),
                allocations: vec![LineRequest {
                    contract_id: contract.id(),
                    quantity: crate::application::usecases::fixtures::sacks(100),
                }],
                remainder_price_per_sack: None,
                confirm_over_contract: false,
                confirm_end_allocations: false,
                correction: None,
            };
            SetSaleAllocationsUseCase::new(
                kit.repositories.clone(),
                kit.ports.clone(),
                kit.fiscal_notes.clone(),
            )
            .handle(&kit.owner(), request)
            .await
            .unwrap();
            sales.push(sale.id());
        }
        kit.store.seed(|state| {
            let undone = state.sales.iter_mut().find(|sale| sale.id() == sales[1]);
            undone.unwrap().undo(true);
        });
        let bill = kit
            .store
            .live_titles()
            .into_iter()
            .find(|title| title.origin() == TitleOrigin::Fixation(fixation.id()))
            .unwrap();
        let mut shown = Vec::new();
        for granted in [
            &["title:read"][..],
            &["title:read", "settlement:delete"][..],
        ] {
            let answer = GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .handle(&kit.member(granted), GetTitleRequest { id: bill.id() })
                .await
                .unwrap();
            let loads: Vec<(Uuid, bool)> = answer
                .payment_loads
                .iter()
                .map(|load| (load.sale_id, load.undone))
                .collect();
            shown.push(loads);
        }
        assert!(shown[0].is_empty());
        shown[1].sort_by_key(|(id, _)| sales.iter().position(|sale| sale == id));
        assert_eq!(shown[1], [(sales[0], false), (sales[1], true)]);
    }

    #[tokio::test]
    async fn a_brokers_bill_shows_what_the_buyers_still_owe_to_who_reads_sales() {
        let kit = Kit::new();
        let mut bills = Vec::new();
        for kind in [ContractKind::Sale, ContractKind::Purchase] {
            let contract = kit.contract(
                kind,
                1_000,
                Pricing::Fixed(12_000),
                PaymentModality::OnDelivery,
                None,
                None,
            );
            let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), None);
            let fixation = kit.fixation(&contract, 100, 12_000, "2026-03-01");
            seeded(
                &kit,
                TitleKind::Receivable,
                TitleOrigin::Fixation(fixation.id()),
                5_000,
            );
            bills.push(seeded(
                &kit,
                TitleKind::Payable,
                TitleOrigin::Brokerage(brokerage.id()),
                100,
            ));
        }
        let reader = kit.member(&["title:read", "sale:read"]);
        let other = kit.member(&["title:read"]);

        let owed = |response: GetTitleResponse| response.contract_sales_open_amount;
        assert_eq!(owed(get_as(&kit, &reader, &bills[0]).await), Some(5_000));
        assert_eq!(owed(get_as(&kit, &other, &bills[0]).await), None);
        assert_eq!(owed(get_as(&kit, &reader, &bills[1]).await), None);
    }

    #[tokio::test]
    async fn gets_a_title_with_its_names() {
        let kit = Kit::new();
        let title = title(&kit);

        let response = GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["title:read"]),
                GetTitleRequest { id: title.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data.title, title);
        assert!(response.data.settlements.is_empty());
        assert_eq!(
            response
                .labels
                .category(title.category_id())
                .map(|category| category.name()),
            Some("Energia")
        );
    }

    fn pix() -> PartnerPaymentAccount {
        PartnerPaymentAccount {
            method: "pix".to_string(),
            pix: Some(PartnerPix {
                key_type: "document".to_string(),
                key: "52998224725".to_string(),
            }),
            bank_account: None,
            holder: None,
            notes: Some("pagar até as 16h".to_string()),
        }
    }

    async fn get_as(kit: &Kit, actor: &Actor, title: &Title) -> GetTitleResponse {
        GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(actor, GetTitleRequest { id: title.id() })
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn shows_the_partners_primary_payment_account_to_a_member_who_reads_it() {
        let kit = Kit::new();
        let title = title(&kit);
        kit.partners
            .set_payment_account(kit.company_id, kit.supplier, pix());

        let response = get_as(
            &kit,
            &kit.member(&["title:read", "partner_payment_account:read"]),
            &title,
        )
        .await;

        assert_eq!(response.partner_payment_account, Some(pix()));
    }

    async fn pay(kit: &Kit, bill: &Title, account: &Account, amount: i64) -> Settlement {
        RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id: bill.id(),
                    version: None,
                    installment_number: 1,
                    account_id: account.id(),
                    amount,
                    interest: 0,
                    discount: 0,
                    settled_on: date("2026-04-10"),
                },
            )
            .await
            .unwrap()
            .data
    }

    async fn undo(kit: &Kit, paid: &Settlement) {
        RemoveSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .stating_no_money_moved(true)
            .handle(
                &kit.owner(),
                RemoveSettlementRequest {
                    id: paid.id(),
                    reason: "Digitei na conta errada.".to_string(),
                },
            )
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_reversed_payment_stays_on_the_bill_with_what_was_stated() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let bill = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
        let paid = pay(&kit, &bill, &account, 400).await;
        assert!(
            get_as(&kit, &kit.owner(), &bill)
                .await
                .reversed_payments
                .is_empty()
        );
        undo(&kit, &paid).await;
        pay(&kit, &bill, &account, 300).await;

        let shown = get_as(&kit, &kit.owner(), &bill).await;

        assert_eq!(shown.data.settlements.len(), 1);
        assert_eq!(shown.reversed_payments.len(), 1);
        let reversed = &shown.reversed_payments[0];
        assert_eq!((reversed.id(), reversed.net()), (paid.id(), 400));
        assert!(reversed.no_money_moved() && shown.reads_reasons);
        assert_eq!(reversed.reversal_reason(), Some("Digitei na conta errada."));
        assert_eq!(shown.labels.account(account.id()), Some("Caixa"));
        let clerk = get_as(&kit, &kit.member(&["title:read"]), &bill).await;
        assert_eq!(clerk.reversed_payments.len(), 1);
        assert!(!clerk.reads_reasons);
        let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());
        assert!(!get_as(&kit, &assistant, &bill).await.reads_reasons);
    }

    #[tokio::test]
    async fn names_who_asked_the_assistant_and_leaves_a_removed_member_unnamed() {
        let kit = Kit::new();
        let title = title(&kit);
        let (member, removed) = (Uuid::now_v7(), Uuid::now_v7());
        kit.members.set(kit.company_id, member, "Maria");

        for (author, name) in [
            (TitleAuthor::Assistant(member), Some("Maria".to_string())),
            (TitleAuthor::User(removed), None),
        ] {
            kit.store.seed(|state| {
                state.title_authors.insert(title.id(), author);
            });
            assert_eq!(
                get_as(&kit, &kit.owner(), &title).await.author,
                Some(NamedAuthor {
                    author: Some(author),
                    name
                })
            );
        }
    }

    /// Owed between companies since a payment that is, may be or isn't of payroll.
    fn between_companies(kit: &Kit, payroll: Option<bool>) -> Title {
        let payment_id = Uuid::now_v7();
        let settlement = Settlement::intercompany(IntercompanySettlementDraft {
            company_id: kit.company_id,
            payment_id,
            title_id: title(kit).id(),
            installment_number: 1,
            amount: 1_000,
            interest: 0,
            discount: 0,
            settled_on: date("2026-04-10"),
        })
        .unwrap();
        let title = seeded(
            kit,
            TitleKind::Payable,
            TitleOrigin::IntercompanyPayable(payment_id),
            1_000,
        );
        let payment = IntercompanyPayment::new(IntercompanyPaymentData {
            id: payment_id,
            link_id: None,
            expense: Some(ExpenseSide {
                company_id: kit.company_id,
                settlement_id: settlement.id(),
                payable_title_id: title.id(),
            }),
            account: None,
            snapshots: PaymentSnapshots {
                expense_company_name: "Cerealista".to_string(),
                account_company_name: "Fazenda".to_string(),
                account_name: "Conta".to_string(),
                description: "Acerto".to_string(),
            },
            net_amount: 1_000,
            settled_on: date("2026-04-10"),
            payroll,
            created_by: Uuid::now_v7(),
            created_at: chrono::Utc::now(),
            reversal: None,
        });
        kit.store.seed(|state| {
            state.settlements.push(settlement.clone());
            state.intercompany_payments.push(payment.clone());
        });
        title
    }

    #[tokio::test]
    async fn hides_the_author_of_a_bill_between_companies_of_a_payroll_payment() {
        let kit = Kit::new();
        let clerk = kit.member(&["title:read"]);
        for (payroll, hidden) in [(Some(true), true), (None, true), (Some(false), false)] {
            let title = between_companies(&kit, payroll);

            let author = get_as(&kit, &clerk, &title).await.author;

            assert_eq!(author.is_none(), hidden, "{payroll:?}");
            assert!(get_as(&kit, &kit.owner(), &title).await.author.is_some());
        }
    }

    #[tokio::test]
    async fn a_bill_between_companies_of_a_payroll_payment_is_named_only_to_who_sees_the_payroll() {
        let kit = Kit::new();
        let clerk = kit.member(&["title:read"]);
        let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());
        for (payroll, hidden) in [(Some(true), true), (None, true), (Some(false), false)] {
            let bill = between_companies(&kit, payroll);
            for actor in [&clerk, &assistant] {
                let read = get_as(&kit, actor, &bill).await.data.title;

                let text = if hidden { PAYROLL_LINE } else { "Contrato" };
                assert_eq!(read.description(), text, "{payroll:?}");
            }
            let read = get_as(&kit, &kit.owner(), &bill).await.data.title;
            assert_eq!(read.description(), "Contrato");
        }
    }

    #[tokio::test]
    async fn why_a_payroll_payment_was_reversed_is_shown_only_to_who_reads_the_payroll() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        let clerk = kit.member(&["title:read", "change_record:read"]);
        let salary = TitleOrigin::EmployeePayment(Uuid::now_v7());
        for (bill, readers) in [
            (title(&kit), "title:read"),
            (
                seeded(&kit, TitleKind::Payable, salary, 1_000),
                "payroll:read",
            ),
            (between_companies(&kit, Some(false)), "title:read"),
            (between_companies(&kit, Some(true)), "payroll:read"),
            (between_companies(&kit, None), "payroll:read"),
        ] {
            let paid = pay(&kit, &bill, &account, 400).await;
            undo(&kit, &paid).await;

            let page = get_as(&kit, &clerk, &bill).await;

            assert_eq!(page.reversed_payments.len(), 1);
            assert_eq!(page.reads_reasons, readers == "title:read", "{bill:?}");
            assert!(get_as(&kit, &kit.owner(), &bill).await.reads_reasons);
            let record = kit.store.actions().pop().unwrap();
            assert_eq!(record.action, "finance.settlement.remove");
            assert_eq!(record.read_permission.as_deref(), Some(readers));
        }
    }

    #[tokio::test]
    async fn a_discount_between_companies_is_audited_as_the_payment_it_came_from() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        for (payroll, readers) in [
            (Some(false), "title:read"),
            (Some(true), "payroll:read"),
            (None, "payroll:read"),
        ] {
            let bill = between_companies(&kit, payroll);

            RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
                .with_adjustment_reason(Some("Falta justificada".to_string()))
                .handle(
                    &kit.owner(),
                    RegisterSettlementRequest {
                        card_id: None,
                        installments: None,
                        retry: None,
                        title_id: bill.id(),
                        version: None,
                        installment_number: 1,
                        account_id: account.id(),
                        amount: 400,
                        interest: 0,
                        discount: 100,
                        settled_on: date("2026-04-10"),
                    },
                )
                .await
                .unwrap();

            let record = kit.store.actions().pop().unwrap();
            assert_eq!(record.action, "finance.settlement.register");
            assert_eq!(
                record.read_permission.as_deref(),
                Some(readers),
                "{payroll:?}"
            );
        }
    }

    #[tokio::test]
    async fn shows_the_live_shareholder_mark_only_with_shareholder_account_read() {
        let kit = Kit::new();
        let title = title(&kit);
        let magno = Uuid::now_v7();
        kit.partners.set(kit.company_id, magno, "Magno");
        let mark = ShareholderBillMark::new(kit.company_id, title.id(), magno, Uuid::now_v7());
        kit.store
            .seed(|state| state.shareholder_marks.push(mark.clone()));

        let reader = get_as(
            &kit,
            &kit.member(&["title:read", "shareholder_account:read"]),
            &title,
        )
        .await;
        let owner = get_as(&kit, &kit.owner(), &title).await;
        let other = get_as(&kit, &kit.member(&["title:read"]), &title).await;

        let expected = Some(TitleShareholderMark {
            mark,
            partner_name: Some("Magno".to_string()),
        });
        assert_eq!(reader.shareholder_mark, expected);
        assert_eq!(owner.shareholder_mark, expected);
        assert_eq!(other.shareholder_mark, None);
    }

    #[tokio::test]
    async fn an_unmarked_title_carries_no_shareholder_mark() {
        let kit = Kit::new();
        let title = title(&kit);
        let mut mark =
            ShareholderBillMark::new(kit.company_id, title.id(), Uuid::now_v7(), Uuid::now_v7());
        mark.unmark(Uuid::now_v7(), "Engano").unwrap();
        kit.store.seed(|state| state.shareholder_marks.push(mark));

        assert_eq!(
            get_as(&kit, &kit.owner(), &title).await.shareholder_mark,
            None
        );
    }

    #[tokio::test]
    async fn the_owner_sees_the_partners_primary_payment_account() {
        let kit = Kit::new();
        let title = title(&kit);
        kit.partners
            .set_payment_account(kit.company_id, kit.supplier, pix());

        let response = get_as(&kit, &kit.owner(), &title).await;

        assert_eq!(response.partner_payment_account, Some(pix()));
    }

    #[tokio::test]
    async fn payment_account_is_null_when_the_partner_has_none() {
        let kit = Kit::new();
        let title = title(&kit);

        let response = get_as(
            &kit,
            &kit.member(&["title:read", "partner_payment_account:read"]),
            &title,
        )
        .await;

        assert_eq!(response.partner_payment_account, None);
    }

    #[tokio::test]
    async fn payment_account_is_hidden_without_partner_payment_account_read() {
        let kit = Kit::new();
        let title = title(&kit);
        kit.partners
            .set_payment_account(kit.company_id, kit.supplier, pix());

        let response = get_as(&kit, &kit.member(&["title:read"]), &title).await;

        assert_eq!(response.partner_payment_account, None);
        assert_eq!(response.data.title, title);
    }

    #[tokio::test]
    async fn a_receivable_carries_no_payment_account() {
        let kit = Kit::new();
        let receivable = Title::new(TitleDraft {
            company_id: kit.company_id,
            kind: TitleKind::Receivable,
            partner_id: Some(kit.buyer),
            description: "Venda de milho",
            category_id: kit.income().id(),
            origin: TitleOrigin::Manual,
            installments: vec![InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 1_000,
            }],
        })
        .unwrap();
        kit.store
            .seed(|state| state.titles.push(receivable.clone()));
        kit.partners
            .set_payment_account(kit.company_id, kit.buyer, pix());

        let response = get_as(&kit, &kit.owner(), &receivable).await;

        assert_eq!(response.partner_payment_account, None);
        assert_eq!(response.data.title, receivable);
    }

    #[tokio::test]
    async fn payment_account_of_the_partner_in_another_company_is_not_shown() {
        let kit = Kit::new();
        let title = title(&kit);
        kit.partners
            .set_payment_account(Uuid::now_v7(), kit.supplier, pix());

        let response = get_as(&kit, &kit.owner(), &title).await;

        assert_eq!(response.partner_payment_account, None);
    }

    #[tokio::test]
    async fn reading_payment_accounts_alone_does_not_open_a_title() {
        let kit = Kit::new();
        let title = title(&kit);
        kit.partners
            .set_payment_account(kit.company_id, kit.supplier, pix());

        let result = GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(&["partner_payment_account:read"]),
                GetTitleRequest { id: title.id() },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("title:read"))));
    }

    #[tokio::test]
    async fn another_company_is_not_found_and_reading_needs_permission() {
        let kit = Kit::new();
        let other = title(&Kit::new());
        let usecase = GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone());

        assert!(matches!(
            usecase
                .handle(&kit.owner(), GetTitleRequest { id: other.id() })
                .await,
            Err(UseCaseError::NotFound("title"))
        ));
        assert!(matches!(
            usecase
                .handle(&kit.member(&[]), GetTitleRequest { id: other.id() })
                .await,
            Err(UseCaseError::Forbidden("title:read"))
        ));
    }
}
