//! The broker's commission of a sale's bill, chosen at the "Não cobrar" (ADR 0042 amendment
//! A12.2, A12.7): left as it is, or taken back whole.
use std::collections::HashMap;

use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::token::CommissionBinding;
use crate::application::usecases::brokerage::{Book, books_of_deliveries, take_back};
use crate::application::usecases::commercial::allocation_commission_origins;
use crate::application::usecases::{Repositories, invalid};
use crate::enterprise::entities::commission::{paid_shares, settled_of_live};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::reversal_cause::ReversalCause;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

pub const NO_COMMISSION: &str = "Esta conta não tem comissão de corretor para estornar.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveCommission {
    pub id: Uuid,
    pub broker_id: Uuid,
    pub value: Option<i64>,
    pub paid: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokerPayable {
    pub title_id: Uuid,
    pub amount_before: i64,
    pub amount_after: i64,
    pub settled: i64,
}

#[derive(Debug, Default)]
pub struct TitleCommission {
    pub commissions: Vec<LiveCommission>,
    /// Only when the commission is taken back.
    pub payable: Option<BrokerPayable>,
    /// Only when the commission is taken back and a part of it was already paid.
    pub broker_debit_proposed: Option<i64>,
    pub bindings: Vec<CommissionBinding>,
    pub payable_bindings: Vec<(Uuid, i64)>,
    /// What the "Não cobrar" writes: empty when the commission stays.
    pub books: Vec<Book>,
}

/// The commission of the bill is the one of its own delivery: a part's bill never touches the
/// commission of another part. A whole load's bill and commission may be under different origins.
async fn origins_of(
    repositories: &Repositories,
    company_id: Uuid,
    title: &Title,
) -> Result<Vec<CommissionOrigin>, UseCaseError> {
    let (sale_id, allocation_id) = match title.origin() {
        TitleOrigin::Sale(id) => (Some(id), None),
        TitleOrigin::SaleAllocation(id) => {
            let sales = repositories
                .sales
                .sales_of_allocations(company_id, &[id])
                .await?;
            (sales.get(&id).copied(), Some(id))
        }
        _ => return Ok(Vec::new()),
    };
    let sale = match sale_id {
        Some(id) => repositories.sales.find(company_id, id).await?,
        None => None,
    };
    let allocation_id =
        allocation_id.or_else(|| sale.as_ref().and_then(|sale| sale.whole_allocation_id()));
    Ok(match (&sale, allocation_id) {
        (Some(sale), Some(allocation_id)) => allocation_commission_origins(sale, allocation_id),
        (None, Some(allocation_id)) => vec![CommissionOrigin::SaleAllocation(allocation_id)],
        (_, None) => sale_id.map(CommissionOrigin::Sale).into_iter().collect(),
    })
}

/// Reads the bill's live commission and, with `cause`, takes it back in the books, writing nothing.
pub async fn commission_of(
    repositories: &Repositories,
    company_id: Uuid,
    title: &Title,
    cause: Option<ReversalCause>,
) -> Result<TitleCommission, UseCaseError> {
    let origins = origins_of(repositories, company_id, title).await?;
    let mut books = books_of_deliveries(repositories, company_id, &origins).await?;
    if books.is_empty() {
        return match cause {
            Some(_) => Err(invalid("reverse_commission", NO_COMMISSION)),
            None => Ok(TitleCommission::default()),
        };
    }
    let brokerage_ids: Vec<Uuid> = books.iter().map(|book| book.brokerage().id()).collect();
    let marks = repositories
        .commissions
        .paid_marks(company_id, &brokerage_ids)
        .await?;
    let settled: HashMap<Uuid, i64> = books
        .iter()
        .filter_map(|book| {
            let bill = book.payable()?;
            Some((
                book.brokerage().id(),
                settled_of_live(bill, book.commissions()),
            ))
        })
        .collect();
    let mut found = TitleCommission::default();
    for book in &books {
        let paid = paid_shares(book.commissions(), &settled, &marks);
        for commission in book.commissions().iter().filter(|commission| {
            commission.status().is_active() && origins.contains(&commission.origin())
        }) {
            found.commissions.push(LiveCommission {
                id: commission.id(),
                broker_id: book.broker_id(),
                value: commission.value(),
                paid: paid.get(&commission.id()).copied().unwrap_or(0),
            });
            found.bindings.push(CommissionBinding {
                id: commission.id(),
                status: commission.status().as_str(),
                value: commission.value(),
            });
        }
        found.payable_bindings.extend(
            book.payable()
                .map(|payable| (payable.id(), payable.version())),
        );
    }
    let Some(cause) = cause else {
        return Ok(found);
    };
    let before: Vec<Option<(Uuid, i64, i64)>> = books
        .iter()
        .map(|book| {
            book.payable()
                .map(|payable| (payable.id(), payable.amount(), payable.settled()))
        })
        .collect();
    take_back(repositories, company_id, &mut books, &origins, Some(cause)).await?;
    for book in &mut books {
        book.reconcile()?;
    }
    found.payable = books.iter().zip(before).find_map(|(book, before)| {
        before.map(|(title_id, amount_before, settled)| BrokerPayable {
            title_id,
            amount_before,
            amount_after: book.payable().map_or(0, Title::amount),
            settled,
        })
    });
    let proposed: i64 = books.iter().map(Book::proposed_debit).sum();
    found.broker_debit_proposed = (proposed > 0).then_some(proposed);
    found.books = books;
    Ok(found)
}
