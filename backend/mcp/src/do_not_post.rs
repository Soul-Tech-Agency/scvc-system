//! #150 AC-15: "Não lançar" by the assistant. The exit is the person's choice: a preview without
//! one lists the candidates and asks; a preview with one shows it and both weights.

use chrono::{DateTime, FixedOffset};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::api::{Identity, ToolFailure};
use crate::enrichers::{Enriched, kilograms, record_path, shown_name};
use crate::privacy::{self, Employees};
use crate::tools::Assistant;

pub const MARK: &str = "weighing_ticket_do_not_post";
pub const UNDO: &str = "weighing_ticket_do_not_post_undo";
pub const REPOST: &str = "weighing_ticket_repost";
const CANDIDATES: &str = "weighing_ticket_covering_exit_list";
const LISTED: usize = 10;

const IN_STOCK: &str = "Desfaça o lançamento do ticket no estoque antes de marcar “Não lançar”.";
const CHOOSE: &str = "Escolha a saída já lançada desta carga.";
const ASK_EXIT: &str = "Mostre as saídas ao membro e pergunte qual delas é a desta carga. Nunca escolha por ele, nem quando houver só uma.";
const NONE_FREE: &str =
    "Não encontrei saída lançada à mão com quantidade livre para cobrir este ticket.";
const HIDDEN: &str =
    "A sua permissão não mostra a quantidade desta saída, e a prévia precisa dela. Faça pela tela.";
const NOT_MARKED: &str = "Este ticket não está marcado “Não lançar”.";
const MARKS: &str = "Ao confirmar, o ticket não vai para o estoque e não gera venda.";
const UNDOES: &str =
    "O ticket vai tirar o grão do estoque. Se a saída digitada continuar, o grão sai duas vezes.";
const ANOTHER_LOAD: &str =
    "Só confirme se for outra carga: o ticket vai para o estoque mesmo assim.";
const ASK_LOAD: &str =
    "Pergunte ao membro se é outra carga. Só envie post_anyway depois que ele disser que é.";
const COMPANY_EXIT: &str =
    "Se o estoque da companhia não tiver essa quantidade, ele fica negativo.";

fn blocked(code: &str, message: &str, hint: Option<&str>, lines: Vec<String>) -> Enriched {
    Enriched {
        lines: std::iter::once(message.to_owned()).chain(lines).collect(),
        blocked: Some(json!({ "code": code, "message": message, "hint": hint })),
        ..Enriched::default()
    }
}

/// The API's kilograms (`"29500"`, `"-0.5"`) in grams.
fn grams(value: &Value) -> Option<i64> {
    let text = value.as_str()?;
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, text),
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    if fraction.len() > 3 {
        return None;
    }
    let whole = whole.parse::<i64>().ok()?.checked_mul(1000)?;
    let fraction = format!("{fraction:0<3}").parse::<i64>().ok()?;
    Some(sign * whole.checked_add(fraction)?)
}

fn weight(value: &Value) -> String {
    grams(value).map_or_else(|| "peso não informado".to_owned(), kilograms)
}

/// The day of a moment in Brasília, as the screens show it.
fn day(moment: &Value) -> String {
    moment
        .as_str()
        .and_then(|moment| DateTime::parse_from_rfc3339(moment).ok())
        .zip(FixedOffset::west_opt(3 * 3600))
        .map_or_else(
            || "data não informada".to_owned(),
            |(moment, brasilia)| {
                moment
                    .with_timezone(&brasilia)
                    .format("%d/%m/%Y")
                    .to_string()
            },
        )
}

fn ticket_line(ticket: &Value) -> String {
    let product = shown_name(&ticket["product"]["product_name"])
        .or_else(|| shown_name(&ticket["product"]["name"]))
        .unwrap_or_else(|| "produto não informado".to_owned());
    format!(
        "Ticket {}, de {}: {product}, {}",
        shown_name(&ticket["scale_code"]).unwrap_or_else(|| "sem código".to_owned()),
        day(&ticket["second_weighing_at"]),
        weight(&ticket["final_weight_kg"])
    )
}

fn exit_text(exit: &Value) -> String {
    let what = match shown_name(&exit["code"]) {
        Some(code) => format!("ticket manual {code}"),
        None => "saída digitada".to_owned(),
    };
    let buyer =
        shown_name(&exit["partner_name"]).unwrap_or_else(|| "comprador não informado".to_owned());
    let left = match (grams(&exit["quantity_kg"]), grams(&exit["free_kg"])) {
        (Some(quantity), Some(free)) if free < quantity => {
            format!(" (restam {})", kilograms(free))
        }
        _ => String::new(),
    };
    format!(
        "{what} de {}, {buyer}, {}{left}",
        day(&exit["occurred_at"]),
        weight(&exit["quantity_kg"])
    )
}

fn difference_line(grams: i64) -> String {
    let side = match grams {
        0 => return "O ticket e a saída digitada têm o mesmo peso.".to_owned(),
        1.. => "a mais",
        _ => "a menos",
    };
    format!(
        "O ticket tem {} {side} que a saída digitada. O estoque fica com o que foi digitado.",
        kilograms(grams.saturating_abs())
    )
}

fn ask(exits: &[Value]) -> Enriched {
    if exits.is_empty() {
        return blocked("covering_exit_required", NONE_FREE, None, Vec::new());
    }
    let mut lines: Vec<String> = exits
        .iter()
        .take(LISTED)
        .map(|exit| format!("Pode ser: {}", exit_text(exit)))
        .collect();
    if exits.len() > LISTED {
        lines.push(format!("E mais {}.", exits.len() - LISTED));
    }
    Enriched {
        detail: json!({ "covering_exits": exits }),
        ..blocked("covering_exit_required", CHOOSE, Some(ASK_EXIT), lines)
    }
}

fn same_id(left: &Value, right: &Value) -> bool {
    let id = |value: &Value| value.as_str().and_then(|id| Uuid::parse_str(id).ok());
    id(left).is_some() && id(left) == id(right)
}

fn marked(ticket: &Value, listed: &Value, body: &Value) -> Enriched {
    if matches!(
        ticket["stock_status"].as_str(),
        Some("requested" | "posted" | "reversal_requested")
    ) {
        return blocked("ticket_in_stock", IN_STOCK, None, Vec::new());
    }
    let exits = listed["data"].as_array().map_or(&[][..], Vec::as_slice);
    let Some(exit) = exits.iter().find(|exit| {
        exit["covered_by"] == body["covered_by"]
            && same_id(&exit["covered_by_id"], &body["covered_by_id"])
    }) else {
        return ask(exits);
    };
    let (Some(_), Some(difference)) = (grams(&exit["free_kg"]), grams(&exit["difference_kg"]))
    else {
        return blocked("forbidden", HIDDEN, None, Vec::new());
    };
    let mut lines = vec![
        ticket_line(ticket),
        format!("Já lançado à mão: {}", exit_text(exit)),
    ];
    let moved_from = &exit["moved_from_ticket_id"];
    if !moved_from.is_null() {
        let code = exit["covers"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|covered| same_id(&covered["ticket_id"], moved_from))
            .and_then(|covered| shown_name(&covered["scale_code"]))
            .unwrap_or_else(|| "sem código".to_owned());
        lines.push(format!(
            "A saída passa do ticket {code}, excluído na balança, para este ticket."
        ));
    }
    lines.push(difference_line(difference));
    if exits.len() > 1 || listed["has_more"] == true {
        lines.push("Há outras saídas que podem cobrir este ticket. Confira se é esta.".to_owned());
    }
    lines.push(MARKS.to_owned());
    let mut sent = body.clone();
    if let Some(fields) = sent.as_object_mut() {
        fields.remove("confirmed_difference_kg");
    }
    if difference != 0 {
        sent["confirmed_difference_kg"] = exit["difference_kg"].clone();
    }
    sent["moved_from_ticket_id"] = moved_from.clone();
    Enriched {
        lines,
        body: Some(sent),
        ..Enriched::default()
    }
}

fn undone(ticket: &Value) -> Enriched {
    let mark = &ticket["do_not_post"];
    if mark.is_null() {
        return blocked("ticket_not_marked", NOT_MARKED, None, Vec::new());
    }
    let mut lines = vec![ticket_line(ticket)];
    if mark["exit"].is_object() {
        lines.push(format!("Já lançado à mão: {}", exit_text(&mark["exit"])));
    }
    lines.push(UNDOES.to_owned());
    lines.extend(company_exit(ticket).map(str::to_owned));
    Enriched {
        lines,
        ..Enriched::default()
    }
}

/// What to say of an exit of the company's own grain: a load enters whatever the balance.
fn company_exit(ticket: &Value) -> Option<&'static str> {
    let own = ticket["participants"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|participant| {
            participant["partner_type"] == "producer" && participant["own_stock"] == true
        });
    (own && ticket["direction"] == "outbound" && ticket["product"]["product_category"] == "grain")
        .then_some(COMPANY_EXIT)
}

/// The repost of a ticket held beside a marked one, or beside a typed or weighed twin already in
/// the stock, waits for the person's answer. `post_anyway`
/// is dropped when there was no warning to show.
pub fn reposted(ticket: Option<&Value>, body: &Value) -> Enriched {
    let warnings: Vec<String> = ticket
        .and_then(|ticket| ticket["possible_duplicates"].as_array())
        .into_iter()
        .flatten()
        .map(|other| {
            let held = if other["do_not_post"] == true {
                "marcado “Não lançar”"
            } else {
                "do mesmo caminhão e dia, já no estoque"
            };
            let removed = if other["removed_at_scale"] == true {
                " e excluído na balança"
            } else {
                ""
            };
            format!(
                "Possível duplicado do ticket {}, {held}{removed}.",
                shown_name(&other["scale_code"]).unwrap_or_else(|| "sem código".to_owned())
            )
        })
        .collect();
    let anyway = body["post_anyway"] == true;
    let below_zero = ticket
        .and_then(|ticket| Some([ticket_line(ticket), company_exit(ticket)?.to_owned()]))
        .into_iter()
        .flatten();
    if warnings.is_empty() {
        let mut sent = body.clone();
        if let Some(fields) = sent.as_object_mut() {
            fields.remove("post_anyway");
        }
        return Enriched {
            lines: below_zero.collect(),
            body: anyway.then_some(sent),
            ..Enriched::default()
        };
    }
    if !anyway {
        return blocked(
            "possible_duplicate",
            &warnings.join(" "),
            Some(ASK_LOAD),
            Vec::new(),
        );
    }
    Enriched {
        lines: warnings
            .into_iter()
            .chain([ANOTHER_LOAD.to_owned()])
            .chain(below_zero)
            .collect(),
        ..Enriched::default()
    }
}

impl Assistant {
    pub(crate) async fn mark_do_not_post(
        &self,
        identity: &Identity,
        employees: &Employees,
        path_args: &Map<String, Value>,
        body: &Value,
        ticket: Option<&Value>,
    ) -> Result<Enriched, ToolFailure> {
        let ticket = ticket.ok_or_else(|| ToolFailure::new(privacy::UNAVAILABLE))?;
        let path = record_path("tickets", &path_args["id"])?;
        let mut listed = self
            .state
            .api
            .get_json(identity, &format!("{path}/covering-exits"))
            .await?;
        privacy::filter_employees(CANDIDATES, &mut listed, employees).map_err(ToolFailure::new)?;
        privacy::apply_full(CANDIDATES, &mut listed).map_err(ToolFailure::new)?;
        Ok(marked(ticket, &listed, body))
    }

    pub(crate) async fn undo_do_not_post(
        &self,
        identity: &Identity,
        employees: &Employees,
        path_args: &Map<String, Value>,
    ) -> Result<Enriched, ToolFailure> {
        let path = record_path("tickets", &path_args["id"])?;
        Ok(undone(&self.record(identity, employees, &path).await?))
    }
}
