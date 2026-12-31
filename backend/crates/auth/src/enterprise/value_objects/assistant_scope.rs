use shared_kernel::DomainError;

macro_rules! with_read_permissions {
    ($($extra:literal),*) => {
        &[
            "partner:read",
            "account:read",
            "transaction:read",
            "title:read",
            "settlement:read",
            "contract:read",
            "service_contract:read",
            "service_statement:read",
            "fixation:read",
            "contract_link:read",
            "purchase:read",
            "sale:read",
            "board_price:read",
            "freight:read",
            "withdrawal:read",
            "input_purchase:read",
            "category:read",
            "finance_report:read",
            "withholding_tax:read",
            "commission:read",
            "quality_standard:read",
            "invoice:read",
            "tax_rule:read",
            "tax_profile:read",
            "partner_tax_profile:read",
            "product_tax:read",
            "product:read",
            "harvest:read",
            "movement:read",
            "stock_balance:read",
            "purchase_request:read",
            "quote:read",
            "task:read",
            "observation:read",
            "routine:read",
            "scale:read",
            "ticket:read",
            "participant_alias:read",
            "product_alias:read",
            "discount_alias:read",
            "drying_cost:read",
            "dryer:read",
            "drying_shift:read",
            "receiving_capacity:read",
            "field:read",
            "field_application:read",
            "field_harvest:read",
            "field_cost:read",
            "payroll_summary:read",
            "camera:read",
            $($extra),*
        ]
    };
}

const READ_PERMISSIONS: &[&str] = with_read_permissions!();

const PARTNERS_TITLES_PERMISSIONS: &[&str] = with_read_permissions!(
    "partner:create",
    "partner:update",
    "title:create",
    "title:update"
);
pub const NEVER_GRANTED: &[&str] = &[
    "integration_key:",
    "partner_contract:",
    "partner_payment_account:",
    "member:",
    "employee:",
    "time_punch:",
    "employee_payment:",
    "request_record:",
    "change_record:",
    "payroll:",
    "payroll_guide:",
    "salary:",
    "title_without_salary:",
    "shareholder_account:",
    "fiscal_profile:",
    "printable_form:",
    "printable_form_template:",
    "price:",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AssistantScope {
    Read,
    PartnersTitles,
    Full,
}

impl AssistantScope {
    pub const ALL: [AssistantScope; 3] = [
        AssistantScope::Read,
        AssistantScope::PartnersTitles,
        AssistantScope::Full,
    ];
    pub const OFFERED: [AssistantScope; 2] = [AssistantScope::Read, AssistantScope::Full];

    pub fn parse(value: &str) -> Result<Self, DomainError> {
        match value {
            "read" => Ok(Self::Read),
            "partners_titles" => Ok(Self::PartnersTitles),
            "full" => Ok(Self::Full),
            _ => Err(DomainError::Invalid {
                field: "scope",
                message: "Escolha o que o assistente pode fazer.".to_string(),
            }),
        }
    }

    pub fn parse_offered(value: &str) -> Result<Self, DomainError> {
        let scope = Self::parse(value)?;
        if Self::OFFERED.contains(&scope) {
            return Ok(scope);
        }
        Err(DomainError::Invalid {
            field: "scope",
            message: "Escolha o que o assistente pode fazer.".to_string(),
        })
    }

    pub fn parse_requested(value: Option<&str>) -> Result<Vec<Self>, DomainError> {
        let named: Vec<Self> = value
            .unwrap_or_default()
            .split(' ')
            .filter(|scope| !scope.is_empty())
            .map(Self::parse)
            .collect::<Result<_, _>>()?;
        let mut scopes: Vec<Self> = named
            .iter()
            .copied()
            .filter(|scope| Self::OFFERED.contains(scope))
            .collect();
        if scopes.is_empty() && !named.is_empty() {
            return Err(DomainError::Invalid {
                field: "scope",
                message: "Escolha o que o assistente pode fazer.".to_string(),
            });
        }
        if scopes.is_empty() {
            scopes.push(Self::Read);
        }
        scopes.sort();
        scopes.dedup();
        Ok(scopes)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::PartnersTitles => "partners_titles",
            Self::Full => "full",
        }
    }

    pub fn permissions(&self) -> &'static [&'static str] {
        match self {
            Self::Read => READ_PERMISSIONS,
            Self::PartnersTitles => PARTNERS_TITLES_PERMISSIONS,
            Self::Full => &[],
        }
    }

    pub fn follows_the_member(&self) -> bool {
        matches!(self, Self::Full)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_the_scopes_it_serves() {
        assert_eq!(AssistantScope::parse("read").unwrap(), AssistantScope::Read);
        assert_eq!(
            AssistantScope::parse("partners_titles").unwrap(),
            AssistantScope::PartnersTitles
        );
        assert_eq!(AssistantScope::parse("full").unwrap(), AssistantScope::Full);
        for value in ["write", "READ", "", "staff"] {
            assert!(AssistantScope::parse(value).is_err(), "{value}");
        }
    }

    #[test]
    fn a_request_without_scope_asks_to_read() {
        assert_eq!(
            AssistantScope::parse_requested(None).unwrap(),
            [AssistantScope::Read]
        );
        assert_eq!(
            AssistantScope::parse_requested(Some("read  read")).unwrap(),
            [AssistantScope::Read]
        );
        assert!(AssistantScope::parse_requested(Some("read write")).is_err());
    }

    #[test]
    fn a_new_request_may_ask_for_full_but_no_longer_for_partners_and_titles() {
        assert_eq!(
            AssistantScope::parse_requested(Some("full read")).unwrap(),
            [AssistantScope::Read, AssistantScope::Full]
        );
        assert_eq!(
            AssistantScope::parse_requested(Some("read partners_titles")).unwrap(),
            [AssistantScope::Read]
        );
        assert_eq!(
            AssistantScope::parse_requested(Some("partners_titles full")).unwrap(),
            [AssistantScope::Full]
        );
        assert!(AssistantScope::parse_requested(Some("partners_titles")).is_err());
        assert!(AssistantScope::parse_offered("partners_titles").is_err());
        assert_eq!(
            AssistantScope::OFFERED,
            [AssistantScope::Read, AssistantScope::Full]
        );
    }

    #[test]
    fn only_full_follows_the_member_and_carries_no_fixed_permission() {
        assert!(AssistantScope::Full.follows_the_member());
        assert!(AssistantScope::Full.permissions().is_empty());
        assert!(!AssistantScope::Read.follows_the_member());
        assert!(!AssistantScope::PartnersTitles.follows_the_member());
    }

    #[test]
    fn no_scope_grants_watching_or_recordings() {
        for scope in AssistantScope::ALL {
            for permission in scope.permissions() {
                assert!(!permission.ends_with(":watch"), "{permission}");
                assert!(!permission.starts_with("camera_recording:"), "{permission}");
            }
        }
    }

    #[test]
    fn reading_grants_only_read_permissions() {
        for permission in AssistantScope::Read.permissions() {
            assert!(permission.ends_with(":read"), "{permission}");
        }
    }

    #[test]
    fn partners_and_titles_adds_only_their_creations_and_edits_to_reading() {
        let extra: Vec<&str> = AssistantScope::PartnersTitles
            .permissions()
            .iter()
            .filter(|permission| !READ_PERMISSIONS.contains(permission))
            .copied()
            .collect();
        assert_eq!(
            extra,
            [
                "partner:create",
                "partner:update",
                "title:create",
                "title:update"
            ]
        );
        for permission in READ_PERMISSIONS {
            assert!(
                AssistantScope::PartnersTitles
                    .permissions()
                    .contains(permission)
            );
        }
    }

    #[test]
    fn reading_lists_and_reads_cameras_but_never_watches_or_writes_them() {
        let read = AssistantScope::Read.permissions();

        assert!(read.contains(&"camera:read"));
        for permission in [
            "camera:watch",
            "camera:create",
            "camera:update",
            "camera:delete",
        ] {
            assert!(!read.contains(&permission), "{permission}");
        }
        assert!(
            !read
                .iter()
                .any(|permission| permission.starts_with("camera_recording:"))
        );
    }

    #[test]
    fn reading_reaches_service_contracts_and_their_statements() {
        let read = AssistantScope::Read.permissions();

        assert!(read.contains(&"service_contract:read"));
        assert!(read.contains(&"service_statement:read"));
    }

    #[test]
    fn the_shareholder_account_is_never_granted_to_a_read_connection() {
        assert!(NEVER_GRANTED.contains(&"shareholder_account:"));
        let read = AssistantScope::Read.permissions();
        assert!(!read.contains(&"shareholder_account:read"));
        assert!(!read.contains(&"shareholder_account:post"));
    }

    #[test]
    fn no_limited_scope_negotiates_prices() {
        assert!(NEVER_GRANTED.contains(&"price:"));
        for scope in AssistantScope::ALL {
            assert!(
                !scope.permissions().contains(&"price:negotiate"),
                "{scope:?}"
            );
        }
    }

    #[test]
    fn no_scope_grants_a_permission_the_assistant_must_never_have() {
        for scope in AssistantScope::ALL {
            for permission in scope.permissions() {
                assert!(
                    !NEVER_GRANTED
                        .iter()
                        .any(|resource| permission.starts_with(resource)),
                    "{permission}"
                );
            }
        }
    }
}
