use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::api::{Identity, ToolFailure};
use crate::catalog::Operation;
use crate::privacy;
use crate::tools::Assistant;

const SETTLEMENT_REGISTER: &str = "finance_settlement_register";
const SETTLEMENT_REMOVE: &str = "finance_settlement_remove";
const ACCOUNT_TRANSFER: &str = "finance_account_transfer";
const COMPANY_REMOVE: &str = "party_company_remove";
const ASSISTANT_UPDATE: &str = "party_company_update_assistant";
const CONNECTION_REMOVE: &str = "auth_assistant_connection_remove";

pub const ENRICHED: [&str; 11] = [
    SETTLEMENT_REGISTER,
    SETTLEMENT_REMOVE,
    ACCOUNT_TRANSFER,
    "party_company_update",
    COMPANY_REMOVE,
    "finance_settings_update",
    "procurement_settings_update",
    "fiscal_profile_update",
    "fiscal_profile_set_environment",
    ASSISTANT_UPDATE,
    CONNECTION_REMOVE,
];

const BATCHED: [&str; 2] = [SETTLEMENT_REGISTER, SETTLEMENT_REMOVE];

const NO_ENABLING: &str = "O assistente não pode ativar o assistente da empresa.";
const OWN_CONNECTION_ONLY: &str =
    "O assistente só pode encerrar a própria conexão. Para encerrar outras, faça pelo sistema.";
const ENDS_ALL: &str = "Encerra todas as conexões do assistente nesta empresa, inclusive esta";
const ENDS_THIS: &str =
    "Encerra esta conexão; o assistente para de funcionar até você conectar de novo";
const COMPANY_GONE: &str =
    "A empresa sai do sistema para todos os membros e não há como restaurá-la pelo sistema";

pub fn has(operation_id: &str) -> bool {
    ENRICHED.contains(&operation_id)
}

pub fn batches(operation_id: &str) -> bool {
    BATCHED.contains(&operation_id)
}

/// Whether a request of a physically-deleting operation actually removes the
/// record. Most such operations always do; a few (a nullable setter) remove
/// only when the body clears the field.
pub fn removes(operation_id: &str, body: &Value) -> bool {
    match operation_id {
        "fiscal_partner_tax_profile_update" => body.get("profile_id").is_some_and(Value::is_null),
        // Undoing a step goes back a stage; it deletes nothing (see `note`).
        "procurement_purchase_request_undo_buy" | "procurement_purchase_request_undo_choice" => {
            false
        }
        _ => true,
    }
}

pub const PHONE_LABELS_KEPT: &str = "Os rótulos dos telefones que continuam na lista são mantidos.";

pub fn body_note(operation_id: &str, body: &Value) -> Option<&'static str> {
    (operation_id == "party_partner_update" && body.get("phones").is_some_and(Value::is_array))
        .then_some(PHONE_LABELS_KEPT)
}

pub fn note(operation_id: &str) -> Option<&'static str> {
    match operation_id {
        "inventory_movement_reverse" => Some("Desfaz a entrada no estoque"),
        "procurement_purchase_request_undo_buy" => Some(
            "O pedido não é apagado: a compra sai dele e o pedido volta a uma etapa anterior. Você pode marcar a compra de novo.",
        ),
        "procurement_purchase_request_undo_choice" => Some(
            "O pedido não é apagado: a escolha da loja sai dele e o pedido volta a uma etapa anterior. Você pode escolher a loja de novo.",
        ),
        _ => None,
    }
}

#[derive(Debug, Default)]
pub struct Enriched {
    pub lines: Vec<String>,
    pub detail: Value,
    pub amount: Option<i64>,
}

pub fn brl(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    let whole = (cents / 100).to_string();
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    format!("{sign}R$ {grouped},{:02}", cents % 100)
}

pub fn total_line(operation_id: &str, items: &[Enriched]) -> Option<String> {
    let amounts: Vec<i64> = items.iter().filter_map(|item| item.amount).collect();
    if amounts.is_empty() {
        return None;
    }
    let total = amounts
        .iter()
        .fold(0_i64, |sum, amount| sum.saturating_add(*amount));
    let what = if operation_id == SETTLEMENT_REMOVE {
        "Total estornado"
    } else {
        "Total das baixas"
    };
    Some(format!("{what}: {} em {} itens", brl(total), amounts.len()))
}

fn record_path(collection: &str, id: &Value) -> Result<String, ToolFailure> {
    id.as_str()
        .and_then(|id| Uuid::parse_str(id).ok())
        .map(|id| format!("/{collection}/{id}"))
        .ok_or_else(|| ToolFailure::new("Identificador inválido."))
}

const MAX_CENTS: i64 = 10_000_000_000_000;

fn capped(values: &[&Value]) -> Result<(), ToolFailure> {
    if values
        .iter()
        .any(|value| cents(value).unsigned_abs() > MAX_CENTS.unsigned_abs())
    {
        return Err(ToolFailure::new(format!(
            "Informe um valor de até {}.",
            brl(MAX_CENTS)
        )));
    }
    Ok(())
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("?")
}

fn cents(value: &Value) -> i64 {
    value.as_i64().unwrap_or_default()
}

impl Assistant {
    async fn record(&self, identity: &Identity, path: &str) -> Result<Value, ToolFailure> {
        let mut body = self.state.api.get_json(identity, path).await?;
        privacy::apply_full(&mut body).map_err(ToolFailure::new)?;
        Ok(body["data"].take())
    }

    pub(crate) async fn enrich(
        &self,
        identity: &Identity,
        operation: &Operation,
        path_args: &Map<String, Value>,
        body: &Value,
        before: Option<&Value>,
    ) -> Result<Enriched, ToolFailure> {
        match operation.id.as_str() {
            SETTLEMENT_REGISTER => self.settlement_register(identity, body).await,
            SETTLEMENT_REMOVE => self.settlement_remove(identity, before).await,
            ACCOUNT_TRANSFER => self.account_transfer(identity, path_args, body).await,
            "party_company_cancel_purge" => self.cancel_purge(identity).await,
            COMPANY_REMOVE => Ok(Enriched {
                lines: vec![COMPANY_GONE.to_owned()],
                ..Enriched::default()
            }),
            ASSISTANT_UPDATE => match body["enabled"].as_bool() {
                Some(true) => Err(ToolFailure::new(NO_ENABLING)),
                _ => Ok(Enriched {
                    lines: vec![ENDS_ALL.to_owned()],
                    ..Enriched::default()
                }),
            },
            CONNECTION_REMOVE => {
                let own = path_args.get("id").and_then(Value::as_str)
                    == Some(identity.connection_id.to_string().as_str());
                if own {
                    Ok(Enriched {
                        lines: vec![ENDS_THIS.to_owned()],
                        ..Enriched::default()
                    })
                } else {
                    Err(ToolFailure::new(OWN_CONNECTION_ONLY))
                }
            }
            _ => Ok(Enriched::default()),
        }
    }

    async fn cancel_purge(&self, identity: &Identity) -> Result<Enriched, ToolFailure> {
        let company = self.record(identity, "/company").await?;
        let purge = &company["purge"];
        let name = text(&company["name"]);
        let line = if purge.is_null() {
            format!("A empresa {name} não tem exclusão agendada")
        } else {
            format!(
                "Cancela a exclusão da empresa {name}, prevista para {} (pedida por {})",
                text(&purge["purge_at"]),
                purge["requested_by_name"].as_str().unwrap_or("?")
            )
        };
        Ok(Enriched {
            lines: vec![line],
            detail: json!({ "company": company["name"], "purge": purge }),
            amount: None,
        })
    }

    async fn settlement_register(
        &self,
        identity: &Identity,
        body: &Value,
    ) -> Result<Enriched, ToolFailure> {
        capped(&[&body["amount"], &body["interest"], &body["discount"]])?;
        let title = self
            .record(identity, &record_path("titles", &body["title_id"])?)
            .await?;
        let account = self
            .record(identity, &record_path("accounts", &body["account_id"])?)
            .await?;
        let number = body["installment_number"].as_i64().unwrap_or_default();
        let installment = title["installments"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|installment| installment["number"].as_i64() == Some(number))
            .ok_or_else(|| ToolFailure::new("Essa parcela não existe nesta conta."))?;
        let amount = cents(&body["amount"]);
        let open = cents(&installment["open"]);
        let net = amount
            .saturating_add(cents(&body["interest"]))
            .saturating_sub(cents(&body["discount"]));
        let partner = title["partner_name"].as_str().unwrap_or("sem parceiro");
        Ok(Enriched {
            lines: vec![format!(
                "Dá baixa de {} na parcela {number} de {partner} (em {})",
                brl(amount),
                text(&body["settled_on"])
            )],
            detail: json!({
                "partner": title["partner_name"],
                "title": title["description"],
                "installment": number,
                "installment_amount": installment["amount"],
                "installment_open": installment["open"],
                "settled": amount,
                "interest": body["interest"],
                "discount": body["discount"],
                "net": net,
                "settled_on": body["settled_on"],
                "account": account["name"],
                "open_after": open.saturating_sub(amount),
            }),
            amount: Some(amount),
        })
    }

    async fn settlement_remove(
        &self,
        identity: &Identity,
        before: Option<&Value>,
    ) -> Result<Enriched, ToolFailure> {
        let settlement = before.ok_or_else(|| ToolFailure::new("Baixa não encontrada."))?;
        let title = self
            .record(identity, &record_path("titles", &settlement["title_id"])?)
            .await?;
        let amount = cents(&settlement["amount"]);
        let number = settlement["installment_number"]
            .as_i64()
            .unwrap_or_default();
        let partner = title["partner_name"].as_str().unwrap_or("sem parceiro");
        let installment = title["installments"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|installment| installment["number"].as_i64() == Some(number));
        Ok(Enriched {
            lines: vec![format!(
                "Estorna a baixa de {} de {partner} (parcela {number}, {})",
                brl(amount),
                text(&settlement["settled_on"])
            )],
            detail: json!({
                "partner": title["partner_name"],
                "title": title["description"],
                "installment": number,
                "settled": amount,
                "settled_on": settlement["settled_on"],
                "account": settlement["account_name"],
                "installment_amount": installment.map(|installment| installment["amount"].clone()),
                "open_after": installment.map(|installment| cents(&installment["open"]).saturating_add(amount)),
            }),
            amount: Some(amount),
        })
    }

    async fn account_transfer(
        &self,
        identity: &Identity,
        path_args: &Map<String, Value>,
        body: &Value,
    ) -> Result<Enriched, ToolFailure> {
        capped(&[&body["amount"]])?;
        let from = self
            .record(identity, &record_path("accounts", &path_args["id"])?)
            .await?;
        let to = self
            .record(identity, &record_path("accounts", &body["to_account_id"])?)
            .await?;
        let amount = cents(&body["amount"]);
        Ok(Enriched {
            lines: vec![format!(
                "Transfere {} de {} para {} em {}",
                brl(amount),
                text(&from["name"]),
                text(&to["name"]),
                text(&body["occurred_on"])
            )],
            detail: json!({
                "from": { "name": from["name"], "balance": from["balance"], "balance_after": cents(&from["balance"]).saturating_sub(amount) },
                "to": { "name": to["name"], "balance": to["balance"], "balance_after": cents(&to["balance"]).saturating_add(amount) },
                "amount": amount,
            }),
            amount: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_money_in_reais() {
        assert_eq!(brl(0), "R$ 0,00");
        assert_eq!(brl(5), "R$ 0,05");
        assert_eq!(brl(123_456), "R$ 1.234,56");
        assert_eq!(brl(100_000_000), "R$ 1.000.000,00");
        assert_eq!(brl(-250), "-R$ 2,50");
    }

    #[test]
    fn only_settlements_batch() {
        assert!(batches(SETTLEMENT_REGISTER) && batches(SETTLEMENT_REMOVE));
        assert!(!batches(ACCOUNT_TRANSFER) && !batches(COMPANY_REMOVE));
    }

    #[test]
    fn sums_the_batch() {
        let items = [1000, 2550].map(|amount| Enriched {
            amount: Some(amount),
            ..Enriched::default()
        });
        assert_eq!(
            total_line(SETTLEMENT_REGISTER, &items).unwrap(),
            "Total das baixas: R$ 35,50 em 2 itens"
        );
        assert!(total_line(ACCOUNT_TRANSFER, &[Enriched::default()]).is_none());
    }
}
