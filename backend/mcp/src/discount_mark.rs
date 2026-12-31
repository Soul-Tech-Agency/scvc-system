//! A moisture mark that also reaches the tickets already received (Received tickets in
//! `crates/weighing/docs/linking.md`): the preview reads how many change, says it, and sends the
//! numbers it showed, never the model's.

use serde_json::{Map, Value};

use crate::api::{Identity, ToolFailure};
use crate::enrichers::{Enriched, record_path};
use crate::privacy;
use crate::tools::Assistant;

pub const UPDATE: &str = "weighing_discount_alias_update";
const TICKETS: &str = "received_tickets";
const TWO_MOISTURES: &str = "received_with_two_moistures";

fn lines(tickets: i64, with_two_moistures: i64) -> Vec<String> {
    let changed = match tickets {
        0 => "Nenhum ticket já lançado muda.".to_owned(),
        1 => "Isto muda a secagem e a taxa de 1 ticket já lançado.".to_owned(),
        _ => format!("Isto muda a secagem e a taxa de {tickets} tickets já lançados."),
    };
    let unbilled = match (tickets, with_two_moistures) {
        (_, 0) => None,
        (1, _) => Some("Ele fica com duas umidades e deixa de ser cobrado.".to_owned()),
        (_, 1) => Some("1 deles fica com duas umidades e deixa de ser cobrado.".to_owned()),
        _ => Some(format!(
            "{with_two_moistures} deles ficam com duas umidades e deixam de ser cobrados."
        )),
    };
    std::iter::once(changed).chain(unbilled).collect()
}

impl Assistant {
    pub(crate) async fn discount_mark(
        &self,
        identity: &Identity,
        path_args: &Map<String, Value>,
        body: &Value,
        before: Option<&Value>,
    ) -> Result<Enriched, ToolFailure> {
        if body[TICKETS].is_null() && body[TWO_MOISTURES].is_null() {
            return Ok(Enriched::default());
        }
        let unavailable = || ToolFailure::new(privacy::UNAVAILABLE);
        let moisture = body["moisture"]
            .as_bool()
            .or_else(|| before?["moisture"].as_bool())
            .ok_or_else(unavailable)?;
        let path = record_path("discount-aliases", &path_args["id"])?;
        let count = self
            .state
            .api
            .get_json(
                identity,
                &format!("{path}/received-tickets?moisture={moisture}"),
            )
            .await?;
        let number = |field: &str| count["data"][field].as_i64().ok_or_else(unavailable);
        let (tickets, with_two_moistures) = (number("tickets")?, number("with_two_moistures")?);
        let mut sent = body.clone();
        sent[TICKETS] = tickets.into();
        sent[TWO_MOISTURES] = with_two_moistures.into();
        Ok(Enriched {
            lines: lines(tickets, with_two_moistures),
            body: Some(sent),
            ..Enriched::default()
        })
    }
}
