use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde_json::Value;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    pub id: String,
    pub class: Class,
    pub delete: Delete,
    pub takes_body: bool,
    pub requires: Requirement,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Requirement {
    Nothing,
    Permission(String),
    Owner,
}

const REQUIREMENT_PREFIXES: [&str; 2] = ["Missing `", "Neither the owner nor `"];
const UNCONDITIONAL_AFTER: [&str; 3] = [",", " (", " here"];
const OWNER_ONLY: [&str; 3] = ["Only an owner", "Only the owner", "Only owner"];

impl Requirement {
    fn of(forbidden: Option<&str>) -> Self {
        let Some(description) = forbidden else {
            return Self::Nothing;
        };
        if let Some((permission, after)) = REQUIREMENT_PREFIXES
            .iter()
            .find_map(|prefix| description.strip_prefix(prefix))
            .and_then(|rest| rest.split_once('`'))
            && permission.contains(':')
            && !permission.contains(' ')
            && UNCONDITIONAL_AFTER
                .iter()
                .any(|start| after.starts_with(start))
        {
            return Self::Permission(permission.to_string());
        }
        if OWNER_ONLY
            .iter()
            .any(|start| description.starts_with(start))
        {
            return Self::Owner;
        }
        Self::Nothing
    }

    #[cfg(test)]
    fn label(&self) -> String {
        match self {
            Self::Nothing => "usecase".to_string(),
            Self::Permission(permission) => permission.clone(),
            Self::Owner => "owner".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    Literal(String),
    Parameter(String),
}

#[derive(Debug)]
struct Route {
    segments: Vec<Segment>,
    operation: Arc<Operation>,
}

pub type Parameters = BTreeMap<String, String>;

#[derive(Debug, Default)]
pub struct Operations {
    by_template: HashMap<(String, String), usize>,
    routes: HashMap<String, Vec<Route>>,
}

const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];
const CAMERAS_TAG: &str = "monitoring";

pub fn without_cameras(mut spec: Value) -> Value {
    if let Some(paths) = spec["paths"].as_object_mut() {
        paths.retain(|_, item| {
            !METHODS
                .iter()
                .any(|method| item[method]["tags"][0].as_str() == Some(CAMERAS_TAG))
        });
    }
    spec
}

fn segments_of(template: &str) -> Vec<Segment> {
    template
        .split('/')
        .skip(1)
        .map(
            |segment| match segment.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                Some(name) => Segment::Parameter(name.to_string()),
                None => Segment::Literal(segment.to_string()),
            },
        )
        .collect()
}

fn shape(template: &str) -> String {
    template
        .split('/')
        .map(|segment| {
            if segment.starts_with('{') && segment.ends_with('}') {
                "{}"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn matches(segments: &[Segment], path: &str) -> Option<Parameters> {
    let parts: Vec<&str> = path.split('/').skip(1).collect();
    if !path.starts_with('/') || parts.len() != segments.len() {
        return None;
    }
    let mut parameters = Parameters::new();
    for (segment, part) in segments.iter().zip(parts) {
        match segment {
            Segment::Literal(literal) if literal == part => {}
            Segment::Parameter(name) if !part.is_empty() => {
                parameters.insert(name.clone(), part.to_string());
            }
            _ => return None,
        }
    }
    Some(parameters)
}

fn specificity(segments: &[Segment]) -> Vec<bool> {
    segments
        .iter()
        .map(|segment| matches!(segment, Segment::Literal(_)))
        .collect()
}

impl Operations {
    pub fn new(spec: &Value) -> Result<Self, String> {
        let lines = parse(FILE)?;
        let mut operations = Self::default();
        let paths = spec["paths"]
            .as_object()
            .ok_or("the OpenAPI spec has no paths")?;
        for (template, item) in paths {
            for method in METHODS {
                let Some(id) = item[method]["operationId"].as_str() else {
                    continue;
                };
                let Some(line) = lines.get(id) else {
                    continue;
                };
                let operation = Arc::new(Operation {
                    id: id.to_string(),
                    class: line.class,
                    delete: line.delete,
                    takes_body: item[method].get("requestBody").is_some(),
                    requires: Requirement::of(
                        item[method]["responses"]["403"]["description"].as_str(),
                    ),
                });
                let routes = operations.routes.entry(method.to_string()).or_default();
                operations
                    .by_template
                    .insert((method.to_string(), shape(template)), routes.len());
                routes.push(Route {
                    segments: segments_of(template),
                    operation,
                });
            }
        }
        Ok(operations)
    }

    fn method_key(method: &str) -> String {
        match method.to_ascii_lowercase().as_str() {
            "head" => "get".to_string(),
            other => other.to_string(),
        }
    }

    pub fn of_route(
        &self,
        method: &str,
        template: &str,
        path: &str,
    ) -> Option<(Arc<Operation>, Parameters)> {
        let method = Self::method_key(method);
        let index = *self.by_template.get(&(method.clone(), shape(template)))?;
        let route = &self.routes.get(&method)?[index];
        let parameters = matches(&route.segments, path)?;
        Some((route.operation.clone(), parameters))
    }

    pub fn of_path(&self, method: &str, path: &str) -> Option<(Arc<Operation>, Parameters)> {
        self.routes
            .get(&Self::method_key(method))?
            .iter()
            .filter_map(|route| Some((route, matches(&route.segments, path)?)))
            .max_by(|(a, _), (b, _)| specificity(&a.segments).cmp(&specificity(&b.segments)))
            .map(|(route, parameters)| (route.operation.clone(), parameters))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::openapi;

    const PURGE_CANCELS: [&str; 2] = [
        "party_company_cancel_purge",
        "party_company_cancel_purge_removed",
    ];
    const COMPANY_PURGE_CONFIRMATION: &str = "auth_login_code_confirm_company_purge";
    const REMOVING_WORDS: [&str; 4] = ["remove", "cancel", "revert", "reverse"];
    const SENSITIVE: [&str; 18] = [
        "auth_assistant_connection_remove",
        "finance_account_transfer",
        "finance_document_link",
        "finance_settings_update",
        "finance_settlement_register",
        "finance_settlement_remove",
        "fiscal_invoice_cancel",
        "fiscal_invoice_issue",
        "fiscal_invoice_retry",
        "fiscal_invoice_import_confirm",
        "fiscal_profile_set_environment",
        "fiscal_profile_update",
        "party_company_remove",
        "party_company_update",
        "party_company_update_assistant",
        "procurement_settings_update",
        "weighing_ticket_do_not_post",
        "weighing_ticket_do_not_post_undo",
    ];
    const WAITING_FOR_AN_ENRICHER: [&str; 28] = [
        "auth_integration_key_register",
        "auth_integration_key_remove",
        "auth_integration_key_update",
        "auth_session_remove",
        "auth_session_remove_all",
        "finance_card_bill_carry",
        "finance_card_bill_pay",
        "finance_card_bill_payment_remove",
        "finance_card_charge_register",
        "finance_card_entry_move",
        "finance_card_entry_remove",
        "finance_card_refund_register",
        "finance_employee_payment_cancel",
        "finance_employee_payment_register",
        "finance_shareholder_bill_mark_register",
        "finance_shareholder_bill_mark_unmark",
        "finance_shareholder_reference_price_set",
        "finance_title_from_fiscal_note",
        "finance_title_paid_by_other_register",
        "finance_title_paid_by_other_undo",
        "fiscal_invoice_correct",
        "fiscal_number_void",
        "party_member_register",
        "party_member_remove",
        "party_member_update",
        "party_partner_payment_account_register",
        "party_partner_payment_account_remove",
        "party_partner_payment_account_update",
    ];

    const CONDITION_TO_LEAVE_THE_WAITING_LIST: [(&str, &str); 1] = [(
        "finance_employee_payment_register",
        "register may cancel an automatic salary (ADR 0015 C1-S1b): its enricher must state AC-35's consequence (ADR 0015 Delta A.6 preview contract, assistant-texts.md 15.4) before it leaves WAITING_FOR_AN_ENRICHER",
    )];

    const READ_BY_POST: [&str; 6] = [
        "finance_service_statement_preview",
        "finance_title_not_charged_preview",
        "fiscal_invoice_issue_preview",
        "fiscal_invoice_retry_preview",
        "inventory_movement_batch_preview",
        "weighing_manual_ticket_duplicate_check",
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
    fn the_cancels_of_a_purge_request_are_closed_and_are_not_purges() {
        let lines = lines();

        for id in PURGE_CANCELS {
            assert_eq!(lines[id].class, Class::Closed, "{id}");
        }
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

    /// A connection may cover the farm and not the cerealista.
    #[test]
    fn what_the_farm_reads_at_a_linked_cerealista_stays_closed_to_the_assistant() {
        let lines = lines();

        for id in [
            "inventory_movement_at_grain_merchants",
            "inventory_stock_balance_at_grain_merchants",
        ] {
            assert_eq!(lines[id].class, Class::Closed, "{id}");
        }
    }

    /// #175: only the owner, in person.
    #[test]
    fn the_old_exits_stay_closed_to_the_assistant() {
        assert_eq!(lines()["inventory_movement_old_exits"].class, Class::Closed);
    }

    #[test]
    fn the_scale_auto_reversal_switch_stays_closed_to_the_assistant() {
        let lines = lines();

        assert_eq!(
            lines["weighing_scale_auto_reversal_set"].class,
            Class::Closed
        );
    }

    /// A ticket typed here would enter as if the scale had weighed it, with no approval.
    #[test]
    fn a_new_ticket_stays_closed_to_the_assistant() {
        let lines = lines();

        for id in [
            "weighing_ticket_register",
            "weighing_manual_ticket_register",
        ] {
            assert_eq!(lines[id].class, Class::Closed, "{id}");
        }
    }

    fn screen_of(folder: &std::path::Path, code: &mut String) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.to_string_lossy().into_owned();
            if path.is_dir() {
                screen_of(&path, code);
            } else if !name.contains(".test.") && (name.ends_with(".ts") || name.ends_with(".tsx"))
            {
                code.extend(std::fs::read_to_string(&path).unwrap().split_whitespace());
            }
        }
    }

    /// #150: the assistant would hold tickets nobody can release, so its lines are open only in a
    /// tree whose ticket screen marks, undoes and posts anyway. It fails until the screen is there.
    #[test]
    fn the_assistant_marks_do_not_post_only_together_with_the_screen() {
        let lines = lines();
        let mut screen = String::new();
        screen_of(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../frontend/src/features/weighing"),
            &mut screen,
        );
        let missing: Vec<_> = [
            "GET(\"/tickets/{id}/covering-exits\"",
            "POST(\"/tickets/{id}/do-not-post\"",
            "POST(\"/tickets/{id}/do-not-post/undo\"",
            "post_anyway",
        ]
        .into_iter()
        .filter(|call| !screen.contains(call))
        .collect();

        for id in [
            "weighing_ticket_covering_exit_list",
            "weighing_ticket_do_not_post",
            "weighing_ticket_do_not_post_undo",
        ] {
            assert!(
                lines[id].class == Class::Closed || missing.is_empty(),
                "{id} is open to the assistant and the ticket's screen has no {missing:?}"
            );
        }
    }

    /// Whoever opens one adds, to its preview, the refusal of an offered account that is a credit
    /// card while the assistant doesn't have credit cards.
    #[test]
    fn what_pays_with_another_company_s_account_or_refunds_it_stays_closed_to_the_assistant() {
        let lines = lines();

        for id in [
            "finance_intercompany_payment_register",
            "finance_intercompany_payment_remove",
            "finance_intercompany_refund_register",
            "finance_intercompany_refund_remove",
        ] {
            assert_eq!(lines[id].class, Class::Closed, "{id}");
        }
    }

    #[test]
    fn what_settles_a_balance_in_two_companies_stays_closed_to_the_assistant() {
        let lines = lines();

        for id in [
            "finance_intercompany_both_sides_register",
            "finance_intercompany_both_sides_reverse",
            "finance_intercompany_both_sides_terms",
            "finance_intercompany_differing_list",
            "finance_intercompany_settlement_preview",
            "finance_intercompany_settlement_register",
            "finance_intercompany_settlement_reverse",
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
            if reads && READ_BY_POST.contains(&operation.id.as_str()) {
                assert_eq!(class, Class::FullRead, "{}", operation.id);
                assert_eq!(operation.method, "POST", "{}", operation.id);
            } else if reads {
                assert_eq!(operation.method, "GET", "{}", operation.id);
            }
            if writes {
                assert_ne!(operation.method, "GET", "{}", operation.id);
            }
        }
    }

    #[test]
    fn the_note_s_previews_are_full_reads_and_its_issue_retry_and_cancel_sensitive_writes() {
        let lines = lines();

        for id in READ_BY_POST {
            assert_eq!(lines[id].class, Class::FullRead, "{id}");
            assert_ne!(lines[id].label, "-", "{id}");
        }
        for id in [
            "fiscal_invoice_issue",
            "fiscal_invoice_retry",
            "fiscal_invoice_cancel",
        ] {
            assert_eq!(lines[id].class, Class::WriteS, "{id}");
        }
        assert_eq!(lines["fiscal_invoice_cancel"].delete, Delete::Soft);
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
                assert!(
                    matches!(line.class, Class::Write | Class::Closed),
                    "{} (Q-A)",
                    operation.id
                );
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
                "finance_contract_attachment_remove",
                "finance_contract_link_remove",
                "finance_fixation_remove",
                "finance_service_contract_attachment_remove",
                "finance_service_ticket_link_remove",
                "fiscal_partner_tax_profile_update",
                "party_company_link_remove",
                "procurement_purchase_request_undo_buy",
                "procurement_purchase_request_undo_choice",
                "procurement_quote_remove",
                "tasks_attachment_remove",
                "tasks_task_step_remove",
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
            let condition = CONDITION_TO_LEAVE_THE_WAITING_LIST
                .iter()
                .find(|(waiting, _)| *waiting == id)
                .map_or("", |(_, condition)| condition);
            assert_eq!(lines[id].class, Class::Closed, "{id} {condition}");
            assert_ne!(lines[id].label, "-", "{id} keeps its label for the slice");
        }
        for (id, condition) in CONDITION_TO_LEAVE_THE_WAITING_LIST {
            assert!(WAITING_FOR_AN_ENRICHER.contains(&id), "{id}: {condition}");
        }
    }

    fn index() -> Operations {
        Operations::new(&serde_json::to_value(openapi::spec()).unwrap()).unwrap()
    }

    #[test]
    fn the_writes_of_partners_titles_are_still_the_four_of_slice_2() {
        let index = index();
        let id = "0190a8a8-7b1c-7c3e-8f00-000000000001";
        let found = |method: &str, path: &str| {
            index
                .of_path(method, path)
                .map(|(operation, _)| (operation.id.clone(), operation.class))
        };

        for (method, path, operation) in [
            ("POST", "/partners".to_string(), "party_partner_register"),
            ("PATCH", format!("/partners/{id}"), "party_partner_update"),
            ("POST", "/titles".to_string(), "finance_title_register"),
            ("PATCH", format!("/titles/{id}"), "finance_title_update"),
        ] {
            assert_eq!(
                found(method, &path),
                Some((operation.to_string(), Class::WritePt)),
                "{method} {path}"
            );
        }
        let write_pt = lines()
            .into_values()
            .filter(|line| line.class == Class::WritePt)
            .count();
        assert_eq!(write_pt, 4);
    }

    #[test]
    fn every_operation_is_found_by_its_route_and_by_a_path_of_its_route() {
        let index = index();
        let lines = lines();
        let mut found = 0;

        for operation in operations() {
            let path = concrete_uuid(&operation.path);
            let (by_route, parameters) = index
                .of_route(&operation.method, &operation.path, &path)
                .unwrap();
            let (by_path, same) = index.of_path(&operation.method, &path).unwrap();

            assert_eq!(by_route.id, operation.id);
            assert_eq!(by_path.id, operation.id, "{} {}", operation.method, path);
            assert_eq!(parameters, same);
            assert_eq!(by_route.class, lines[&operation.id].class);
            found += 1;
        }
        assert_eq!(found, lines.len());
    }

    #[test]
    fn a_route_template_is_found_whatever_its_parameters_are_called() {
        let index = index();
        let id = "0190a8a8-7b1c-7c3e-8f00-000000000001";

        let (operation, parameters) = index
            .of_route(
                "PATCH",
                "/partners/{partner_id}",
                &format!("/partners/{id}"),
            )
            .unwrap();

        assert_eq!(operation.id, "party_partner_update");
        assert_eq!(parameters.values().collect::<Vec<_>>(), [id]);
        assert!(index.of_route("HEAD", "/partners", "/partners").is_some());
        assert!(index.of_route("GET", "/nowhere", "/nowhere").is_none());
    }

    #[test]
    fn a_path_matches_whole_segments_and_prefers_a_literal_one() {
        let index = index();

        for path in [
            "/partners/",
            "/partners//x",
            "partners",
            "/partners/x/y/z/w",
            "",
        ] {
            assert!(
                index
                    .of_path("PATCH", path)
                    .is_none_or(|(operation, _)| operation.id != "party_partner_update"),
                "{path}"
            );
        }
        assert!(index.of_path("POST", "/partners/").is_none());
        let (operation, _) = index.of_path("POST", "/company/purge/cancel").unwrap();
        assert_eq!(operation.id, "party_company_cancel_purge");
        assert_eq!(operation.class, Class::Closed);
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
    fn every_write_names_what_the_member_needs_except_the_ones_its_usecase_decides() {
        let index = index();
        let mut decided_by_the_usecase = BTreeSet::new();

        for operation in operations() {
            let (found, _) = index
                .of_route(
                    &operation.method,
                    &operation.path,
                    &concrete_uuid(&operation.path),
                )
                .unwrap();
            if !matches!(found.class, Class::WritePt | Class::Write | Class::WriteS) {
                continue;
            }
            if found.requires == Requirement::Nothing {
                decided_by_the_usecase.insert(found.id.clone());
            }
        }

        assert_eq!(
            decided_by_the_usecase,
            BTreeSet::from(
                [
                    "auth_assistant_connection_remove",
                    "fiscal_invoice_import_confirm",
                    "fiscal_invoice_import_register",
                    "party_company_link_register",
                    "party_user_update",
                    "procurement_purchase_request_mark",
                    "procurement_purchase_request_register",
                    "procurement_purchase_request_unmark",
                    "procurement_quote_register",
                    "procurement_quote_update",
                    "tasks_attachment_remove",
                    "tasks_observation_register",
                    "tasks_routine_run_conclude",
                    "tasks_task_change_status",
                    "tasks_task_comment_register",
                    "tasks_task_comment_update",
                    "tasks_task_seen",
                    "tasks_task_step_register",
                    "tasks_task_step_remove",
                    "tasks_task_step_update",
                ]
                .map(str::to_string)
            )
        );
        let found =
            |method: &str, path: &str| index.of_path(method, path).unwrap().0.requires.clone();
        assert_eq!(
            found("POST", "/partners"),
            Requirement::Permission("partner:create".to_string())
        );
        assert_eq!(found("PUT", "/company/assistant"), Requirement::Owner);
    }

    #[test]
    fn a_requirement_is_the_first_permission_of_the_403_or_an_owner_only_route() {
        assert_eq!(
            Requirement::of(Some(
                "Missing `employee:create`, or `time_punch:update` with `user_id` (`forbidden`)"
            )),
            Requirement::Permission("employee:create".to_string())
        );
        assert_eq!(
            Requirement::of(Some("Only owner (`forbidden`)")),
            Requirement::Owner
        );
        assert_eq!(
            Requirement::of(Some("Only an owner changes it (`forbidden`)")),
            Requirement::Owner
        );
        assert_eq!(
            Requirement::of(Some("Not an owner cerealista (`forbidden`)")),
            Requirement::Nothing
        );
        assert_eq!(Requirement::of(None), Requirement::Nothing);
    }

    #[test]
    fn a_403_with_another_way_in_is_left_to_the_usecase() {
        for description in [
            "Not its sender nor holding `observation:update`, or an integration key (`forbidden`)",
            "Without `task:update`: a task he isn't responsible for, one that doesn't exist, or canceling or reopening (`forbidden`)",
            "Missing `observation:create` and, on a task, not its responsible, or an integration key (`forbidden`)",
            "Missing `partner:create`or anything else",
            "Missing `partner create` (`forbidden`)",
        ] {
            assert_eq!(
                Requirement::of(Some(description)),
                Requirement::Nothing,
                "{description}"
            );
        }
        for (description, permission) in [
            ("Missing `partner:create` (`forbidden`)", "partner:create"),
            (
                "Neither the owner nor `withdrawal:update` (`forbidden`)",
                "withdrawal:update",
            ),
            (
                "Missing `observation:update`, also for its author (`forbidden`)",
                "observation:update",
            ),
            (
                "Missing `movement:create` here or in the destination company (`forbidden`)",
                "movement:create",
            ),
        ] {
            assert_eq!(
                Requirement::of(Some(description)),
                Requirement::Permission(permission.to_string()),
                "{description}"
            );
        }
    }

    #[test]
    fn the_requirement_of_every_write_is_the_reviewed_snapshot() {
        let index = index();
        let mut lines: Vec<String> = operations()
            .into_iter()
            .filter_map(|operation| {
                let (found, _) = index
                    .of_route(
                        &operation.method,
                        &operation.path,
                        &concrete_uuid(&operation.path),
                    )
                    .unwrap();
                matches!(found.class, Class::WritePt | Class::Write | Class::WriteS)
                    .then(|| format!("{} {}", found.id, found.requires.label()))
            })
            .collect();
        lines.sort();

        let snapshot: Vec<&str> = include_str!("fixtures/assistant-requirements.txt")
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect();
        assert_eq!(
            lines, snapshot,
            "a write's 403 changed what the assistant's registration requires: review it and update app/src/fixtures/assistant-requirements.txt"
        );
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
}
