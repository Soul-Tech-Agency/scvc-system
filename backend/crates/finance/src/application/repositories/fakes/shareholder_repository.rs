use std::collections::{BTreeMap, HashMap, HashSet};

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use super::{FakeFinance, State};
use crate::application::repositories::traits::shareholder_repository::{
    AdvanceLine, FarmChoice, Lines, PaidBillLine, PartnerLines, PositionSnapshot,
    PurchaseBreakdown, ReturnLine, ShareholderRepository, TitleLine,
};
use crate::application::repositories::traits::title_repository::TitleRepository;
use crate::enterprise::entities::settlement::SettlementKind;
use crate::enterprise::entities::shareholder_bill_mark::ShareholderBillMark;
use crate::enterprise::entities::shareholder_reference_price::ShareholderReferencePrice;
use crate::enterprise::entities::title::{Installment, Title};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::{TitleOrigin, TitleOriginKind};
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

fn counts(title: &Title) -> bool {
    match title.kind() {
        TitleKind::Payable => title.origin().kind() != TitleOriginKind::EmployeePayment,
        TitleKind::Receivable => !matches!(
            title.origin().kind(),
            TitleOriginKind::Withdrawal
                | TitleOriginKind::ServiceStatement
                | TitleOriginKind::WaiverShortfallCharge
        ),
    }
}

/// What is open on the title and owed to the partner: the installments they paid, or, for the
/// title's own partner, those nobody else paid.
fn owed_to(title: &Title, partner_id: Uuid) -> Vec<&Installment> {
    title
        .installments()
        .iter()
        .filter(|installment| {
            installment
                .reimbursement()
                .map(|owed| owed.partner_id)
                .or(title.partner_id())
                == Some(partner_id)
        })
        .collect()
}

pub(super) fn is_payroll(state: &State, title: &Title) -> bool {
    matches!(title.origin(), TitleOrigin::EmployeePayment(_))
        || state
            .categories
            .iter()
            .any(|category| category.id() == title.category_id() && category.is_payroll())
}

fn title_line(state: &State, title: &Title, partner_id: Uuid) -> TitleLine {
    let owed = owed_to(title, partner_id);
    let sum = |figure: fn(&Installment) -> i64| -> i128 {
        owed.iter()
            .map(|installment| i128::from(figure(installment)))
            .sum()
    };
    let reversed: i128 = state
        .settlements
        .iter()
        .filter(|settlement| {
            settlement.title_id() == title.id()
                && !settlement.is_removed()
                && owed
                    .iter()
                    .any(|installment| installment.number() == settlement.installment_number())
                && state.offsets.iter().any(|offset| {
                    settlement.offset_id() == Some(offset.id()) && offset.is_reversal()
                })
        })
        .map(|settlement| i128::from(settlement.amount()))
        .sum();
    let purchase = match title.origin() {
        TitleOrigin::Purchase(id) if title.partner_id() == Some(partner_id) => state
            .purchases
            .iter()
            .find(|purchase| purchase.id() == id && purchase.company_id() == title.company_id())
            .map(|purchase| PurchaseBreakdown {
                purchase_id: purchase.id(),
                occurred_on: purchase.purchased_on(),
                gross_value: i128::from(purchase.value().unwrap_or(0)),
                withheld: purchase
                    .withholdings()
                    .iter()
                    .filter(|withholding| withholding.status() == WithholdingStatus::Withheld)
                    .filter_map(|withholding| withholding.amount())
                    .map(i128::from)
                    .sum(),
            }),
        _ => None,
    };
    TitleLine {
        title_id: title.id(),
        partner_id,
        description: title.description().to_string(),
        origin: title.origin().kind(),
        category_name: state
            .categories
            .iter()
            .find(|category| category.id() == title.category_id())
            .map(|category| category.name().to_string()),
        payroll: is_payroll(state, title),
        next_due_on: owed
            .iter()
            .filter(|installment| installment.open() > 0)
            .map(|installment| installment.due_on())
            .min(),
        amount: sum(Installment::amount),
        settled_amount: sum(Installment::settled) - reversed,
        encontro_amount: state
            .settlements
            .iter()
            .filter(|settlement| settlement.title_id() == title.id() && !settlement.is_removed())
            .filter(|settlement| {
                owed.iter()
                    .any(|each| each.number() == settlement.installment_number())
            })
            .filter(|settlement| {
                state.offsets.iter().any(|offset| {
                    settlement.offset_id() == Some(offset.id())
                        && offset.purpose()
                            == crate::enterprise::value_objects::offset_purpose::OffsetPurpose::Encontro
                })
            })
            .map(|settlement| i128::from(settlement.amount()))
            .sum(),
        reversed_amount: reversed,
        open_amount: sum(Installment::open),
        purchase,
    }
}

fn lines<T>(mut items: Vec<T>, limit: usize, total: impl Fn(&T) -> i128) -> Lines<T> {
    let count = i64::try_from(items.len()).unwrap();
    let sum = items.iter().map(total).sum();
    items.truncate(limit);
    Lines {
        items,
        count,
        total: sum,
    }
}

fn paid_bill(state: &State, mark: &ShareholderBillMark) -> Option<PaidBillLine> {
    let title = state.titles.iter().find(|title| {
        title.id() == mark.title_id()
            && title.company_id() == mark.company_id()
            && !title.is_removed()
    })?;
    let paid: Vec<_> = state
        .settlements
        .iter()
        .filter(|settlement| {
            settlement.title_id() == title.id()
                && !settlement.is_removed()
                && matches!(
                    settlement.kind(),
                    SettlementKind::Payment { .. } | SettlementKind::Intercompany { .. }
                )
        })
        .collect();
    Some(PaidBillLine {
        mark_id: mark.id(),
        title_id: title.id(),
        partner_id: mark.partner_id(),
        payee_id: title.partner_id(),
        description: title.description().to_string(),
        payroll: is_payroll(state, title),
        last_settled_on: paid.iter().map(|settlement| settlement.settled_on()).max(),
        paid_amount: paid
            .iter()
            .map(|settlement| {
                i128::from(settlement.amount()) + i128::from(settlement.interest())
                    - i128::from(settlement.discount())
            })
            .sum(),
        marked_by: mark.marked_by(),
        marked_at: mark.marked_at(),
    })
}

fn return_lines(
    state: &State,
    undone: &HashSet<Uuid>,
    partner_id: Uuid,
    kind: TitleKind,
) -> Vec<ReturnLine> {
    let mut found: Vec<ReturnLine> = state
        .titles
        .iter()
        .filter(|title| undone.contains(&title.id()) && title.kind() == kind && counts(title))
        .filter(|title| title.partner_id() == Some(partner_id))
        .filter_map(|title| {
            let paid = state.settlements.iter().filter(|settlement| {
                settlement.title_id() == title.id()
                    && !settlement.is_removed()
                    && match settlement.offset_id() {
                        None => true,
                        Some(id) => state.offsets.iter().any(|offset| {
                            offset.id() == id && offset.purpose() == OffsetPurpose::ContractAdvance
                        }),
                    }
            });
            Some(ReturnLine {
                title_id: title.id(),
                description: title.description().to_string(),
                payroll: is_payroll(state, title),
                last_settled_on: paid
                    .clone()
                    .map(|settlement| settlement.settled_on())
                    .max()?,
                amount: paid.map(|settlement| i128::from(settlement.net())).sum(),
            })
        })
        .collect();
    found.sort_by_key(|line| (line.last_settled_on, line.title_id));
    found
}

fn advances(state: &State, company_id: Uuid, partner_id: Uuid) -> Vec<AdvanceLine> {
    let mut contracts: Vec<_> = state
        .contracts
        .iter()
        .filter(|contract| {
            contract.company_id() == company_id
                && contract.partner_id() == partner_id
                && contract.kind() == ContractKind::Purchase
        })
        .collect();
    contracts.sort_by_key(|contract| (contract.created_at(), contract.id()));
    contracts
        .into_iter()
        .map(|contract| {
            let live: Vec<_> = state
                .contract_advances
                .iter()
                .filter(|advance| advance.contract_id == contract.id() && advance.is_live())
                .collect();
            let moved: i128 = state
                .contract_advance_moves
                .iter()
                .filter(|entry| {
                    entry.is_live() && live.iter().any(|advance| advance.id == entry.advance_id)
                })
                .map(|entry| i128::from(entry.amount))
                .sum();
            let advanced: i128 = live.iter().map(|advance| i128::from(advance.amount)).sum();
            AdvanceLine {
                contract_id: Some(contract.id()),
                contract_number: contract.number().map(|number| number.as_str().to_string()),
                closed: contract.closed_at().is_some(),
                balance: advanced - moved,
            }
        })
        .filter(|line| line.balance > 0)
        .collect()
}

fn partner_lines(
    state: &State,
    undone: &HashSet<Uuid>,
    company_id: Uuid,
    partner_id: Uuid,
    limit: usize,
) -> PartnerLines {
    let mut titles: Vec<&Title> = state
        .titles
        .iter()
        .filter(|title| {
            title.company_id() == company_id
                && !title.is_removed()
                && owed_to(title, partner_id)
                    .iter()
                    .any(|installment| installment.open() > 0)
                && counts(title)
                && !undone.contains(&title.id())
        })
        .collect();
    titles.sort_by_key(|title| (title.next_due_on(), title.id()));
    let of_kind = |kind: TitleKind| -> Vec<TitleLine> {
        titles
            .iter()
            .filter(|title| title.kind() == kind)
            .map(|title| title_line(state, title, partner_id))
            .collect()
    };
    let mut bills: Vec<PaidBillLine> = state
        .shareholder_marks
        .iter()
        .filter(|mark| {
            mark.company_id() == company_id && mark.partner_id() == partner_id && mark.is_live()
        })
        .filter_map(|mark| paid_bill(state, mark))
        .collect();
    bills.sort_by_key(|bill| {
        (
            bill.last_settled_on.is_none(),
            bill.last_settled_on,
            bill.mark_id,
        )
    });
    PartnerLines {
        open_payables: lines(of_kind(TitleKind::Payable), limit, |line| line.open_amount),
        open_receivables: lines(of_kind(TitleKind::Receivable), limit, |line| {
            line.open_amount
        }),
        paid_bills: lines(bills, limit, |bill| bill.paid_amount),
        advances: lines(advances(state, company_id, partner_id), limit, |line| {
            line.balance
        }),
        returns_to_him: lines(
            return_lines(state, undone, partner_id, TitleKind::Receivable),
            limit,
            |line| line.amount,
        ),
        returns_from_him: lines(
            return_lines(state, undone, partner_id, TitleKind::Payable),
            limit,
            |line| line.amount,
        ),
    }
}

fn latest(
    prices: impl Iterator<Item = ShareholderReferencePrice>,
) -> Option<ShareholderReferencePrice> {
    prices.max_by_key(|price| (price.created_at(), price.id()))
}

#[async_trait]
impl ShareholderRepository for FakeFinance {
    async fn position(
        &self,
        company_id: Uuid,
        partner_id: Option<Uuid>,
        limit: usize,
    ) -> Result<PositionSnapshot, RepositoryError> {
        let bills: Vec<Uuid> = self.state().titles.iter().map(Title::id).collect();
        let undone = self.undone_bills(company_id, &bills).await?;
        let state = self.state();
        let mut shareholder_ids: Vec<Uuid> = state
            .settings
            .iter()
            .filter(|settings| settings.company_id() == company_id)
            .flat_map(|settings| settings.shareholder_ids().to_vec())
            .filter(|id| partner_id.is_none_or(|asked| asked == *id))
            .collect();
        shareholder_ids.sort();
        let lines: HashMap<Uuid, PartnerLines> = shareholder_ids
            .iter()
            .map(|id| (*id, partner_lines(&state, &undone, company_id, *id, limit)))
            .collect();
        let mut keys: Vec<(Uuid, Uuid)> = state
            .shareholder_prices
            .iter()
            .filter(|price| {
                price.company_id() == company_id && shareholder_ids.contains(&price.partner_id())
            })
            .map(|price| (price.partner_id(), price.product_id()))
            .collect();
        keys.sort();
        keys.dedup();
        let prices = keys
            .into_iter()
            .filter_map(|(partner, product)| {
                latest(
                    state
                        .shareholder_prices
                        .iter()
                        .filter(|price| {
                            price.company_id() == company_id
                                && price.partner_id() == partner
                                && price.product_id() == product
                        })
                        .cloned(),
                )
            })
            .collect();
        Ok(PositionSnapshot {
            shareholder_ids,
            lines,
            prices,
        })
    }

    async fn farm_choices(&self, company_id: Uuid) -> Result<Vec<FarmChoice>, RepositoryError> {
        Ok(self
            .state()
            .shareholder_farms
            .iter()
            .filter(|(company, _)| *company == company_id)
            .map(|(_, choice)| choice.clone())
            .collect())
    }

    async fn owed_by_companies(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<(Uuid, i128)>, RepositoryError> {
        let state = self.state();
        let payments = state
            .intercompany_payments
            .iter()
            .filter(|payment| !payment.is_reversed())
            .filter_map(|payment| {
                let account = payment
                    .account()
                    .filter(|side| side.company_id == company_id)?;
                Some((account.receivable_title_id, payment.expense_company_id()?))
            });
        let refunds = state
            .intercompany_refunds
            .iter()
            .filter(|refund| !refund.is_reversed())
            .filter_map(|refund| {
                let expense = refund
                    .expense
                    .filter(|side| side.company_id == company_id)?;
                Some((expense.receivable_id?, refund.account?.company_id))
            });
        let mut owed: BTreeMap<Uuid, i128> = BTreeMap::new();
        for (title_id, other) in payments.chain(refunds) {
            let open = state
                .titles
                .iter()
                .find(|title| {
                    title.id() == title_id
                        && title.company_id() == company_id
                        && !title.is_removed()
                })
                .map_or(0, Title::open_amount);
            if open > 0 {
                *owed.entry(other).or_default() += i128::from(open);
            }
        }
        Ok(owed.into_iter().collect())
    }

    async fn price(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ShareholderReferencePrice>, RepositoryError> {
        Ok(self
            .state()
            .shareholder_prices
            .iter()
            .find(|price| price.company_id() == company_id && price.id() == id)
            .cloned())
    }

    async fn current_price(
        &self,
        company_id: Uuid,
        partner_id: Uuid,
        product_id: Uuid,
    ) -> Result<Option<ShareholderReferencePrice>, RepositoryError> {
        Ok(latest(
            self.state()
                .shareholder_prices
                .iter()
                .filter(|price| {
                    price.company_id() == company_id
                        && price.partner_id() == partner_id
                        && price.product_id() == product_id
                })
                .cloned(),
        ))
    }

    async fn live_mark(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ShareholderBillMark>, RepositoryError> {
        Ok(self
            .state()
            .shareholder_marks
            .iter()
            .find(|mark| mark.company_id() == company_id && mark.id() == id && mark.is_live())
            .cloned())
    }

    async fn marks_of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Vec<ShareholderBillMark>, RepositoryError> {
        Ok(self
            .state()
            .shareholder_marks
            .iter()
            .filter(|mark| mark.company_id() == company_id && mark.title_id() == title_id)
            .cloned()
            .collect())
    }

    async fn live_mark_of_title(
        &self,
        company_id: Uuid,
        title_id: Uuid,
    ) -> Result<Option<ShareholderBillMark>, RepositoryError> {
        Ok(self
            .state()
            .shareholder_marks
            .iter()
            .find(|mark| {
                mark.company_id() == company_id && mark.title_id() == title_id && mark.is_live()
            })
            .cloned())
    }
}
