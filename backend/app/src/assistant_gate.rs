use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use shared_kernel::http::error_response;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::assistant_operations::{Class, Operation, Parameters, Requirement};

pub const CONFIRMATION_REGISTER: &str = "auth_assistant_confirmation_register";
const PARTNERS_TITLES: &str = "partners_titles";

const PURGE_MESSAGE: &str =
    "O assistente não apaga nada de forma definitiva. Para excluir de vez, faça pelo sistema.";
const OTHER_CONNECTION_MESSAGE: &str =
    "O assistente só pode encerrar a própria conexão. Para encerrar outras, faça pelo sistema.";
const ENABLE_MESSAGE: &str = "O assistente não pode ativar o assistente da empresa.";
const GRANT_MESSAGE: &str =
    "O assistente não torna ninguém dono nem dá permissão para gerenciar membros.";
const SALARY_MESSAGE: &str = "Salário de funcionário não pode ser lançado nem alterado pelo assistente. Use a tela Funcionários.";
const EMPLOYEE_DATA_MESSAGE: &str = "Dados de funcionários, ponto e folha de pagamento ficam fora do assistente: ele não lê nem altera. Use as telas do sistema.";
const EMPLOYEE_DATA_PREFIXES: [&str; 4] = [
    "staff_",
    "payroll_",
    "finance_employee_payment_",
    "finance_repeating_salary_lines_",
];
const WITHOUT_EMPLOYEE_DATA: [&str; 2] =
    ["payroll_charge_profile_list", "payroll_cost_center_list"];
const BODY_MESSAGE: &str = "Esta operação não recebe corpo.";
const PREVIEW_MESSAGE: &str = "Gere a prévia da nota antes de emitir.";
const PRODUCTION_MESSAGE: &str =
    "O ambiente de produção só pode ser ativado na tela Perfil fiscal, pelo próprio usuário.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Read,
    PartnersTitles,
    Full,
}

impl Scope {
    pub fn of(scope: &str) -> Self {
        if auth::assistant_scope_follows_the_member(scope) {
            Self::Full
        } else if scope == PARTNERS_TITLES {
            Self::PartnersTitles
        } else {
            Self::Read
        }
    }

    pub fn follows_the_member(self) -> bool {
        self == Self::Full
    }

    fn reaches(self, class: Class) -> bool {
        match class {
            Class::Read | Class::Internal => true,
            Class::WritePt => self != Self::Read,
            Class::FullRead | Class::Write | Class::WriteS => self == Self::Full,
            Class::Purge | Class::Closed => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Closed,
    Purge,
    OtherConnection,
    EnablesTheAssistant,
    GrantsOwnerOrMembers,
    BodyNotTaken,
    EmployeeSalary,
    EmployeeData,
    PreviewRequired,
    SwitchesToProduction,
    NotAllowed,
    TooManyItems,
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let forbidden = |message| error_response(StatusCode::FORBIDDEN, "forbidden", message);
        match self {
            Self::Closed | Self::NotAllowed => UseCaseError::Forbidden("assistant").into_response(),
            Self::Purge => forbidden(PURGE_MESSAGE),
            Self::OtherConnection => forbidden(OTHER_CONNECTION_MESSAGE),
            Self::EnablesTheAssistant => forbidden(ENABLE_MESSAGE),
            Self::GrantsOwnerOrMembers => forbidden(GRANT_MESSAGE),
            Self::EmployeeSalary => forbidden(SALARY_MESSAGE),
            Self::EmployeeData => forbidden(EMPLOYEE_DATA_MESSAGE),
            Self::PreviewRequired => forbidden(PREVIEW_MESSAGE),
            Self::SwitchesToProduction => forbidden(PRODUCTION_MESSAGE),
            Self::TooManyItems => error_response(
                StatusCode::TOO_MANY_REQUESTS,
                "too_many_requests",
                crate::middleware::ASSISTANT_TOO_MANY,
            ),
            Self::BodyNotTaken => UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "body",
                message: BODY_MESSAGE.to_string(),
            })
            .into_response(),
        }
    }
}

pub fn is_write(class: Class) -> bool {
    matches!(class, Class::WritePt | Class::Write | Class::WriteS)
}

pub fn admits(scope: Scope, operation: Option<&Operation>) -> Result<(), Refusal> {
    match operation {
        Some(operation) if operation.class == Class::Purge => Err(Refusal::Purge),
        Some(operation) if is_employee_data(&operation.id) => Err(Refusal::EmployeeData),
        Some(operation) if scope.reaches(operation.class) => Ok(()),
        _ => Err(Refusal::Closed),
    }
}

/// Employees' data, the time clock and the payroll stay out of the assistant in every scope
/// (AC-8c), whatever the operation's class. The company's charge profiles and cost centers name
/// no employee.
pub fn is_employee_data(operation_id: &str) -> bool {
    EMPLOYEE_DATA_PREFIXES
        .iter()
        .any(|prefix| operation_id.starts_with(prefix))
        && !WITHOUT_EMPLOYEE_DATA.contains(&operation_id)
}

pub fn check_member(actor: &Actor, operation: &Operation) -> Result<(), Refusal> {
    let allowed = match &operation.requires {
        Requirement::Nothing => true,
        Requirement::Permission(permission) => actor.has(permission),
        Requirement::Owner => actor.is_owner(),
    };
    if allowed {
        Ok(())
    } else {
        Err(Refusal::NotAllowed)
    }
}

pub fn check_write(
    scope: Scope,
    connection_id: Uuid,
    operation: &Operation,
    parameters: &Parameters,
    body: &Value,
) -> Result<(), Refusal> {
    admits(scope, Some(operation))?;
    if !is_write(operation.class) || parameters.values().any(|value| value.contains('%')) {
        return Err(Refusal::Closed);
    }
    if !operation.takes_body && !body.is_null() {
        return Err(Refusal::BodyNotTaken);
    }
    match operation.id.as_str() {
        "auth_assistant_connection_remove" => {
            let own = parameters
                .get("id")
                .and_then(|id| Uuid::parse_str(id).ok())
                .is_some_and(|id| id == connection_id);
            if !own {
                return Err(Refusal::OtherConnection);
            }
        }
        "party_company_update_assistant" if body.get("enabled") != Some(&Value::Bool(false)) => {
            return Err(Refusal::EnablesTheAssistant);
        }
        "party_member_register" | "party_member_update"
            if grants_owner(body) || grants_members(body) =>
        {
            return Err(Refusal::GrantsOwnerOrMembers);
        }
        "auth_integration_key_register" | "auth_integration_key_update" if grants_members(body) => {
            return Err(Refusal::GrantsOwnerOrMembers);
        }
        "staff_employee_register" | "staff_employee_update" if carries_salary(body) => {
            return Err(Refusal::EmployeeSalary);
        }
        "fiscal_invoice_issue" | "fiscal_invoice_retry" if !previewed(body) => {
            return Err(Refusal::PreviewRequired);
        }
        "fiscal_profile_set_environment"
            if body.get("environment").and_then(Value::as_str) != Some("homologation") =>
        {
            return Err(Refusal::SwitchesToProduction);
        }
        _ => {}
    }
    Ok(())
}

/// A body that names a salary field, even with `null` (ADR 0015, Erratum 3).
fn carries_salary(body: &Value) -> bool {
    ["salary", "pay_day", "salary_category_id"]
        .iter()
        .any(|field| body.get(field).is_some())
}

/// The employee a staff write targets, for the operations the salary gate checks against the
/// employee's terms (update, terminate, remove). `Ok(None)` for any other operation; a target
/// whose id cannot be read is refused (fail closed).
pub fn employee_of_salary_target(
    operation: &Operation,
    parameters: &Parameters,
) -> Result<Option<Uuid>, Refusal> {
    if !matches!(
        operation.id.as_str(),
        "staff_employee_update" | "staff_employee_terminate" | "staff_employee_remove"
    ) {
        return Ok(None);
    }
    parameters
        .get("id")
        .and_then(|id| Uuid::parse_str(id).ok())
        .map(Some)
        .ok_or(Refusal::EmployeeSalary)
}

fn previewed(body: &Value) -> bool {
    body.get("document_sha256")
        .and_then(Value::as_str)
        .is_some_and(|hash| {
            hash.len() == 64
                && hash
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
}

fn grants_owner(body: &Value) -> bool {
    match body.get("role") {
        None | Some(Value::Null) => false,
        Some(Value::String(role)) => role != "restricted",
        Some(_) => true,
    }
}

fn grants_members(body: &Value) -> bool {
    match body.get("permissions") {
        Some(Value::Array(permissions)) => permissions.iter().any(|permission| {
            permission.as_str().is_none_or(|permission| {
                permission
                    .trim()
                    .to_ascii_lowercase()
                    .starts_with("member:")
            })
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::assistant_operations::Delete;

    fn operation(id: &str, class: Class, takes_body: bool) -> Operation {
        Operation {
            id: id.to_string(),
            class,
            delete: Delete::None,
            takes_body,
            requires: Requirement::Nothing,
        }
    }

    fn write(id: &str, body: &Value) -> Result<(), Refusal> {
        check_write(
            Scope::Full,
            Uuid::now_v7(),
            &operation(id, Class::WriteS, true),
            &Parameters::new(),
            body,
        )
    }

    #[test]
    fn a_member_registers_only_what_they_may_do_and_an_owner_everything() {
        let company = Uuid::now_v7();
        let member = Actor::user(
            None,
            Uuid::now_v7(),
            company,
            false,
            ["partner:create".to_string()].into(),
        );
        let owner = Actor::user(None, Uuid::now_v7(), company, true, Default::default());
        let needs = |requires| Operation {
            requires,
            ..operation("x", Class::Write, true)
        };
        let create = needs(Requirement::Permission("partner:create".to_string()));
        let update = needs(Requirement::Permission("partner:update".to_string()));
        let owner_only = needs(Requirement::Owner);

        assert!(check_member(&member, &create).is_ok());
        assert_eq!(check_member(&member, &update), Err(Refusal::NotAllowed));
        assert_eq!(check_member(&member, &owner_only), Err(Refusal::NotAllowed));
        assert!(check_member(&member, &needs(Requirement::Nothing)).is_ok());
        for operation in [&create, &update, &owner_only] {
            assert!(check_member(&owner, operation).is_ok());
        }
    }

    #[test]
    fn the_scope_follows_the_connection_and_an_unknown_one_reads_only() {
        assert_eq!(Scope::of("full"), Scope::Full);
        assert_eq!(Scope::of("partners_titles"), Scope::PartnersTitles);
        assert_eq!(Scope::of("read"), Scope::Read);
        assert_eq!(Scope::of("anything"), Scope::Read);
    }

    #[test]
    fn each_class_is_reached_only_by_its_scopes() {
        let all = [Scope::Read, Scope::PartnersTitles, Scope::Full];
        let cases = [
            (Class::Read, &all[..]),
            (Class::Internal, &all[..]),
            (Class::WritePt, &[Scope::PartnersTitles, Scope::Full][..]),
            (Class::FullRead, &[Scope::Full][..]),
            (Class::Write, &[Scope::Full][..]),
            (Class::WriteS, &[Scope::Full][..]),
            (Class::Purge, &[][..]),
            (Class::Closed, &[][..]),
        ];
        for (class, reached) in cases {
            for scope in all {
                assert_eq!(
                    admits(scope, Some(&operation("x", class, false))).is_ok(),
                    reached.contains(&scope),
                    "{class:?} {scope:?}"
                );
            }
        }
        assert_eq!(admits(Scope::Full, None), Err(Refusal::Closed));
        assert_eq!(
            admits(Scope::Full, Some(&operation("x", Class::Purge, false))),
            Err(Refusal::Purge)
        );
    }

    #[test]
    fn employees_the_time_clock_and_the_payroll_are_refused_in_every_scope_whatever_the_class() {
        let ids = [
            "staff_employee_list",
            "staff_employee_get",
            "staff_employee_register",
            "staff_time_punch_list",
            "staff_time_punch_add",
            "staff_time_sheet_get",
            "payroll_run_record",
            "payroll_charges_get",
            "finance_employee_payment_list",
            "finance_employee_payment_register",
            "finance_repeating_salary_lines_get",
            "finance_repeating_salary_lines_set",
        ];
        let classes = [
            Class::Read,
            Class::FullRead,
            Class::Write,
            Class::WriteS,
            Class::Closed,
        ];
        for scope in [Scope::Read, Scope::PartnersTitles, Scope::Full] {
            for id in ids {
                for class in classes {
                    assert_eq!(
                        admits(scope, Some(&operation(id, class, true))),
                        Err(Refusal::EmployeeData),
                        "{scope:?} {id} {class:?}"
                    );
                }
            }
            assert_eq!(
                admits(
                    scope,
                    Some(&operation("party_user_register", Class::Closed, true))
                ),
                Err(Refusal::Closed)
            );
            assert_eq!(
                admits(
                    scope,
                    Some(&operation("staff_employee_purge", Class::Purge, false))
                ),
                Err(Refusal::Purge)
            );
            for id in WITHOUT_EMPLOYEE_DATA {
                assert_eq!(
                    admits(scope, Some(&operation(id, Class::Read, false))),
                    Ok(())
                );
            }
        }
        assert_eq!(
            Refusal::EmployeeData.into_response().status(),
            StatusCode::FORBIDDEN
        );
    }

    #[test]
    fn only_a_write_goes_into_a_confirmation_and_a_body_only_where_the_operation_takes_one() {
        let connection = Uuid::now_v7();
        let none = Parameters::new();
        for class in [Class::Read, Class::Internal, Class::FullRead] {
            assert_eq!(
                check_write(
                    Scope::Full,
                    connection,
                    &operation("x", class, true),
                    &none,
                    &Value::Null
                ),
                Err(Refusal::Closed),
                "{class:?}"
            );
        }
        let without_body = operation("x", Class::Write, false);
        assert_eq!(
            check_write(Scope::Full, connection, &without_body, &none, &json!({})),
            Err(Refusal::BodyNotTaken)
        );
        assert!(check_write(Scope::Full, connection, &without_body, &none, &Value::Null).is_ok());
        assert_eq!(
            check_write(
                Scope::PartnersTitles,
                connection,
                &operation("x", Class::Write, true),
                &none,
                &json!({})
            ),
            Err(Refusal::Closed)
        );
    }

    #[test]
    fn a_write_s_path_parameter_is_never_percent_encoded() {
        let id = Uuid::now_v7().to_string();
        let update = operation("party_partner_update", Class::WritePt, true);
        let with = |id: String| Parameters::from([("id".to_string(), id)]);

        assert!(
            check_write(
                Scope::PartnersTitles,
                Uuid::now_v7(),
                &update,
                &with(id.clone()),
                &json!({})
            )
            .is_ok()
        );
        assert_eq!(
            check_write(
                Scope::PartnersTitles,
                Uuid::now_v7(),
                &update,
                &with(id.replace('-', "%2D")),
                &json!({})
            ),
            Err(Refusal::Closed)
        );
    }

    #[test]
    fn the_assistant_ends_only_its_own_connection() {
        let own = Uuid::now_v7();
        let remove = operation("auth_assistant_connection_remove", Class::WriteS, false);
        let with = |id: String| Parameters::from([("id".to_string(), id)]);

        assert!(
            check_write(
                Scope::Full,
                own,
                &remove,
                &with(own.to_string()),
                &Value::Null
            )
            .is_ok()
        );
        assert!(
            check_write(
                Scope::Full,
                own,
                &remove,
                &with(own.to_string().to_uppercase()),
                &Value::Null
            )
            .is_ok()
        );
        for id in [Uuid::now_v7().to_string(), "x".to_string(), String::new()] {
            assert_eq!(
                check_write(Scope::Full, own, &remove, &with(id.clone()), &Value::Null),
                Err(Refusal::OtherConnection),
                "{id}"
            );
        }
        assert_eq!(
            check_write(Scope::Full, own, &remove, &Parameters::new(), &Value::Null),
            Err(Refusal::OtherConnection)
        );
    }

    #[test]
    fn the_assistant_disables_the_company_s_assistant_but_never_enables_it() {
        let update = "party_company_update_assistant";
        assert!(write(update, &json!({ "enabled": false })).is_ok());
        for body in [
            json!({ "enabled": true }),
            json!({ "enabled": "false" }),
            json!({}),
            Value::Null,
        ] {
            assert_eq!(
                write(update, &body),
                Err(Refusal::EnablesTheAssistant),
                "{body}"
            );
        }
    }

    #[test]
    fn the_assistant_issues_or_retries_a_note_only_with_its_preview_s_hash() {
        let hash = "0123456789abcdef".repeat(4);
        for id in ["fiscal_invoice_issue", "fiscal_invoice_retry"] {
            assert!(
                write(
                    id,
                    &json!({ "sale_id": Uuid::now_v7(), "document_sha256": hash })
                )
                .is_ok(),
                "{id}"
            );
            for body in [
                Value::Null,
                json!({}),
                json!({ "sale_id": Uuid::now_v7() }),
                json!({ "document_sha256": null }),
                json!({ "document_sha256": 7 }),
                json!({ "document_sha256": hash.to_uppercase() }),
                json!({ "document_sha256": &hash[1..] }),
                json!({ "document_sha256": format!("{hash}0") }),
                json!({ "document_sha256": hash.replace('a', "g") }),
            ] {
                assert_eq!(
                    write(id, &body),
                    Err(Refusal::PreviewRequired),
                    "{id} {body}"
                );
            }
        }
        assert!(write("fiscal_invoice_cancel", &json!({ "reason": "x" })).is_ok());
    }

    #[test]
    fn the_assistant_never_switches_the_fiscal_environment_to_production() {
        let id = "fiscal_profile_set_environment";
        assert!(write(id, &json!({ "environment": "homologation" })).is_ok());
        for body in [
            json!({ "environment": "production" }),
            json!({ "environment": "Homologation" }),
            json!({ "environment": " homologation" }),
            json!({ "environment": null }),
            json!({}),
            Value::Null,
        ] {
            assert_eq!(
                write(id, &body),
                Err(Refusal::SwitchesToProduction),
                "{body}"
            );
        }
    }

    #[test]
    fn the_assistant_never_makes_an_owner_nor_grants_member_management() {
        for id in ["party_member_register", "party_member_update"] {
            for body in [
                json!({ "contact": "a@b.c", "role": "owner" }),
                json!({ "role": "Owner" }),
                json!({ "role": 1 }),
                json!({ "role": "restricted", "permissions": ["member:read"] }),
                json!({ "permissions": ["partner:read", " Member:Create "] }),
                json!({ "permissions": [7] }),
            ] {
                assert_eq!(
                    write(id, &body),
                    Err(Refusal::GrantsOwnerOrMembers),
                    "{id} {body}"
                );
            }
            for body in [
                json!({ "contact": "a@b.c", "role": "restricted", "permissions": ["partner:read", "integration_key:create"] }),
                json!({ "role": null, "permissions": null }),
                json!({ "permissions": ["members_report:read"] }),
            ] {
                assert!(write(id, &body).is_ok(), "{id} {body}");
            }
        }
        for id in [
            "auth_integration_key_register",
            "auth_integration_key_update",
        ] {
            assert_eq!(
                write(
                    id,
                    &json!({ "name": "k", "permissions": ["member:update"] })
                ),
                Err(Refusal::GrantsOwnerOrMembers)
            );
            assert!(write(id, &json!({ "name": "k", "permissions": ["ticket:read"] })).is_ok());
        }
    }

    #[test]
    fn a_full_write_of_an_employee_or_a_punch_is_refused_salary_or_not() {
        for id in [
            "staff_employee_register",
            "staff_employee_update",
            "staff_employee_terminate",
            "staff_time_punch_add",
            "staff_time_sheet_close",
        ] {
            for body in [
                json!({ "salary": 300000 }),
                json!({ "job_title": "Operador" }),
            ] {
                assert_eq!(write(id, &body), Err(Refusal::EmployeeData), "{id} {body}");
            }
        }
    }

    #[test]
    fn the_salary_gate_looks_up_the_employee_of_update_terminate_and_remove() {
        let id = Uuid::now_v7();
        let parameters = Parameters::from([("id".to_string(), id.to_string())]);
        for operation_id in [
            "staff_employee_update",
            "staff_employee_terminate",
            "staff_employee_remove",
        ] {
            let operation = operation(operation_id, Class::Write, true);
            assert_eq!(
                employee_of_salary_target(&operation, &parameters),
                Ok(Some(id))
            );
            assert_eq!(
                employee_of_salary_target(&operation, &Parameters::new()),
                Err(Refusal::EmployeeSalary)
            );
        }
        let register = operation("staff_employee_register", Class::Write, true);
        assert_eq!(employee_of_salary_target(&register, &parameters), Ok(None));
    }
}
