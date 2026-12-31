use std::collections::BTreeSet;

use crate::error::DomainError;

const ACTIONS: [&str; 11] = [
    "create",
    "read",
    "update",
    "delete",
    "use",
    "watch",
    "post",
    "reconcile",
    "manage",
    "issue",
    "negotiate",
];

/// Permissions only an owner may grant to a member (ADR 0025 D1.2, ADR 0042 D8.1, ADR 0049 D5,
/// ADR 0045 R4.3 Q-32, the accountant's guides, FOL F13, undoing a linked ticket, BAL-P2, and the
/// fiscal ones, `accountant-tax-rules` AC-7 and AC-8, with the changes to the withheld taxes).
/// Integration keys never carry them. Removing one stays open to whoever may update the member,
/// since it narrows access.
pub const OWNER_GRANTED_PERMISSIONS: &[&str] = &[
    "shared_account:use",
    "shareholder_account:read",
    "shareholder_account:post",
    "manual_ticket:create",
    "manual_ticket:manage",
    "linked_ticket:manage",
    "bank_statement:create",
    "bank_statement:reconcile",
    "payroll_guide:manage",
    "tax_rule:create",
    "tax_rule:update",
    "tax_rule:delete",
    "fiscal_profile:read",
    "product_tax:update",
    "tax_profile:create",
    "tax_profile:update",
    "tax_profile:delete",
    "partner_tax_profile:update",
    "withholding_tax:create",
    "withholding_tax:update",
    "withholding_tax:delete",
];

const NO_CAMERAS: &str = "Chaves de integração não acessam câmeras nem gravações.";
const NO_PRINTABLE_FORMS: &str =
    "Chaves de integração não acessam modelos nem documentos para impressão.";

/// Permission prefixes an integration key never holds, each with the text that refuses it (ADR
/// 0033 D8.1, ADR 0049 D5, ADR 0045 R2.9 F9, B11): cameras and their recordings, the manual
/// ticket, undoing a linked ticket, and the bank statements are reached only by members.
pub const KEY_FORBIDDEN_PERMISSION_PREFIXES: &[(&str, &str)] = &[
    ("camera:", NO_CAMERAS),
    ("camera_recording:", NO_CAMERAS),
    (
        "manual_ticket:",
        "Chaves de integração não criam ticket manual.",
    ),
    (
        "linked_ticket:",
        "Chaves de integração não desfazem ticket ligado a nota, contrato ou conta.",
    ),
    ("printable_form:", NO_PRINTABLE_FORMS),
    ("printable_form_template:", NO_PRINTABLE_FORMS),
    (
        "bank_statement:",
        "Chaves de integração não enviam nem conciliam extratos.",
    ),
    (
        "input_receipt:",
        "Chaves de integração não registram recebimento de insumos.",
    ),
];

/// The refusal text of the first key-forbidden prefix the permission starts with.
pub fn key_forbidden_message(permission: &str) -> Option<&'static str> {
    KEY_FORBIDDEN_PERMISSION_PREFIXES
        .iter()
        .find(|(prefix, _)| permission.starts_with(prefix))
        .map(|(_, message)| *message)
}

/// What each permission brings besides itself. `effective_codes` goes over what was granted once,
/// never over its own answer: twice, the bills without the pay, once open, would bring it (#158).
pub const IMPLIED_PERMISSIONS: &[(&str, &[&str])] = &[
    ("camera:watch", &["camera:read"]),
    ("movement:create", &["stock_entry_exit:create"]),
    ("title:read", &["title_without_salary:read", "salary:read"]),
    ("title_without_salary:read", &["title:read"]),
    ("employee_payment:read", &["salary:read"]),
    ("payroll:read", &["salary:read"]),
];

/// Where each person's pay shows to who doesn't see the bills, since `Actor::hides_pay` hides it
/// only from who does (#158): the entries, the settlements, the history, and the changes that
/// answer the saved bill, entry, settlement or employee payment. Changing a settlement only
/// refuses.
pub(crate) const PAY_BESIDE_THE_BILLS: [&str; 9] = [
    "transaction:read",
    "transaction:update",
    "transaction:delete",
    "settlement:read",
    "settlement:delete",
    "title:update",
    "title:delete",
    "change_record:read",
    "employee_payment:delete",
];

/// Those of `PAY_BESIDE_THE_BILLS` that list everybody's pay, and not one record at a time.
pub(crate) const PAY_LISTS: [&str; 3] =
    ["transaction:read", "settlement:read", "change_record:read"];

pub const PAYROLL_READ: &str = "payroll:read";
pub const PAYROLL_SUMMARY_READ: &str = "payroll_summary:read";

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Permission(String);

impl Permission {
    pub fn new(value: &str, catalog: &[&str]) -> Result<Self, DomainError> {
        if !has_valid_format(value) {
            return Err(invalid("Permissão inválida."));
        }

        if !catalog.contains(&value) {
            return Err(invalid("Permissão desconhecida."));
        }

        Ok(Self(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub fn effective_permissions(granted: &[Permission]) -> Vec<Permission> {
    let codes: Vec<&str> = granted.iter().map(Permission::as_str).collect();
    effective_codes(&codes, IMPLIED_PERMISSIONS)
        .into_iter()
        .map(Permission)
        .collect()
}

/// What was granted and what it brings. The bills without the pay open when the lists leave the
/// pay out (#158, slices 2 to 4). Until then, who ends with `title_without_salary:read` and without
/// `salary:read` ends without `title:read` and `PAY_BESIDE_THE_BILLS`, the granted ones too.
pub fn effective_codes<S: AsRef<str>>(
    granted: &[S],
    implications: &[(&str, &[&str])],
) -> BTreeSet<String> {
    let mut effective: BTreeSet<String> = granted
        .iter()
        .map(|code| code.as_ref().to_string())
        .collect();
    for code in granted {
        for (implier, implied) in implications {
            if *implier == code.as_ref() {
                effective.extend(implied.iter().map(|value| value.to_string()));
            }
        }
    }
    if effective.contains("title_without_salary:read") && !effective.contains("salary:read") {
        effective
            .retain(|code| code != "title:read" && !PAY_BESIDE_THE_BILLS.contains(&code.as_str()));
    }
    effective
}

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "permission",
        message: message.to_string(),
    }
}

fn has_valid_format(value: &str) -> bool {
    let Some((resource, action)) = value.split_once(':') else {
        return false;
    };

    let mut characters = resource.chars();
    let starts_with_letter = characters
        .next()
        .is_some_and(|character| character.is_ascii_lowercase());

    starts_with_letter
        && characters.all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
        })
        && ACTIONS.contains(&action)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &[&str] = &["partner:create", "partner:read", "participant_alias:update"];

    fn assert_invalid(value: &str, message: &str) {
        match Permission::new(value, CATALOG) {
            Err(DomainError::Invalid {
                field: "permission",
                message: actual,
            }) => assert_eq!(actual, message, "{value}"),
            other => panic!("{value} should be invalid, got {other:?}"),
        }
    }

    #[test]
    fn the_payroll_permission_has_the_catalog_format() {
        assert_eq!(PAYROLL_READ, "payroll:read");
        assert_eq!(
            Permission::new(PAYROLL_READ, &[PAYROLL_READ])
                .unwrap()
                .as_str(),
            "payroll:read"
        );
    }

    #[test]
    fn the_payroll_summary_permission_has_the_catalog_format() {
        assert_eq!(PAYROLL_SUMMARY_READ, "payroll_summary:read");
        assert_eq!(
            Permission::new(PAYROLL_SUMMARY_READ, &[PAYROLL_SUMMARY_READ])
                .unwrap()
                .as_str(),
            "payroll_summary:read"
        );
    }

    #[test]
    fn accepts_a_permission_in_the_catalog() {
        assert_eq!(
            Permission::new("partner:create", CATALOG).unwrap().as_str(),
            "partner:create"
        );
        assert_eq!(
            Permission::new("participant_alias:update", CATALOG)
                .unwrap()
                .as_str(),
            "participant_alias:update"
        );
    }

    #[test]
    fn rejects_a_well_formed_permission_outside_the_catalog() {
        assert_invalid("partner:delete", "Permissão desconhecida.");
    }

    #[test]
    fn rejects_an_unknown_action() {
        assert_invalid("partner:purge", "Permissão inválida.");
    }

    #[test]
    fn rejects_a_value_without_action() {
        assert_invalid("partner", "Permissão inválida.");
        assert_invalid("partner:", "Permissão inválida.");
    }

    #[test]
    fn rejects_a_resource_that_is_not_snake_case() {
        assert_invalid("Partner:read", "Permissão inválida.");
        assert_invalid("participant-alias:read", "Permissão inválida.");
        assert_invalid(":read", "Permissão inválida.");
        assert_invalid("1partner:read", "Permissão inválida.");
    }

    #[test]
    fn rejects_extra_parts() {
        assert_invalid("partner:read:all", "Permissão inválida.");
    }

    #[test]
    fn rejects_an_action_in_another_case_or_with_spaces() {
        assert_invalid("partner:Read", "Permissão inválida.");
        assert_invalid("partner:read ", "Permissão inválida.");
        assert_invalid(" partner:read", "Permissão inválida.");
    }

    #[test]
    fn accepts_each_of_the_four_actions() {
        let catalog = [
            "partner:create",
            "partner:read",
            "partner:update",
            "partner:delete",
        ];

        for permission in catalog {
            assert_eq!(
                Permission::new(permission, &catalog).unwrap().as_str(),
                permission
            );
        }
    }

    #[test]
    fn accepts_the_use_action_of_the_shared_account_permission() {
        let catalog = ["shared_account:use"];

        assert_eq!(
            Permission::new("shared_account:use", &catalog)
                .unwrap()
                .as_str(),
            "shared_account:use"
        );
        assert_invalid("partner:Use", "Permissão inválida.");
    }

    #[test]
    fn accepts_the_watch_action_of_the_camera_permission() {
        let catalog = ["camera:watch"];

        assert_eq!(
            Permission::new("camera:watch", &catalog).unwrap().as_str(),
            "camera:watch"
        );
        assert_invalid("partner:Watch", "Permissão inválida.");
    }

    #[test]
    fn accepts_the_post_action_of_the_shareholder_account() {
        let catalog = ["shareholder_account:post"];

        assert_eq!(
            Permission::new("shareholder_account:post", &catalog)
                .unwrap()
                .as_str(),
            "shareholder_account:post"
        );
        assert_invalid("shareholder_account:post", "Permissão desconhecida.");
    }

    #[test]
    fn accepts_the_manage_and_issue_actions_of_the_printable_forms_only_from_the_catalog() {
        let catalog = ["printable_form_template:manage", "printable_form:issue"];

        for value in catalog {
            assert_eq!(Permission::new(value, &catalog).unwrap().as_str(), value);
        }
        assert_invalid("printable_form:issue", "Permissão desconhecida.");
        assert_invalid("printable_form:Issue", "Permissão inválida.");
    }

    #[test]
    fn accepts_the_negotiate_action_only_from_the_catalog() {
        let catalog = ["price:negotiate"];

        assert_eq!(
            Permission::new("price:negotiate", &catalog)
                .unwrap()
                .as_str(),
            "price:negotiate"
        );
        assert_invalid("price:negotiate", "Permissão desconhecida.");
        assert_invalid("price:Negotiate", "Permissão inválida.");
    }

    #[test]
    fn negotiating_a_price_is_given_by_who_holds_it_and_comes_from_no_other_permission() {
        assert!(!OWNER_GRANTED_PERMISSIONS.contains(&"price:negotiate"));
        assert_eq!(key_forbidden_message("price:negotiate"), None);
        for (implier, implied) in IMPLIED_PERMISSIONS {
            assert!(!implied.contains(&"price:negotiate"), "{implier}");
        }
    }

    #[test]
    fn the_watch_action_is_only_valid_for_what_the_catalog_lists() {
        assert_invalid("camera:watch", "Permissão desconhecida.");
        assert_invalid("camera: watch", "Permissão inválida.");
        assert_invalid("Camera:watch", "Permissão inválida.");
        assert_invalid("camera:WATCH", "Permissão inválida.");
        assert_invalid(" camera:watch", "Permissão inválida.");
    }

    #[test]
    fn a_permission_that_is_not_in_canonical_form_never_starts_with_a_forbidden_prefix() {
        for value in ["Camera:read", " camera:read", "CAMERA:read", "camera :read"] {
            assert!(Permission::new(value, &[value]).is_err(), "{value}");
        }
        let accepted = Permission::new("cameraman:read", &["cameraman:read"]).unwrap();
        assert_eq!(key_forbidden_message(accepted.as_str()), None);
    }

    #[test]
    fn only_an_owner_grants_the_shareholder_account() {
        assert!(OWNER_GRANTED_PERMISSIONS.contains(&"shareholder_account:read"));
        assert!(OWNER_GRANTED_PERMISSIONS.contains(&"shareholder_account:post"));
    }

    #[test]
    fn only_an_owner_grants_the_manual_ticket() {
        for permission in ["manual_ticket:create", "manual_ticket:manage"] {
            assert!(
                OWNER_GRANTED_PERMISSIONS.contains(&permission),
                "{permission}"
            );
            assert!(key_forbidden_message(permission).is_some(), "{permission}");
        }
    }

    #[test]
    fn only_an_owner_grants_undoing_a_linked_ticket_and_no_other_permission_carries_it() {
        assert!(OWNER_GRANTED_PERMISSIONS.contains(&"linked_ticket:manage"));
        assert_eq!(
            key_forbidden_message("linked_ticket:manage"),
            Some("Chaves de integração não desfazem ticket ligado a nota, contrato ou conta.")
        );
        for (implier, implied) in IMPLIED_PERMISSIONS {
            assert!(!implied.contains(&"linked_ticket:manage"), "{implier}");
        }
    }

    #[test]
    fn only_an_owner_grants_the_bank_statement_permissions() {
        assert!(OWNER_GRANTED_PERMISSIONS.contains(&"bank_statement:create"));
        assert!(OWNER_GRANTED_PERMISSIONS.contains(&"bank_statement:reconcile"));
    }

    #[test]
    fn only_an_owner_grants_the_fiscal_changes_and_the_fiscal_profile() {
        for permission in [
            "tax_rule:create",
            "tax_rule:update",
            "tax_rule:delete",
            "fiscal_profile:read",
            "product_tax:update",
            "tax_profile:create",
            "tax_profile:update",
            "tax_profile:delete",
            "partner_tax_profile:update",
            "withholding_tax:create",
            "withholding_tax:update",
            "withholding_tax:delete",
        ] {
            assert!(
                OWNER_GRANTED_PERMISSIONS.contains(&permission),
                "{permission}"
            );
        }
        for permission in [
            "tax_rule:read",
            "tax_profile:read",
            "product_tax:read",
            "partner_tax_profile:read",
            "withholding_tax:read",
        ] {
            assert!(
                !OWNER_GRANTED_PERMISSIONS.contains(&permission),
                "{permission}"
            );
        }
    }

    #[test]
    fn reconcile_is_an_action_of_the_catalog_format() {
        assert!(Permission::new("bank_statement:reconcile", &["bank_statement:reconcile"]).is_ok());
    }

    #[test]
    fn a_key_never_holds_a_bank_statement_permission() {
        for permission in ["bank_statement:create", "bank_statement:reconcile"] {
            assert_eq!(
                key_forbidden_message(permission),
                Some("Chaves de integração não enviam nem conciliam extratos."),
                "{permission}"
            );
        }
        assert_eq!(key_forbidden_message("bank_account:read"), None);
    }

    #[test]
    fn each_key_forbidden_prefix_answers_its_own_text() {
        assert_eq!(
            key_forbidden_message("manual_ticket:create"),
            Some("Chaves de integração não criam ticket manual.")
        );
        assert_eq!(
            key_forbidden_message("camera:watch"),
            Some("Chaves de integração não acessam câmeras nem gravações.")
        );
        assert_eq!(
            key_forbidden_message("camera_recording:read"),
            Some("Chaves de integração não acessam câmeras nem gravações.")
        );
        assert_eq!(
            key_forbidden_message("input_receipt:create"),
            Some("Chaves de integração não registram recebimento de insumos.")
        );
        assert_eq!(key_forbidden_message("ticket:create"), None);
        assert_eq!(key_forbidden_message("input_purchase:create"), None);
    }

    #[test]
    fn a_key_never_holds_a_printable_forms_permission() {
        for permission in [
            "printable_form_template:manage",
            "printable_form:issue",
            "printable_form:read",
        ] {
            assert_eq!(
                key_forbidden_message(permission),
                Some("Chaves de integração não acessam modelos nem documentos para impressão."),
                "{permission}"
            );
        }
        assert_eq!(key_forbidden_message("printable_formats:read"), None);
    }

    #[test]
    fn the_owner_granted_permissions_have_the_catalog_format() {
        for permission in OWNER_GRANTED_PERMISSIONS {
            assert!(Permission::new(permission, OWNER_GRANTED_PERMISSIONS).is_ok());
        }
    }

    #[test]
    fn the_key_forbidden_prefixes_are_resources_of_the_catalog_format() {
        for (prefix, _) in KEY_FORBIDDEN_PERMISSION_PREFIXES {
            let permission = format!("{prefix}read");
            assert!(Permission::new(&permission, &[permission.as_str()]).is_ok());
        }
    }

    fn granted(values: &[&str]) -> Vec<Permission> {
        values
            .iter()
            .map(|value| Permission::new(value, values).unwrap())
            .collect()
    }

    fn codes(permissions: &[Permission]) -> Vec<&str> {
        permissions.iter().map(Permission::as_str).collect()
    }

    #[test]
    fn watching_cameras_implies_reading_them() {
        assert_eq!(
            codes(&effective_permissions(&granted(&["camera:watch"]))),
            ["camera:read", "camera:watch"]
        );
    }

    #[test]
    fn the_bills_the_employee_payments_and_the_payroll_bring_the_pay() {
        let brought: [(&str, &[&str]); 4] = [
            (
                "title:read",
                &["salary:read", "title:read", "title_without_salary:read"],
            ),
            ("title_without_salary:read", &["title_without_salary:read"]),
            (
                "employee_payment:read",
                &["employee_payment:read", "salary:read"],
            ),
            ("payroll:read", &["payroll:read", "salary:read"]),
        ];

        for (code, effective) in brought {
            assert_eq!(
                codes(&effective_permissions(&granted(&[code]))),
                effective,
                "{code}"
            );
        }
    }

    #[test]
    fn the_bills_without_the_pay_open_nothing_until_the_pay_comes_with_them() {
        let given = [
            &["partner:read", "title_without_salary:read"][..],
            &PAY_BESIDE_THE_BILLS,
        ]
        .concat();

        assert_eq!(
            codes(&effective_permissions(&granted(&given))),
            ["partner:read", "title_without_salary:read"]
        );
        for pay in [
            "title:read",
            "employee_payment:read",
            "payroll:read",
            "salary:read",
        ] {
            let effective = effective_permissions(&granted(&[&given[..], &[pay]].concat()));
            for code in given.iter().chain(&["title:read", "salary:read"]) {
                assert!(codes(&effective).contains(code), "{pay}: {code}");
            }
        }
    }

    #[test]
    fn an_implied_permission_also_granted_is_not_duplicated() {
        assert_eq!(
            codes(&effective_permissions(&granted(&[
                "camera:watch",
                "camera:read"
            ]))),
            ["camera:read", "camera:watch"]
        );
    }

    #[test]
    fn no_permission_granted_derives_none() {
        assert!(effective_permissions(&[]).is_empty());
    }

    #[test]
    fn permissions_without_implication_pass_through_sorted() {
        assert_eq!(
            codes(&effective_permissions(&granted(&[
                "partner:read",
                "camera:read",
                "partner:create"
            ]))),
            ["camera:read", "partner:create", "partner:read"]
        );
    }

    #[test]
    fn every_implied_permission_has_the_catalog_format() {
        for (implier, implied) in IMPLIED_PERMISSIONS {
            assert!(Permission::new(implier, &[implier]).is_ok(), "{implier}");
            for code in *implied {
                assert!(Permission::new(code, &[code]).is_ok(), "{code}");
            }
        }
    }

    #[test]
    fn an_implication_never_reaches_what_its_implier_is_refused() {
        let owner_granted = |code: &str| OWNER_GRANTED_PERMISSIONS.contains(&code);
        let key_forbidden = |code: &str| key_forbidden_message(code).is_some();
        for (implier, implied) in IMPLIED_PERMISSIONS {
            for code in *implied {
                assert!(
                    !owner_granted(code) || owner_granted(implier),
                    "{implier} -> {code}"
                );
                assert!(
                    !key_forbidden(code) || key_forbidden(implier),
                    "{implier} -> {code}"
                );
            }
        }
    }

    #[test]
    fn rejects_everything_against_an_empty_catalog() {
        assert!(matches!(
            Permission::new("partner:read", &[]),
            Err(DomainError::Invalid {
                field: "permission",
                ..
            })
        ));
    }

    #[test]
    fn permissions_with_the_same_value_are_equal() {
        assert_eq!(
            Permission::new("partner:read", CATALOG).unwrap(),
            Permission::new("partner:read", CATALOG).unwrap()
        );
    }
}
