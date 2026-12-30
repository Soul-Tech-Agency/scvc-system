//! The previews of a settlement's register (one or a batch) and of an account's
//! opening balance (ADR 0022 Decision 10; texts `assistant-texts.md` 15.1). A
//! payment and a lançamento are never corrected through the assistant: it
//! reverses or removes them and registers again.

use std::collections::HashMap;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::api::{Identity, ToolFailure};
use crate::enrichers::{
    CREDIT_CARD_UNAVAILABLE, CREDIT_CARDS_OFFERED, Enriched, brl, capped, cents, date, record_path,
};
use crate::import_confirm::clean;
use crate::privacy::Employees;
use crate::tools::Assistant;

pub const SETTLEMENT_REGISTER: &str = "finance_settlement_register";
pub const ACCOUNT_UPDATE: &str = "finance_account_update";

const NO_PAYEE: &str = "Sem favorecido";
const UNCHANGED_ONE: &str = "O saldo da conta não muda.";
const UNCHANGED_ALL: &str = "Os saldos das contas não mudam.";
/// A baixa that leaves a salary payable's installment paid (`assistant-texts.md` 15.5).
pub const SALARY_SETTLED: &str = "Pagamento a funcionário: se este for um salário lançado automaticamente, com esta baixa a parcela fica paga, e o sistema pode lançar desde já os salários dos próximos meses (até dois).";
/// An estorno of a salary payable's baixa (15.5).
pub const SALARY_REOPENED: &str = "Pagamento a funcionário: se este for um salário lançado automaticamente, ao estornar esta baixa a parcela volta a ter valor em aberto. Se ela ficar sem nenhuma baixa, registrar um pagamento do tipo Salário para o mesmo mês cancela este salário.";

/// What the items of one preview share: the titles read, the installments'
/// open amounts as the earlier items leave them, and each account's balance
/// change.
#[derive(Debug, Default)]
pub struct Batch {
    titles: HashMap<Uuid, Value>,
    opens: HashMap<(Uuid, i64), i64>,
    names: HashMap<(String, Uuid), String>,
    balances: Vec<(Option<Uuid>, String, i64)>,
    items: usize,
    due: usize,
    purchased: HashMap<(Uuid, Uuid, Option<Uuid>), i64>,
    pub(crate) contracted: HashMap<Uuid, i64>,
    /// The codes of the colheitas of the batch, in lower case.
    pub ticket_codes: Vec<String>,
    /// The kind, partner, total and first due date of the new bills of the batch.
    pub new_titles: Vec<String>,
    loaded: HashMap<Uuid, i64>,
    pub task_lines: HashMap<String, String>,
    pub purchase_request_lines: HashMap<String, String>,
}

fn card_line(card: Option<&str>, paid: &Value) -> Option<String> {
    let card = card?;
    Some(match paid["installments"].as_i64() {
        Some(parts) if parts > 1 => format!("Cartão: {card} · {parts} parcelas"),
        _ => format!("Cartão: {card}"),
    })
}

impl Batch {
    /// AC-3b: what earlier purchases of the batch take from one producer's
    /// balance of a product and harvest.
    pub fn purchased(&self, key: (Uuid, Uuid, Option<Uuid>)) -> i64 {
        self.purchased.get(&key).copied().unwrap_or_default()
    }

    pub fn purchase(&mut self, key: (Uuid, Uuid, Option<Uuid>), quantity: i64) {
        let total = self.purchased.entry(key).or_default();
        *total = total.saturating_add(quantity);
    }

    /// CON-P1: what earlier sales of the batch add to one contract, or take from it.
    pub fn loaded(&self, contract: Uuid) -> i64 {
        self.loaded.get(&contract).copied().unwrap_or_default()
    }

    pub fn load(&mut self, contract: Uuid, quantity: i64) {
        let total = self.loaded.entry(contract).or_default();
        *total = total.saturating_add(quantity);
    }

    fn move_balance(&mut self, account: Option<Uuid>, name: &str, delta: i64) {
        match self
            .balances
            .iter_mut()
            .find(|(id, shown, _)| *id == account && (account.is_some() || shown == name))
        {
            Some((_, _, total)) => *total = total.saturating_add(delta),
            None => self.balances.push((account, name.to_owned(), delta)),
        }
    }
}

/// "Atenção: a data do pagamento é igual ao vencimento da parcela ({data}). …"
pub fn due_line(due_on: &Value) -> String {
    format!(
        "Atenção: a data do pagamento é igual ao vencimento da parcela ({}). Confira no extrato do banco se o dinheiro entrou ou saiu nesse dia.",
        date(due_on)
    )
}

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// The first lines of a settlements' preview (15.1): the count, the items whose
/// date is the due date, and one line per account whose balance changes.
pub fn batch_lines(operation_id: &str, batch: &Batch) -> Option<Vec<String>> {
    let mut first = match operation_id {
        SETTLEMENT_REGISTER => {
            format!("Dá baixa em {}", plural(batch.items, "parcela", "parcelas"))
        }
        _ => return None,
    };
    if batch.due > 0 {
        first.push_str(&format!(" · {} com a data igual ao vencimento", batch.due));
    }
    let mut lines = vec![first];
    let balances = balance_lines(
        batch
            .balances
            .iter()
            .map(|(_, name, delta)| (name.as_str(), *delta)),
    );
    if balances.is_empty() {
        lines.push(
            if batch.items == 1 {
                UNCHANGED_ONE
            } else {
                UNCHANGED_ALL
            }
            .to_owned(),
        );
    } else {
        lines.extend(balances);
    }
    Some(lines)
}

/// "+R$ 850,00" / "−R$ 580,00".
fn signed(cents: i64) -> String {
    if cents < 0 {
        format!("−{}", brl(cents.saturating_abs()))
    } else {
        format!("+{}", brl(cents))
    }
}

fn uuid_of(value: &Value) -> Option<Uuid> {
    value.as_str().and_then(|id| Uuid::parse_str(id).ok())
}

/// The title's partner as shown, "Sem favorecido" without one.
fn partner_of(title: &Value) -> String {
    match &title["partner_name"] {
        Value::Null => NO_PAYEE.to_owned(),
        name => clean(name),
    }
}

/// The salary line (15.5) of a register on a title of origin
/// `employee_payment` whose installment goes from open to paid.
fn salary_line(title: &Value, open: i64, open_after: i64) -> Option<&'static str> {
    (title["origin"] == "employee_payment" && open > 0 && open_after <= 0).then_some(SALARY_SETTLED)
}

/// +1 for a receivable (money comes in), −1 for a payable.
fn direction_of(title: &Value) -> i64 {
    if title["kind"] == "payable" { -1 } else { 1 }
}

impl Assistant {
    async fn title_in(
        &self,
        identity: &Identity,
        employees: &Employees,
        batch: &mut Batch,
        id: &Value,
    ) -> Result<(Uuid, Value), ToolFailure> {
        let path = record_path("titles", id)?;
        let id = uuid_of(id).ok_or_else(|| ToolFailure::new("Identificador inválido."))?;
        if let Some(title) = batch.titles.get(&id) {
            return Ok((id, title.clone()));
        }
        let title = self.record(identity, employees, &path).await?;
        batch.titles.insert(id, title.clone());
        Ok((id, title))
    }

    async fn account_name(
        &self,
        identity: &Identity,
        employees: &Employees,
        batch: &mut Batch,
        id: &Value,
    ) -> Result<String, ToolFailure> {
        self.batch_name(identity, employees, batch, "accounts", id)
            .await
    }

    /// A record's name, read once per batch.
    async fn batch_name(
        &self,
        identity: &Identity,
        employees: &Employees,
        batch: &mut Batch,
        collection: &str,
        id: &Value,
    ) -> Result<String, ToolFailure> {
        let path = record_path(collection, id)?;
        let id = uuid_of(id).ok_or_else(|| ToolFailure::new("Identificador inválido."))?;
        let key = (collection.to_owned(), id);
        if let Some(name) = batch.names.get(&key) {
            return Ok(name.clone());
        }
        let record = self.record(identity, employees, &path).await?;
        if collection == "cards" && record["kind"] == "credit" && !CREDIT_CARDS_OFFERED {
            return Err(ToolFailure::new(CREDIT_CARD_UNAVAILABLE));
        }
        let name = clean(&record["name"]);
        batch.names.insert(key, name.clone());
        Ok(name)
    }

    /// The card a payment, a receipt or a lançamento names.
    async fn card_name(
        &self,
        identity: &Identity,
        employees: &Employees,
        batch: &mut Batch,
        paid: &Value,
    ) -> Result<Option<String>, ToolFailure> {
        match paid.get("card_id").filter(|id| !id.is_null()) {
            Some(id) => Ok(Some(
                self.batch_name(identity, employees, batch, "cards", id)
                    .await?,
            )),
            None => Ok(None),
        }
    }

    pub(crate) async fn paid_card_line(
        &self,
        identity: &Identity,
        employees: &Employees,
        batch: &mut Batch,
        paid: &Value,
    ) -> Result<Option<String>, ToolFailure> {
        let card = self.card_name(identity, employees, batch, paid).await?;
        Ok(card_line(card.as_deref(), paid))
    }

    /// One settlement registered (15.1): "Dá baixa de … · Data do pagamento: … · Conta: …".
    pub(crate) async fn settlement_register(
        &self,
        identity: &Identity,
        employees: &Employees,
        body: &Value,
        batch: &mut Batch,
    ) -> Result<Enriched, ToolFailure> {
        capped(&[&body["amount"], &body["interest"], &body["discount"]])?;
        let (title_id, title) = self
            .title_in(identity, employees, batch, &body["title_id"])
            .await?;
        let account = self
            .account_name(identity, employees, batch, &body["account_id"])
            .await?;
        let number = body["installment_number"].as_i64().unwrap_or_default();
        let installment = installment_of(&title, number)?;
        let amount = cents(&body["amount"]);
        let open = *batch
            .opens
            .get(&(title_id, number))
            .unwrap_or(&cents(&installment["open"]));
        let open_after = open.saturating_sub(amount);
        batch.opens.insert((title_id, number), open_after);
        let net = amount
            .saturating_add(cents(&body["interest"]))
            .saturating_sub(cents(&body["discount"]));
        let partner = partner_of(&title);
        let mut lines = vec![format!(
            "Dá baixa de {} na parcela {number} de {partner} · Data do pagamento: {} · Conta: {account}",
            brl(amount),
            date(&body["settled_on"])
        )];
        let card = self.card_name(identity, employees, batch, body).await?;
        lines.extend(card_line(card.as_deref(), body));
        lines.extend(salary_line(&title, open, open_after).map(str::to_owned));
        if body["settled_on"] == installment["due_on"] {
            lines.push(due_line(&installment["due_on"]));
            batch.due += 1;
        }
        let marked: Vec<String> = body["commissions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|mark| brl(cents(&mark["amount"])))
            .collect();
        if !marked.is_empty() {
            lines.push(format!("Comissões marcadas: {}", marked.join(", ")));
        }
        let reason = &body["adjustment_reason"];
        if reason.as_str().is_some_and(|text| !text.trim().is_empty()) {
            lines.push(format!("Motivo: {}", clean(reason)));
        }
        batch.move_balance(
            uuid_of(&body["account_id"]),
            &account,
            net.saturating_mul(direction_of(&title)),
        );
        batch.items += 1;
        Ok(Enriched {
            lines,
            detail: json!({
                "partner": title["partner_name"],
                "title": title["description"],
                "installment": number,
                "installment_amount": installment["amount"],
                "installment_open": open,
                "settled": amount,
                "interest": body["interest"],
                "discount": body["discount"],
                "adjustment_reason": body["adjustment_reason"],
                "commissions": body["commissions"],
                "net": net,
                "settled_on": body["settled_on"],
                "account": account,
                "card": card,
                "open_after": open_after,
            }),
            amount: Some(amount),
            ..Enriched::default()
        })
    }
}

/// "{conta}: o saldo sobe/cai {valor}", one per account whose balance changes.
fn balance_lines<'a>(moves: impl Iterator<Item = (&'a str, i64)>) -> Vec<String> {
    moves
        .filter_map(|(name, delta)| match delta.signum() {
            1 => Some(format!("{name}: o saldo sobe {}", brl(delta))),
            -1 => Some(format!(
                "{name}: o saldo cai {}",
                brl(delta.saturating_abs())
            )),
            _ => None,
        })
        .collect()
}

/// S3 (ADR 0022 Decision 10): an opening balance changed on an account with
/// lançamentos shifts the balance and every `balance_after`.
pub fn account_update(body: &Value, before: Option<&Value>) -> Enriched {
    let lines = match (before, body.get("opening_balance").and_then(Value::as_i64)) {
        (Some(account), Some(balance)) if account["has_transactions"] == true => {
            let difference = balance.saturating_sub(cents(&account["opening_balance"]));
            if difference == 0 {
                Vec::new()
            } else {
                vec![format!(
                    "O saldo da conta e de todos os lançamentos muda em {}.",
                    signed(difference)
                )]
            }
        }
        _ => Vec::new(),
    };
    Enriched {
        lines,
        ..Enriched::default()
    }
}

fn installment_of(title: &Value, number: i64) -> Result<Value, ToolFailure> {
    title["installments"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|installment| installment["number"].as_i64() == Some(number))
        .cloned()
        .ok_or_else(|| ToolFailure::new("Essa parcela não existe nesta conta."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partner_name_loses_bidi_characters() {
        assert_eq!(partner_of(&json!({ "partner_name": "T\u{202e}X" })), "TX");
        assert_eq!(
            partner_of(&json!({ "partner_name": null })),
            "Sem favorecido"
        );
    }

    #[test]
    fn the_due_date_line_is_the_designers() {
        assert_eq!(
            due_line(&json!("2026-09-30")),
            "Atenção: a data do pagamento é igual ao vencimento da parcela (30/09/2026). Confira no extrato do banco se o dinheiro entrou ou saiu nesse dia."
        );
    }

    #[test]
    fn the_batch_lines_count_the_items_the_due_dates_and_the_balances() {
        let account = Some(Uuid::nil());
        let mut batch = Batch {
            items: 30,
            due: 3,
            ..Batch::default()
        };
        batch.move_balance(account, "Sicredi PJ", 144_000_000);
        batch.move_balance(Some(Uuid::max()), "Banco do Brasil PF", -144_000_000);
        batch.move_balance(None, "Caixa", 0);
        assert_eq!(
            batch_lines(SETTLEMENT_REGISTER, &batch).unwrap(),
            vec![
                "Dá baixa em 30 parcelas · 3 com a data igual ao vencimento",
                "Sicredi PJ: o saldo sobe R$ 1.440.000,00",
                "Banco do Brasil PF: o saldo cai R$ 1.440.000,00",
            ]
        );
        let one = Batch {
            items: 1,
            ..Batch::default()
        };
        assert_eq!(
            batch_lines(SETTLEMENT_REGISTER, &one).unwrap(),
            vec!["Dá baixa em 1 parcela", "O saldo da conta não muda."]
        );
        assert!(batch_lines("finance_settlement_remove", &one).is_none());
    }

    #[test]
    fn an_opening_balance_change_names_the_shift() {
        let account = json!({ "has_transactions": true, "opening_balance": 81_200_000 });
        assert_eq!(
            account_update(&json!({ "opening_balance": 43_700 }), Some(&account)).lines,
            vec!["O saldo da conta e de todos os lançamentos muda em −R$ 811.563,00."]
        );
        assert_eq!(
            account_update(&json!({ "opening_balance": 81_300_000 }), Some(&account)).lines,
            vec!["O saldo da conta e de todos os lançamentos muda em +R$ 1.000,00."]
        );
        let empty = json!({ "has_transactions": false, "opening_balance": 0 });
        assert!(
            account_update(&json!({ "opening_balance": 10 }), Some(&empty))
                .lines
                .is_empty()
        );
        assert!(
            account_update(&json!({ "name": "X" }), Some(&account))
                .lines
                .is_empty()
        );
    }
}
