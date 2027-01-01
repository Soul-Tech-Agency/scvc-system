use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use chrono::NaiveDate;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, CallerKind, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::competence_mover::{
    ApplyRequest, CompetenceMover, PlanRequest, Planned, RecomputeScope, Recomputed,
};
use crate::application::usecases::{
    LabelIds, Labels, Ports, Repositories, brl, invalid, load_labels, rule, system_category,
};
use crate::enterprise::entities::monthly_withholding::{describe, guide_suffix};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::competence_plan::{
    GuideAmounts, GuideFigures, HeldBy, Outcome, Plan,
};
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::text::RECOMPUTE_NOTE;

const MAX_PURCHASE_IDS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecomputeMode {
    DryRun,
    Apply,
}

pub struct RecomputeCompetenceRequest {
    pub mode: String,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub purchase_ids: Option<Vec<Uuid>>,
    pub force: bool,
    pub note: Option<String>,
    pub plan_digest: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecomputeSummary {
    pub moves: usize,
    pub forced: usize,
    pub held: usize,
    pub emptying: usize,
    pub held_installments: usize,
    pub competence_only: usize,
    pub issue_date_unknown: usize,
    pub pending_cleared: usize,
}

impl RecomputeSummary {
    pub fn of(plan: &Plan) -> Self {
        let mut summary = Self::default();
        for outcome in plan.items.iter().filter_map(|item| item.outcome) {
            match outcome {
                Outcome::Move => summary.moves += 1,
                Outcome::ForcedMove => summary.forced += 1,
                Outcome::HeldLeavingSettled
                | Outcome::HeldEnteringSettled
                | Outcome::HeldPeriodClosed => summary.held += 1,
                Outcome::EmptyingSettledMonth => summary.emptying += 1,
                Outcome::HeldInstallments => summary.held_installments += 1,
                Outcome::CompetenceOnly => summary.competence_only += 1,
                Outcome::IssueDateUnknown => summary.issue_date_unknown += 1,
                Outcome::PendingCleared => summary.pending_cleared += 1,
                Outcome::AwaitingRecompute => {}
            }
        }
        summary
    }
}

pub struct RecomputeResult {
    pub mode: RecomputeMode,
    pub planned: Planned,
    pub summary: RecomputeSummary,
    pub tax_names: HashMap<Uuid, String>,
}

pub struct RecomputeCompetenceResponse {
    pub data: RecomputeResult,
    pub labels: Labels,
}

pub struct RecomputeCompetenceUseCase {
    repositories: Repositories,
    ports: Ports,
    mover: Arc<dyn CompetenceMover>,
}

fn mode_of(text: &str) -> Result<RecomputeMode, UseCaseError> {
    match text {
        "dry_run" => Ok(RecomputeMode::DryRun),
        "apply" => Ok(RecomputeMode::Apply),
        _ => Err(invalid("mode", "Informe dry_run ou apply.")),
    }
}

fn scope_of(request: &RecomputeCompetenceRequest) -> Result<RecomputeScope, UseCaseError> {
    match (request.from, request.to) {
        (Some(from), Some(to)) if from > to => {
            return Err(invalid("from", "A data inicial deve ser anterior à final."));
        }
        (Some(_), None) | (None, Some(_)) => {
            return Err(invalid(
                "from",
                "Informe as duas datas do período, ou nenhuma.",
            ));
        }
        _ => {}
    }
    let purchase_ids = request.purchase_ids.clone().unwrap_or_default();
    if purchase_ids.len() > MAX_PURCHASE_IDS {
        return Err(invalid(
            "purchase_ids",
            "Informe no máximo 500 compras de uma vez.",
        ));
    }
    let mut unique = purchase_ids.clone();
    unique.sort();
    unique.dedup();
    if unique.len() != purchase_ids.len() {
        return Err(invalid(
            "purchase_ids",
            "Uma compra foi informada mais de uma vez.",
        ));
    }
    Ok(RecomputeScope {
        from: request.from,
        to: request.to,
        purchase_ids: unique,
    })
}

/// Why what a guide holds stays on it (#172, AC-10 and AC-11); `None` only when it holds nothing.
pub fn guide_notice(guide: &GuideFigures) -> Option<String> {
    let held_by = guide.held_by?;
    let (paid, open) = (guide.before.paid, guide.before.open());
    if paid > 0 && open > 0 && guide.held > open {
        return Some(format!(
            "{} não cabem no que falta pagar desta guia ({}). A guia não muda. Confira com o contador.",
            brl(guide.held),
            brl(open)
        ));
    }
    let text = match held_by {
        _ if paid > 0 && open == 0 => {
            "Esta guia já foi paga inteira. O imposto fica nela. Confira com o contador."
        }
        HeldBy::Payment => {
            "Esta guia já tem pagamento. Sem o motivo do dono, o imposto fica nela. Simule com o motivo para ver se sai."
        }
        HeldBy::NewerGuide => {
            "Esta guia já tem pagamento e o mês já tem outra guia. O imposto fica nesta. Confira com o contador."
        }
        HeldBy::Installments => {
            "As parcelas desta guia, ou de outra guia da mesma compra, não deixam tirar o valor. Acerte as parcelas e simule de novo."
        }
        HeldBy::OtherGuide => {
            "A compra também tem imposto em outra guia, que não pode mudar. Os impostos de uma compra mudam de mês juntos, então esta guia também não muda."
        }
    };
    Some(text.to_string())
}

fn guides_json<'a>(
    guides: impl Iterator<Item = &'a GuideFigures>,
    amounts: impl Fn(&GuideFigures) -> GuideAmounts,
) -> Value {
    guides
        .map(|guide| {
            let amounts = amounts(guide);
            json!({
                "title_id": guide.guide_id,
                "tax_id": guide.tax_id,
                "month": guide.month,
                "number": guide.number,
                "amount": amounts.original,
                "reversed": amounts.reversed,
                "settled": amounts.paid,
            })
        })
        .collect()
}

/// The run's own record (Delta 1 §7), with the guides it changed (#172, AC-15): the note lives only
/// here, as a personal field that goes with any producer of the purchases answered.
pub fn run_action(actor: &Actor, request: &ApplyRequest, plan: &Plan) -> ActionPerformed {
    let summary = RecomputeSummary::of(plan);
    let scope = &request.plan.scope;
    let mut action = ActionPerformed::new(
        actor,
        "finance.purchase_withholding.recompute_competence",
        "company",
        request.plan.company_id,
    )
    .after(json!({
        "run_id": request.run_id,
        "scope": {
            "from": scope.from,
            "to": scope.to,
            "purchase_ids": scope.purchase_ids,
        },
        "force": request.plan.force,
        "note": request.note,
        "plan_digest": request.plan_digest,
        "summary": {
            "moves": summary.moves,
            "forced": summary.forced,
            "held": summary.held,
            "emptying": summary.emptying,
            "held_installments": summary.held_installments,
            "competence_only": summary.competence_only,
            "issue_date_unknown": summary.issue_date_unknown,
            "pending_cleared": summary.pending_cleared,
        },
    }))
    .read_permission("purchase:read");
    let changed = || {
        plan.guides
            .iter()
            .filter(|guide| guide.before != guide.after)
    };
    if let Some(after) = action.after.as_mut().filter(|_| changed().next().is_some()) {
        after["guides"] = guides_json(changed(), |guide| guide.after);
        action = action.before(json!({
            "guides": guides_json(
                changed().filter(|guide| guide.guide_id.is_some()),
                |guide| guide.before,
            ),
        }));
    }
    if request.note.is_some() {
        let producers: BTreeSet<Uuid> = plan
            .items
            .iter()
            .filter(|item| item.outcome.is_some())
            .map(|item| item.producer_id)
            .collect();
        action = action.personal_fields(["/note"]).subject_ids(producers);
    }
    action
}

impl RecomputeCompetenceUseCase {
    pub fn new(repositories: Repositories, ports: Ports, mover: Arc<dyn CompetenceMover>) -> Self {
        Self {
            repositories,
            ports,
            mover,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RecomputeCompetenceRequest,
    ) -> Result<RecomputeCompetenceResponse, UseCaseError> {
        if actor.caller().assistant_connection_id().is_some() {
            return Err(UseCaseError::Forbidden("assistant"));
        }
        if matches!(actor.caller().kind(), CallerKind::Integration(_)) {
            return Err(UseCaseError::Forbidden("owner"));
        }
        actor.require_owner()?;
        let mode = mode_of(&request.mode)?;
        let scope = scope_of(&request)?;
        let note = if request.force {
            Some(RECOMPUTE_NOTE.required(request.note.as_deref().unwrap_or_default())?)
        } else {
            RECOMPUTE_NOTE.optional(request.note.as_deref())?
        };
        let plan_request = PlanRequest {
            company_id: actor.company_id(),
            scope,
            force: request.force,
            today: today(),
        };
        let answer = match mode {
            RecomputeMode::DryRun => self.mover.dry_run(&plan_request).await?,
            RecomputeMode::Apply => {
                let Some(plan_digest) = request
                    .plan_digest
                    .map(|digest| digest.trim().to_string())
                    .filter(|digest| !digest.is_empty())
                else {
                    return Err(invalid("plan_digest", "Simule antes de aplicar."));
                };
                let category =
                    system_category(&self.repositories, actor, SystemCategory::WithheldTax).await?;
                self.mover
                    .apply(&ApplyRequest {
                        plan: plan_request,
                        plan_digest,
                        run_id: Uuid::now_v7(),
                        actor: actor.clone(),
                        category_id: category.id(),
                        note,
                    })
                    .await?
            }
        };
        let mut planned = match answer {
            Recomputed::Planned(planned) => planned,
            Recomputed::TooLarge(count) => {
                return Err(rule(
                    "recompute_too_large",
                    &format!(
                        "Há compras demais para recalcular de uma vez ({count}). Informe um período menor."
                    ),
                ));
            }
            Recomputed::NotFound => return Err(UseCaseError::NotFound("purchase")),
            Recomputed::PlanChanged => {
                return Err(UseCaseError::Conflict {
                    code: "recompute_plan_changed",
                    message: "Os dados mudaram desde a simulação. Simule de novo antes de aplicar."
                        .to_string(),
                });
            }
        };
        let mut tax_ids: Vec<Uuid> = planned
            .plan
            .months
            .iter()
            .map(|month| month.tax_id)
            .collect();
        tax_ids.sort();
        tax_ids.dedup();
        let tax_names: HashMap<Uuid, String> = if tax_ids.is_empty() {
            HashMap::new()
        } else {
            self.repositories
                .withholding_taxes
                .find_many(actor.company_id(), &tax_ids)
                .await?
                .into_iter()
                .map(|tax| (tax.id(), tax.name().to_string()))
                .collect()
        };
        for guide in &mut planned.plan.guides {
            if guide.description.is_none() {
                guide.description = tax_names
                    .get(&guide.tax_id)
                    .map(|name| describe(name, guide.month) + &guide_suffix(guide.number));
            }
        }
        let labels = load_labels(
            &self.repositories,
            &self.ports,
            actor.company_id(),
            LabelIds {
                partners: planned
                    .plan
                    .items
                    .iter()
                    .filter(|item| item.outcome.is_some())
                    .map(|item| item.producer_id)
                    .collect(),
                ..LabelIds::default()
            },
        )
        .await?;
        Ok(RecomputeCompetenceResponse {
            data: RecomputeResult {
                mode,
                summary: RecomputeSummary::of(&planned.plan),
                planned,
                tax_names,
            },
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::competence_mover::FakeCompetenceMover;
    use crate::application::usecases::fixtures::{Kit, assert_typed_text_is_personal, date};
    use crate::enterprise::value_objects::competence::Competence;
    use crate::enterprise::value_objects::competence_plan::PlanItem;

    fn request(mode: &str) -> RecomputeCompetenceRequest {
        RecomputeCompetenceRequest {
            mode: mode.to_string(),
            from: None,
            to: None,
            purchase_ids: None,
            force: false,
            note: None,
            plan_digest: None,
        }
    }

    fn usecase(kit: &Kit, mover: &Arc<FakeCompetenceMover>) -> RecomputeCompetenceUseCase {
        RecomputeCompetenceUseCase::new(kit.repositories.clone(), kit.ports.clone(), mover.clone())
    }

    fn invalid_field(result: Result<RecomputeCompetenceResponse, UseCaseError>) -> &'static str {
        match result {
            Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
            other => panic!("expected invalid, got {:?}", other.err()),
        }
    }

    #[tokio::test]
    async fn only_the_owner_recomputes_never_a_member_a_key_or_the_assistant() {
        let kit = Kit::new();
        let mover = Arc::new(FakeCompetenceMover::default());
        let usecase = usecase(&kit, &mover);
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            kit.company_id,
            BTreeSet::from(["purchase:update".to_string()]),
        );
        let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());

        let member = usecase
            .handle(
                &kit.member(&["purchase:update", "purchase:read"]),
                request("dry_run"),
            )
            .await;
        let integration = usecase.handle(&key, request("dry_run")).await;
        let through_assistant = usecase.handle(&assistant, request("dry_run")).await;

        assert!(matches!(member, Err(UseCaseError::Forbidden("owner"))));
        assert!(matches!(integration, Err(UseCaseError::Forbidden("owner"))));
        assert!(matches!(
            through_assistant,
            Err(UseCaseError::Forbidden("assistant"))
        ));
        assert!(mover.dry_runs.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_dry_run_hands_the_scope_and_writes_nothing() {
        let kit = Kit::new();
        let mover = Arc::new(FakeCompetenceMover::default());
        let purchase_id = Uuid::now_v7();

        let response = usecase(&kit, &mover)
            .handle(
                &kit.owner(),
                RecomputeCompetenceRequest {
                    from: Some(date("2026-09-01")),
                    to: Some(date("2026-10-31")),
                    purchase_ids: Some(vec![purchase_id]),
                    ..request("dry_run")
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.mode, RecomputeMode::DryRun);
        let runs = mover.dry_runs.lock().unwrap();
        assert_eq!(runs[0].company_id, kit.company_id);
        assert_eq!(runs[0].scope.purchase_ids, vec![purchase_id]);
        assert!(mover.applies.lock().unwrap().is_empty());
        assert!(kit.store.actions().is_empty());
    }

    #[tokio::test]
    async fn the_body_is_checked_before_anything_is_read() {
        let kit = Kit::new();
        let mover = Arc::new(FakeCompetenceMover::default());
        let usecase = usecase(&kit, &mover);
        let repeated = Uuid::now_v7();

        assert_eq!(
            invalid_field(usecase.handle(&kit.owner(), request("run")).await),
            "mode"
        );
        assert_eq!(
            invalid_field(
                usecase
                    .handle(
                        &kit.owner(),
                        RecomputeCompetenceRequest {
                            from: Some(date("2026-09-01")),
                            ..request("dry_run")
                        }
                    )
                    .await
            ),
            "from"
        );
        assert_eq!(
            invalid_field(
                usecase
                    .handle(
                        &kit.owner(),
                        RecomputeCompetenceRequest {
                            from: Some(date("2026-10-01")),
                            to: Some(date("2026-09-01")),
                            ..request("dry_run")
                        }
                    )
                    .await
            ),
            "from"
        );
        assert_eq!(
            invalid_field(
                usecase
                    .handle(
                        &kit.owner(),
                        RecomputeCompetenceRequest {
                            purchase_ids: Some(vec![repeated, repeated]),
                            ..request("dry_run")
                        }
                    )
                    .await
            ),
            "purchase_ids"
        );
        assert_eq!(
            invalid_field(
                usecase
                    .handle(
                        &kit.owner(),
                        RecomputeCompetenceRequest {
                            purchase_ids: Some((0..501).map(|_| Uuid::now_v7()).collect()),
                            ..request("dry_run")
                        }
                    )
                    .await
            ),
            "purchase_ids"
        );
        for note in [None, Some("   "), Some("a\u{7}b")] {
            assert_eq!(
                invalid_field(
                    usecase
                        .handle(
                            &kit.owner(),
                            RecomputeCompetenceRequest {
                                force: true,
                                note: note.map(str::to_string),
                                ..request("dry_run")
                            }
                        )
                        .await
                ),
                "note"
            );
        }
        let message = match usecase.handle(&kit.owner(), request("apply")).await {
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "plan_digest",
                message,
            })) => message,
            other => panic!("expected plan_digest, got {:?}", other.err()),
        };
        assert_eq!(message, "Simule antes de aplicar.");
        assert!(mover.dry_runs.lock().unwrap().is_empty());
        assert!(mover.applies.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_forced_apply_hands_the_digest_and_the_trimmed_note() {
        let kit = Kit::new();
        let mover = Arc::new(FakeCompetenceMover::default());

        usecase(&kit, &mover)
            .handle(
                &kit.owner(),
                RecomputeCompetenceRequest {
                    force: true,
                    note: Some("  Conferido com o contador  ".to_string()),
                    plan_digest: Some("abc".to_string()),
                    ..request("apply")
                },
            )
            .await
            .unwrap();

        let applies = mover.applies.lock().unwrap();
        assert!(applies[0].0.force);
        assert_eq!(applies[0].1, "abc");
        assert_eq!(applies[0].2.as_deref(), Some("Conferido com o contador"));
    }

    fn guide(paid: i64, held: i64) -> GuideFigures {
        let before = GuideAmounts {
            original: 48_900,
            reversed: 0,
            paid,
        };
        GuideFigures {
            tax_id: Uuid::nil(),
            month: date("2026-11-01"),
            number: 1,
            guide_id: Some(Uuid::now_v7()),
            version: Some(1),
            description: Some("Funrural retido em 11/2026".to_string()),
            before,
            after: before,
            held,
            held_by: (held > 0).then_some(HeldBy::Payment),
        }
    }

    #[test]
    fn a_guide_says_why_what_it_holds_cannot_leave_it() {
        for (paid, held, expected) in [
            (0, 0, None),
            (20_000, 0, None),
            (48_900, 0, None),
            (
                20_000,
                28_900,
                Some(
                    "Esta guia já tem pagamento. Sem o motivo do dono, o imposto fica nela. Simule com o motivo para ver se sai.",
                ),
            ),
            (
                20_000,
                32_600,
                Some(
                    "R$ 326,00 não cabem no que falta pagar desta guia (R$ 289,00). A guia não muda. Confira com o contador.",
                ),
            ),
            (
                48_900,
                16_300,
                Some("Esta guia já foi paga inteira. O imposto fica nela. Confira com o contador."),
            ),
        ] {
            assert_eq!(guide_notice(&guide(paid, held)).as_deref(), expected);
        }
        for (by, paid, text) in [
            (HeldBy::NewerGuide, 20_000, "o mês já tem outra guia"),
            (HeldBy::Installments, 0, "As parcelas desta guia"),
            (HeldBy::OtherGuide, 0, "imposto em outra guia"),
        ] {
            let mut held = guide(paid, 16_300);
            held.held_by = Some(by);
            assert!(guide_notice(&held).unwrap().contains(text));
        }
    }

    #[test]
    fn the_run_note_goes_with_each_producer_of_the_purchases_answered_once() {
        let actor = crate::application::usecases::fixtures::owner(Uuid::now_v7());
        let (joao, ana, untouched) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let purchased_on = date("2026-11-28");
        let item = |producer_id: Uuid, outcome: Option<Outcome>| PlanItem {
            purchase_id: Uuid::now_v7(),
            producer_id,
            purchased_on,
            competence: date("2026-11-01"),
            resolved: Some(date("2026-12-01")),
            source: None,
            warnings: vec![],
            amounts: vec![],
            reverted: vec![],
            leaves: vec![],
            outcome,
            before: Competence::of_purchase(purchased_on),
            after: None,
        };
        let mut items = vec![
            item(joao, Some(Outcome::ForcedMove)),
            item(ana, Some(Outcome::HeldLeavingSettled)),
            item(untouched, None),
        ];
        items.extend((0..4_997).map(|_| item(joao, Some(Outcome::Move))));
        let plan = Plan {
            items,
            ..Plan::default()
        };
        let request = |note: Option<&str>| ApplyRequest {
            plan: PlanRequest {
                company_id: actor.company_id(),
                scope: RecomputeScope::default(),
                force: note.is_some(),
                today: date("2026-12-10"),
            },
            plan_digest: "abc".to_string(),
            run_id: Uuid::now_v7(),
            actor: actor.clone(),
            category_id: Uuid::now_v7(),
            note: note.map(str::to_string),
        };

        let told = run_action(&actor, &request(Some("Conferido")), &plan);
        let silent = run_action(&actor, &request(None), &plan);

        let mut expected = vec![joao, ana];
        expected.sort();
        assert_eq!(told.subject_ids, expected);
        assert!(silent.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn the_mover_refusals_answer_their_codes() {
        let kit = Kit::new();
        for (answer, expected) in [
            (Recomputed::TooLarge(5_001), "recompute_too_large"),
            (Recomputed::PlanChanged, "recompute_plan_changed"),
            (Recomputed::NotFound, "not_found"),
        ] {
            let mover = Arc::new(FakeCompetenceMover::answering(answer));
            let error = usecase(&kit, &mover)
                .handle(
                    &kit.owner(),
                    RecomputeCompetenceRequest {
                        plan_digest: Some("abc".to_string()),
                        ..request("apply")
                    },
                )
                .await
                .err()
                .unwrap();
            let code = match &error {
                UseCaseError::Domain(DomainError::Rule { code, message }) => {
                    assert_eq!(
                        message,
                        "Há compras demais para recalcular de uma vez (5001). Informe um período menor."
                    );
                    *code
                }
                UseCaseError::Conflict { code, message } => {
                    assert_eq!(
                        message,
                        "Os dados mudaram desde a simulação. Simule de novo antes de aplicar."
                    );
                    *code
                }
                UseCaseError::NotFound("purchase") => "not_found",
                other => panic!("unexpected {other:?}"),
            };
            assert_eq!(code, expected);
        }
    }

    #[test]
    fn the_run_record_keeps_the_note_as_personal_and_counts_the_outcomes() {
        let actor = crate::application::usecases::fixtures::owner(Uuid::now_v7());
        let request = ApplyRequest {
            plan: PlanRequest {
                company_id: actor.company_id(),
                scope: RecomputeScope::default(),
                force: true,
                today: date("2026-11-25"),
            },
            plan_digest: "abc".to_string(),
            run_id: Uuid::now_v7(),
            actor: actor.clone(),
            category_id: Uuid::now_v7(),
            note: Some("Conferido".to_string()),
        };

        let action = run_action(&actor, &request, &Plan::default());

        assert_eq!(
            action.action,
            "finance.purchase_withholding.recompute_competence"
        );
        assert_eq!(action.entity, "company");
        assert_typed_text_is_personal(&action, &["Conferido"]);
        assert_eq!(action.read_permission.as_deref(), Some("purchase:read"));
        let after = action.after.unwrap();
        assert_eq!(after["note"], "Conferido");
        assert_eq!(after["plan_digest"], "abc");
        assert_eq!(after["summary"]["moves"], 0);
        assert!(after.get("guides").is_none());
        assert_eq!(action.before, None);

        let untouched = guide(48_900, 0);
        let mut reversed = guide(20_000, 0);
        reversed.after.reversed = 16_300;
        let mut opened = guide(0, 0);
        opened.guide_id = None;
        opened.number = 2;
        opened.before = GuideAmounts::default();
        let plan = Plan {
            guides: vec![untouched, reversed.clone(), opened],
            ..Plan::default()
        };

        let action = run_action(&actor, &request, &plan);

        let amounts = |guide: &Value| {
            [
                guide["title_id"].clone(),
                guide["amount"].clone(),
                guide["reversed"].clone(),
                guide["settled"].clone(),
            ]
        };
        let shown = |state: Option<Value>| -> Vec<[Value; 4]> {
            state.unwrap()["guides"]
                .as_array()
                .unwrap()
                .iter()
                .map(amounts)
                .collect()
        };
        let id = json!(reversed.guide_id);
        assert_typed_text_is_personal(&action, &["Conferido"]);
        assert_eq!(
            shown(action.before),
            [[id.clone(), json!(48_900), json!(0), json!(20_000)]]
        );
        assert_eq!(
            shown(action.after),
            [
                [id, json!(48_900), json!(16_300), json!(20_000)],
                [Value::Null, json!(48_900), json!(0), json!(0)]
            ]
        );
    }
}
