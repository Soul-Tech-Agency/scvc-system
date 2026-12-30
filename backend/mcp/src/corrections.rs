//! Correcting finance entries through the assistant (ADR 0022 Decisions 7, 10
//! to 12; texts `assistant-texts.md` 15.1): the previews of a settlement's
//! register and correction (one or a batch, S4), of a transaction's correction
//! and of an account's opening balance.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::api::{Identity, ToolFailure};
use crate::enrichers::{
    CREDIT_CARD_UNAVAILABLE, CREDIT_CARDS_OFFERED, Enriched, brl, capped, cents, date, record_path,
    text,
};
use crate::import_confirm::clean;
use crate::privacy::Employees;
use crate::tools::Assistant;

pub const SETTLEMENT_REGISTER: &str = "finance_settlement_register";
pub const SETTLEMENT_UPDATE: &str = "finance_settlement_update";
pub const TRANSACTION_UPDATE: &str = "finance_transaction_update";
pub const ACCOUNT_UPDATE: &str = "finance_account_update";

const NO_PAYEE: &str = "Sem favorecido";
const CORRECTS: &str = "Corrige a baixa da ";
const NO_PLANTING: &str = "nenhum";
const NO_CARD: &str = "nenhum";
/// Names the title of a correction in its bound summary, so `apply_confirmed`
/// can stop the later items of a title whose earlier item was not applied.
const TITLE_KEY: &str = "Id da conta a pagar/receber: ";
const REPEATED: &str =
    "Esta baixa aparece mais de uma vez no lote. Junte as mudanças dela num item só.";
pub const STOPPED_TITLE: &str = "Parou: a correção anterior deste título não foi aplicada";
/// The API's `settlement_is_offset` message, shown before the confirmation.
const OFFSET: &str = "Esta baixa é uma compensação da troca e não pode ser editada. Estorne a compensação para refazê-la.";
const UNCHANGED_ONE: &str = "O saldo da conta não muda.";
const UNCHANGED_ALL: &str = "Os saldos das contas não mudam.";
const UNCONFIRMED_THESE: &str = "Não consegui confirmar estas; vou conferir.";
/// A baixa that leaves a salary payable's installment paid (`assistant-texts.md` 15.5).
pub const SALARY_SETTLED: &str = "Pagamento a funcionário: se este for um salário lançado automaticamente, com esta baixa a parcela fica paga, e o sistema pode lançar desde já os salários dos próximos meses (até dois).";
/// A correction that leaves a salary payable's installment paid (15.5).
pub const SALARY_SETTLED_BY_UPDATE: &str = "Pagamento a funcionário: se este for um salário lançado automaticamente, com esta correção a parcela fica paga, e o sistema pode lançar desde já os salários dos próximos meses (até dois).";
/// A correction that reopens a salary payable's installment (15.5).
pub const SALARY_REOPENED_BY_UPDATE: &str = "Pagamento a funcionário: se este for um salário lançado automaticamente, com esta correção a parcela volta a ter valor em aberto. Os salários dos próximos meses que já foram lançados continuam lançados.";
/// An estorno of a salary payable's baixa (15.5).
pub const SALARY_REOPENED: &str = "Pagamento a funcionário: se este for um salário lançado automaticamente, ao estornar esta baixa a parcela volta a ter valor em aberto. Se ela ficar sem nenhuma baixa, registrar um pagamento do tipo Salário para o mesmo mês cancela este salário.";

/// What the items of one preview share: the titles read, the installments'
/// open amounts as the earlier items leave them, the titles whose `version`
/// is already bound, and each account's balance change.
#[derive(Debug, Default)]
pub struct Batch {
    titles: HashMap<Uuid, Value>,
    opens: HashMap<(Uuid, i64), i64>,
    bound: HashSet<Uuid>,
    settlements: HashSet<Uuid>,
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
        SETTLEMENT_UPDATE => format!("Corrige {}", plural(batch.items, "baixa", "baixas")),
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

/// An account id as a comparable key: the parsed UUID, else the raw text.
fn key_of(value: &Value) -> String {
    uuid_of(value).map_or_else(
        || value.as_str().unwrap_or_default().to_owned(),
        |id| id.to_string(),
    )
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

/// The salary line (15.5) of a register or correction on a title of origin
/// `employee_payment` whose installment goes from open to paid, or, for a
/// correction, from paid to open.
pub fn salary_line(
    operation_id: &str,
    title: &Value,
    open: i64,
    open_after: i64,
) -> Option<&'static str> {
    if title["origin"] != "employee_payment" {
        return None;
    }
    match (operation_id, open > 0, open_after > 0) {
        (SETTLEMENT_REGISTER, true, false) => Some(SALARY_SETTLED),
        (SETTLEMENT_UPDATE, true, false) => Some(SALARY_SETTLED_BY_UPDATE),
        (SETTLEMENT_UPDATE, false, true) => Some(SALARY_REOPENED_BY_UPDATE),
        _ => None,
    }
}

/// +1 for a receivable (money comes in), −1 for a payable.
fn direction_of(title: &Value) -> i64 {
    if title["kind"] == "payable" { -1 } else { 1 }
}

fn changed<'a>(body: &'a Value, before: &Value, key: &str) -> Option<&'a Value> {
    body.get(key)
        .filter(|value| !value.is_null() && *value != &before[key])
        .filter(|value| uuid_of(value).is_none_or(|id| uuid_of(&before[key]) != Some(id)))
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

    async fn name_at(
        &self,
        identity: &Identity,
        employees: &Employees,
        collection: &str,
        id: &Value,
    ) -> Result<String, ToolFailure> {
        let record = self
            .record(identity, employees, &record_path(collection, id)?)
            .await?;
        Ok(clean(&record["name"]))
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
        lines.extend(salary_line(SETTLEMENT_REGISTER, &title, open, open_after).map(str::to_owned));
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
        batch.bound.insert(title_id);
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

    /// One settlement corrected (S2, S4; 15.1): only the fields that change, the
    /// open amount after (in sequence for items of one installment), the due-date
    /// line, and the title's `version` bound on the first item of each title.
    pub(crate) async fn settlement_update(
        &self,
        identity: &Identity,
        employees: &Employees,
        body: &Value,
        before: Option<&Value>,
        batch: &mut Batch,
    ) -> Result<Enriched, ToolFailure> {
        let saved = before.ok_or_else(|| ToolFailure::new("Baixa não encontrada."))?;
        if !batch
            .settlements
            .insert(uuid_of(&saved["id"]).ok_or_else(|| ToolFailure::new("Baixa não encontrada."))?)
        {
            return Err(ToolFailure::new(REPEATED));
        }
        if saved["kind"] == "offset" {
            batch.items += 1;
            return Ok(Enriched {
                lines: vec![OFFSET.to_owned()],
                blocked: Some(
                    json!({ "code": "settlement_is_offset", "message": OFFSET, "hint": null }),
                ),
                ..Enriched::default()
            });
        }
        capped(&[&body["amount"], &body["interest"], &body["discount"]])?;
        let (title_id, title) = self
            .title_in(identity, employees, batch, &saved["title_id"])
            .await?;
        let number = saved["installment_number"].as_i64().unwrap_or_default();
        let installment = installment_of(&title, number)?;
        let pick = |key: &str| changed(body, saved, key).unwrap_or(&saved[key]).clone();
        let (amount, interest, discount) = (pick("amount"), pick("interest"), pick("discount"));
        let settled_on = pick("settled_on");
        let saved_net = saved["net"].as_i64().unwrap_or_else(|| {
            cents(&saved["amount"])
                .saturating_add(cents(&saved["interest"]))
                .saturating_sub(cents(&saved["discount"]))
        });
        let net = cents(&amount)
            .saturating_add(cents(&interest))
            .saturating_sub(cents(&discount));
        let saved_account = clean(&saved["account_name"]);
        let account = match changed(body, saved, "account_id") {
            Some(id) => self.account_name(identity, employees, batch, id).await?,
            None => saved_account.clone(),
        };
        let saved_card = saved["card"]["id"]
            .is_string()
            .then(|| clean(&saved["card"]["name"]));
        let card = match body.get("card_id") {
            Some(Value::Null) => None,
            Some(id) if key_of(id) == key_of(&saved["card"]["id"]) => saved_card.clone(),
            Some(id) => Some(
                self.batch_name(identity, employees, batch, "cards", id)
                    .await?,
            ),
            None if changed(body, saved, "account_id").is_some() => None,
            None => saved_card.clone(),
        };
        let partner = partner_of(&title);
        let mut lines = vec![format!(
            "{CORRECTS}parcela {number} de {partner} ({})",
            clean(&title["description"])
        )];
        if changed(body, saved, "settled_on").is_some() {
            lines.push(format!(
                "  Data do pagamento: {} → {}",
                date(&saved["settled_on"]),
                date(&settled_on)
            ));
        }
        if changed(body, saved, "account_id").is_some() {
            lines.push(format!("  Conta: {saved_account} → {account}"));
        }
        if card != saved_card {
            let shown = |card: &Option<String>| card.clone().unwrap_or(NO_CARD.to_owned());
            lines.push(format!(
                "  Cartão: {} → {}",
                shown(&saved_card),
                shown(&card)
            ));
        }
        for (key, label) in [
            ("amount", "Valor"),
            ("interest", "Juros e multa"),
            ("discount", "Desconto"),
        ] {
            if let Some(after) = changed(body, saved, key) {
                lines.push(format!(
                    "  {label}: {} → {}",
                    brl(cents(&saved[key])),
                    brl(cents(after))
                ));
            }
        }
        let open = *batch
            .opens
            .get(&(title_id, number))
            .unwrap_or(&cents(&installment["open"]));
        let open_after = open
            .saturating_add(cents(&saved["amount"]))
            .saturating_sub(cents(&amount));
        batch.opens.insert((title_id, number), open_after);
        lines.push(format!("  Falta na parcela depois: {}", brl(open_after)));
        lines.push(format!("  {TITLE_KEY}{title_id}"));
        lines.extend(salary_line(SETTLEMENT_UPDATE, &title, open, open_after).map(str::to_owned));
        if settled_on == installment["due_on"] {
            lines.push(due_line(&installment["due_on"]));
            batch.due += 1;
        }
        let sign = direction_of(&title);
        batch.move_balance(
            uuid_of(&saved["account_id"]),
            &saved_account,
            saved_net.saturating_mul(-sign),
        );
        let new_account = changed(body, saved, "account_id")
            .and_then(uuid_of)
            .or_else(|| uuid_of(&saved["account_id"]));
        batch.move_balance(new_account, &account, net.saturating_mul(sign));
        let mut sent = match body {
            Value::Object(fields) => fields.clone(),
            _ => Map::new(),
        };
        if batch.bound.insert(title_id) {
            sent.insert("version".to_owned(), title["version"].clone());
        } else {
            sent.remove("version");
        }
        batch.items += 1;
        Ok(Enriched {
            lines,
            detail: json!({
                "partner": title["partner_name"],
                "title": title["description"],
                "installment": number,
                "installment_open": open,
                "settled_on": { "before": saved["settled_on"], "after": settled_on },
                "account": { "before": saved_account, "after": account },
                "card": { "before": saved_card, "after": card },
                "settled": { "before": saved["amount"], "after": amount },
                "interest": { "before": saved["interest"], "after": interest },
                "discount": { "before": saved["discount"], "after": discount },
                "net": net,
                "open_after": open_after,
            }),
            body: Some(Value::Object(sent)),
            ..Enriched::default()
        })
    }

    /// A transfer side after the body: the given account when it differs (by
    /// id) from the saved one, else the saved one.
    async fn side(
        &self,
        identity: &Identity,
        employees: &Employees,
        body: &Value,
        field: &str,
        id: &str,
        name: &str,
    ) -> Result<(String, String), ToolFailure> {
        match body.get(field).filter(|value| !value.is_null()) {
            Some(given) if key_of(given) != id => Ok((
                key_of(given),
                self.name_at(identity, employees, "accounts", given).await?,
            )),
            _ => Ok((id.to_owned(), name.to_owned())),
        }
    }

    /// "{talhão} ({safra})" of a planting, "nenhum" for none.
    async fn planting_label(
        &self,
        identity: &Identity,
        employees: &Employees,
        id: &Value,
    ) -> Result<String, ToolFailure> {
        if id.is_null() {
            return Ok(NO_PLANTING.to_owned());
        }
        let planting = self
            .record(identity, employees, &record_path("plantings", id)?)
            .await?;
        Ok(match planting["harvest_name"].as_str() {
            Some(_) => format!(
                "{} ({})",
                clean(&planting["field_name"]),
                clean(&planting["harvest_name"])
            ),
            None => clean(&planting["field_name"]),
        })
    }

    /// A manual transaction or a transfer corrected (S1; texts 15.1): the first
    /// line names it by its saved values, then the balance lines, then only the
    /// fields that change.
    pub(crate) async fn transaction_update(
        &self,
        identity: &Identity,
        employees: &Employees,
        body: &Value,
        before: Option<&Value>,
    ) -> Result<Enriched, ToolFailure> {
        let saved = before.ok_or_else(|| ToolFailure::new("Lançamento não encontrado."))?;
        capped(&[&body["amount"]])?;
        let transfer = saved["origin"] == "transfer";
        let out = saved["direction"] == "out";
        let old_amount = cents(&saved["amount"]);
        let amount = changed(body, saved, "amount").map_or(old_amount, cents);
        let account_name = clean(&saved["account_name"]);
        let description = clean(&saved["description"]);
        let day = date(&saved["occurred_on"]);
        let mut fields = Vec::new();
        let mut moves: Vec<(String, String, i64)> = Vec::new();
        let mut add = |id: &str, name: &str, delta: i64| match moves
            .iter_mut()
            .find(|(known, _, _)| known == id)
        {
            Some((_, _, total)) => *total = total.saturating_add(delta),
            None => moves.push((id.to_owned(), name.to_owned(), delta)),
        };
        let first = if transfer {
            let counterpart = clean(&saved["counterpart_account_name"]);
            let (from_id, to_id) = if out {
                (
                    key_of(&saved["account_id"]),
                    key_of(&saved["counterpart_account_id"]),
                )
            } else {
                (
                    key_of(&saved["counterpart_account_id"]),
                    key_of(&saved["account_id"]),
                )
            };
            let (from, to) = if out {
                (account_name, counterpart)
            } else {
                (counterpart, account_name)
            };
            let (new_from_id, new_from) = self
                .side(
                    identity,
                    employees,
                    body,
                    "from_account_id",
                    &from_id,
                    &from,
                )
                .await?;
            let (new_to_id, new_to) = self
                .side(identity, employees, body, "to_account_id", &to_id, &to)
                .await?;
            if new_from_id != from_id {
                fields.push(format!("  Sai da conta: {from} → {new_from}"));
            }
            if new_to_id != to_id {
                fields.push(format!("  Entra na conta: {to} → {new_to}"));
            }
            add(&from_id, &from, old_amount);
            add(&to_id, &to, old_amount.saturating_neg());
            add(&new_from_id, &new_from, amount.saturating_neg());
            add(&new_to_id, &new_to, amount);
            format!(
                "Corrige a transferência de {} de {day}, de {from} para {to} ({description})",
                brl(old_amount)
            )
        } else {
            let account_id = key_of(&saved["account_id"]);
            let (new_id, new_account) =
                match body.get("account_id").filter(|value| !value.is_null()) {
                    Some(given) if key_of(given) != account_id => {
                        let name = self.name_at(identity, employees, "accounts", given).await?;
                        fields.push(format!("  Conta: {account_name} → {name}"));
                        (key_of(given), name)
                    }
                    _ => (account_id.clone(), account_name.clone()),
                };
            let sign = if out { -1 } else { 1 };
            add(&account_id, &account_name, old_amount.saturating_mul(-sign));
            add(&new_id, &new_account, amount.saturating_mul(sign));
            format!(
                "Corrige a {} de {} de {day} na conta {account_name} ({description})",
                if out { "saída" } else { "entrada" },
                brl(old_amount)
            )
        };
        if amount != old_amount {
            fields.push(format!("  Valor: {} → {}", brl(old_amount), brl(amount)));
        }
        if let Some(after) = changed(body, saved, "occurred_on") {
            fields.push(format!("  Data: {day} → {}", date(after)));
        }
        if let Some(after) = changed(body, saved, "description") {
            fields.push(format!("  Descrição: {description} → {}", clean(after)));
        }
        if !transfer {
            if let Some(id) = changed(body, saved, "category_id") {
                let name = self.name_at(identity, employees, "categories", id).await?;
                fields.push(format!(
                    "  Categoria: {} → {name}",
                    clean(&saved["category_name"])
                ));
            }
            if body.get("planting_id").is_some() && body["planting_id"] != saved["planting_id"] {
                let old = self
                    .planting_label(identity, employees, &saved["planting_id"])
                    .await?;
                let new = self
                    .planting_label(identity, employees, &body["planting_id"])
                    .await?;
                fields.push(format!("  Talhão: {old} → {new}"));
            }
        }
        let mut lines = vec![first];
        let balances = balance_lines(moves.iter().map(|(_, name, delta)| (name.as_str(), *delta)));
        if balances.is_empty() {
            lines.push(
                if transfer {
                    UNCHANGED_ALL
                } else {
                    UNCHANGED_ONE
                }
                .to_owned(),
            );
        } else {
            lines.extend(balances);
        }
        lines.extend(fields);
        Ok(Enriched {
            lines,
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

/// The installment of a correction item, from its bound summary: "parcela 1 de TX (Venda soja TX)".
fn corrected_of(item: &Value) -> String {
    item["summary"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find_map(|line| line.split_once(CORRECTS).map(|(_, rest)| rest.to_owned()))
        .unwrap_or_else(|| "baixa".to_owned())
}

/// The title of a settlement correction item, from its bound summary.
pub fn title_of(item: &Value) -> Option<Uuid> {
    item["summary"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .find_map(|line| line.trim_start().strip_prefix(TITLE_KEY))
        .and_then(|id| Uuid::parse_str(id).ok())
}

/// Whether an apply item is a settlement correction (`PATCH /settlements/{uuid}`).
fn corrects_a_settlement(item: &Value) -> bool {
    item["method"]
        .as_str()
        .is_some_and(|method| method.eq_ignore_ascii_case("patch"))
        && item["path"]
            .as_str()
            .and_then(|path| path.strip_prefix("/settlements/"))
            .is_some_and(|id| Uuid::parse_str(id.split('?').next().unwrap_or(id)).is_ok())
}

/// The title of each item (`None` for other operations). A settlement
/// correction without its title line fails closed: `None` overall.
pub fn titles_of(items: &[Value]) -> Option<Vec<Option<Uuid>>> {
    items
        .iter()
        .map(|item| {
            if corrects_a_settlement(item) {
                title_of(item).map(Some)
            } else {
                Some(None)
            }
        })
        .collect()
}

/// After a batch of corrections (15.1, AC-30): "Corrigidas: {n}", "Não
/// corrigidas: {n}" with each refused item's installment and message.
pub fn outcome(items: &[Value], results: &[Value]) -> Option<Vec<String>> {
    let corrections = !items.is_empty()
        && items.iter().all(|item| {
            item["method"]
                .as_str()
                .is_some_and(|m| m.eq_ignore_ascii_case("patch"))
                && item["path"]
                    .as_str()
                    .and_then(|path| path.strip_prefix("/settlements/"))
                    .is_some_and(|id| Uuid::parse_str(id.split('?').next().unwrap_or(id)).is_ok())
        });
    if !corrections {
        return None;
    }
    let mut done = 0;
    let mut refused = Vec::new();
    let mut unknown = Vec::new();
    let mut to_check = false;
    for (item, result) in items.iter().zip(results) {
        match result["status"].as_str() {
            Some("done") => done += 1,
            Some("unconfirmed") => {
                unknown.push(corrected_of(item));
                to_check |= !crate::writes::asks_to_resend(result);
            }
            _ => refused.push(format!(
                "{}: {}",
                corrected_of(item),
                text(&result["message"])
            )),
        }
    }
    let mut lines = Vec::new();
    if done > 0 {
        lines.push(format!("Corrigidas: {done}"));
    }
    if !refused.is_empty() {
        lines.push(format!("Não corrigidas: {}", refused.len()));
        lines.extend(refused);
    }
    if !unknown.is_empty() {
        lines.push(format!("Sem confirmação: {}", unknown.len()));
        lines.extend(unknown);
        if to_check {
            lines.push(UNCONFIRMED_THESE.to_owned());
        }
    }
    Some(lines)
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
            batch_lines(SETTLEMENT_UPDATE, &batch).unwrap(),
            vec![
                "Corrige 30 baixas · 3 com a data igual ao vencimento",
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

    #[test]
    fn the_outcome_lists_the_corrected_and_the_refused() {
        let item = |n: u8| {
            json!({
                "method": "PATCH",
                "path": format!("/settlements/{}", Uuid::now_v7()),
                "summary": ["Corrigir baixa", "Empresa: F", format!("Corrige a baixa da parcela {n} de TX (Venda soja TX)")],
            })
        };
        let items = [item(1), item(2), item(3)];
        let results = [
            json!({ "status": "done" }),
            json!({ "status": "failed", "message": "O valor passa do que falta pagar desta parcela." }),
            json!({ "status": "unconfirmed", "message": "Não confirmado; confira na tela." }),
        ];
        assert_eq!(
            outcome(&items, &results).unwrap(),
            vec![
                "Corrigidas: 1",
                "Não corrigidas: 1",
                "parcela 2 de TX (Venda soja TX): O valor passa do que falta pagar desta parcela.",
                "Sem confirmação: 1",
                "parcela 3 de TX (Venda soja TX)",
                "Não consegui confirmar estas; vou conferir.",
            ]
        );
        let resend = json!({ "status": "unconfirmed", "message": crate::writes::RESTARTING });
        assert_eq!(
            outcome(&items[..2], &[json!({ "status": "done" }), resend.clone()]).unwrap(),
            vec![
                "Corrigidas: 1",
                "Sem confirmação: 1",
                "parcela 2 de TX (Venda soja TX)",
            ]
        );
        assert_eq!(
            outcome(&items[1..], &[results[2].clone(), resend])
                .unwrap()
                .last()
                .unwrap(),
            "Não consegui confirmar estas; vou conferir."
        );
        let register = [json!({ "method": "POST", "path": "/settlements" })];
        assert!(outcome(&register, &[json!({ "status": "done" })]).is_none());
    }
}
