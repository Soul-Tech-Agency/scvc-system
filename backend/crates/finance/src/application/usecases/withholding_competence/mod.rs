pub mod recompute;
pub mod refresh;

use std::collections::BTreeMap;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shared_kernel::Caller;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::application::repositories::traits::competence_mover::PlanRequest;
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::competence_plan::{Plan, PlanItem};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompetenceTrigger {
    Document,
    FiscalNote,
    Recompute,
}

impl CompetenceTrigger {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::FiscalNote => "fiscal_note",
            Self::Recompute => "recompute",
        }
    }
}

pub fn competence_json(competence: &Competence) -> Value {
    let pending = competence.pending();
    json!({
        "competence": competence.month(),
        "competence_source": competence.source().as_str(),
        "competence_pending": pending.map(|pending| pending.month()),
        "competence_pending_reason": pending.map(|pending| pending.reason().as_str()),
    })
}

/// Who and why a competence change is recorded for (ADR 0028 D8, Delta 1 §7, Delta 2 §2).
pub struct CompetenceAudit {
    pub caller: Caller,
    pub company_id: Uuid,
    pub assistant_connection_id: Option<Uuid>,
    pub trigger: CompetenceTrigger,
    pub run_id: Option<Uuid>,
    pub forced: bool,
    pub replay: bool,
    pub requested_by: Option<Uuid>,
}

impl CompetenceAudit {
    pub fn from_action(action: &ActionPerformed, trigger: CompetenceTrigger) -> Option<Self> {
        Some(Self {
            caller: Caller::new(action.request_id, action.actor),
            company_id: action.company_id?,
            assistant_connection_id: action.assistant_connection_id,
            trigger,
            run_id: None,
            forced: false,
            replay: false,
            requested_by: None,
        })
    }
}

/// One `finance.purchase.competence_change` per purchase the plan changes. `months` are the
/// purchase's own month deltas (`months_json` shape); `subjects` the producer and the payees.
pub fn competence_action(
    audit: &CompetenceAudit,
    item: &PlanItem,
    months: Value,
    subjects: Vec<Uuid>,
) -> Option<ActionPerformed> {
    let after = item.after.as_ref()?;
    let mut action = ActionPerformed::new(
        &audit.caller,
        "finance.purchase.competence_change",
        "purchase",
        item.purchase_id,
    )
    .before(competence_json(&item.before))
    .after(json!({
        "competence": competence_json(after),
        "outcome": item.outcome.map(|outcome| outcome.as_str()),
        "withholding_months": months,
        "reverted_tax_ids": item.reverted,
        "trigger": audit.trigger.as_str(),
        "forced": audit.forced,
        "replay": audit.replay,
        "run_id": audit.run_id,
        "requested_by": audit.requested_by,
    }))
    .subject_ids(subjects)
    .read_permission("purchase:read");
    action.company_id = Some(audit.company_id);
    action.assistant_connection_id = audit.assistant_connection_id;
    Some(action)
}

fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, &Value> = map.iter().collect();
            let fields: Vec<String> = sorted
                .into_iter()
                .map(|(key, value)| format!("{}:{}", Value::String(key.clone()), canonical(value)))
                .collect();
            format!("{{{}}}", fields.join(","))
        }
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", items.join(","))
        }
        other => other.to_string(),
    }
}

/// Delta 1 §7 (I-1): lowercase hex SHA-256 over the canonical JSON of the ordered plan.
pub fn plan_digest(request: &PlanRequest, plan: &Plan) -> String {
    let mut purchase_ids = request.scope.purchase_ids.clone();
    purchase_ids.sort();
    purchase_ids.dedup();
    let mut items: Vec<&PlanItem> = plan
        .items
        .iter()
        .filter(|item| item.outcome.is_some())
        .collect();
    items.sort_by_key(|item| item.purchase_id);
    let mut months: Vec<_> = plan.months.iter().collect();
    months.sort_by_key(|month| (month.tax_id, month.month));
    let mut value = json!({
        "v": 1,
        "company_id": request.company_id,
        "scope": {
            "from": request.scope.from,
            "to": request.scope.to,
            "purchase_ids": purchase_ids,
        },
        "force": request.force,
        "items": items.iter().map(|item| {
            let mut amounts = item.amounts.clone();
            amounts.sort();
            json!({
                "purchase_id": item.purchase_id,
                "competence": item.competence,
                "resolved": item.resolved,
                "outcome": item.outcome.map(|outcome| outcome.as_str()),
                "reverted": item.reverted,
                "amounts": amounts.iter().map(|(tax_id, amount)| json!({
                    "tax_id": tax_id,
                    "amount": amount,
                })).collect::<Vec<_>>(),
            })
        }).collect::<Vec<_>>(),
        "months": months.iter().map(|month| json!({
            "tax_id": month.tax_id,
            "month": month.month,
            "withheld_before": month.withheld_before,
            "settled": month.settled,
            "payable_version": month.payable_version,
        })).collect::<Vec<_>>(),
    });
    if !plan.guides.is_empty() {
        value["guides"] = plan
            .guides
            .iter()
            .map(|guide| {
                json!({
                    "title_id": guide.guide_id,
                    "version": guide.version,
                    "settled": guide.before.paid,
                    "amount": guide.after.original,
                    "reversed": guide.after.reversed,
                })
            })
            .collect();
    }
    hex::encode(Sha256::digest(canonical(&value).as_bytes()))
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::application::repositories::traits::competence_mover::RecomputeScope;
    use crate::enterprise::value_objects::competence_plan::{
        GuideAmounts, GuideFigures, MonthFigures, Outcome,
    };

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn request(force: bool, ids: Vec<Uuid>) -> PlanRequest {
        PlanRequest {
            company_id: Uuid::nil(),
            scope: RecomputeScope {
                from: None,
                to: None,
                purchase_ids: ids,
            },
            force,
            today: date("2026-11-25"),
        }
    }

    fn plan(settled: i64) -> Plan {
        let purchased_on = date("2026-09-28");
        Plan {
            items: vec![PlanItem {
                purchase_id: Uuid::from_u128(7),
                producer_id: Uuid::from_u128(8),
                purchased_on,
                competence: date("2026-09-01"),
                resolved: Some(date("2026-10-01")),
                source: None,
                warnings: vec![],
                amounts: vec![(Uuid::from_u128(1), 48_900)],
                reverted: vec![],
                leaves: vec![],
                outcome: Some(Outcome::Move),
                before: Competence::of_purchase(purchased_on),
                after: None,
            }],
            months: vec![MonthFigures {
                tax_id: Uuid::from_u128(1),
                month: date("2026-09-01"),
                withheld_before: 48_900,
                withheld_after: 0,
                payable_id: None,
                payable_version: Some(3),
                payable_before: 48_900,
                payable_after: 0,
                settled,
                overpaid_after: 0,
                delta: -48_900,
                held_difference: 0,
            }],
            guides: vec![],
        }
    }

    #[test]
    fn the_digest_is_stable_and_changes_with_the_plan_the_force_and_the_scope() {
        let base = plan_digest(&request(false, vec![]), &plan(0));

        assert_eq!(base.len(), 64);
        assert!(
            base.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert_eq!(base, plan_digest(&request(false, vec![]), &plan(0)));
        assert_ne!(base, plan_digest(&request(false, vec![]), &plan(1)));
        assert_ne!(base, plan_digest(&request(true, vec![]), &plan(0)));
        assert_ne!(
            base,
            plan_digest(&request(false, vec![Uuid::nil()]), &plan(0))
        );
    }

    #[test]
    fn a_payment_on_any_guide_changes_the_digest() {
        let of = |paid: i64| {
            let before = GuideAmounts {
                original: 48_900,
                reversed: 0,
                paid,
            };
            Plan {
                guides: vec![GuideFigures {
                    tax_id: Uuid::from_u128(1),
                    month: date("2026-09-01"),
                    number: 1,
                    guide_id: Some(Uuid::from_u128(3)),
                    version: Some(1),
                    description: None,
                    before,
                    after: before,
                    held: 0,
                    held_by: None,
                }],
                ..plan(0)
            }
        };
        let request = request(true, vec![]);

        assert_ne!(plan_digest(&request, &of(0)), plan_digest(&request, &of(1)));
        assert_ne!(
            plan_digest(&request, &of(0)),
            plan_digest(&request, &plan(0))
        );
    }

    #[test]
    fn the_scope_ids_are_sorted_and_deduplicated_in_the_digest() {
        let one = Uuid::from_u128(1);
        let two = Uuid::from_u128(2);

        assert_eq!(
            plan_digest(&request(false, vec![two, one, two]), &plan(0)),
            plan_digest(&request(false, vec![one, two]), &plan(0))
        );
    }

    #[test]
    fn canonical_json_sorts_keys_without_whitespace() {
        assert_eq!(
            canonical(&json!({"b": 1, "a": [true, null, "x"]})),
            r#"{"a":[true,null,"x"],"b":1}"#
        );
    }
}
