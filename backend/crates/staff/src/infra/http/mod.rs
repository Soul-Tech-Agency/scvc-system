mod absence;
mod employee;
mod error;
mod salary;
mod time_clock;
mod time_punch;
mod time_sheet;
mod work_schedule;

use std::sync::Arc;

use axum::Router;
use axum::routing::{delete, get, post, put};
use serde::{Deserialize, Deserializer};
use sqlx::PgPool;
use utoipa::openapi::{Ref, RefOr};
use utoipa::{Modify, OpenApi};

use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::ports::cost_center_directory::CostCenterDirectory;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::ports::time_clock_limits::TimeClockLimits;
use crate::application::repositories::traits::absence_repository::AbsenceRepository;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::salary_ledger_repository::SalaryLedgerRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::application::repositories::traits::work_schedule_repository::WorkScheduleRepository;
use crate::application::usecases::absence::register::RegisterAbsenceUseCase;
use crate::application::usecases::absence::remove::RemoveAbsenceUseCase;
use crate::application::usecases::employee::SalaryPorts;
use crate::application::usecases::employee::change_kind::ChangeEmployeeKindUseCase;
use crate::application::usecases::employee::get::GetEmployeeUseCase;
use crate::application::usecases::employee::get_own::GetOwnEmployeeUseCase;
use crate::application::usecases::employee::list::ListEmployeesUseCase;
use crate::application::usecases::employee::purge::PurgeEmployeeUseCase;
use crate::application::usecases::employee::register::RegisterEmployeeUseCase;
use crate::application::usecases::employee::remove::RemoveEmployeeUseCase;
use crate::application::usecases::employee::terminate::TerminateEmployeeUseCase;
use crate::application::usecases::employee::update::UpdateEmployeeUseCase;
use crate::application::usecases::salary::edit_amount::EditSalaryLaunchAmountUseCase;
use crate::application::usecases::salary::launches::ListSalaryLaunchesUseCase;
use crate::application::usecases::salary::preview::SalaryPreviewUseCase;
use crate::application::usecases::salary::resume::ResumeSalaryLaunchesUseCase;
use crate::application::usecases::salary::stop::StopSalaryLaunchesUseCase;
use crate::application::usecases::time_clock::get::GetTimeClockAccessUseCase;
use crate::application::usecases::time_clock::invite::InviteToTimeClockUseCase;
use crate::application::usecases::time_clock::release::ReleaseTimeClockUseCase;
use crate::application::usecases::time_clock::show_name::ShowAccountNameUseCase;
use crate::application::usecases::time_clock::{ShownAccounts, TimeClockPorts};
use crate::application::usecases::time_punch::add::AddPunchUseCase;
use crate::application::usecases::time_punch::change::ChangePunchUseCase;
use crate::application::usecases::time_punch::check_role::CheckRoleUseCase;
use crate::application::usecases::time_punch::disregard::DisregardPunchUseCase;
use crate::application::usecases::time_punch::list::ListTimePunchesUseCase;
use crate::application::usecases::time_punch::list_own::ListOwnTimePunchesUseCase;
use crate::application::usecases::time_punch::register_own::RegisterOwnPunchUseCase;
use crate::application::usecases::time_sheet::SheetSources;
use crate::application::usecases::time_sheet::close::CloseTimeSheetUseCase;
use crate::application::usecases::time_sheet::day::GetTimeSheetDayUseCase;
use crate::application::usecases::time_sheet::get::GetTimeSheetUseCase;
use crate::application::usecases::time_sheet::get_own::GetOwnTimeSheetUseCase;
use crate::application::usecases::time_sheet::notices::ListTimeSheetNoticesUseCase;
use crate::application::usecases::time_sheet::reopen::ReopenTimeSheetUseCase;
use crate::application::usecases::work_schedule::list::ListWorkSchedulesUseCase;
use crate::application::usecases::work_schedule::remove::RemoveWorkScheduleUseCase;
use crate::application::usecases::work_schedule::set::SetWorkScheduleUseCase;
use crate::infra::clock::SystemClock;
use crate::infra::database::absence_repository::PgAbsenceRepository;
use crate::infra::database::employee_repository::PgEmployeeRepository;
use crate::infra::database::salary_ledger_repository::PgSalaryLedgerRepository;
use crate::infra::database::time_clock_invitation_repository::PgTimeClockInvitationRepository;
use crate::infra::database::time_punch_repository::PgTimePunchRepository;
use crate::infra::database::time_sheet_closing_repository::PgTimeSheetClosingRepository;
use crate::infra::database::work_schedule_repository::PgWorkScheduleRepository;

struct UseCases {
    register_employee: RegisterEmployeeUseCase,
    list_employees: ListEmployeesUseCase,
    get_employee: GetEmployeeUseCase,
    get_own_employee: GetOwnEmployeeUseCase,
    update_employee: UpdateEmployeeUseCase,
    terminate_employee: TerminateEmployeeUseCase,
    change_employee_kind: ChangeEmployeeKindUseCase,
    remove_employee: RemoveEmployeeUseCase,
    purge_employee: PurgeEmployeeUseCase,
    salary_preview: SalaryPreviewUseCase,
    list_salary_launches: ListSalaryLaunchesUseCase,
    edit_salary_launch_amount: EditSalaryLaunchAmountUseCase,
    stop_salary_launches: StopSalaryLaunchesUseCase,
    resume_salary_launches: ResumeSalaryLaunchesUseCase,
    get_time_clock: GetTimeClockAccessUseCase,
    invite_to_time_clock: InviteToTimeClockUseCase,
    show_account_name: ShowAccountNameUseCase,
    release_time_clock: ReleaseTimeClockUseCase,
    register_own_punch: RegisterOwnPunchUseCase,
    add_punch: AddPunchUseCase,
    change_punch: ChangePunchUseCase,
    disregard_punch: DisregardPunchUseCase,
    check_role: CheckRoleUseCase,
    list_time_punches: ListTimePunchesUseCase,
    list_own_time_punches: ListOwnTimePunchesUseCase,
    get_time_sheet: GetTimeSheetUseCase,
    get_own_time_sheet: GetOwnTimeSheetUseCase,
    get_time_sheet_day: GetTimeSheetDayUseCase,
    list_time_sheet_notices: ListTimeSheetNoticesUseCase,
    close_time_sheet: CloseTimeSheetUseCase,
    reopen_time_sheet: ReopenTimeSheetUseCase,
    list_work_schedules: ListWorkSchedulesUseCase,
    set_work_schedule: SetWorkScheduleUseCase,
    remove_work_schedule: RemoveWorkScheduleUseCase,
    register_absence: RegisterAbsenceUseCase,
    remove_absence: RemoveAbsenceUseCase,
}

type StaffState = axum::extract::State<Arc<UseCases>>;

fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

pub fn router_with_finance(
    pool: PgPool,
    partners: Arc<dyn PartnerDirectory>,
    memberships: Arc<dyn MembershipDirectory>,
    companies: Arc<dyn CompanyDirectory>,
    finance: Arc<dyn FinanceDirectory>,
    cost_centers: Arc<dyn CostCenterDirectory>,
    time_clock_limits: Arc<dyn TimeClockLimits>,
) -> Router {
    let ledger: Arc<dyn SalaryLedgerRepository> =
        Arc::new(PgSalaryLedgerRepository::new(pool.clone()));
    let salary = SalaryPorts {
        ledger: ledger.clone(),
        finance: finance.clone(),
        clock: Arc::new(SystemClock),
    };
    let employees: Arc<dyn EmployeeRepository> = Arc::new(PgEmployeeRepository::new(pool.clone()));
    let punches: Arc<dyn TimePunchRepository> = Arc::new(PgTimePunchRepository::new(pool.clone()));
    let closings: Arc<dyn TimeSheetClosingRepository> =
        Arc::new(PgTimeSheetClosingRepository::new(pool.clone()));
    let schedules: Arc<dyn WorkScheduleRepository> =
        Arc::new(PgWorkScheduleRepository::new(pool.clone()));
    let absences: Arc<dyn AbsenceRepository> = Arc::new(PgAbsenceRepository::new(pool.clone()));
    let time_clock = TimeClockPorts {
        employees: employees.clone(),
        invitations: Arc::new(PgTimeClockInvitationRepository::new(pool)),
        partners: partners.clone(),
        memberships: memberships.clone(),
        limits: time_clock_limits.clone(),
        shown: Arc::new(ShownAccounts::default()),
        clock: Arc::new(SystemClock),
    };
    let sources = SheetSources {
        punches: punches.clone(),
        closings: closings.clone(),
        schedules: schedules.clone(),
        absences: absences.clone(),
        partners: partners.clone(),
        memberships: memberships.clone(),
        companies,
    };

    let usecases = UseCases {
        register_employee: RegisterEmployeeUseCase::new(
            employees.clone(),
            partners.clone(),
            memberships.clone(),
            salary.clone(),
        )
        .with_cost_centers(cost_centers.clone()),
        list_employees: ListEmployeesUseCase::new(
            employees.clone(),
            partners.clone(),
            memberships.clone(),
            finance.clone(),
        ),
        get_employee: GetEmployeeUseCase::new(
            employees.clone(),
            partners.clone(),
            memberships.clone(),
            finance.clone(),
        ),
        get_own_employee: GetOwnEmployeeUseCase::new(
            employees.clone(),
            partners.clone(),
            memberships.clone(),
        ),
        update_employee: UpdateEmployeeUseCase::new(
            employees.clone(),
            punches.clone(),
            partners.clone(),
            memberships.clone(),
            salary.clone(),
        )
        .with_cost_centers(cost_centers)
        .with_time_clock_limits(time_clock_limits.clone()),
        terminate_employee: TerminateEmployeeUseCase::new(
            employees.clone(),
            punches.clone(),
            partners.clone(),
            memberships.clone(),
            salary.clone(),
        ),
        change_employee_kind: ChangeEmployeeKindUseCase::new(
            employees.clone(),
            punches.clone(),
            partners.clone(),
            memberships.clone(),
            salary.clone(),
        ),
        remove_employee: RemoveEmployeeUseCase::new(
            employees.clone(),
            punches.clone(),
            partners.clone(),
            memberships.clone(),
            salary.clone(),
        )
        .with_time_clock_limits(time_clock_limits),
        purge_employee: PurgeEmployeeUseCase::new(
            employees.clone(),
            punches.clone(),
            partners,
            memberships.clone(),
            ledger.clone(),
        ),
        salary_preview: SalaryPreviewUseCase::new(
            employees.clone(),
            ledger.clone(),
            finance.clone(),
            Arc::new(SystemClock),
        ),
        list_salary_launches: ListSalaryLaunchesUseCase::new(employees.clone(), ledger, finance),
        edit_salary_launch_amount: EditSalaryLaunchAmountUseCase::new(
            employees.clone(),
            salary.clone(),
        ),
        stop_salary_launches: StopSalaryLaunchesUseCase::new(employees.clone(), salary.clone()),
        resume_salary_launches: ResumeSalaryLaunchesUseCase::new(employees.clone(), salary),
        get_time_clock: GetTimeClockAccessUseCase::new(time_clock.clone()),
        invite_to_time_clock: InviteToTimeClockUseCase::new(time_clock.clone()),
        show_account_name: ShowAccountNameUseCase::new(time_clock.clone()),
        release_time_clock: ReleaseTimeClockUseCase::new(time_clock),
        register_own_punch: RegisterOwnPunchUseCase::new(
            employees.clone(),
            punches.clone(),
            closings.clone(),
            Arc::new(SystemClock),
        ),
        add_punch: AddPunchUseCase::new(
            employees.clone(),
            punches.clone(),
            closings.clone(),
            memberships.clone(),
        ),
        change_punch: ChangePunchUseCase::new(
            employees.clone(),
            punches.clone(),
            closings.clone(),
            memberships.clone(),
        ),
        disregard_punch: DisregardPunchUseCase::new(
            employees.clone(),
            punches.clone(),
            closings.clone(),
            memberships.clone(),
        ),
        check_role: CheckRoleUseCase::new(
            employees.clone(),
            punches.clone(),
            closings.clone(),
            memberships.clone(),
        ),
        list_time_punches: ListTimePunchesUseCase::new(punches.clone(), memberships.clone()),
        list_own_time_punches: ListOwnTimePunchesUseCase::new(
            employees.clone(),
            punches,
            memberships.clone(),
        ),
        get_time_sheet: GetTimeSheetUseCase::new(employees.clone(), sources.clone()),
        get_own_time_sheet: GetOwnTimeSheetUseCase::new(employees.clone(), sources.clone()),
        get_time_sheet_day: GetTimeSheetDayUseCase::new(employees.clone(), sources.clone()),
        list_time_sheet_notices: ListTimeSheetNoticesUseCase::new(
            employees.clone(),
            sources.clone(),
        ),
        close_time_sheet: CloseTimeSheetUseCase::new(employees.clone(), sources),
        reopen_time_sheet: ReopenTimeSheetUseCase::new(
            employees.clone(),
            closings.clone(),
            memberships,
        ),
        list_work_schedules: ListWorkSchedulesUseCase::new(employees.clone(), schedules.clone()),
        set_work_schedule: SetWorkScheduleUseCase::new(
            employees.clone(),
            schedules.clone(),
            absences.clone(),
            closings.clone(),
        ),
        remove_work_schedule: RemoveWorkScheduleUseCase::new(
            employees.clone(),
            schedules.clone(),
            absences.clone(),
            closings.clone(),
        ),
        register_absence: RegisterAbsenceUseCase::new(
            employees.clone(),
            schedules.clone(),
            absences.clone(),
            closings.clone(),
        ),
        remove_absence: RemoveAbsenceUseCase::new(employees, schedules, absences, closings),
    };

    Router::new()
        .route("/employees", post(employee::register).get(employee::list))
        .route("/employees/me", get(employee::get_own))
        .route("/employees/salary-preview", get(salary::preview))
        .route("/employees/me/time-punches", get(time_punch::list_own))
        .route(
            "/employees/me/time-sheets/{month}",
            get(time_sheet::get_own),
        )
        .route(
            "/employees/{id}",
            get(employee::get)
                .patch(employee::update)
                .delete(employee::remove),
        )
        .route("/employees/{id}/purge", post(employee::purge))
        .route("/employees/{id}/terminate", post(employee::terminate))
        .route("/employees/{id}/change-kind", post(employee::change_kind))
        .route("/employees/{id}/salary-launches", get(salary::launches))
        .route(
            "/employees/{id}/salary-launches/{launch_id}/amount",
            put(salary::edit_amount),
        )
        .route("/employees/{id}/salary-launches/stop", post(salary::stop))
        .route(
            "/employees/{id}/salary-launches/resume",
            post(salary::resume),
        )
        .route("/employees/{id}/time-clock", get(time_clock::get))
        .route(
            "/employees/{id}/time-clock/invitation",
            post(time_clock::invite),
        )
        .route(
            "/employees/{id}/time-clock/account-name",
            post(time_clock::show_name),
        )
        .route(
            "/employees/{id}/time-clock/release",
            post(time_clock::release),
        )
        .route("/employees/{id}/time-punches", post(time_punch::add))
        .route("/employees/{id}/time-sheets/{month}", get(time_sheet::get))
        .route(
            "/employees/{id}/time-sheets/{month}/close",
            post(time_sheet::close),
        )
        .route(
            "/employees/{id}/time-sheets/{month}/reopen",
            post(time_sheet::reopen),
        )
        .route("/employees/{id}/work-schedules", get(work_schedule::list))
        .route(
            "/employees/{id}/work-schedules/{starts_on}",
            put(work_schedule::set).delete(work_schedule::remove),
        )
        .route("/employees/{id}/absences", post(absence::register))
        .route("/absences/{id}", delete(absence::remove))
        .route(
            "/time-punches",
            post(time_punch::register_own).get(time_punch::list),
        )
        .route(
            "/time-punches/{id}",
            axum::routing::patch(time_punch::change),
        )
        .route("/time-punches/{id}/disregard", post(time_punch::disregard))
        .route(
            "/time-punches/{id}/check-role",
            post(time_punch::check_role),
        )
        .route("/time-sheets/day", get(time_sheet::day))
        .route("/time-sheets/notices", get(time_sheet::notices))
        .with_state(Arc::new(usecases))
}

#[derive(OpenApi)]
#[openapi(
    paths(
        employee::register,
        employee::list,
        employee::get_own,
        employee::get,
        employee::update,
        employee::terminate,
        employee::change_kind,
        employee::remove,
        employee::purge,
        salary::preview,
        salary::launches,
        salary::edit_amount,
        salary::stop,
        salary::resume,
        time_clock::get,
        time_clock::invite,
        time_clock::show_name,
        time_clock::release,
        time_punch::register_own,
        time_punch::list,
        time_punch::list_own,
        time_punch::add,
        time_punch::change,
        time_punch::disregard,
        time_punch::check_role,
        time_sheet::get,
        time_sheet::get_own,
        time_sheet::day,
        time_sheet::notices,
        time_sheet::close,
        time_sheet::reopen,
        work_schedule::list,
        work_schedule::set,
        work_schedule::remove,
        absence::register,
        absence::remove,
    ),
    components(schemas(
        employee::EmploymentKindData,
        employee::EmploymentStatusData,
        employee::RegisterEmployeeBody,
        employee::UpdateEmployeeBody,
        employee::TerminateEmployeeBody,
        employee::ChangeEmployeeKindBody,
        employee::EmployeeData,
        employee::EmployeeBody,
        employee::EmployeeListBody,
        salary::SalaryDueRuleData,
        salary::SalaryLaunchStatusData,
        salary::LaunchedMonthData,
        salary::SalaryLaunchData,
        salary::SalaryLaunchListBody,
        salary::SalaryLaunchBody,
        salary::EditSalaryLaunchAmountBody,
        salary::StopSalaryLaunchesBody,
        salary::ResumeSalaryLaunchesBody,
        salary::SalaryStopsBody,
        salary::SalaryStopsData,
        salary::SalaryStopData,
        salary::PreviewMonthData,
        salary::PreviousMonthData,
        salary::SalaryPreviewData,
        salary::SalaryPreviewBody,
        time_clock::TimeClockStateData,
        time_clock::TimeClockAccessData,
        time_clock::TimeClockAccessBody,
        time_clock::InviteBody,
        time_clock::AccountNameData,
        time_clock::AccountNameBody,
        time_clock::ReleaseBody,
        time_punch::PunchRoleData,
        time_punch::PunchOriginData,
        time_punch::AdjustmentKindData,
        time_punch::RegisteredPunchData,
        time_punch::RegisteredPunchBody,
        time_punch::AddPunchBody,
        time_punch::ChangePunchBody,
        time_punch::DisregardPunchBody,
        time_punch::CheckRoleBody,
        time_punch::RoleCheckData,
        time_punch::AdjustmentData,
        time_punch::TimePunchData,
        time_punch::TimePunchBody,
        time_punch::PunchPageMeta,
        time_punch::TimePunchListBody,
        time_sheet::PunchMarkData,
        time_sheet::PairData,
        time_sheet::DisregardedPunchData,
        time_sheet::DaySituationData,
        time_sheet::SheetDayData,
        time_sheet::SheetHoursData,
        time_sheet::SituationDaysData,
        time_sheet::SheetTotalsData,
        time_sheet::ClosingData,
        time_sheet::ClosingBody,
        time_sheet::ServerMeta,
        time_sheet::TimeSheetData,
        time_sheet::TimeSheetBody,
        time_sheet::CheckReasonData,
        time_sheet::DayEmployeeData,
        time_sheet::DayToCheckData,
        time_sheet::TimeSheetDayData,
        time_sheet::TimeSheetDayBody,
        time_sheet::CloseTimeSheetBody,
        time_sheet::LongNightBody,
        time_sheet::ReopenTimeSheetBody,
        work_schedule::WorkScheduleData,
        work_schedule::WorkScheduleBody,
        work_schedule::WorkScheduleListBody,
        work_schedule::SetWorkScheduleBody,
        absence::AbsenceKindData,
        absence::AbsenceData,
        absence::AbsenceBody,
        absence::RegisterAbsenceBody,
    )),
    modifiers(&ActiveCompanyHeader),
    tags((name = "staff", description = "Employees, their time punches, the monthly time sheet, and closed months"))
)]
pub struct ApiDoc;

const COMPANY_HEADER: &str = "#/components/parameters/XCompanyId";

struct ActiveCompanyHeader;

impl Modify for ActiveCompanyHeader {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        for item in openapi.paths.paths.values_mut() {
            let operations = [
                &mut item.get,
                &mut item.post,
                &mut item.put,
                &mut item.patch,
                &mut item.delete,
            ];
            for operation in operations.into_iter().flatten() {
                operation
                    .parameters
                    .get_or_insert_with(Vec::new)
                    .insert(0, RefOr::Ref(Ref::new(COMPANY_HEADER)));
            }
        }
    }
}

#[cfg(test)]
mod punch_retry_tests;

#[cfg(test)]
mod tests;
