//! A bill that looks repeated (`crates/finance/docs/titles-and-settlements.md`): the model's flag
//! is always dropped, and it is set only beside the warning the preview shows.

use serde_json::Value;

use crate::api::{Identity, ToolFailure};
use crate::corrections::Batch;
use crate::enrichers::{brl, cents, date, shown_name};
use crate::generic::with_query;
use crate::privacy::{self, Employees};
use crate::tools::Assistant;

const LIST: &str = "finance_title_list";
const FLAG: &str = "confirm_duplicate";
const SHOWN: usize = 3;

/// The total and the first due date of a bill, of a body or of a saved title.
fn size(bill: &Value) -> Option<(i64, &str)> {
    let installments = bill["installments"].as_array()?;
    let first = installments
        .iter()
        .filter_map(|installment| installment["due_on"].as_str())
        .min()?;
    let total = installments
        .iter()
        .map(|installment| cents(&installment["amount"]))
        .sum();
    Some((total, first))
}

fn described(title: &Value) -> String {
    let (total, _) = size(title).unwrap_or_default();
    format!(
        "{} de {}, vencimento {}",
        shown_name(&title["description"]).unwrap_or_else(|| "conta sem descrição".to_owned()),
        brl(total),
        date(&title["installments"][0]["due_on"])
    )
}

impl Assistant {
    /// The warning line of a new bill; `sent` leaves with the flag only when a repeated one shows.
    pub(crate) async fn repeated_title(
        &self,
        identity: &Identity,
        employees: &Employees,
        sent: &mut Value,
        batch: &mut Batch,
    ) -> Option<String> {
        if let Some(fields) = sent.as_object_mut() {
            fields.remove(FLAG);
        }
        let (total, first) = size(sent)?;
        let kind = sent["kind"].as_str()?;
        let partner = sent["partner_id"].as_str()?.to_lowercase();
        let key = format!("{kind} {partner} {total} {first}");
        let query = [
            ("kind".to_owned(), kind.to_owned()),
            ("partner_id".to_owned(), partner.clone()),
            ("from".to_owned(), first.to_owned()),
            ("to".to_owned(), first.to_owned()),
            ("per_page".to_owned(), "100".to_owned()),
        ];
        let found = self
            .same_size(identity, employees, &query, &partner, (total, first))
            .await;
        let in_batch = batch.new_titles.contains(&key);
        batch.new_titles.push(key);
        let place = match found {
            Ok(found) if !found.is_empty() => found.join("; "),
            _ if in_batch => "nesta mesma prévia".to_owned(),
            Ok(_) => return None,
            Err(_) => {
                return Some(
                    "Não foi possível conferir se já existe uma conta igual a esta. Se existir, ela não será salva."
                        .to_owned(),
                );
            }
        };
        sent[FLAG] = Value::Bool(true);
        Some(format!(
            "Já existe uma conta igual, do mesmo parceiro, com o mesmo valor e o mesmo vencimento: {place}. Confirme para salvar assim mesmo."
        ))
    }

    /// The list also brings the bills of others to be reimbursed to the partner: not the same bill.
    async fn same_size(
        &self,
        identity: &Identity,
        employees: &Employees,
        query: &[(String, String)],
        partner: &str,
        wanted: (i64, &str),
    ) -> Result<Vec<String>, ToolFailure> {
        let mut listed = self
            .state
            .api
            .get_json(identity, &with_query("/titles", query))
            .await?;
        privacy::filter_employees(LIST, &mut listed, employees).map_err(ToolFailure::new)?;
        let titles = listed["data"]
            .as_array()
            .ok_or_else(|| ToolFailure::new(privacy::UNAVAILABLE))?;
        Ok(titles
            .iter()
            .filter(|title| size(title) == Some(wanted) && title["status"] != "reversed")
            .filter(|title| {
                let of = title["partner_id"].as_str();
                of.is_none_or(|of| of == partner)
            })
            .take(SHOWN)
            .map(described)
            .collect())
    }
}
