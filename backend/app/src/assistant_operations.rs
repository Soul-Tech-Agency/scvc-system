use std::collections::BTreeMap;

pub const FILE: &str = include_str!("../../assistant-operations.txt");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Read,
    FullRead,
    WritePt,
    Write,
    WriteS,
    Purge,
    Closed,
    Internal,
}

impl Class {
    fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "read" => Self::Read,
            "full_read" => Self::FullRead,
            "write_pt" => Self::WritePt,
            "write" => Self::Write,
            "write_s" => Self::WriteS,
            "purge" => Self::Purge,
            "closed" => Self::Closed,
            "internal" => Self::Internal,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delete {
    Soft,
    Physical,
    None,
}

impl Delete {
    fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "soft" => Self::Soft,
            "physical" => Self::Physical,
            "-" => Self::None,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub class: Class,
    pub delete: Delete,
    pub label: String,
}

fn column(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    (end > 0).then(|| text.split_at(end))
}

pub fn parse(text: &str) -> Result<BTreeMap<String, Line>, String> {
    let mut lines = BTreeMap::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let columns = column(line)
            .and_then(|(id, rest)| Some((id, column(rest)?)))
            .and_then(|(id, (class, rest))| Some((id, class, column(rest)?)));
        let Some((id, class, (delete, label))) = columns else {
            return Err(format!("line {}: needs id, class and delete", number + 1));
        };
        let label = label.trim();
        let class = Class::parse(class)
            .ok_or_else(|| format!("line {}: unknown class {class:?}", number + 1))?;
        let delete = Delete::parse(delete)
            .ok_or_else(|| format!("line {}: unknown delete {delete:?}", number + 1))?;
        if label.is_empty() {
            return Err(format!("line {}: {id} has no label", number + 1));
        }
        let entry = Line {
            class,
            delete,
            label: label.to_string(),
        };
        if lines.insert(id.to_string(), entry).is_some() {
            return Err(format!("line {}: {id} is listed twice", number + 1));
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{middleware, openapi};

    const PURGE_CANCELS: [&str; 2] = [
        "party_company_cancel_purge",
        "party_company_cancel_purge_removed",
    ];
    const COMPANY_PURGE_CONFIRMATION: &str = "auth_login_code_confirm_company_purge";
    const REMOVING_WORDS: [&str; 4] = ["remove", "cancel", "revert", "reverse"];
    const SENSITIVE: [&str; 11] = [
        "auth_assistant_connection_remove",
        "finance_account_transfer",
        "finance_settings_update",
        "finance_settlement_register",
        "finance_settlement_remove",
        "fiscal_profile_set_environment",
        "fiscal_profile_update",
        "party_company_remove",
        "party_company_update",
        "party_company_update_assistant",
        "procurement_settings_update",
    ];
    const WAITING_FOR_AN_ENRICHER: [&str; 16] = [
        "auth_integration_key_register",
        "auth_integration_key_remove",
        "auth_integration_key_update",
        "auth_session_remove",
        "auth_session_remove_all",
        "finance_employee_payment_cancel",
        "finance_employee_payment_register",
        "fiscal_invoice_cancel",
        "fiscal_invoice_issue",
        "fiscal_invoice_retry",
        "party_member_register",
        "party_member_remove",
        "party_member_update",
        "party_partner_payment_account_register",
        "party_partner_payment_account_remove",
        "party_partner_payment_account_update",
    ];

    struct Operation {
        id: String,
        method: String,
        path: String,
    }

    fn lines() -> BTreeMap<String, Line> {
        parse(FILE).unwrap()
    }

    fn operations() -> Vec<Operation> {
        let spec = serde_json::to_value(openapi::spec()).unwrap();
        let mut operations = Vec::new();
        for (path, item) in spec["paths"].as_object().unwrap() {
            for (method, operation) in item.as_object().unwrap() {
                if let Some(id) = operation["operationId"].as_str() {
                    operations.push(Operation {
                        id: id.to_string(),
                        method: method.to_ascii_uppercase(),
                        path: path.clone(),
                    });
                }
            }
        }
        operations
    }

    fn concrete(path: &str) -> String {
        path.split('/')
            .map(|segment| {
                if segment.starts_with('{') {
                    "x"
                } else {
                    segment
                }
            })
            .collect::<Vec<_>>()
            .join("/")
    }

    fn must_be_purge(operation: &Operation) -> bool {
        if PURGE_CANCELS.contains(&operation.id.as_str()) {
            return false;
        }
        operation.id.ends_with("_purge")
            || operation.path.split('/').any(|segment| segment == "purge")
            || operation.id == COMPANY_PURGE_CONFIRMATION
    }

    fn removes(operation: &Operation) -> bool {
        operation.method == "DELETE"
            || operation
                .id
                .split('_')
                .any(|word| REMOVING_WORDS.contains(&word))
    }

    #[test]
    fn every_operation_of_the_spec_has_exactly_one_line_and_no_line_is_stale() {
        let lines = lines();
        let operations = operations();
        let ids: BTreeSet<&str> = operations.iter().map(|op| op.id.as_str()).collect();

        let unclassified: Vec<_> = ids
            .iter()
            .copied()
            .filter(|id| !lines.contains_key(*id))
            .collect();
        let stale: Vec<_> = lines
            .keys()
            .filter(|id| !ids.contains(id.as_str()))
            .collect();

        assert_eq!(ids.len(), operations.len(), "operation ids must be unique");
        assert!(
            unclassified.is_empty(),
            "classify in backend/assistant-operations.txt: {unclassified:?}"
        );
        assert!(stale.is_empty(), "not in the spec: {stale:?}");
    }

    #[test]
    fn the_file_refuses_a_duplicate_an_unknown_class_and_a_missing_label() {
        assert!(
            parse("a read - A\na read - B")
                .unwrap_err()
                .contains("twice")
        );
        assert!(parse("a other - A").unwrap_err().contains("unknown class"));
        assert!(
            parse("a read maybe A")
                .unwrap_err()
                .contains("unknown delete")
        );
        assert!(parse("a read -").unwrap_err().contains("no label"));
        assert!(parse("a read").unwrap_err().contains("needs"));
        let parsed = parse("# comment\n\na   write   soft   Remover  talhão \n").unwrap();
        assert_eq!(parsed["a"].label, "Remover  talhão");
    }

    #[test]
    fn a_purge_route_is_classified_purge_and_only_a_purge_route_is() {
        let lines = lines();

        for operation in operations() {
            let class = lines[&operation.id].class;
            assert_eq!(
                class == Class::Purge,
                must_be_purge(&operation),
                "{} {} {}",
                operation.id,
                operation.method,
                operation.path
            );
        }
    }

    #[test]
    fn the_cancels_of_a_purge_request_are_not_purges() {
        let lines = lines();

        assert_eq!(lines["party_company_cancel_purge"].class, Class::Write);
        assert_eq!(
            lines["party_company_cancel_purge_removed"].class,
            Class::Closed
        );
        assert_eq!(lines["party_company_request_purge"].class, Class::Purge);
        assert_eq!(lines[COMPANY_PURGE_CONFIRMATION].class, Class::Purge);
    }

    #[test]
    fn a_cancel_of_a_purge_request_deletes_nothing() {
        let lines = lines();

        for id in PURGE_CANCELS {
            assert_eq!(lines[id].delete, Delete::None, "{id}");
        }
    }

    #[test]
    fn the_assistant_protocol_is_closed_and_only_its_connections_are_reachable_by_full() {
        let lines = lines();
        let connections = [
            "auth_assistant_connection_list",
            "auth_assistant_connection_remove",
        ];

        for (id, line) in lines
            .iter()
            .filter(|(id, _)| id.starts_with("auth_assistant_"))
        {
            if connections.contains(&id.as_str()) {
                continue;
            }
            assert!(
                matches!(line.class, Class::Closed | Class::Internal),
                "{id} is protocol and must be closed or internal, not {:?}",
                line.class
            );
        }
        assert_eq!(
            lines["auth_assistant_confirmation_register"].class,
            Class::Internal
        );
        for id in [
            "auth_assistant_authorization_consent",
            "auth_assistant_authorization_deny",
            "auth_assistant_introspect",
            "auth_assistant_revoke",
            "auth_assistant_token",
        ] {
            assert_eq!(lines[id].class, Class::Closed, "{id}");
        }
    }

    #[test]
    fn a_class_fits_the_method_of_its_operation() {
        let lines = lines();

        for operation in operations() {
            let class = lines[&operation.id].class;
            let reads = matches!(class, Class::Read | Class::FullRead);
            let writes = matches!(class, Class::WritePt | Class::Write | Class::WriteS);
            if reads {
                assert_eq!(operation.method, "GET", "{}", operation.id);
            }
            if writes {
                assert_ne!(operation.method, "GET", "{}", operation.id);
            }
        }
    }

    #[test]
    fn every_removal_names_how_it_removes() {
        let lines = lines();

        for operation in operations() {
            let line = &lines[&operation.id];
            if line.class == Class::Purge {
                assert_eq!(line.delete, Delete::Physical, "{}", operation.id);
            } else if operation.method == "GET" {
                assert_eq!(line.delete, Delete::None, "{}", operation.id);
            } else if line.class != Class::Internal
                && !PURGE_CANCELS.contains(&operation.id.as_str())
                && removes(&operation)
            {
                assert_ne!(line.delete, Delete::None, "{}", operation.id);
            }
            if line.delete == Delete::Physical && line.class != Class::Purge {
                assert_eq!(line.class, Class::Write, "{} (Q-A)", operation.id);
            }
        }
    }

    #[test]
    fn the_removals_that_delete_the_row_are_exactly_the_ones_checked_in_the_code() {
        let lines = lines();
        let physical: BTreeSet<&str> = lines
            .iter()
            .filter(|(_, line)| line.class == Class::Write && line.delete == Delete::Physical)
            .map(|(id, _)| id.as_str())
            .collect();

        assert_eq!(
            physical,
            BTreeSet::from([
                "drying_reading_remove",
                "finance_board_price_remove",
                "finance_contract_link_remove",
                "finance_fixation_remove",
                "fiscal_partner_tax_profile_update",
                "party_company_link_remove",
                "procurement_purchase_request_undo_buy",
                "procurement_purchase_request_undo_choice",
                "procurement_quote_remove",
                "tasks_attachment_remove",
            ])
        );
    }

    #[test]
    fn the_sensitive_writes_are_exactly_the_ones_with_an_enricher() {
        let lines = lines();
        let sensitive: BTreeSet<&str> = lines
            .iter()
            .filter(|(_, line)| line.class == Class::WriteS)
            .map(|(id, _)| id.as_str())
            .collect();

        assert_eq!(sensitive, BTreeSet::from(SENSITIVE));
    }

    #[test]
    fn a_sensitive_write_without_its_enricher_stays_closed_until_its_slice() {
        let lines = lines();

        for id in WAITING_FOR_AN_ENRICHER {
            assert_eq!(lines[id].class, Class::Closed, "{id}");
            assert_ne!(lines[id].label, "-", "{id} keeps its label for the slice");
        }
    }

    #[test]
    fn the_four_writes_of_partners_titles_are_the_ones_the_confirmation_already_knows() {
        let lines = lines();

        for operation in operations() {
            let known =
                auth::is_assistant_write(&operation.method, &concrete_uuid(&operation.path));
            assert_eq!(
                known,
                lines[&operation.id].class == Class::WritePt,
                "{}",
                operation.id
            );
        }
    }

    fn concrete_uuid(path: &str) -> String {
        path.split('/')
            .map(|segment| {
                if segment.starts_with('{') {
                    "0190a8a8-7b1c-7c3e-8f00-000000000001"
                } else {
                    segment
                }
            })
            .collect::<Vec<_>>()
            .join("/")
    }

    #[test]
    fn a_line_shown_to_the_member_has_a_label_in_portuguese() {
        for (id, line) in lines() {
            if matches!(line.class, Class::Closed | Class::Purge | Class::Internal) {
                continue;
            }
            assert_ne!(line.label, "-", "{id}");
        }
    }

    #[test]
    fn the_gate_of_today_is_unchanged_reads_are_open_and_the_rest_of_the_reads_stay_closed() {
        let lines = lines();

        for operation in operations().iter().filter(|op| op.method == "GET") {
            let open = lines[&operation.id].class == Class::Read;
            assert_eq!(
                middleware::is_closed_to_assistant(&concrete(&operation.path)),
                !open,
                "{} {}",
                operation.id,
                operation.path
            );
        }
    }
}
