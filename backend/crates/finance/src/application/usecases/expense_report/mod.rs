//! The expense report per company (ADR 0020, `GET /finance/reports/expenses`).

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use shared_kernel::value_objects::{PAYROLL_READ, PAYROLL_SUMMARY_READ};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::expense_report_repository::{
    ExpenseLine, ExpenseRange,
};
use crate::application::usecases::{Ports, Repositories};
use crate::enterprise::entities::category::Category;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::expense_periods::{DateRange, ExpensePeriods};
use crate::enterprise::value_objects::system_category::SystemCategory;

#[cfg(test)]
pub(crate) mod tests;

const TOP_SUPPLIERS: usize = 10;

pub struct ExpenseReportRequest {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

/// Amounts in cents; the comparisons are on `paid` only (Q-1 (a)).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExpenseAmounts {
    pub paid: i64,
    pub due: i64,
    pub previous_paid: i64,
    pub year_before_paid: i64,
    pub offset_paid: i64,
    pub encontro_paid: i64,
    pub paid_by_other: i64,
    /// #140 A14: the "Perdoado pelo credor" figures, never in the others and ignored by
    /// `is_zero`.
    pub forgiven: ForgivenAmounts,
}

impl ExpenseAmounts {
    fn add(&mut self, other: &Self) {
        self.paid += other.paid;
        self.due += other.due;
        self.previous_paid += other.previous_paid;
        self.year_before_paid += other.year_before_paid;
        self.offset_paid += other.offset_paid;
        self.encontro_paid += other.encontro_paid;
        self.paid_by_other += other.paid_by_other;
        self.forgiven.add(&other.forgiven);
    }

    fn is_zero(&self) -> bool {
        self.paid == 0 && self.due == 0 && self.previous_paid == 0 && self.year_before_paid == 0
    }
}

/// #140 A14.4: cents of `creditor_forgave` in the period and its two comparisons.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ForgivenAmounts {
    pub forgiven: i64,
    pub previous_forgiven: i64,
    pub year_before_forgiven: i64,
}

impl ForgivenAmounts {
    fn add(&mut self, other: &Self) {
        self.forgiven += other.forgiven;
        self.previous_forgiven += other.previous_forgiven;
        self.year_before_forgiven += other.year_before_forgiven;
    }

    fn is_zero(&self) -> bool {
        self.forgiven == 0 && self.previous_forgiven == 0 && self.year_before_forgiven == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgivenCategory {
    pub category_id: Uuid,
    pub category_name: String,
    pub removed: bool,
    pub amounts: ForgivenAmounts,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ForgivenOutside {
    pub grain_purchase: Option<ForgivenAmounts>,
    pub withheld_taxes: Option<ForgivenAmounts>,
}

/// #140 A14.4: the "Perdoado pelo credor" block; `None` when every figure the actor may see is
/// zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgivenBlock {
    pub total: ForgivenAmounts,
    pub categories: Vec<ForgivenCategory>,
    pub personnel: Option<ForgivenAmounts>,
    pub outside: ForgivenOutside,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpenseCategoryLine {
    pub category_id: Uuid,
    pub category_name: String,
    pub removed: bool,
    pub amounts: ExpenseAmounts,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OutsideLines {
    pub grain_purchase: Option<ExpenseAmounts>,
    pub withheld_taxes: Option<ExpenseAmounts>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopSupplier {
    pub payee_id: Uuid,
    pub payee_name: Option<String>,
    pub paid: i64,
    pub previous_paid: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoPayee {
    pub paid: i64,
    pub previous_paid: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OtherSuppliers {
    pub count: i64,
    pub paid: i64,
    pub previous_paid: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suppliers {
    pub top: Vec<TopSupplier>,
    pub none: Option<NoPayee>,
    pub others: Option<OtherSuppliers>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpenseReportResponse {
    pub periods: ExpensePeriods,
    /// Only in a call of the assistant: the ranges that aren't whole months that ended, whose
    /// figures hold no payroll, as a shorter one could tell one person's pay.
    pub payroll_left_out: Vec<DateRange>,
    pub total: ExpenseAmounts,
    pub categories: Vec<ExpenseCategoryLine>,
    pub personnel: Option<ExpenseAmounts>,
    pub outside: OutsideLines,
    pub forgiven: Option<ForgivenBlock>,
    pub suppliers: Option<Suppliers>,
}

/// Where a line goes, decided in ADR 0020 D1-6's fixed order: removed rows are already out
/// (the repository), then payroll, then the outside categories, then the visible categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Bucket {
    Personnel,
    GrainPurchase,
    WithheldTaxes,
    Category(Uuid),
}

#[derive(Clone, Copy)]
enum Basis {
    Current,
    Previous,
    YearBefore,
}

pub struct ExpenseReportUseCase {
    repositories: Repositories,
    ports: Ports,
}

impl ExpenseReportUseCase {
    pub fn new(repositories: Repositories, ports: Ports) -> Self {
        Self {
            repositories,
            ports,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ExpenseReportRequest,
    ) -> Result<ExpenseReportResponse, UseCaseError> {
        self.handle_on(actor, request, today()).await
    }

    /// `today` is Brasília's date (ADR 0020 Decision 4).
    pub(crate) async fn handle_on(
        &self,
        actor: &Actor,
        request: ExpenseReportRequest,
        today: NaiveDate,
    ) -> Result<ExpenseReportResponse, UseCaseError> {
        actor.require("finance_report:read")?;
        let periods = ExpensePeriods::new(request.from, request.to, today)?;
        let company_id = actor.company_id();
        let sums = &self.repositories.expense_report;
        let current = sums.sums(company_id, range(periods.period()), true).await?;
        let previous = sums
            .sums(company_id, range(periods.previous()), false)
            .await?;
        let year_before = if periods.year_before() == periods.previous() {
            previous.clone()
        } else {
            sums.sums(company_id, range(periods.year_before()), false)
                .await?
        };

        let mut ids: Vec<Uuid> = [&current, &previous, &year_before]
            .into_iter()
            .flatten()
            .map(|line| line.category_id)
            .collect();
        ids.sort();
        ids.dedup();
        let categories: HashMap<Uuid, Category> = self
            .repositories
            .categories
            .find_many(company_id, &ids)
            .await?
            .into_iter()
            .map(|category| (category.id(), category))
            .collect();

        let by_assistant = actor.caller().assistant_connection_id().is_some();
        let payroll_left_out: Vec<DateRange> =
            [periods.period(), periods.previous(), periods.year_before()]
                .into_iter()
                .filter(|range| by_assistant && !range.covers_whole_months(today))
                .collect();

        let mut buckets: BTreeMap<Bucket, ExpenseAmounts> = BTreeMap::new();
        for (lines, basis, dates) in [
            (&current, Basis::Current, periods.period()),
            (&previous, Basis::Previous, periods.previous()),
            (&year_before, Basis::YearBefore, periods.year_before()),
        ] {
            for line in lines {
                if line.payroll && payroll_left_out.contains(&dates) {
                    continue;
                }
                let Some(bucket) = bucket_of(line, &categories) else {
                    continue;
                };
                buckets
                    .entry(bucket)
                    .or_default()
                    .add(&amounts(line, basis));
            }
        }

        let sees_personnel = (actor.has(PAYROLL_SUMMARY_READ) || actor.has(PAYROLL_READ))
            && !payroll_left_out.contains(&periods.period());
        let personnel =
            sees_personnel.then(|| buckets.get(&Bucket::Personnel).copied().unwrap_or_default());
        let outside = OutsideLines {
            grain_purchase: visible(buckets.get(&Bucket::GrainPurchase)),
            withheld_taxes: visible(buckets.get(&Bucket::WithheldTaxes)),
        };
        let mut lines: Vec<ExpenseCategoryLine> = buckets
            .iter()
            .filter_map(|(bucket, amounts)| match bucket {
                Bucket::Category(id) if !amounts.is_zero() => {
                    categories.get(id).map(|category| ExpenseCategoryLine {
                        category_id: *id,
                        category_name: category.name().to_string(),
                        removed: category.is_removed(),
                        amounts: *amounts,
                    })
                }
                _ => None,
            })
            .collect();
        lines.sort_by(|a, b| {
            b.amounts
                .paid
                .cmp(&a.amounts.paid)
                .then_with(|| a.category_name.cmp(&b.category_name))
                .then_with(|| a.category_id.cmp(&b.category_id))
        });
        let mut total = ExpenseAmounts::default();
        for line in &lines {
            total.add(&line.amounts);
        }
        if let Some(personnel) = &personnel {
            total.add(personnel);
        }

        let forgiven = forgiven_block(&buckets, &categories, sees_personnel);

        let suppliers = if actor.has("title:read") {
            Some(
                self.suppliers(company_id, &current, &previous, &categories)
                    .await?,
            )
        } else {
            None
        };

        Ok(ExpenseReportResponse {
            periods,
            payroll_left_out,
            total,
            categories: lines,
            personnel,
            outside,
            forgiven,
            suppliers,
        })
    }

    /// ADR 0020 Decision 8: the visible categories' lines only, so no payroll payee and no
    /// outside category is ever ranked (D1-6).
    async fn suppliers(
        &self,
        company_id: Uuid,
        current: &[ExpenseLine],
        previous: &[ExpenseLine],
        categories: &HashMap<Uuid, Category>,
    ) -> Result<Suppliers, UseCaseError> {
        let ranked = |lines: &[ExpenseLine]| {
            let mut payees: HashMap<Uuid, i64> = HashMap::new();
            let mut none = 0;
            for line in lines
                .iter()
                .filter(|line| matches!(bucket_of(line, categories), Some(Bucket::Category(_))))
            {
                match line.payee_id {
                    Some(payee_id) => *payees.entry(payee_id).or_default() += line.paid,
                    None => none += line.paid,
                }
            }
            (payees, none)
        };
        let (paid, none_paid) = ranked(current);
        let (previous_paid, none_previous) = ranked(previous);

        let mut payees: Vec<(Uuid, i64)> = paid
            .iter()
            .filter(|(_, paid)| **paid != 0)
            .map(|(id, paid)| (*id, *paid))
            .collect();
        let ids: Vec<Uuid> = payees.iter().map(|(id, _)| *id).collect();
        let names = if ids.is_empty() {
            HashMap::new()
        } else {
            self.ports.partners.names(company_id, &ids).await?
        };
        payees.sort_by(|(a_id, a_paid), (b_id, b_paid)| {
            let name = |id: &Uuid| names.get(id).map(String::as_str);
            b_paid
                .cmp(a_paid)
                .then_with(|| match (name(a_id), name(b_id)) {
                    (Some(a), Some(b)) => a.cmp(b),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                })
                .then_with(|| a_id.cmp(b_id))
        });
        let rest = payees.split_off(payees.len().min(TOP_SUPPLIERS));
        let top: Vec<TopSupplier> = payees
            .into_iter()
            .map(|(payee_id, paid)| TopSupplier {
                payee_id,
                payee_name: names.get(&payee_id).cloned(),
                paid,
                previous_paid: previous_paid.get(&payee_id).copied().unwrap_or_default(),
            })
            .collect();
        let others = OtherSuppliers {
            count: i64::try_from(rest.len()).unwrap_or(i64::MAX),
            paid: rest.iter().map(|(_, paid)| paid).sum(),
            previous_paid: previous_paid
                .iter()
                .filter(|(id, _)| !top.iter().any(|supplier| supplier.payee_id == **id))
                .map(|(_, paid)| paid)
                .sum(),
        };
        Ok(Suppliers {
            top,
            none: (none_paid != 0 || none_previous != 0).then_some(NoPayee {
                paid: none_paid,
                previous_paid: none_previous,
            }),
            others: (others.count != 0 || others.paid != 0 || others.previous_paid != 0)
                .then_some(others),
        })
    }
}

fn range(dates: DateRange) -> ExpenseRange {
    ExpenseRange {
        from: dates.from,
        to: dates.to,
    }
}

fn bucket_of(line: &ExpenseLine, categories: &HashMap<Uuid, Category>) -> Option<Bucket> {
    if line.payroll {
        return Some(Bucket::Personnel);
    }
    let category = categories.get(&line.category_id)?;
    if category
        .system_key()
        .is_some_and(|key| key.is_intercompany())
    {
        return None;
    }
    Some(match category.system_key() {
        Some(SystemCategory::GrainPurchase) => Bucket::GrainPurchase,
        Some(SystemCategory::WithheldTax) => Bucket::WithheldTaxes,
        _ => Bucket::Category(line.category_id),
    })
}

fn amounts(line: &ExpenseLine, basis: Basis) -> ExpenseAmounts {
    match basis {
        Basis::Current => ExpenseAmounts {
            paid: line.paid,
            due: line.due,
            offset_paid: line.offset_paid,
            encontro_paid: line.encontro_paid,
            paid_by_other: line.paid_by_other,
            forgiven: ForgivenAmounts {
                forgiven: line.forgiven,
                ..ForgivenAmounts::default()
            },
            ..ExpenseAmounts::default()
        },
        Basis::Previous => ExpenseAmounts {
            previous_paid: line.paid,
            forgiven: ForgivenAmounts {
                previous_forgiven: line.forgiven,
                ..ForgivenAmounts::default()
            },
            ..ExpenseAmounts::default()
        },
        Basis::YearBefore => ExpenseAmounts {
            year_before_paid: line.paid,
            forgiven: ForgivenAmounts {
                year_before_forgiven: line.forgiven,
                ..ForgivenAmounts::default()
            },
            ..ExpenseAmounts::default()
        },
    }
}

fn visible(amounts: Option<&ExpenseAmounts>) -> Option<ExpenseAmounts> {
    amounts.filter(|amounts| !amounts.is_zero()).copied()
}

/// #140 A14.4: the same buckets as the report, read on their forgiven figures only.
fn forgiven_block(
    buckets: &BTreeMap<Bucket, ExpenseAmounts>,
    categories: &HashMap<Uuid, Category>,
    sees_personnel: bool,
) -> Option<ForgivenBlock> {
    let figure = |bucket: Bucket| buckets.get(&bucket).map(|amounts| amounts.forgiven);
    let personnel = sees_personnel.then(|| figure(Bucket::Personnel).unwrap_or_default());
    let outside = ForgivenOutside {
        grain_purchase: figure(Bucket::GrainPurchase).filter(|amounts| !amounts.is_zero()),
        withheld_taxes: figure(Bucket::WithheldTaxes).filter(|amounts| !amounts.is_zero()),
    };
    let mut lines: Vec<ForgivenCategory> = buckets
        .iter()
        .filter_map(|(bucket, amounts)| match bucket {
            Bucket::Category(id) if !amounts.forgiven.is_zero() => {
                categories.get(id).map(|category| ForgivenCategory {
                    category_id: *id,
                    category_name: category.name().to_string(),
                    removed: category.is_removed(),
                    amounts: amounts.forgiven,
                })
            }
            _ => None,
        })
        .collect();
    lines.sort_by(|a, b| {
        b.amounts
            .forgiven
            .cmp(&a.amounts.forgiven)
            .then_with(|| a.category_name.cmp(&b.category_name))
            .then_with(|| a.category_id.cmp(&b.category_id))
    });
    let mut total = ForgivenAmounts::default();
    for line in &lines {
        total.add(&line.amounts);
    }
    if let Some(personnel) = &personnel {
        total.add(personnel);
    }
    let empty = lines.is_empty()
        && personnel.is_none_or(|amounts| amounts.is_zero())
        && outside.grain_purchase.is_none()
        && outside.withheld_taxes.is_none();
    (!empty).then_some(ForgivenBlock {
        total,
        categories: lines,
        personnel,
        outside,
    })
}
