//! The two confirmations of a colheita (`crates/farming/docs/harvest-records.md`, Confirmations):
//! the model's flags are always dropped, and each is set only beside the warning the preview shows.

use serde_json::{Map, Value};
use uuid::Uuid;

use crate::api::{Identity, ToolFailure};
use crate::corrections::Batch;
use crate::enrichers::{Enriched, date, kilograms, shown_name};
use crate::generic::with_query;
use crate::privacy::{self, Employees};
use crate::tools::Assistant;

pub const REGISTER: &str = "farming_harvest_record_register";
pub const UPDATE: &str = "farming_harvest_record_update";
const LIST: &str = "farming_harvest_record_list";
const WEIGHT_FLAG: &str = "weight_confirmed";
const CODE_FLAG: &str = "ticket_code_confirmed";
const CONFIRM_FROM_NET_GRAMS: i64 = 60_000_000;
const MAX_NET_GRAMS: i64 = 100_000_000;

fn id(value: &Value) -> Option<Uuid> {
    value.as_str().and_then(|id| Uuid::parse_str(id).ok())
}

fn weight_line(body: &Value, saved: Option<&Value>) -> Option<String> {
    let grams = body["net_grams"].as_i64()?;
    let kept = saved.is_some_and(|saved| saved["net_grams"].as_i64() == Some(grams));
    (!kept && (CONFIRM_FROM_NET_GRAMS..=MAX_NET_GRAMS).contains(&grams)).then(|| {
        format!(
            "Confirme o peso líquido: é de 60.000 kg ou mais. Esta colheita tem {}.",
            kilograms(grams)
        )
    })
}

fn new_code<'a>(body: &'a Value, saved: Option<&Value>) -> Option<&'a str> {
    let code = body["ticket_code"].as_str()?.trim();
    let kept = saved
        .and_then(|saved| saved["ticket_code"].as_str())
        .is_some_and(|saved| saved.trim().to_lowercase() == code.to_lowercase());
    (!code.is_empty() && !kept).then_some(code)
}

fn place(other: &Value) -> String {
    let field = shown_name(&other["field_name"])
        .map(|name| format!(", {name}"))
        .unwrap_or_default();
    let weight = other["net_grams"]
        .as_i64()
        .map(|grams| format!(", {} de peso líquido", kilograms(grams)))
        .unwrap_or_default();
    format!("{}{field}{weight}", date(&other["harvested_on"]))
}

impl Assistant {
    pub(crate) async fn harvest_record(
        &self,
        identity: &Identity,
        employees: &Employees,
        path_args: &Map<String, Value>,
        body: &Value,
        before: Option<&Value>,
        batch: &mut Batch,
    ) -> Enriched {
        let mut sent = body.clone();
        if let Some(fields) = sent.as_object_mut() {
            fields.remove(WEIGHT_FLAG);
            fields.remove(CODE_FLAG);
        }
        let mut lines = Vec::new();
        if let Some(line) = weight_line(body, before) {
            sent[WEIGHT_FLAG] = Value::Bool(true);
            lines.push(line);
        }
        if let Some(code) = new_code(body, before) {
            let shown = shown_name(&body["ticket_code"]).unwrap_or_default();
            let own = path_args.get("id").and_then(id);
            let other = match self.other_with_code(identity, employees, code, own).await {
                Ok(Some(other)) => Ok(Some(place(&other))),
                Ok(None) => Ok(batch
                    .ticket_codes
                    .contains(&code.to_lowercase())
                    .then(|| "nesta mesma prévia".to_owned())),
                Err(_) => Err(()),
            };
            match other {
                Ok(Some(place)) => {
                    sent[CODE_FLAG] = Value::Bool(true);
                    lines.push(format!(
                        "O ticket {shown} já está em outra colheita: {place}. Confirme para salvar assim mesmo."
                    ));
                }
                Ok(None) => {}
                Err(()) => lines.push(format!(
                    "Não foi possível conferir se o ticket {shown} já está em outra colheita. Se estiver, esta não será salva."
                )),
            }
            batch.ticket_codes.push(code.to_lowercase());
        }
        Enriched {
            lines,
            body: Some(sent),
            ..Enriched::default()
        }
    }

    /// The newest colheita with this code, other than the one being edited.
    async fn other_with_code(
        &self,
        identity: &Identity,
        employees: &Employees,
        code: &str,
        own: Option<Uuid>,
    ) -> Result<Option<Value>, ToolFailure> {
        let query = [
            ("ticket_code".to_owned(), code.to_owned()),
            ("per_page".to_owned(), "2".to_owned()),
        ];
        let mut listed = self
            .state
            .api
            .get_json(identity, &with_query("/harvest-records", &query))
            .await?;
        privacy::filter_employees(LIST, &mut listed, employees).map_err(ToolFailure::new)?;
        let records = listed["data"]
            .as_array()
            .ok_or_else(|| ToolFailure::new(privacy::UNAVAILABLE))?;
        Ok(records
            .iter()
            .find(|record| own.is_none() || id(&record["id"]) != own)
            .cloned())
    }
}
