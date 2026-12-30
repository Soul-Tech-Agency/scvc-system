use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiPath, ApiQuery, ErrorBody};
use shared_kernel::{Actor, UseCaseError};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::PayrollState;
use super::guide::GuideData;
use crate::application::ports::finance_directory::PaymentKind;
use crate::application::usecases::charges::{
    ChargeGroup, GetChargesRequest, SocialSecurityCharges, WithholdingCheck,
};
use crate::application::usecases::provisions::{
    GetProvisionStatementRequest, ListProvisionsRequest,
};
use crate::application::usecases::reconciliation::GetReconciliationRequest;
use crate::enterprise::services::provisions::Amounts;

#[derive(Debug, Serialize, ToSchema)]
pub struct ChargeGroupData {
    estimated: i64,
    #[schema(required = true)]
    actual: Option<i64>,
    #[schema(required = true)]
    difference: Option<i64>,
    #[schema(example = "ok")]
    status: String,
    #[schema(example = "guide")]
    cost_basis: String,
}

impl From<ChargeGroup> for ChargeGroupData {
    fn from(group: ChargeGroup) -> Self {
        Self {
            estimated: group.estimated,
            actual: group.actual,
            difference: group.difference,
            status: group.status.as_str().to_string(),
            cost_basis: if group.guide_basis {
                "guide"
            } else {
                "estimate"
            }
            .to_string(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct WithholdingData {
    run: i64,
    #[schema(required = true)]
    guide: Option<i64>,
    divergent: bool,
}

impl From<WithholdingCheck> for WithholdingData {
    fn from(check: WithholdingCheck) -> Self {
        Self {
            run: check.run,
            guide: check.guide,
            divergent: check.divergent,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SocialSecurityData {
    #[serde(flatten)]
    group: ChargeGroupData,
    employer_inss: i64,
    rat: i64,
    third_parties: i64,
    employee_inss: WithholdingData,
    irrf: WithholdingData,
}

impl From<SocialSecurityCharges> for SocialSecurityData {
    fn from(charges: SocialSecurityCharges) -> Self {
        Self {
            group: charges.group.into(),
            employer_inss: charges.employer_inss,
            rat: charges.rat,
            third_parties: charges.third_parties,
            employee_inss: charges.employee_inss.into(),
            irrf: charges.irrf.into(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConsistencyData {
    role: String,
    titles: i64,
    lines: i64,
    consistent: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GuideTitleTotalData {
    title_id: Uuid,
    #[schema(required = true)]
    total: Option<i64>,
    #[schema(required = true)]
    due_on: Option<NaiveDate>,
    removed_in_finance: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChargeGuideData {
    guide: GuideData,
    titles: Vec<GuideTitleTotalData>,
    consistency: Vec<ConsistencyData>,
    no_breakdown: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EmployeeFgtsData {
    employee_id: Uuid,
    partner_id: Uuid,
    #[schema(required = true)]
    employee_name: Option<String>,
    employee_purged: bool,
    reported: i64,
    estimated: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChargesData {
    competence: NaiveDate,
    profile_missing: bool,
    #[schema(required = true)]
    profile_valid_from: Option<NaiveDate>,
    fgts: ChargeGroupData,
    social_security: SocialSecurityData,
    #[schema(required = true)]
    social_security_thirteenth: Option<SocialSecurityData>,
    guides: Vec<ChargeGuideData>,
    #[schema(required = true)]
    fgts_by_employee: Option<Vec<EmployeeFgtsData>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChargesBody {
    data: ChargesData,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CompetenceQuery {
    #[param(example = "2026-10-01")]
    competence: NaiveDate,
}

#[utoipa::path(
    get,
    path = "/payroll/charges",
    operation_id = "payroll_charges_get",
    tag = "payroll",
    security(("session" = [])),
    params(CompetenceQuery),
    responses(
        (status = 200, description = "FGTS and the employer previdenciário estimated vs actual (divergence > R$ 1,00), the withholdings check, the guides with their titles and consistency; `fgts_by_employee` only with `payroll:read`", body = ChargesBody),
        (status = 403, description = "Missing `payroll_summary:read`, `payroll:read` and `payroll_guide:manage` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid competência (`invalid`) or over the money cap (`payroll_overflow`)", body = ErrorBody),
    )
)]
pub async fn charges(
    State(usecases): PayrollState,
    actor: Actor,
    ApiQuery(query): ApiQuery<CompetenceQuery>,
) -> Result<Json<ChargesBody>, UseCaseError> {
    let response = usecases
        .charges
        .handle(
            &actor,
            GetChargesRequest {
                competence: query.competence,
            },
        )
        .await?;
    let names = usecases
        .employee_names
        .handle(
            &actor,
            response
                .fgts_by_employee
                .iter()
                .flatten()
                .map(|row| row.partner_id),
        )
        .await?;
    Ok(Json(ChargesBody {
        data: ChargesData {
            competence: response.competence.first_day(),
            profile_missing: response.profile_missing,
            profile_valid_from: response.profile_valid_from,
            fgts: response.fgts.into(),
            social_security: response.social_security.into(),
            social_security_thirteenth: response.social_security_thirteenth.map(Into::into),
            guides: response
                .guides
                .iter()
                .map(|(view, consistency)| ChargeGuideData {
                    guide: GuideData::new(&view.guide),
                    titles: view
                        .titles
                        .iter()
                        .map(|title| GuideTitleTotalData {
                            title_id: title.title_id,
                            total: title.total,
                            due_on: title.due_on,
                            removed_in_finance: title.total.is_none(),
                        })
                        .collect(),
                    consistency: consistency
                        .iter()
                        .map(|role| ConsistencyData {
                            role: role.role.as_str().to_string(),
                            titles: role.titles,
                            lines: role.lines,
                            consistent: role.consistent,
                        })
                        .collect(),
                    no_breakdown: view.facts.lines.is_empty(),
                })
                .collect(),
            fgts_by_employee: response.fgts_by_employee.map(|rows| {
                rows.into_iter()
                    .map(|row| EmployeeFgtsData {
                        employee_id: row.employee_id,
                        partner_id: row.partner_id,
                        employee_name: names.name(row.partner_id),
                        employee_purged: names.purged(row.partner_id),
                        reported: row.reported,
                        estimated: row.estimated,
                    })
                    .collect()
            }),
        },
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AmountsData {
    vacation: i64,
    vacation_charges: i64,
    thirteenth: i64,
    thirteenth_charges: i64,
    total: i64,
}

impl From<Amounts> for AmountsData {
    fn from(amounts: Amounts) -> Self {
        Self {
            vacation: amounts.vacation,
            vacation_charges: amounts.vacation_charges,
            thirteenth: amounts.thirteenth,
            thirteenth_charges: amounts.thirteenth_charges,
            total: amounts.total(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProvisionBalanceData {
    employee_id: Uuid,
    /// The employee's name; null when the partner was purged (LGPD).
    #[schema(required = true)]
    employee_name: Option<String>,
    /// True when the person's record is gone: show "Funcionário removido".
    employee_purged: bool,
    /// The termination date; "Desligado" when on or before the competência's last day.
    #[schema(required = true)]
    terminated_on: Option<NaiveDate>,
    month: AmountsData,
    balance: AmountsData,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProvisionListBody {
    data: Vec<ProvisionBalanceData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct StatementRowData {
    competence: NaiveDate,
    #[schema(example = "accrual")]
    kind: String,
    amounts: AmountsData,
    #[schema(required = true)]
    base_salary: Option<i64>,
    variable_average: i64,
    months_counted: i64,
    balance: AmountsData,
    /// The run behind a consumption row; null on accrual and opening rows.
    #[schema(required = true)]
    run_id: Option<Uuid>,
    #[schema(required = true)]
    run_type: Option<String>,
    #[schema(required = true)]
    version: Option<i32>,
    #[schema(required = true)]
    recorded_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProvisionStatementBody {
    data: Vec<StatementRowData>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct EmployeePath {
    employee_id: Uuid,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RangeQuery {
    #[param(example = "2026-01-01")]
    from: NaiveDate,
    #[param(example = "2026-12-01")]
    to: NaiveDate,
}

#[utoipa::path(
    get,
    path = "/payroll/provisions",
    operation_id = "payroll_provision_list",
    tag = "payroll",
    security(("session" = [])),
    params(CompetenceQuery),
    responses(
        (status = 200, description = "Per employee: the month's net movement and the balance at the end of the competência (vacation and 13th, each with charges); a negative balance is 'pago além do provisionado'", body = ProvisionListBody),
        (status = 403, description = "Missing `payroll:read` (`forbidden`)", body = ErrorBody),
    )
)]
pub async fn provisions(
    State(usecases): PayrollState,
    actor: Actor,
    ApiQuery(query): ApiQuery<CompetenceQuery>,
) -> Result<Json<ProvisionListBody>, UseCaseError> {
    let response = usecases
        .provisions
        .list(
            &actor,
            ListProvisionsRequest {
                competence: query.competence,
            },
        )
        .await?;
    let names = usecases
        .employee_names
        .handle(
            &actor,
            response.data.iter().filter_map(|row| row.partner_id),
        )
        .await?;
    Ok(Json(ProvisionListBody {
        data: response
            .data
            .into_iter()
            .map(|row| ProvisionBalanceData {
                employee_id: row.employee_id,
                employee_name: row.partner_id.and_then(|partner_id| names.name(partner_id)),
                employee_purged: row
                    .partner_id
                    .is_none_or(|partner_id| names.purged(partner_id)),
                terminated_on: row.terminated_on,
                month: row.month.into(),
                balance: row.balance.into(),
            })
            .collect(),
    }))
}

#[utoipa::path(
    get,
    path = "/payroll/provisions/{employee_id}",
    operation_id = "payroll_provision_statement",
    tag = "payroll",
    security(("session" = [])),
    params(EmployeePath, RangeQuery),
    responses(
        (status = 200, description = "The employee's statement: opening, accruals (with base salary, variable average and months counted) and consumption, with the running balance", body = ProvisionStatementBody),
        (status = 403, description = "Missing `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid period (`invalid`)", body = ErrorBody),
    )
)]
pub async fn statement(
    State(usecases): PayrollState,
    actor: Actor,
    ApiPath(path): ApiPath<EmployeePath>,
    ApiQuery(query): ApiQuery<RangeQuery>,
) -> Result<Json<ProvisionStatementBody>, UseCaseError> {
    let response = usecases
        .provisions
        .statement(
            &actor,
            GetProvisionStatementRequest {
                employee_id: path.employee_id,
                from: query.from,
                to: query.to,
            },
        )
        .await?;
    Ok(Json(ProvisionStatementBody {
        data: response
            .data
            .into_iter()
            .map(|row| StatementRowData {
                competence: row.competence.first_day(),
                kind: row.kind.as_str().to_string(),
                amounts: row.amounts.into(),
                base_salary: row.base_salary,
                variable_average: row.variable_average,
                months_counted: row.months_counted,
                balance: row.balance.into(),
                run_id: row.source.map(|source| source.run_id),
                run_type: row
                    .source
                    .map(|source| source.run_type.as_str().to_string()),
                version: row.source.map(|source| source.version),
                recorded_at: row.source.map(|source| source.recorded_at),
            })
            .collect(),
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentData {
    id: Uuid,
    amount: i64,
    paid: i64,
    due_on: NaiveDate,
    reference_month: NaiveDate,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OriginData {
    #[schema(example = "paid_with_vacation")]
    source: String,
    competence: NaiveDate,
    run_type: String,
    run_employee_id: Uuid,
    amount: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UnmatchedTitleData {
    id: Uuid,
    total: i64,
    due_on: NaiveDate,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReconciliationRowData {
    employee_id: Uuid,
    #[schema(required = true)]
    employee_name: Option<String>,
    employee_purged: bool,
    payroll_run_employee_id: Uuid,
    #[schema(example = "salary")]
    purpose: String,
    adjustment_origin_id: Uuid,
    net: i64,
    origins: Vec<OriginData>,
    payments: Vec<PaymentData>,
    difference: i64,
    #[schema(example = "replace")]
    action: String,
    #[schema(required = true)]
    blocked_reason: Option<String>,
    #[schema(example = "salary")]
    payment_kind: String,
    #[schema(required = true)]
    deadline: Option<NaiveDate>,
    unmatched_payroll_titles: Vec<UnmatchedTitleData>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReconciliationBody {
    data: Vec<ReconciliationRowData>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ReconciliationQuery {
    #[param(example = "2026-10-01")]
    competence: NaiveDate,
    #[param(example = "monthly")]
    run_type: Option<String>,
}

#[utoipa::path(
    get,
    path = "/payroll/reconciliation",
    operation_id = "payroll_reconciliation_get",
    tag = "payroll",
    security(("session" = [])),
    params(ReconciliationQuery),
    responses(
        (status = 200, description = "Per employee: the accountant's net vs the month's employee payments of the run type's kind, the difference and the action (`launch`, `replace`, `complement`, `warn_only`, `none`); the 13th 1st installment also counts the part paid with vacation", body = ReconciliationBody),
        (status = 403, description = "Missing `payroll:read` (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Invalid competência or run type (termination is not reconciled) (`invalid`)", body = ErrorBody),
    )
)]
pub async fn reconciliation(
    State(usecases): PayrollState,
    actor: Actor,
    ApiQuery(query): ApiQuery<ReconciliationQuery>,
) -> Result<Json<ReconciliationBody>, UseCaseError> {
    let response = usecases
        .reconciliation
        .handle(
            &actor,
            GetReconciliationRequest {
                competence: query.competence,
                run_type: query.run_type,
            },
        )
        .await?;
    Ok(Json(ReconciliationBody {
        data: response
            .data
            .into_iter()
            .map(|row| ReconciliationRowData {
                employee_id: row.employee_id,
                employee_name: row.name,
                employee_purged: row.purged,
                payroll_run_employee_id: row.run_employee_id,
                purpose: row.purpose.as_str().to_string(),
                adjustment_origin_id: row.adjustment_key,
                net: row.net,
                origins: row
                    .origins
                    .iter()
                    .map(|origin| OriginData {
                        source: origin.source.as_str().to_string(),
                        competence: origin.competence.first_day(),
                        run_type: origin.run_type.as_str().to_string(),
                        run_employee_id: origin.run_employee_id,
                        amount: origin.amount,
                    })
                    .collect(),
                payments: row
                    .payments
                    .iter()
                    .map(|payment| PaymentData {
                        id: payment.id,
                        amount: payment.amount,
                        paid: payment.paid,
                        due_on: payment.due_on,
                        reference_month: payment.reference_month,
                    })
                    .collect(),
                difference: row.difference,
                action: row.decision.action.as_str().to_string(),
                blocked_reason: row.decision.reason.map(str::to_string),
                payment_kind: match row.payment_kind {
                    PaymentKind::Salary => "salary",
                    PaymentKind::ThirteenthSalary => "thirteenth_salary",
                    PaymentKind::Other => "other",
                }
                .to_string(),
                deadline: row.deadline,
                unmatched_payroll_titles: row
                    .unmatched_titles
                    .iter()
                    .map(|title| UnmatchedTitleData {
                        id: title.id,
                        total: title.total,
                        due_on: title.due_on,
                    })
                    .collect(),
            })
            .collect(),
    }))
}
