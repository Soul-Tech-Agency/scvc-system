use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::common::FinanceState;
use crate::application::usecases::expense_report::{
    ExpenseAmounts, ExpenseReportRequest, ExpenseReportResponse, ExpenseReportUseCase,
    ForgivenAmounts, ForgivenBlock, Suppliers,
};
use crate::enterprise::value_objects::expense_periods::DateRange;

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExpenseReportQuery {
    #[param(example = "2026-10-01")]
    from: NaiveDate,
    #[param(example = "2026-10-31")]
    to: NaiveDate,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExpenseRangeData {
    from: NaiveDate,
    to: NaiveDate,
    /// Only `true`, and only for the assistant: this range isn't whole months already ended, so
    /// its figures hold no payroll
    #[serde(skip_serializing_if = "Option::is_none")]
    payroll_left_out: Option<bool>,
}

/// Cents. `offset_paid` is the part of `paid` that came from barter offsets; `paid_by_other`, the
/// part paid with someone else's card that the company will not pay back (ADR 0053); `encontro_paid`,
/// the part settled by an encontro de contas.
#[derive(Debug, Serialize, ToSchema)]
pub struct ExpenseAmountsData {
    #[schema(example = 18_540_000)]
    paid: i64,
    #[schema(example = 19_200_000)]
    due: i64,
    previous_paid: i64,
    year_before_paid: i64,
    offset_paid: i64,
    encontro_paid: i64,
    paid_by_other: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExpenseCategoryData {
    category_id: Uuid,
    category_name: String,
    removed: bool,
    paid: i64,
    due: i64,
    previous_paid: i64,
    year_before_paid: i64,
    offset_paid: i64,
    encontro_paid: i64,
    paid_by_other: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExpenseOutsideLineData {
    paid: i64,
    due: i64,
    previous_paid: i64,
    year_before_paid: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExpenseOutsideData {
    #[schema(required = true)]
    grain_purchase: Option<ExpenseOutsideLineData>,
    #[schema(required = true)]
    withheld_taxes: Option<ExpenseOutsideLineData>,
}

/// Cents of "Perdoado pelo credor" (#140 A14.4)
#[derive(Debug, Serialize, ToSchema)]
pub struct ForgivenAmountsData {
    #[schema(example = 120_000)]
    forgiven: i64,
    previous_forgiven: i64,
    year_before_forgiven: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ForgivenCategoryData {
    category_id: Uuid,
    category_name: String,
    removed: bool,
    forgiven: i64,
    previous_forgiven: i64,
    year_before_forgiven: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ForgivenOutsideData {
    #[schema(required = true)]
    grain_purchase: Option<ForgivenAmountsData>,
    #[schema(required = true)]
    withheld_taxes: Option<ForgivenAmountsData>,
}

/// "Perdoado pelo credor" (#140 A14.4): the live `creditor_forgave` settlements, never in `paid`,
/// `offset_paid` or the report's `total`
#[derive(Debug, Serialize, ToSchema)]
pub struct ForgivenData {
    /// Σ `categories` plus `personnel` when it is not `null`; never `outside`
    total: ForgivenAmountsData,
    /// Visible categories with any non-zero figure, removed ones included, by `forgiven`
    /// descending, then name
    categories: Vec<ForgivenCategoryData>,
    /// `null` without `payroll_summary:read` or `payroll:read`, as the report's `personnel`
    #[schema(required = true)]
    personnel: Option<ForgivenAmountsData>,
    outside: ForgivenOutsideData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TopSupplierData {
    payee_id: Uuid,
    #[schema(required = true)]
    payee_name: Option<String>,
    paid: i64,
    previous_paid: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct NoPayeeData {
    paid: i64,
    previous_paid: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OtherSuppliersData {
    count: i64,
    paid: i64,
    previous_paid: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExpenseSuppliersData {
    top: Vec<TopSupplierData>,
    #[schema(required = true)]
    none: Option<NoPayeeData>,
    #[schema(required = true)]
    others: Option<OtherSuppliersData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExpenseReportData {
    period: ExpenseRangeData,
    previous: ExpenseRangeData,
    year_before: ExpenseRangeData,
    #[schema(required = true)]
    compared_until: Option<NaiveDate>,
    total: ExpenseAmountsData,
    categories: Vec<ExpenseCategoryData>,
    #[schema(required = true)]
    personnel: Option<ExpenseAmountsData>,
    outside: ExpenseOutsideData,
    /// `null` when every figure the caller may see is zero
    #[schema(required = true)]
    forgiven: Option<ForgivenData>,
    #[schema(required = true)]
    suppliers: Option<ExpenseSuppliersData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ExpenseReportBody {
    data: ExpenseReportData,
}

#[utoipa::path(
    get,
    path = "/finance/reports/expenses",
    operation_id = "finance_expense_report_get",
    tag = "finance",
    security(("session" = []), ("integration_key" = [])),
    params(ExpenseReportQuery),
    responses(
        (status = 200, description = "The company's expenses in the period (ADR 0020), in cents: `paid` (settlements by `settled_on`, amount + interest − discount, barter offsets included and also in `offset_paid`, what went on someone else's card and is not paid back included and also in `paid_by_other`, never a \"Perdoado pelo credor\", plus manual outgoing lançamentos), and `forgiven` (\"Perdoado pelo credor\": the live `creditor_forgave` by `settled_on`, per visible category, `personnel` with the same gate, `outside` never in its `total`, with the same comparisons; `null` when every figure the caller may see is zero), `due` (installments by `due_on`), and `paid` in the previous period and a year before (`previous`, `year_before`; cut to the same days when the period includes today, then `compared_until` is today in Brasília). `categories` are the expense categories with any amount, removed ones included, by `paid` descending then name, without payroll and without the outside categories. `personnel` is every payroll amount, `null` without `payroll_summary:read` or `payroll:read` (then `total` leaves it out), and for the assistant unless the period is whole months already ended; a comparison that isn't holds no payroll either, and `payroll_left_out` marks each such range. `outside` (grain purchases, withheld taxes) is never in `total`, and each is `null` at zero. `suppliers` (top 10 payees by `paid`, then no payee, which holds every manual lançamento, then the others) is `null` without `title:read`; payroll payees are never there", body = ExpenseReportBody),
        (status = 400, description = "Malformed query or a missing date (`bad_request`), or no active company (`company_required`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "Missing `finance_report:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "The period ends before it starts, or is longer than 366 days (`invalid` on `to`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn report(
    State(finance): FinanceState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ExpenseReportQuery>,
) -> Result<Json<ExpenseReportBody>, UseCaseError> {
    let response = ExpenseReportUseCase::new(finance.repositories.clone(), finance.ports.clone())
        .handle(
            &actor,
            ExpenseReportRequest {
                from: query.from,
                to: query.to,
            },
        )
        .await?;
    Ok(Json(ExpenseReportBody {
        data: data(response),
    }))
}

fn data(response: ExpenseReportResponse) -> ExpenseReportData {
    let periods = response.periods;
    let range = |dates: DateRange| ExpenseRangeData {
        from: dates.from,
        to: dates.to,
        payroll_left_out: response.payroll_left_out.contains(&dates).then_some(true),
    };
    ExpenseReportData {
        period: range(periods.period()),
        previous: range(periods.previous()),
        year_before: range(periods.year_before()),
        compared_until: periods.compared_until(),
        total: amounts(response.total),
        categories: response
            .categories
            .into_iter()
            .map(|line| ExpenseCategoryData {
                category_id: line.category_id,
                category_name: line.category_name,
                removed: line.removed,
                paid: line.amounts.paid,
                due: line.amounts.due,
                previous_paid: line.amounts.previous_paid,
                year_before_paid: line.amounts.year_before_paid,
                offset_paid: line.amounts.offset_paid,
                encontro_paid: line.amounts.encontro_paid,
                paid_by_other: line.amounts.paid_by_other,
            })
            .collect(),
        personnel: response.personnel.map(amounts),
        outside: ExpenseOutsideData {
            grain_purchase: response.outside.grain_purchase.map(outside),
            withheld_taxes: response.outside.withheld_taxes.map(outside),
        },
        forgiven: response.forgiven.map(forgiven),
        suppliers: response.suppliers.map(suppliers),
    }
}

fn forgiven_amounts(amounts: ForgivenAmounts) -> ForgivenAmountsData {
    ForgivenAmountsData {
        forgiven: amounts.forgiven,
        previous_forgiven: amounts.previous_forgiven,
        year_before_forgiven: amounts.year_before_forgiven,
    }
}

fn forgiven(block: ForgivenBlock) -> ForgivenData {
    ForgivenData {
        total: forgiven_amounts(block.total),
        categories: block
            .categories
            .into_iter()
            .map(|line| ForgivenCategoryData {
                category_id: line.category_id,
                category_name: line.category_name,
                removed: line.removed,
                forgiven: line.amounts.forgiven,
                previous_forgiven: line.amounts.previous_forgiven,
                year_before_forgiven: line.amounts.year_before_forgiven,
            })
            .collect(),
        personnel: block.personnel.map(forgiven_amounts),
        outside: ForgivenOutsideData {
            grain_purchase: block.outside.grain_purchase.map(forgiven_amounts),
            withheld_taxes: block.outside.withheld_taxes.map(forgiven_amounts),
        },
    }
}

fn amounts(amounts: ExpenseAmounts) -> ExpenseAmountsData {
    ExpenseAmountsData {
        paid: amounts.paid,
        due: amounts.due,
        previous_paid: amounts.previous_paid,
        year_before_paid: amounts.year_before_paid,
        offset_paid: amounts.offset_paid,
        encontro_paid: amounts.encontro_paid,
        paid_by_other: amounts.paid_by_other,
    }
}

fn outside(amounts: ExpenseAmounts) -> ExpenseOutsideLineData {
    ExpenseOutsideLineData {
        paid: amounts.paid,
        due: amounts.due,
        previous_paid: amounts.previous_paid,
        year_before_paid: amounts.year_before_paid,
    }
}

fn suppliers(suppliers: Suppliers) -> ExpenseSuppliersData {
    ExpenseSuppliersData {
        top: suppliers
            .top
            .into_iter()
            .map(|supplier| TopSupplierData {
                payee_id: supplier.payee_id,
                payee_name: supplier.payee_name,
                paid: supplier.paid,
                previous_paid: supplier.previous_paid,
            })
            .collect(),
        none: suppliers.none.map(|none| NoPayeeData {
            paid: none.paid,
            previous_paid: none.previous_paid,
        }),
        others: suppliers.others.map(|others| OtherSuppliersData {
            count: others.count,
            paid: others.paid,
            previous_paid: others.previous_paid,
        }),
    }
}
