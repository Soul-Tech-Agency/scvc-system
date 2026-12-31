use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use shared_kernel::{Page, PageRequest};

use super::shareholder_repository::is_payroll;
use super::{FakeFinance, paginate};
use crate::application::repositories::traits::sharing_repository::{
    BothSidesLabel, DifferingBalance, ExpenseView, LiveOffer, NamedOffer, OfferState,
    PaymentFilter, PaymentView, SharingRepository,
};
use crate::enterprise::entities::account_offer::AccountOffer;
use crate::enterprise::entities::intercompany_payment::{IntercompanyPayment, PaymentSide};
use crate::enterprise::entities::intercompany_refund::IntercompanyRefund;
use crate::enterprise::entities::intercompany_settlement::{IntercompanySettlement, PairKind};
use crate::enterprise::entities::sharing_link::{SharingLink, pair};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

impl FakeFinance {
    fn payment_view(&self, company_id: Uuid, payment: &IntercompanyPayment) -> Option<PaymentView> {
        let side = payment.side_of(company_id)?;
        let state = self.state();
        let expense = match side {
            PaymentSide::Expense => payment.expense().and_then(|expense| {
                state
                    .settlements
                    .iter()
                    .find(|settlement| settlement.id() == expense.settlement_id)
                    .map(|settlement| ExpenseView {
                        settlement_id: settlement.id(),
                        title_id: settlement.title_id(),
                        installment_number: settlement.installment_number(),
                        payable_title_id: expense.payable_title_id,
                        amount: settlement.amount(),
                        interest: settlement.interest(),
                        discount: settlement.discount(),
                    })
            }),
            PaymentSide::Account => None,
        };
        Some(PaymentView {
            id: payment.id(),
            side,
            other_company_name: payment.other_company_name(side).to_string(),
            account_name: payment.snapshots().account_name.clone(),
            description: payment.snapshots().description.clone(),
            net: payment.net_amount(),
            settled_on: payment.settled_on(),
            other_company_purged: payment.other_company_id(side).is_none(),
            reversed: payment.is_reversed(),
            expense,
            account: match side {
                PaymentSide::Account => payment.account(),
                PaymentSide::Expense => None,
            },
            created_at: payment.created_at(),
            credit_card: false,
            refunds: Vec::new(),
            payroll_hidden: false,
        })
    }

    fn named(&self, offers: Vec<AccountOffer>) -> Vec<NamedOffer> {
        let state = self.state();
        let mut named: Vec<NamedOffer> = offers
            .into_iter()
            .filter_map(|offer| {
                state
                    .accounts
                    .iter()
                    .find(|account| {
                        account.id() == offer.account_id()
                            && account.company_id() == offer.account_company_id()
                            && !account.is_removed()
                    })
                    .map(|account| NamedOffer {
                        offer,
                        account_name: account.name().to_string(),
                        credit_card: false,
                    })
            })
            .collect();
        named.sort_by(|a, b| {
            (a.account_name.as_str(), a.offer.id()).cmp(&(b.account_name.as_str(), b.offer.id()))
        });
        named
    }

    fn live_link(&self, id: Uuid) -> bool {
        self.state()
            .sharing_links
            .iter()
            .any(|link| link.id() == id && !link.is_removed())
    }
}

#[async_trait]
impl SharingRepository for FakeFinance {
    async fn find_link(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<SharingLink>, RepositoryError> {
        Ok(self
            .state()
            .sharing_links
            .iter()
            .find(|link| {
                link.id() == id && link.other_side(company_id).is_some() && !link.is_removed()
            })
            .copied())
    }

    async fn live_link_between(&self, one: Uuid, other: Uuid) -> Result<bool, RepositoryError> {
        let (low, high) = pair(one, other);
        Ok(self.state().sharing_links.iter().any(|link| {
            link.low_company_id() == low && link.high_company_id() == high && !link.is_removed()
        }))
    }

    async fn links(&self, company_id: Uuid) -> Result<Vec<SharingLink>, RepositoryError> {
        let mut links: Vec<SharingLink> = self
            .state()
            .sharing_links
            .iter()
            .filter(|link| link.other_side(company_id).is_some() && !link.is_removed())
            .copied()
            .collect();
        links.sort_by_key(|link| std::cmp::Reverse((link.created_at(), link.id())));
        Ok(links)
    }

    async fn offers_on(
        &self,
        company_id: Uuid,
        link_ids: &[Uuid],
    ) -> Result<Vec<NamedOffer>, RepositoryError> {
        let offers: Vec<AccountOffer> = self
            .state()
            .account_offers
            .iter()
            .filter(|offer| {
                link_ids.contains(&offer.link_id())
                    && !offer.is_withdrawn()
                    && (offer.account_company_id() == company_id
                        || offer.offered_to_company_id() == company_id)
            })
            .copied()
            .collect();
        Ok(self.named(offers))
    }

    async fn offers_to(&self, company_id: Uuid) -> Result<Vec<NamedOffer>, RepositoryError> {
        let offers: Vec<AccountOffer> = self
            .state()
            .account_offers
            .iter()
            .filter(|offer| offer.offered_to_company_id() == company_id && !offer.is_withdrawn())
            .copied()
            .collect();
        let live: Vec<AccountOffer> = offers
            .into_iter()
            .filter(|offer| self.live_link(offer.link_id()))
            .collect();
        Ok(self.named(live))
    }

    async fn live_offer(
        &self,
        account_company_id: Uuid,
        link_id: Uuid,
        account_id: Uuid,
    ) -> Result<Option<AccountOffer>, RepositoryError> {
        Ok(self
            .state()
            .account_offers
            .iter()
            .find(|offer| {
                offer.account_company_id() == account_company_id
                    && offer.link_id() == link_id
                    && offer.account_id() == account_id
                    && !offer.is_withdrawn()
            })
            .copied())
    }

    async fn live_offers_of_link(
        &self,
        link_id: Uuid,
    ) -> Result<Vec<AccountOffer>, RepositoryError> {
        Ok(self
            .state()
            .account_offers
            .iter()
            .filter(|offer| offer.link_id() == link_id && !offer.is_withdrawn())
            .copied()
            .collect())
    }

    async fn live_offers_of_account(
        &self,
        account_company_id: Uuid,
        account_id: Uuid,
    ) -> Result<Vec<AccountOffer>, RepositoryError> {
        let mut offers: Vec<AccountOffer> = self
            .state()
            .account_offers
            .iter()
            .filter(|offer| {
                offer.account_company_id() == account_company_id
                    && offer.account_id() == account_id
                    && !offer.is_withdrawn()
            })
            .copied()
            .collect();
        offers.sort_by_key(|offer| (offer.link_id(), offer.id()));
        Ok(offers)
    }

    async fn offer_state(
        &self,
        offered_to_company_id: Uuid,
        account_id: Uuid,
    ) -> Result<OfferState, RepositoryError> {
        let state = self.state();
        let mut offers: Vec<(bool, LiveOffer)> = state
            .account_offers
            .iter()
            .filter(|offer| {
                offer.account_id() == account_id
                    && offer.offered_to_company_id() == offered_to_company_id
            })
            .map(|offer| {
                let link_live = state
                    .sharing_links
                    .iter()
                    .any(|link| link.id() == offer.link_id() && !link.is_removed());
                (
                    link_live && !offer.is_withdrawn(),
                    LiveOffer {
                        offer_id: offer.id(),
                        link_id: offer.link_id(),
                        account_company_id: offer.account_company_id(),
                    },
                )
            })
            .collect();
        offers.sort_by_key(|(live, _)| !*live);
        Ok(match offers.first() {
            None => OfferState::Never,
            Some((false, _)) => OfferState::Gone,
            Some((true, offer)) => OfferState::Live(*offer),
        })
    }

    async fn intercompany_payment(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IntercompanyPayment>, RepositoryError> {
        Ok(self
            .state()
            .intercompany_payments
            .iter()
            .find(|payment| payment.id() == id && payment.side_of(company_id).is_some())
            .cloned())
    }

    async fn intercompany_view(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<PaymentView>, RepositoryError> {
        Ok(self.intercompany_views_of(company_id, &[id]).await?.pop())
    }

    async fn intercompany_payroll(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        let state = self.state();
        let title_paid = |settlement_id: Uuid| -> Option<&Title> {
            let settlement = state
                .settlements
                .iter()
                .find(|settlement| settlement.id() == settlement_id)?;
            state
                .titles
                .iter()
                .find(|title| title.id() == settlement.title_id())
        };
        let payments: HashSet<Uuid> = state
            .intercompany_payments
            .iter()
            .filter(|payment| payment.side_of(company_id).is_some())
            .filter(|payment| {
                payment.payroll() != Some(false)
                    || payment
                        .expense()
                        .and_then(|expense| title_paid(expense.settlement_id))
                        .is_none_or(|title| is_payroll(&state, title))
            })
            .map(IntercompanyPayment::id)
            .collect();
        let of_payroll = |title: &Title| {
            let origin = title.origin();
            origin
                .intercompany_payment_id()
                .or_else(|| {
                    let refund_id = origin.intercompany_refund_id()?;
                    state
                        .intercompany_refunds
                        .iter()
                        .find(|refund| refund.id == refund_id)
                        .map(|refund| refund.payment_id)
                })
                .is_some_and(|payment_id| payments.contains(&payment_id))
        };
        let titles = state
            .titles
            .iter()
            .filter(|title| title.company_id() == company_id && of_payroll(title))
            .map(Title::id);
        let transactions = state
            .transactions
            .iter()
            .filter(|transaction| transaction.company_id() == company_id)
            .filter(|transaction| match transaction.origin() {
                TransactionOrigin::Intercompany(id) => payments.contains(&id),
                TransactionOrigin::Settlement(id) => title_paid(id).is_some_and(of_payroll),
                _ => false,
            })
            .map(|transaction| transaction.id());
        Ok(titles
            .chain(transactions)
            .chain(payments.iter().copied())
            .filter(|id| ids.contains(id))
            .collect())
    }

    async fn intercompany_views(
        &self,
        company_id: Uuid,
        filter: &PaymentFilter,
        page: &PageRequest,
    ) -> Result<Page<PaymentView>, RepositoryError> {
        let payments = self.state().intercompany_payments.clone();
        let mut views: Vec<PaymentView> = payments
            .iter()
            .filter_map(|payment| self.payment_view(company_id, payment))
            .filter(|view| filter.side.is_none_or(|side| side == view.side))
            .filter(|view| {
                filter
                    .period
                    .from()
                    .is_none_or(|from| view.settled_on >= from)
            })
            .filter(|view| filter.period.to().is_none_or(|to| view.settled_on <= to))
            .collect();
        views.sort_by(|a, b| {
            (b.settled_on, b.created_at, b.id).cmp(&(a.settled_on, a.created_at, a.id))
        });
        Ok(paginate(views, page))
    }

    async fn intercompany_views_of(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<PaymentView>, RepositoryError> {
        let payments = self.state().intercompany_payments.clone();
        Ok(payments
            .iter()
            .filter(|payment| ids.contains(&payment.id()))
            .filter_map(|payment| self.payment_view(company_id, payment))
            .collect())
    }

    async fn intercompany_refund(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<IntercompanyRefund>, RepositoryError> {
        Ok(self
            .state()
            .intercompany_refunds
            .iter()
            .find(|refund| refund.id == id && refund.side_of(company_id).is_some())
            .cloned())
    }

    async fn intercompany_settlement(
        &self,
        company_id: Uuid,
        id: Uuid,
        kind: PairKind,
    ) -> Result<Option<IntercompanySettlement>, RepositoryError> {
        Ok(self
            .state()
            .intercompany_settlements
            .iter()
            .find(|pair| pair.id == id && pair.kind == kind && pair.record_of(company_id).is_some())
            .cloned())
    }

    async fn paid_on_both_sides(
        &self,
        company_id: Uuid,
        settlement_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, BothSidesLabel>, RepositoryError> {
        Ok(self
            .state()
            .intercompany_settlements
            .iter()
            .filter(|pair| pair.kind == PairKind::Payment && !pair.is_reversed())
            .filter(|pair| pair.other_side(company_id).is_some())
            .filter_map(|pair| {
                let label = BothSidesLabel {
                    pair_id: pair.id,
                    other_company_name: pair.other_company_name(company_id).to_string(),
                };
                Some((pair.record_of(company_id)?, label))
            })
            .filter(|(settlement_id, _)| settlement_ids.contains(settlement_id))
            .collect())
    }

    async fn differing_balances(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<DifferingBalance>, RepositoryError> {
        let state = self.state();
        let open = |title_id: Uuid| {
            state
                .titles
                .iter()
                .find(|title| title.id() == title_id)
                .map(|title| title.open_amount())
        };
        Ok(state
            .intercompany_payments
            .iter()
            .filter(|payment| !payment.is_reversed())
            .filter_map(|payment| {
                let side = payment.side_of(company_id)?;
                let (expense, account) = (payment.expense()?, payment.account()?);
                let (title_id, other_title_id) = match side {
                    PaymentSide::Expense => (expense.payable_title_id, account.receivable_title_id),
                    PaymentSide::Account => (account.receivable_title_id, expense.payable_title_id),
                };
                Some(DifferingBalance {
                    title_id,
                    open_amount: open(title_id)?,
                    other_company_id: payment.other_company_id(side)?,
                    other_company_name: payment.other_company_name(side).to_string(),
                    other_open_amount: open(other_title_id)?,
                })
            })
            .filter(|balance| balance.open_amount != balance.other_open_amount)
            .collect())
    }

    async fn intercompany_refunds_of(
        &self,
        company_id: Uuid,
        payment_ids: &[Uuid],
    ) -> Result<Vec<IntercompanyRefund>, RepositoryError> {
        let mut refunds: Vec<IntercompanyRefund> = self
            .state()
            .intercompany_refunds
            .iter()
            .filter(|refund| payment_ids.contains(&refund.payment_id))
            .filter(|refund| !refund.is_reversed() && refund.side_of(company_id).is_some())
            .cloned()
            .collect();
        refunds.sort_by_key(|refund| (refund.refunded_on, refund.created_at, refund.id));
        Ok(refunds)
    }

    async fn intercompany_refund_payments(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, (Uuid, String)>, RepositoryError> {
        let state = self.state();
        Ok(state
            .intercompany_refunds
            .iter()
            .filter(|refund| ids.contains(&refund.id))
            .filter_map(|refund| {
                let side = refund.side_of(company_id)?;
                let payment = state
                    .intercompany_payments
                    .iter()
                    .find(|payment| payment.id() == refund.payment_id)?;
                Some((
                    refund.id,
                    (payment.id(), payment.other_company_name(side).to_string()),
                ))
            })
            .collect())
    }
}
