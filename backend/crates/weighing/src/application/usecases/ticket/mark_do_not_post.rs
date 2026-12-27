use std::sync::Arc;

use chrono::Utc;
use rust_decimal::Decimal;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Detailed, DetailedStatus, PathMessage, UseCaseError};
use uuid::Uuid;

use super::covering_exits::available;
use super::{MARK_REASON, TicketAliasMap, TicketLabels, TicketSources, rule, stock_and_mark_json};
use crate::application::repositories::traits::ticket_repository::{
    CoveringExit, ExitChoice, MarkWrite, Recorded, TicketRepository,
};
use crate::enterprise::entities::ticket::Ticket;
use crate::enterprise::value_objects::do_not_post::{CoveringExitKind, DoNotPost, kilograms_text};
use crate::enterprise::value_objects::reason::Reason;
use crate::enterprise::value_objects::weights::{kilograms, moment};

const CHOOSE_EXIT: &str = "Escolha a saída já lançada desta carga.";
const NO_EXIT: &str = "Não há saída lançada à mão para esta carga. Lance o ticket no estoque.";
const ALL_USED: &str = "As saídas lançadas à mão mais próximas desta carga já cobrem outros tickets e não têm mais quantidade.";
const USED_EXIT: &str =
    "Esta saída já cobre outros tickets e não tem mais quantidade. Escolha outra saída.";

pub struct MarkDoNotPostRequest {
    pub id: Uuid,
    pub exit: Option<(CoveringExitKind, Uuid)>,
    pub reason: String,
    /// The difference in kilograms the person saw; none when the weights are equal.
    pub confirmed_difference_kg: Option<Decimal>,
    /// The ticket deleted at the scale that gives its exit to this one (AC-19).
    pub moved_from: Option<Uuid>,
}

pub struct MarkDoNotPostResponse {
    pub data: Ticket,
    pub labels: TicketLabels,
}

pub struct MarkDoNotPostUseCase {
    ticket_repository: Arc<dyn TicketRepository>,
    sources: TicketSources,
}

fn difference_message(grams: i64) -> String {
    if grams == 0 {
        return "O ticket e a saída digitada têm agora o mesmo peso. Confira e marque de novo."
            .to_string();
    }
    let side = if grams > 0 { "a mais" } else { "a menos" };
    format!(
        "O ticket tem {} kg {side} que a saída digitada. O estoque fica com o que foi digitado.",
        kilograms_text(grams)
    )
}

/// The difference of now goes in `details` too: the person may not see the exit's quantity.
fn other_difference(grams: i64) -> UseCaseError {
    Detailed::new(
        DetailedStatus::UnprocessableEntity,
        "covering_exit_difference",
        difference_message(grams),
    )
    .with_details(vec![PathMessage::new(
        "confirmed_difference_kg",
        kilograms(grams).to_string(),
    )])
    .into()
}

fn not_movable() -> UseCaseError {
    rule(
        "exit_not_movable",
        "Só a saída de um ticket da mesma carga, marcado «Não lançar» e excluído na balança, passa para este ticket.",
    )
}

/// The ticket ends its mark against `choice` and gives the exit to `ticket`.
fn released(other: &Ticket, ticket: &Ticket, choice: &ExitChoice) -> Result<Ticket, UseCaseError> {
    let covered = other
        .stock()
        .mark()
        .is_some_and(|mark| (mark.covered_by, mark.covered_by_id) == (choice.kind, choice.id));
    if !covered || ticket.load_key().is_none() || other.load_key() != ticket.load_key() {
        return Err(not_movable());
    }
    if !other.held_by_scale_removal() {
        return Err(rule(
            "exit_not_movable",
            &format!(
                "O ticket {} ainda existe na balança e fica com a saída dele. Escolha outra saída ou lance este ticket.",
                other.scale_code()
            ),
        ));
    }
    let mut other = other.clone();
    other.release_do_not_post();
    Ok(other)
}

fn moved_json(ticket: &Ticket) -> Value {
    json!({ "ticket_id": ticket.id(), "scale_code": ticket.scale_code() })
}

impl MarkDoNotPostUseCase {
    pub fn new(ticket_repository: Arc<dyn TicketRepository>, sources: TicketSources) -> Self {
        Self {
            ticket_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: MarkDoNotPostRequest,
    ) -> Result<MarkDoNotPostResponse, UseCaseError> {
        actor.require("ticket:update")?;
        let user_id = actor.user_id().ok_or(UseCaseError::Forbidden("user"))?;

        let ticket = self.ticket(actor, request.id).await?;
        let aliases =
            TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[&ticket]).await?;
        let links = aliases.links(&ticket);
        ticket.ensure_markable(&links)?;
        let reason = Reason::of_mark(&request.reason)?;
        let Some((kind, id)) = request.exit else {
            let found =
                available(self.ticket_repository.as_ref(), &ticket, links.product_id).await?;
            let message = if found.all_used {
                ALL_USED
            } else if found.options.is_empty() {
                NO_EXIT
            } else {
                CHOOSE_EXIT
            };
            return Err(rule("covering_exit_required", message));
        };
        let choice = ExitChoice {
            company_id: actor.company_id(),
            kind,
            id,
        };
        let leaving = match request.moved_from {
            Some(id) => Some(self.ticket(actor, id).await?),
            None => None,
        };
        let partner_ids = aliases.partner_ids(&ticket);
        let leaving_partner_ids = match &leaving {
            Some(other) => {
                TicketAliasMap::load(&self.sources.aliases, actor.company_id(), &[other])
                    .await?
                    .partner_ids(other)
            }
            None => Vec::new(),
        };
        let moved = leaving
            .as_ref()
            .map(|other| released(other, &ticket, &choice))
            .transpose()?;

        let decide = |exit: Option<&CoveringExit>| -> Result<MarkWrite, UseCaseError> {
            let Some(exit) = exit.filter(|exit| Some(exit.product_id) == links.product_id) else {
                return Err(rule("covering_exit_required", CHOOSE_EXIT));
            };
            let free = exit.free_grams(moved.as_ref().map(Ticket::id));
            if free == 0 {
                return Err(rule("covering_exit_used", USED_EXIT));
            }
            let difference = ticket.final_weight_grams() - free;
            if request.confirmed_difference_kg.unwrap_or_default() != kilograms(difference) {
                return Err(other_difference(difference));
            }
            let mut marked = ticket.clone();
            marked.mark_do_not_post(DoNotPost {
                at: moment(Utc::now()),
                user_id,
                reason: reason.as_str().to_string(),
                covered_by: kind,
                covered_by_id: id,
                covered_quantity_grams: Some(free),
            });
            let record = |name: &str, before: &Ticket, after: &Ticket, extra: Option<Value>| {
                let subjects = if after.id() == ticket.id() {
                    &partner_ids
                } else {
                    &leaving_partner_ids
                };
                let mut value = stock_and_mark_json(after);
                value["exit_quantity_kg"] = json!(kilograms(exit.quantity_grams).to_string());
                if let Some(Value::Object(extra)) = extra {
                    for (field, moved) in extra {
                        value[field] = moved;
                    }
                    value["note"] = json!(format!(
                        "A saída passou para o ticket {}",
                        ticket.scale_code()
                    ));
                }
                Recorded {
                    action: ActionPerformed::new(actor, name, "ticket", after.id())
                        .before(stock_and_mark_json(before))
                        .after(value)
                        .personal_fields(vec![MARK_REASON.to_string()])
                        .subject_ids(subjects.iter().copied()),
                    events: Vec::new(),
                }
            };
            let mut records = vec![record(
                "weighing.ticket.do_not_post",
                &ticket,
                &marked,
                leaving
                    .as_ref()
                    .map(|other| json!({ "moved_from": moved_json(other) })),
            )];
            if let (Some(before), Some(after)) = (&leaving, &moved) {
                records.push(record(
                    "weighing.ticket.do_not_post_moved",
                    before,
                    after,
                    Some(json!({ "moved_to": moved_json(&ticket) })),
                ));
            }
            Ok(MarkWrite {
                ticket: marked,
                moved_from: moved.clone(),
                records,
            })
        };
        let data = self
            .ticket_repository
            .mark_do_not_post(&choice, &decide)
            .await?;

        let labels = TicketLabels::load(&self.sources, actor.company_id(), &[&data]).await?;
        Ok(MarkDoNotPostResponse { data, labels })
    }

    async fn ticket(&self, actor: &Actor, id: Uuid) -> Result<Ticket, UseCaseError> {
        self.ticket_repository
            .find_by_id(actor.company_id(), id)
            .await?
            .ok_or(UseCaseError::NotFound("ticket"))
    }
}
