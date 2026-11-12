use reqwest::StatusCode;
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
const IMPORT_CONFIRM: &str = "fiscal_invoice_import_confirm";
pub const INVOICE_ISSUE: &str = "fiscal_invoice_issue";
pub const INVOICE_RETRY: &str = "fiscal_invoice_retry";
pub const INVOICE_CANCEL: &str = "fiscal_invoice_cancel";

pub const ENRICHED: [&str; 15] = [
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
    IMPORT_CONFIRM,
    INVOICE_ISSUE,
    INVOICE_RETRY,
    INVOICE_CANCEL,
];

/// Read by an enricher only, never a tool: a `full_read` that is a `POST`.
#[cfg(test)]
pub const PREVIEW_ONLY: [&str; 2] = [
    "fiscal_invoice_issue_preview",
    "fiscal_invoice_retry_preview",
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

const PRODUCTION: &str = "Ambiente: produção. A nota tem valor fiscal.";
const HOMOLOGATION: &str = "Ambiente de homologação: a nota é de teste e não tem valor fiscal.";
const PRODUCTION_CONFIRMS: &str = "Em produção, a nota só é emitida com a sua confirmação.";
const ISSUE_SENDS: &str = "Ao confirmar, a nota é enviada à SEFAZ.";
const RETRY_SENDS: &str = "Ao confirmar, a nota é reenviada à SEFAZ.";
const CANCEL_SENDS: &str = "O cancelamento é enviado à SEFAZ e não pode ser desfeito.";
const ENVIRONMENT_UNKNOWN: &str = "Não foi possível confirmar o ambiente da nota. Faça pela tela.";
const NO_PRODUCTION: &str =
    "O ambiente de produção só pode ser ativado na tela Perfil fiscal, pelo próprio usuário.";
const SET_ENVIRONMENT: &str = "fiscal_profile_set_environment";
const NOT_AUTHORIZED: &str = "Só uma nota autorizada pela SEFAZ pode ser cancelada.";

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

const PARTNER_REGISTER: &str = "party_partner_register";
const PARTNER_UPDATE: &str = "party_partner_update";

fn blank(value: &Value) -> bool {
    value.as_str().is_none_or(|text| text.trim().is_empty())
}

/// ADR 0026 B5: the "cadastro incompleto" line of a partner write, naming what
/// the partner will lack once saved, in `missing_fields` order. An edit starts
/// from the record's `missing_fields` and applies the body as party does:
/// `document` absent keeps, `null` or blank clears; a `phones` list replaces
/// the phones; `phone` blank clears and `null` keeps. A new partner starts
/// with nothing. `None` when nothing will be missing.
pub fn incomplete_line(operation_id: &str, body: &Value, before: Option<&Value>) -> Option<String> {
    let (mut document, mut phone) = match operation_id {
        PARTNER_REGISTER => (true, true),
        PARTNER_UPDATE => {
            let missing = before
                .and_then(|record| record["missing_fields"].as_array())
                .map(Vec::as_slice)
                .unwrap_or_default();
            let lacks = |field: &str| missing.iter().any(|missing| missing == field);
            (lacks("document"), lacks("phone"))
        }
        _ => return None,
    };
    if let Some(value) = body.get("document") {
        document = blank(value);
    }
    match body.get("phones") {
        Some(Value::Array(phones)) => phone = phones.is_empty(),
        _ => {
            if let Some(value) = body
                .get("phone")
                .filter(|value| operation_id == PARTNER_REGISTER || !value.is_null())
            {
                phone = blank(value);
            }
        }
    }
    Some(
        match (document, phone) {
            (true, true) => "Cadastro incompleto: faltam CPF/CNPJ e telefone.",
            (true, false) => "Cadastro incompleto: falta CPF/CNPJ.",
            (false, true) => "Cadastro incompleto: falta telefone.",
            (false, false) => return None,
        }
        .to_owned(),
    )
}

/// A refusal decided by the body alone, before anything is read.
pub fn refused_early(operation_id: &str, body: &Value) -> Option<&'static str> {
    (operation_id == SET_ENVIRONMENT && body["environment"] != "homologation")
        .then_some(NO_PRODUCTION)
}

/// Whether the generic preview reads the record the write starts from. An
/// issue creates a note, so the list of notes at its parent path is no record.
pub fn reads_before(operation_id: &str) -> bool {
    operation_id != INVOICE_ISSUE
}

/// Whether the generic line of a soft removal is shown: a canceled note stays
/// on the screens, so its cancel never shows it.
pub fn shows_soft_removal(operation_id: &str) -> bool {
    operation_id != INVOICE_CANCEL
}

pub fn hint(code: &str) -> Option<&'static str> {
    Some(match code {
        "fiscal_profile_incomplete" => {
            "O perfil fiscal da empresa ou o certificado A1 precisa ser completado na tela Perfil fiscal. O certificado nunca passa pelo assistente."
        }
        "sale_not_priced" => "Informe o preço da venda e peça a prévia de novo.",
        "sale_already_invoiced" => {
            "Esta venda já tem nota. Consulte as notas da venda antes de tentar de novo."
        }
        "recipient_incomplete" => {
            "Complete o cadastro do cliente (a mensagem acima diz o que falta) e peça a prévia de novo. O assistente pode ajudar a alterar o cadastro, com prévia."
        }
        "carrier_incomplete" => {
            "Complete o CPF/CNPJ do transportador do frete da venda e peça a prévia de novo. O assistente pode ajudar a alterar o cadastro, com prévia."
        }
        "product_without_ncm" => {
            "Informe o NCM do produto na tributação do produto e peça a prévia de novo."
        }
        "tax_rule_missing" => {
            "Cadastre a regra fiscal para este tipo de cliente e destino e peça a prévia de novo."
        }
        "nfe_data_pending" => {
            "Os dados fiscais ainda dependem do contador. Por enquanto a nota não pode ser emitida; não há o que fazer pelo assistente."
        }
        _ => return None,
    })
}

pub fn environment_line(environment: &Value) -> Option<&'static str> {
    match environment.as_str() {
        Some("production") => Some(PRODUCTION),
        Some("homologation") => Some(HOMOLOGATION),
        _ => None,
    }
}

fn environment_unknown() -> Enriched {
    Enriched {
        lines: vec![ENVIRONMENT_UNKNOWN.to_owned()],
        blocked: Some(json!({
            "code": "environment_unknown",
            "message": ENVIRONMENT_UNKNOWN,
            "hint": null,
        })),
        ..Enriched::default()
    }
}

pub fn date(value: &Value) -> String {
    let text = text(value);
    match text.get(..10).map(|day| day.split('-').collect::<Vec<_>>()) {
        Some(parts) if parts.len() == 3 => format!("{}/{}/{}", parts[2], parts[1], parts[0]),
        _ => text.to_owned(),
    }
}

fn grouped(whole: u64) -> String {
    let whole = whole.to_string();
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    grouped
}

pub fn kilograms(grams: i64) -> String {
    let sign = if grams < 0 { "-" } else { "" };
    let grams = grams.unsigned_abs();
    let rest = grams % 1000;
    if rest == 0 {
        format!("{sign}{} kg", grouped(grams / 1000))
    } else {
        let fraction = format!("{rest:03}");
        format!(
            "{sign}{},{} kg",
            grouped(grams / 1000),
            fraction.trim_end_matches('0')
        )
    }
}

fn freight_line(transport: &Value) -> String {
    let carrier = transport["carrier"]["name"].as_str();
    let terms = match transport["mode"].as_str() {
        Some("by_issuer") => "por conta do emitente (CIF)",
        Some("by_recipient") => "por conta do destinatário (FOB)",
        _ => return "Sem frete".to_owned(),
    };
    match carrier {
        Some(carrier) => format!("Frete {terms}, transportadora {carrier}"),
        None => format!("Frete {terms}"),
    }
}

/// The note's preview lines and the index of its total among them.
pub fn note_lines(operation_id: &str, data: &Value) -> Option<(Vec<String>, usize)> {
    let document = &data["document"];
    let environment = environment_line(&data["environment"])?;
    let mut lines = vec![if operation_id == INVOICE_RETRY {
        format!(
            "Reenviar a nota {}-{} rejeitada, para {} ({})",
            data["series"],
            data["expected_number"],
            text(&data["buyer_name"]),
            text(&document["recipient"]["document"])
        )
    } else {
        format!(
            "Emitir nota fiscal da venda para {}",
            text(&data["buyer_name"])
        )
    }];
    lines.push(environment.to_owned());
    if environment == PRODUCTION {
        lines.push(PRODUCTION_CONFIRMS.to_owned());
    }
    for (number, item) in document["items"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        lines.push(format!(
            "Item {}: {}: {} a {}/kg, {}; CFOP {}, NCM {}",
            number + 1,
            text(&item["description"]),
            kilograms(cents(&item["quantity_grams"])),
            brl(cents(&item["unit_price"])),
            brl(cents(&item["value"])),
            text(&item["cfop"]),
            text(&item["ncm"]),
        ));
    }
    let total = lines.len();
    lines.push(format!("Total: {}", brl(cents(&document["total"]))));
    for installment in document["installments"].as_array().into_iter().flatten() {
        lines.push(format!(
            "Parcela {}: {} em {}",
            text(&installment["number"]),
            brl(cents(&installment["amount"])),
            date(&installment["due_on"])
        ));
    }
    lines.push(freight_line(&document["transport"]));
    lines.push(format!("Regra fiscal: {}", text(&data["tax_rule"]["name"])));
    if let Some(info) = document["additional_info"].as_str() {
        lines.push(format!("Informações adicionais: {info}"));
    }
    lines.extend(
        data["notes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned),
    );
    lines.push(
        if operation_id == INVOICE_RETRY {
            RETRY_SENDS
        } else {
            ISSUE_SENDS
        }
        .to_owned(),
    );
    Some((lines, total))
}

pub fn approval_line(url: &str) -> String {
    format!(
        "Nota em produção: o membro precisa aprovar na tela do sistema antes de confirmar. Abra: {url}"
    )
}

pub fn cancel_lines(note: &Value, body: &Value) -> Option<Vec<String>> {
    let environment = environment_line(&note["issue"]["environment"])?;
    Some(vec![
        format!(
            "Cancelar a nota {}-{} de {}, {}, emitida em {}",
            text(&note["series"]),
            text(&note["number"]),
            note["recipient_name"]
                .as_str()
                .unwrap_or("destinatário sem nome"),
            brl(cents(&note["total"])),
            date(&note["issued_on"])
        ),
        format!("Chave de acesso: {}", text(&note["access_key"])),
        environment.to_owned(),
        format!("Motivo: {}", text(&body["reason"])),
        CANCEL_SENDS.to_owned(),
    ])
}

fn blocked(operation_id: &str, code: &str, message: &str) -> Enriched {
    let opening = if operation_id == INVOICE_RETRY {
        "A nota não pode ser reenviada agora"
    } else {
        "A nota não pode ser emitida agora"
    };
    Enriched {
        lines: vec![format!("{opening}: {message}")]
            .into_iter()
            .chain(hint(code).map(str::to_owned))
            .collect(),
        blocked: Some(json!({ "code": code, "message": message, "hint": hint(code) })),
        ..Enriched::default()
    }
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
    pub body: Option<Value>,
    pub blocked: Option<Value>,
    pub pinned: Option<usize>,
}

pub fn brl(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    format!("{sign}R$ {},{:02}", grouped(cents / 100), cents % 100)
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
        let operation = if path.starts_with("/titles/") {
            "finance_title_get"
        } else {
            ""
        };
        let mut body = self.state.api.get_json(identity, path).await?;
        privacy::apply_full(operation, &mut body).map_err(ToolFailure::new)?;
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
            IMPORT_CONFIRM => self.import_confirm(identity, &path_args["id"], body).await,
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
            INVOICE_ISSUE | INVOICE_RETRY => {
                self.invoice_preview(identity, &operation.id, path_args, body)
                    .await
            }
            INVOICE_CANCEL => Ok(Self::invoice_cancel(before, body)),
            _ => Ok(Enriched::default()),
        }
    }

    async fn invoice_preview(
        &self,
        identity: &Identity,
        operation_id: &str,
        path_args: &Map<String, Value>,
        body: &Value,
    ) -> Result<Enriched, ToolFailure> {
        let mut asked = Map::new();
        let path = if operation_id == INVOICE_RETRY {
            format!(
                "{}/retry/preview",
                record_path("invoices", &path_args["id"])?
            )
        } else {
            asked.insert("sale_id".to_owned(), body["sale_id"].clone());
            "/invoices/issue/preview".to_owned()
        };
        if let Some(info) = body.get("additional_info").filter(|info| !info.is_null()) {
            asked.insert("additional_info".to_owned(), info.clone());
        }
        let response = self
            .state
            .api
            .post(identity, &path, &Value::Object(asked))
            .await?;
        if response.status == StatusCode::UNPROCESSABLE_ENTITY {
            let (code, message) = response.error();
            return Ok(blocked(
                operation_id,
                code.as_deref().unwrap_or("invalid"),
                message.as_deref().unwrap_or("A nota não pode ser montada."),
            ));
        }
        let mut answer = response.json()?;
        let mut data = answer["data"].take();
        let hash = data
            .as_object_mut()
            .and_then(|data| data.remove("document_sha256"))
            .filter(Value::is_string)
            .ok_or_else(|| ToolFailure::new("O sistema respondeu algo inesperado."))?;
        let mut sent = match body {
            Value::Object(fields) => fields.clone(),
            _ => Map::new(),
        };
        sent.insert("document_sha256".to_owned(), hash);
        let Some((lines, total)) = note_lines(operation_id, &data) else {
            return Ok(environment_unknown());
        };
        Ok(Enriched {
            lines,
            pinned: Some(total),
            detail: data,
            body: Some(Value::Object(sent)),
            ..Enriched::default()
        })
    }

    fn invoice_cancel(before: Option<&Value>, body: &Value) -> Enriched {
        match before {
            Some(note) if note["issue"]["status"] == "authorized" => match cancel_lines(note, body)
            {
                Some(lines) => Enriched {
                    lines,
                    ..Enriched::default()
                },
                None => environment_unknown(),
            },
            _ => Enriched {
                lines: vec![format!("A nota não pode ser cancelada: {NOT_AUTHORIZED}")],
                blocked: Some(json!({
                    "code": "invoice_not_authorized",
                    "message": NOT_AUTHORIZED,
                    "hint": null,
                })),
                ..Enriched::default()
            },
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
            ..Enriched::default()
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
        let partner = title["partner_name"].as_str().unwrap_or("Sem favorecido");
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
            ..Enriched::default()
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
        let partner = title["partner_name"].as_str().unwrap_or("Sem favorecido");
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
            ..Enriched::default()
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
            ..Enriched::default()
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

    #[test]
    fn a_new_partner_without_document_or_phone_is_told_incomplete_in_field_order() {
        let both = "Cadastro incompleto: faltam CPF/CNPJ e telefone.";
        for body in [
            json!({ "name": "Ana", "person_kind": "individual", "types": ["producer"] }),
            json!({ "name": "Ana", "document": null, "phone": null, "phones": null }),
            json!({ "name": "Ana", "document": "  ", "phone": "", "phones": [] }),
        ] {
            assert_eq!(
                incomplete_line(PARTNER_REGISTER, &body, None).as_deref(),
                Some(both),
                "{body}"
            );
        }
        assert_eq!(
            incomplete_line(
                PARTNER_REGISTER,
                &json!({ "phone": "(14) 98888-7777" }),
                None
            )
            .as_deref(),
            Some("Cadastro incompleto: falta CPF/CNPJ.")
        );
        assert_eq!(
            incomplete_line(
                PARTNER_REGISTER,
                &json!({ "document": "52998224725" }),
                None
            )
            .as_deref(),
            Some("Cadastro incompleto: falta telefone.")
        );
        let phones = json!({ "document": "52998224725",
            "phones": [{ "phone": "(14) 98888-7777", "is_main": true }] });
        assert_eq!(incomplete_line(PARTNER_REGISTER, &phones, None), None);
    }

    #[test]
    fn a_partner_edit_starts_from_the_records_missing_fields_and_applies_the_body() {
        let complete = json!({ "missing_fields": [] });
        let no_document = json!({ "missing_fields": ["document"] });
        let line =
            |body: Value, before: &Value| incomplete_line(PARTNER_UPDATE, &body, Some(before));

        assert_eq!(line(json!({ "name": "Outro" }), &complete), None);
        assert_eq!(
            line(json!({ "document": null }), &complete).as_deref(),
            Some("Cadastro incompleto: falta CPF/CNPJ.")
        );
        assert_eq!(
            line(json!({ "phone": "" }), &complete).as_deref(),
            Some("Cadastro incompleto: falta telefone.")
        );
        assert_eq!(line(json!({ "phone": null }), &complete), None);
        assert_eq!(
            line(json!({ "phones": [] }), &no_document).as_deref(),
            Some("Cadastro incompleto: faltam CPF/CNPJ e telefone.")
        );
        assert_eq!(
            line(json!({ "name": "Outro" }), &no_document).as_deref(),
            Some("Cadastro incompleto: falta CPF/CNPJ.")
        );
        assert_eq!(
            line(json!({ "document": "52998224725" }), &no_document),
            None
        );
        assert_eq!(
            incomplete_line("finance_title_update", &json!({ "document": null }), None),
            None
        );
    }

    #[test]
    fn the_carrier_refusal_has_its_own_hint_naming_the_carrier() {
        let carrier = hint("carrier_incomplete").unwrap();
        assert!(carrier.contains("transportador"), "{carrier}");
        assert!(!carrier.contains("cliente"), "{carrier}");
        assert!(hint("recipient_incomplete").unwrap().contains("cliente"));
    }
}
