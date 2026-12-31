use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use chrono_tz::America::Sao_Paulo;
use reqwest::StatusCode;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::api::{Identity, ToolFailure};
use crate::catalog::Operation;
use crate::generic::with_query;
use crate::import_confirm::clean;
use crate::privacy::{self, Employees};
use crate::tools::Assistant;

use crate::corrections::{self, Batch, SETTLEMENT_REGISTER};
const SETTLEMENT_REMOVE: &str = "finance_settlement_remove";
pub const REVERSAL_MUST_SAY: &str = "A operação desta conta foi desfeita: ao estornar a última baixa, a conta fecha e não aceita outra. Informe to_correct: false para só estornar; true (lançar outra em seguida) é recusado.";
pub const NO_MONEY_MOVED: &str = "Quem confirma declara que esta baixa foi digitada por engano e que nenhum dinheiro saiu nem entrou. Por isso nenhum comprovante é pedido, e a declaração fica no histórico com o motivo.";
pub const WRONG_DATA: &str = "Quem confirma declara que o pagamento existe e foi lançado com dado errado. Por isso nenhum comprovante é pedido, a declaração fica no histórico com o motivo e os donos são avisados.";
const TRANSACTION_REMOVE: &str = "finance_transaction_remove";
pub const ENTRY_REVERSED: &str = "Estorna o lançamento (numa transferência, os dois lados): ele deixa de contar no saldo e fica registrado com o motivo.";
const ACCOUNT_TRANSFER: &str = "finance_account_transfer";
const NAMED_WITHOUT_CARD_NUMBER: [&str; 6] = [
    "finance_account_register",
    "finance_account_update",
    "finance_card_label_register",
    "finance_card_label_update",
    "finance_card_register",
    "finance_card_update",
];
/// Turned on together with the screens of credit cards (slice 5).
pub const CREDIT_CARDS_OFFERED: bool = false;
pub const CREDIT_CARD_UNAVAILABLE: &str =
    "O cartão de crédito ainda não está disponível no sistema.";
const CARD_NUMBER_REFUSED: &str =
    "Não digite o número inteiro do cartão. Use só os 4 últimos dígitos.";
const CARD_NAME_REFUSED: &str =
    "O nome parece ter um número de cartão. Use só um apelido, como Cartão do João.";
const ACCOUNT_NAME_REFUSED: &str = "Este nome parece ter um número de cartão. Se for agência e conta, separe com letras: Ag 1234 CC 12345-6.";
const BRAND_WITH_DIGITS: &str = "A bandeira não pode ter números.";
const INVALID_LAST_DIGITS: &str = "Informe os 4 últimos dígitos do cartão.";
const COMPANY_REMOVE: &str = "party_company_remove";
const ASSISTANT_UPDATE: &str = "party_company_update_assistant";
const CONNECTION_REMOVE: &str = "auth_assistant_connection_remove";
const IMPORT_CONFIRM: &str = "fiscal_invoice_import_confirm";
pub const INVOICE_ISSUE: &str = "fiscal_invoice_issue";
pub const REMOVAL_REASON_SET: &str = "weighing_ticket_scale_removal_reason_set";
pub const INVOICE_RETRY: &str = "fiscal_invoice_retry";
pub const INVOICE_CANCEL: &str = "fiscal_invoice_cancel";
const INVOICE_UPDATE: &str = "fiscal_invoice_update";
const INVOICE_REMOVE: &str = "fiscal_invoice_remove";
const PURCHASE_REGISTER: &str = "finance_purchase_register";
const PURCHASE_UPDATE: &str = "finance_purchase_update";
const OVER_CONTRACT_FLAG: &str = "confirm_over_contract";
const SECOND_NOTE: &str = "sale_has_outside_note";
const SECOND_NOTE_FLAG: &str = "confirm_second_note";
const WITHOUT_NOTE: &str = "Sem nota do produtor: o Funrural não será retido desta compra.";
const NOTE_UNANSWERED: &str = "Nota do produtor não informada: se a empresa retém imposto, a compra só é lançada com a resposta. O produtor tem nota, emitida ou a emitir?";
const TAXES_KEPT: &str = "Os impostos desta compra não mudam.";
const NOTE_MISSING: &str = "Nota do produtor não informada.";
const PURCHASE_NOTE_UNREAD: &str = "Não consegui ler a nota desta compra.";
const NOTE_BACK: &str = "Nota do produtor passa a \"com nota\": os impostos dele voltam a valer; se houver imposto retido, o valor a pagar diminui.";
/// Above this a reversal reason would not fit whole in the summary the member confirms.
const MAX_REASON_BYTES: usize = 6 * 1024;
/// Under the summary's cut of a line, the prefix included.
const REASON_LINE_CHARS: usize = 900;
const SALE_UPDATE: &str = "finance_sale_update";
const SALE_SPLIT: &str = "finance_sale_allocations_set";
const DUE_UNREAD: &str = "Não consegui ver o vencimento; confira na conta depois de gravar.";
pub const OVER_CONTRACT_UNREAD: &str = "Não foi possível conferir a quantidade do contrato agora. Se a carga passar do contrato, ela não será lançada.";
const REQUEST_REGISTER: &str = "procurement_purchase_request_register";
const TRANSACTION_REGISTER: &str = "finance_transaction_register";
const TITLE_REGISTER: &str = "finance_title_register";
const INPUT_PURCHASE_REGISTER: &str = "finance_input_purchase_register";
const SERVICE_STATEMENT_REGISTER: &str = "finance_service_statement_register";
pub const SHORTFALL_CHARGE_APPROVE: &str = "finance_waiver_shortfall_charge_approve";
pub const SHORTFALL_CHARGE_DISMISS: &str = "finance_waiver_shortfall_charge_dismiss";
const SHORTFALL_CHARGE_GONE: &str = "Não encontrei essa cobrança de isenção nesta empresa.";
const SHORTFALL_CHARGE_DECIDED: &str = "Esta cobrança de isenção já foi decidida.";
pub const SHORTFALL_REASON_GIVEN: &str =
    "Motivo da dispensa: informado (o texto não aparece na prévia)";
const GRAMS_PER_SACA: u64 = 60_000;
const SETTINGS_UPDATE: &str = "finance_settings_update";
const PROFILE_UPDATE: &str = "fiscal_profile_update";
const WITHDRAWAL_UPDATE: &str = "finance_withdrawal_update";
const CONTRACT_REGISTER: &str = "finance_contract_register";
const CONTRACT_UPDATE: &str = "finance_contract_update";
const CONTRACT_REMOVE: &str = "finance_contract_remove";
pub const CONTRACT_REMOVED: &str = "O contrato sai das listas e dos totais e fica em Contratos, na situação Removidos, de onde pode voltar pela tela. As ligações com outros contratos, a troca e o corretor saem com ele e não voltam.";
const PROFILE_SERIES: &str = "Série";
const PROFILE_NEXT_IN: &str = "Próximo número em";
const PROFILE_EMPTY: &str = "vazio";
const PROFILE_HOMOLOGATION: &str = "homologação";
const PROFILE_PRODUCTION: &str = "produção";

pub const ENRICHED: [&str; 18] = [
    SETTLEMENT_REGISTER,
    SETTLEMENT_REMOVE,
    ACCOUNT_TRANSFER,
    "party_company_update",
    COMPANY_REMOVE,
    SETTINGS_UPDATE,
    "procurement_settings_update",
    PROFILE_UPDATE,
    "fiscal_profile_set_environment",
    ASSISTANT_UPDATE,
    CONNECTION_REMOVE,
    IMPORT_CONFIRM,
    INVOICE_ISSUE,
    INVOICE_RETRY,
    INVOICE_CANCEL,
    crate::attach::DOCUMENT_LINK,
    crate::do_not_post::MARK,
    crate::do_not_post::UNDO,
];

/// A `full_read` POST that is never a tool (read by an enricher, or by none).
#[cfg(test)]
pub const PREVIEW_ONLY: [&str; 5] = [
    "finance_service_statement_preview",
    "fiscal_invoice_issue_preview",
    "fiscal_invoice_retry_preview",
    "inventory_movement_batch_preview",
    "weighing_manual_ticket_duplicate_check",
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
pub const STATEMENT_TICKETS_REFUSED: &str =
    "Há tickets que não podem entrar na medição. Tire-os da lista e faça a prévia de novo.";
const STATEMENT_PREVIEW_PATH: &str = "/service-statements/preview";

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

/// EST-18: what a withdrawal's new fee charges, on the grain that pays it. With none, the API
/// accepts the fee and saves 0.
pub fn withdrawal_fee_line(
    operation_id: &str,
    body: &Value,
    before: Option<&Value>,
) -> Option<String> {
    let fee = body["fee_per_sack"]
        .as_i64()
        .filter(|_| operation_id == WITHDRAWAL_UPDATE)?;
    let charged = before?["charged_quantity"].as_i64()?;
    Some(match charged {
        0 => "Nada a cobrar nesta retirada: a taxa fica em zero.".to_owned(),
        _ => format!(
            "{} sobre {} sc = {}",
            brl(fee),
            sacks(charged),
            brl(shortfall_value(charged, fee))
        ),
    })
}

/// A refusal decided by the body alone, before anything is read.
pub fn refused_early(operation_id: &str, body: &Value) -> Option<&'static str> {
    if operation_id == SET_ENVIRONMENT && body["environment"] != "homologation" {
        return Some(NO_PRODUCTION);
    }
    let of_credit = operation_id == "finance_card_label_register"
        || (operation_id == "finance_card_register" && body["kind"] == "credit");
    if of_credit && !CREDIT_CARDS_OFFERED {
        return Some(CREDIT_CARD_UNAVAILABLE);
    }
    if !NAMED_WITHOUT_CARD_NUMBER.contains(&operation_id) {
        return None;
    }
    let typed = |field: &str| body[field].as_str().unwrap_or_default().to_owned();
    if holds_card_number(&typed("name")) {
        return Some(if operation_id.starts_with("finance_card_") {
            CARD_NAME_REFUSED
        } else {
            ACCOUNT_NAME_REFUSED
        });
    }
    if typed("brand").chars().any(char::is_numeric) {
        return Some(BRAND_WITH_DIGITS);
    }
    refused_last_digits(&body["last_digits"])
}

/// The API's `LastDigits`: exactly 4 digits.
fn refused_last_digits(value: &Value) -> Option<&'static str> {
    if value.is_null() {
        return None;
    }
    let typed = value.as_str().map(str::trim).unwrap_or_default();
    let digits = typed.chars().filter_map(digit_of).count();
    match digits {
        4 if typed.len() == 4 => None,
        5.. => Some(CARD_NUMBER_REFUSED),
        _ => Some(INVALID_LAST_DIGITS),
    }
}

/// The saved value of a field of the body. A payment answers its card as an object, and a
/// withdrawal its fee inside its charge.
pub fn saved_value(record: &Map<String, Value>, key: &str) -> Value {
    match (record.get(key), key) {
        (Some(value), _) => value.clone(),
        (None, "card_id") => record
            .get("card")
            .map_or(Value::Null, |card| card["id"].clone()),
        (None, "fee_per_sack") => record
            .get("charge")
            .map_or(Value::Null, |charge| charge["fee_per_sack"].clone()),
        (None, _) => Value::Null,
    }
}

/// The same rule as `finance`'s `card_number` (ADR 0053 D2), so the number reaches no preview.
fn passes_check_digit(digits: &[u32]) -> bool {
    digits
        .iter()
        .rev()
        .enumerate()
        .map(|(index, digit)| match index % 2 {
            0 => *digit,
            _ => digit * 2 / 10 + digit * 2 % 10,
        })
        .sum::<u32>()
        .is_multiple_of(10)
}

fn digit_of(character: char) -> Option<u32> {
    match character {
        '\u{ff10}'..='\u{ff19}' => Some(u32::from(character) - 0xff10),
        _ => character.to_digit(10),
    }
}

fn joins_digits(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            '-' | '.' | '_' | '\u{2010}'..='\u{2015}' | '\u{2212}'
        )
}

/// Whether a run of digits holds 13 to 19 digits that pass the card check digit: neighbouring
/// groups taken whole, the 16 digits that start at a group, 16 digits of a block of 17 to 19, or 13
/// to 19 of a longer block. Spaces, dashes, dots and underscores join groups, invisible characters
/// are ignored, and anything else, a slash included, ends the run.
fn holds_card_number(text: &str) -> bool {
    let text = text.replace(
        [
            '\u{ad}', '\u{200b}', '\u{200c}', '\u{200d}', '\u{2060}', '\u{feff}',
        ],
        "",
    );
    text.split(|character: char| digit_of(character).is_none() && !joins_digits(character))
        .any(|run| {
            let groups: Vec<Vec<u32>> = run
                .split(joins_digits)
                .map(|group| group.chars().filter_map(digit_of).collect::<Vec<u32>>())
                .filter(|group| !group.is_empty())
                .collect();
            let in_a_block = groups.iter().any(|group| {
                let sizes = match group.len() {
                    17..=19 => 16..=16,
                    20.. => 13..=19,
                    _ => return false,
                };
                sizes
                    .into_iter()
                    .any(|size| group.windows(size).any(passes_check_digit))
            });
            in_a_block
                || (0..groups.len()).any(|first| {
                    let digits = groups[first..].concat();
                    digits.get(..16).is_some_and(passes_check_digit)
                })
                || (0..groups.len()).any(|first| {
                    let mut digits = Vec::new();
                    groups[first..]
                        .iter()
                        .map_while(|group| {
                            digits.extend(group);
                            (digits.len() <= 19)
                                .then(|| digits.len() >= 13 && passes_check_digit(&digits))
                        })
                        .any(|found| found)
                })
        })
}

fn closed_month(months: &Value, month: &str) -> Option<Enriched> {
    let closed = months
        .as_array()?
        .iter()
        .any(|row| row["month"] == month && row["state"] == "closed");
    let (year, number) = month.split_once('-')?;
    let message = format!(
        "O mês {number}/{year} está fechado no financeiro. Para lançar ou corrigir nesse mês, o dono precisa reabrir o mês."
    );
    closed.then(|| Enriched {
        lines: vec![message.clone()],
        blocked: Some(json!({ "code": "period_closed", "message": message, "hint": null })),
        ..Enriched::default()
    })
}

/// The fields a write's body names differently from the record it changes, and where the record
/// has them.
pub fn stored_fields(operation_id: &str) -> &'static [(&'static str, &'static str)] {
    match operation_id {
        "procurement_purchase_request_update" => &[
            ("bought_by", "/bought/bought_by"),
            ("bought_on", "/bought/bought_on"),
        ],
        "weighing_ticket_update" => &[("source_document", "/manual/source_document")],
        REMOVAL_REASON_SET => &[
            ("note", "/scale_removal/reason_note"),
            ("reason", "/scale_removal/reason"),
        ],
        _ => &[],
    }
}

/// Whether the generic preview reads the record the write starts from. An
/// issue creates a note, so the list of notes at its parent path is no record.
pub fn reads_before(operation_id: &str) -> bool {
    operation_id != INVOICE_ISSUE && operation_id != crate::attach::DOCUMENT_LINK
}

/// Whether the preview goes on without the record it couldn't read, or that names an employee: the
/// API asks these writes for no permission to read the ticket, and refuses what it must itself.
pub fn goes_on_unread(operation_id: &str) -> bool {
    [
        "weighing_ticket_scale_removal_keep",
        "weighing_ticket_scale_removal_revert",
    ]
    .contains(&operation_id)
}

/// Whether the generic line of a soft removal is shown: a canceled note, a
/// reversed entry and a removed contract stay on the screens, so theirs never shows it.
pub fn shows_soft_removal(operation_id: &str) -> bool {
    ![INVOICE_CANCEL, TRANSACTION_REMOVE, CONTRACT_REMOVE].contains(&operation_id)
}

/// The API still answers a removed contract (#162), but takes no write on it: a preview finds none.
pub(crate) fn refuse_removed_contract(path: &str, record: &Value) -> Result<(), ToolFailure> {
    if path.starts_with("/contracts/") && !record["deleted_at"].is_null() {
        return Err(ToolFailure::new("Registro não encontrado."));
    }
    Ok(())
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
        "recipient_document_required" => {
            "Leia os CNPJs do comprador (fiscal_invoice_issue_recipients), mostre ao membro e pergunte para qual deles é a nota. Nunca escolha por ele. Mande o escolhido em recipient_document_id e peça a prévia de novo."
        }
        "carrier_incomplete" => {
            "Acerte o transportador do frete da venda (a mensagem acima diz o motivo) e peça a prévia de novo. O assistente pode ajudar a completar o cadastro, com prévia."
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

/// Sacas of 60 kg with two decimals, half up, as the screens show them.
fn sacks(grams: i64) -> String {
    let sign = if grams < 0 { "-" } else { "" };
    let grams = grams.unsigned_abs();
    let rest = grams % GRAMS_PER_SACA;
    let hundredths = (rest * 100 + GRAMS_PER_SACA / 2) / GRAMS_PER_SACA;
    let whole = grams / GRAMS_PER_SACA + hundredths / 100;
    format!("{sign}{},{:02}", grouped(whole), hundredths % 100)
}

pub const NEGATIVE_FLAG: &str = "confirm_negative_balance";
const MOVEMENT_REVERSE: &str = "inventory_movement_reverse";
const WHOLE_INPUT_PURCHASE: &str = "Desfaz a compra inteira: tudo o que ela trouxe sai do estoque, e a conta a pagar fica “Estornada”.";
const REASON_MISSING: &str = "Informe o motivo.";
const CANCEL_REASON_MISSING: &str = "Informe o motivo do cancelamento.";
const REMOVAL_REASON_MISSING: &str = "Informe o motivo da exclusão.";
const DEARER_REASON_MISSING: &str = "Informe por que não escolheu o menor preço.";
const ARRIVAL_MISSING: &str = "Informe se o insumo já chegou.";
const ASK_ARRIVAL: &str = "Pergunte ao membro se o insumo já chegou e envie a resposta em awaits_delivery: false se já chegou, true se ainda não. Nunca escolha por ele.";
const ENTERS_NOW: &str = "O insumo entra no estoque ao confirmar.";
const ENTERS_LATER: &str = "O insumo não entra no estoque agora: fica como “Falta receber”.";

/// ADR 0032 D6: the assistant never confirms a negative reversal, so the
/// model's flag is dropped (the API would not honour it either).
fn without_negative_flag(body: &Value) -> Enriched {
    match body {
        Value::Object(fields) if fields.contains_key(NEGATIVE_FLAG) => {
            let mut sent = fields.clone();
            sent.remove(NEGATIVE_FLAG);
            Enriched {
                body: Some(Value::Object(sent)),
                ..Enriched::default()
            }
        }
        _ => Enriched::default(),
    }
}

fn of_input_purchase(movement: &Value) -> bool {
    movement["origin"] == "input_purchase"
}

fn of_any_purchase(movement: &Value) -> bool {
    of_input_purchase(movement)
        || (movement["kind"] == "transfer" && movement["transfer_purpose"] == "purchase")
}

/// #107 AC-55: the assistant undoes an input purchase only whole, and says so. The reason of any
/// purchase's undo is shown; `missing_reason` asks for it.
fn movement_reverse(before: Option<&Value>, body: &Value) -> Result<Enriched, ToolFailure> {
    let mut enriched = without_negative_flag(body);
    let movement = before.unwrap_or(&Value::Null);
    if of_input_purchase(movement) {
        enriched.lines.push(WHOLE_INPUT_PURCHASE.to_owned());
    }
    if of_any_purchase(movement) && !blank(&body["reason"]) {
        enriched
            .lines
            .extend(reason_lines(body["reason"].as_str().unwrap_or_default())?);
    }
    Ok(enriched)
}

/// Whether the quote named costs more than the cheapest one of the purchase request.
fn above_lowest(request: &Value, body: &Value) -> bool {
    let total = request["quotes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|quote| uuid(&quote["id"]).is_some_and(|id| uuid(&body["quote_id"]) == Some(id)))
        .and_then(|quote| quote["total"].as_i64());
    total
        .zip(request["lowest_total"].as_i64())
        .is_some_and(|(total, lowest)| total > lowest)
}

fn new_rate(tax: &Value, body: &Value) -> bool {
    let rate = |value: &Value| value["rate"].as_str()?.trim().parse::<f64>().ok();
    rate(tax)
        .zip(rate(body))
        .is_some_and(|(saved, sent)| saved != sent)
}

/// Whether the body leaves the producer without a tax he has, or says so of one for the first time.
fn stops_a_tax(producer: &Value, body: &Value) -> bool {
    let sent = body["taxes"].as_array().map_or(&[][..], Vec::as_slice);
    producer["taxes"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|tax| {
            let default = tax["withheld_by_default"] == true;
            let setting = tax["setting"].as_bool();
            sent.iter()
                .filter(|input| uuid(&input["tax_id"]) == uuid(&tax["tax_id"]))
                .map(|input| input["withheld"].as_bool())
                .any(|withheld| {
                    withheld != setting
                        && (withheld == Some(false)
                            || (setting.unwrap_or(default) && !withheld.unwrap_or(default)))
                })
        })
}

/// The API refuses these writes without a reason, and some with a short one, so it is asked before
/// the member confirms. A fixation's removal is asked too, though the API takes it without one:
/// every reversed bill needs a reason. A condition that can't be read asks nothing: the API still refuses.
pub fn missing_reason(operation_id: &str, body: &Value, before: Option<&Value>) -> Option<Value> {
    let before = before.unwrap_or(&Value::Null);
    let lacks = |field: &str, least: usize| {
        body[field]
            .as_str()
            .is_none_or(|reason| reason.trim().chars().count() < least)
    };
    let removal = &before["scale_removal"];
    let (field, least, message) = match operation_id {
        MOVEMENT_REVERSE if of_any_purchase(before) => {
            ("reason", 1, "Informe o motivo do estorno.")
        }
        "procurement_purchase_request_cancel" => ("reason", 1, CANCEL_REASON_MISSING),
        "tasks_task_change_status" if body["status"] == "canceled" => {
            ("reason", 1, CANCEL_REASON_MISSING)
        }
        INVOICE_CANCEL => ("reason", 15, CANCEL_REASON_MISSING),
        "procurement_purchase_request_choose" if above_lowest(before, body) => {
            ("reason", 1, DEARER_REASON_MISSING)
        }
        "procurement_purchase_request_buy"
            if before["status"] != "approved" && above_lowest(before, body) =>
        {
            ("reason", 1, DEARER_REASON_MISSING)
        }
        SHORTFALL_CHARGE_DISMISS => ("reason", 1, "Informe o motivo da dispensa."),
        "finance_fixation_remove"
        | "finance_harvest_closing_reopen"
        | "finance_withholding_tax_remove" => ("reason", 10, REASON_MISSING),
        "finance_withholding_tax_update" if new_rate(before, body) && lacks("rate_reason", 10) => {
            ("rate_reason", 10, "Diga por que o percentual mudou.")
        }
        "finance_withholding_tax_update"
            if ["active", "withheld_by_default"]
                .iter()
                .any(|field| before[*field] == true && body[*field] == false) =>
        {
            (
                "withholding_reason",
                10,
                "Diga por que o imposto deixa de ser retido.",
            )
        }
        "finance_producer_withholding_update" if stops_a_tax(before, body) => (
            "withholding_reason",
            10,
            "Diga por que este produtor fica sem o imposto.",
        ),
        crate::ticket_weight::UPDATE => ("reason", 3, "Informe o motivo da correção."),
        crate::do_not_post::MARK
        | crate::do_not_post::UNDO
        | "weighing_ticket_remove"
        | "weighing_ticket_revert"
        | "weighing_ticket_scale_change_apply"
        | "weighing_ticket_scale_change_decline" => ("reason", 3, REASON_MISSING),
        crate::do_not_post::REPOST
            if before["direction"] == "outbound"
                && uuid(&body["harvest_id"])
                    .is_some_and(|harvest| uuid(&before["harvest_id"]) != Some(harvest)) =>
        {
            ("reason", 3, "Informe o motivo da troca de safra.")
        }
        REMOVAL_REASON_SET
        | "weighing_ticket_scale_removal_keep"
        | "weighing_ticket_scale_removal_revert"
            if body["reason"] == "other" =>
        {
            ("note", 10, REMOVAL_REASON_MISSING)
        }
        REMOVAL_REASON_SET => ("reason", 1, REMOVAL_REASON_MISSING),
        "weighing_ticket_scale_removal_keep" | "weighing_ticket_scale_removal_revert"
            if removal.is_object() && removal["reason"].is_null() =>
        {
            ("reason", 1, REMOVAL_REASON_MISSING)
        }
        _ => return None,
    };
    let size = if least > 1 {
        format!(", com pelo menos {least} caracteres,")
    } else {
        String::new()
    };
    lacks(field, least).then(|| {
        json!({
            "code": "reason_required",
            "message": message,
            "hint": format!("Pergunte o motivo ao membro{size} e envie em {field}. Nunca invente um."),
        })
    })
}

pub const NEGATIVE_UNCONFIRMED: &str = "negative_balance_unconfirmed";
/// ADR 0032 D6: the assistant cannot confirm a reversal that leaves a
/// partner's balance below zero; that is done on the movement screen.
pub const REVERSE_ON_SCREEN: &str = "Este estorno deixa o saldo do parceiro negativo e precisa da confirmação de quem vê o saldo. Estorne pela tela do movimento, que mostra o saldo e pede a confirmação.";

/// AC-10 of #157: a purchase above what the producer has is not ready, with the API's own answer.
fn above_balance(left: i64, harvest: Option<Uuid>) -> Value {
    let left = left.max(0);
    let harvest = if harvest.is_some() {
        "nesta safra"
    } else {
        "sem safra"
    };
    json!({
        "code": "purchase_above_balance",
        "message": format!(
            "O produtor tem {} sc ({}) {harvest}. A compra não pode passar disso.",
            sacks(left),
            kilograms(left)
        ),
        "hint": null,
    })
}

/// CON-P1: the line of a load that takes its contract past its quantity.
pub fn over_contract_line(number: Option<&str>, excess: i64) -> String {
    format!(
        "Acima do contrato: esta carga passa a quantidade do contrato {} em {} ({} sc). Ao confirmar, a carga é lançada mesmo assim.",
        number.unwrap_or("sem número"),
        kilograms(excess),
        sacks(excess)
    )
}

/// CVR-08: the two parts of a purchase above a fixed-price contract, with the price typed for the
/// sacks that pass it, and their sum.
pub fn two_prices_line(contract_price: i64, typed: i64, quantity: i64, excess: i64) -> String {
    let above = excess.min(quantity);
    let inside = quantity - above;
    let total =
        brl(shortfall_value(inside, contract_price).saturating_add(shortfall_value(above, typed)));
    let (above, typed) = (sacks(above), brl(typed));
    if inside == 0 {
        return format!("As {above} sc ficam a {typed}: total {total}.");
    }
    format!(
        "Ficam {} sc a {} (preço do contrato) e {above} sc a {typed}: total {total}.",
        sacks(inside),
        brl(contract_price)
    )
}

/// The line when the balance cannot be read: the API then decides.
pub fn unread_balance_line(producer: Option<&str>) -> String {
    let whose = match producer {
        Some(name) => format!("de {name}"),
        None => "do produtor".to_owned(),
    };
    format!(
        "Não foi possível conferir o saldo {whose} agora. Se a compra passar do que ele tem, ela não será lançada."
    )
}

/// A name as shown in a line: a non-blank string, cleaned; `None` otherwise.
pub fn shown_name(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(|_| clean(value))
        .filter(|name| !name.trim().is_empty())
}

/// The task of a new purchase request: number and title, the number alone
/// without a readable title, or the id when the task cannot be read.
fn task_line(task: Option<&Value>, id: &str) -> String {
    let number = task.and_then(|task| task["number"].as_i64());
    let title = task.and_then(|task| shown_name(&task["title"]));
    match (number, title) {
        (Some(number), Some(title)) => format!("Da tarefa nº {number}: {title}"),
        (Some(number), None) => format!("Da tarefa nº {number}"),
        (None, _) => format!("Da tarefa {}", crate::stock::unknown_name(id)),
    }
}

/// The purchase request a new expense names: number and item, the number alone
/// without a readable item, or the id when the request cannot be read.
fn purchase_request_line(request: Option<&Value>, id: &str) -> String {
    let number = request.and_then(|request| shown_name(&request["number"]));
    let item = request.and_then(|request| shown_name(&request["item"]));
    match (number, item) {
        (Some(number), Some(item)) => format!("Do pedido de compra nº {number}: {item}"),
        (Some(number), None) => format!("Do pedido de compra nº {number}"),
        (None, _) => format!("Do pedido de compra {}", crate::stock::unknown_name(id)),
    }
}

fn uuid(value: &Value) -> Option<Uuid> {
    value.as_str().and_then(|id| Uuid::parse_str(id).ok())
}

/// The row of `GET /stock-balances` for exactly this key in this company:
/// `Ok(None)` when the company has no such balance (it is zero), `Err` when
/// the answer names another key or another company.
pub fn balance_row(
    rows: &Value,
    company: Uuid,
    key: (Uuid, Uuid, Option<Uuid>),
) -> Result<Option<&Value>, ()> {
    let rows = rows.as_array().ok_or(())?;
    let (product, producer, harvest) = key;
    let this_key = |row: &Value| {
        uuid(&row["company_id"]) == Some(company)
            && uuid(&row["product_id"]) == Some(product)
            && uuid(&row["owner_id"]) == Some(producer)
            && match harvest {
                Some(harvest) => uuid(&row["harvest_id"]) == Some(harvest),
                None => row["harvest_id"].is_null(),
            }
    };
    if !rows.iter().all(this_key) {
        return Err(());
    }
    match rows.as_slice() {
        [] => Ok(None),
        [row] if row["quantity"].is_i64() => Ok(Some(row)),
        _ => Err(()),
    }
}

/// Shown last on a note's preview and approval when a text the API put in the document is masked.
pub const NOTE_MASKED: &str = "O texto desta nota tem um nome ou CPF que o assistente não mostra. Confira a nota na tela do sistema antes de aprovar.";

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

/// Who a note goes to: the buyer, the branch when it has a name, and its CPF/CNPJ.
fn recipient_text(data: &Value) -> String {
    let buyer = text(&data["buyer_name"]);
    let document = text(&data["document"]["recipient"]["document"]);
    match data["recipient_document"]["unit_name"].as_str() {
        Some(unit) => format!("{buyer}, {unit} ({document})"),
        None => format!("{buyer} ({document})"),
    }
}

fn plates_line(vehicles: &Value) -> Option<String> {
    let plates: Vec<String> = vehicles
        .as_array()?
        .iter()
        .map(|vehicle| {
            format!(
                "{} ({})",
                text(&vehicle["plate"]),
                vehicle["uf"].as_str().unwrap_or("falta a UF")
            )
        })
        .collect();
    (!plates.is_empty()).then(|| format!("Placas: {}", plates.join(", ")))
}

/// The note's preview lines and the index of its total among them.
pub fn note_lines(operation_id: &str, data: &Value) -> Option<(Vec<String>, usize)> {
    let document = &data["document"];
    let environment = environment_line(&data["environment"])?;
    let mut lines = vec![if operation_id == INVOICE_RETRY {
        format!(
            "Reenviar a nota {}-{} rejeitada, para {}",
            data["series"],
            data["expected_number"],
            recipient_text(data)
        )
    } else {
        format!("Emitir nota fiscal da venda para {}", recipient_text(data))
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
    lines.extend(plates_line(&data["vehicles"]));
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

/// The body and record fields a preview never shows, in its lines, `before`
/// or `after`: a shortfall charge's reason is free personal text (ADR 0034
/// D15.10, LGPD). The body still carries it to the API.
pub fn hidden_fields(operation_id: &str) -> &'static [&'static str] {
    match operation_id {
        SHORTFALL_CHARGE_APPROVE | SHORTFALL_CHARGE_DISMISS => &["reason"],
        _ => &[],
    }
}

fn shortfall_value(grams: i64, fee_per_sack: i64) -> i64 {
    let product = i128::from(grams) * i128::from(fee_per_sack);
    let divisor = i128::from(GRAMS_PER_SACA);
    i64::try_from((product + divisor / 2) / divisor).unwrap_or(i64::MAX)
}

fn shortfall_blocked(code: &str, message: &str) -> Enriched {
    Enriched {
        lines: vec![message.to_owned()],
        blocked: Some(json!({ "code": code, "message": message, "hint": null })),
        ..Enriched::default()
    }
}

/// ADR 0034 D15.10: what the member approves or dismisses, in pt-BR, from the
/// charge as read: the client, the contract's number when the API shows it,
/// the sacks, the fee, the value and the due date (an approval) or only that a
/// reason is given (a dismissal, never its text). An approval without a
/// `due_on` gets the charge's `proposed_due_on` (the Settings term), so what
/// is shown is what is saved.
pub fn shortfall_charge(operation_id: &str, charge: Option<&Value>, body: &Value) -> Enriched {
    let Some(charge) = charge.filter(|charge| charge.is_object()) else {
        return shortfall_blocked("not_found", SHORTFALL_CHARGE_GONE);
    };
    if charge["status"] != "pending" {
        return shortfall_blocked("shortfall_charge_decided", SHORTFALL_CHARGE_DECIDED);
    }
    let quantity = cents(&charge["quantity"]);
    let mut lines = vec![format!(
        "Cliente: {}",
        shown_name(&charge["partner_name"]).unwrap_or_else(|| "cliente sem nome".to_owned())
    )];
    if let Some(number) = shown_name(&charge["service_contract_number"]) {
        lines.push(format!("Contrato de serviço: {number}"));
    }
    lines.push(format!("Sacas: {} sc", sacks(quantity)));
    let fee = body["fee_per_sack"]
        .as_i64()
        .or_else(|| charge["fee_per_sack"].as_i64());
    let value = fee.map(|fee| shortfall_value(quantity, fee));
    if operation_id == SHORTFALL_CHARGE_DISMISS {
        lines.push(match value {
            Some(value) => format!("Valor que deixa de ser cobrado: {}", brl(value)),
            None => "Valor: sem taxa por saca definida".to_owned(),
        });
        lines.push(SHORTFALL_REASON_GIVEN.to_owned());
        return Enriched {
            lines,
            ..Enriched::default()
        };
    }
    let mut saved = body.clone();
    let due_on = match body.get("due_on").filter(|due_on| !due_on.is_null()) {
        Some(due_on) => due_on.clone(),
        None => {
            let proposed = charge["proposed_due_on"].clone();
            if !proposed.is_null() {
                saved["due_on"] = proposed.clone();
            }
            proposed
        }
    };
    match (fee, value) {
        (Some(fee), Some(value)) => {
            lines.push(format!("Taxa por saca: {}", brl(fee)));
            lines.push(if value > 0 {
                format!("Valor: {} (conta a receber do cliente)", brl(value))
            } else {
                format!("Valor: {} (sem conta a receber)", brl(value))
            });
        }
        _ => lines.push("Taxa por saca: não informada (a aprovação pede a taxa)".to_owned()),
    }
    lines.push(format!("Vencimento: {}", date(&due_on)));
    Enriched {
        lines,
        body: (saved != *body).then_some(saved),
        ..Enriched::default()
    }
}

/// ADR 0039 D7: the sócio switch of a Settings update, in words; `null` or
/// absent leaves it unchanged and shows nothing.
pub fn settings_lines(body: &Value) -> Vec<String> {
    match body["shareholder_withdrawals_fee_free"].as_bool() {
        Some(on) => vec![format!(
            "Retiradas de sócios sem taxa: {}",
            if on { "Ligado" } else { "Desligado" }
        )],
        None => Vec::new(),
    }
}

pub fn fiscal_profile_lines(current: &Value, body: &Value) -> Vec<String> {
    let shown = |value: &Value| match value.as_i64().and_then(|n| u64::try_from(n).ok()) {
        Some(number) => grouped(number),
        None => PROFILE_EMPTY.to_owned(),
    };
    let mut lines = Vec::new();
    if let Some(series) = body["series"].as_i64() {
        let before = match current["series"].as_i64() {
            Some(stored) => stored.to_string(),
            None => PROFILE_EMPTY.to_owned(),
        };
        lines.push(format!("{PROFILE_SERIES}: {before} → {series}"));
    }
    for (field, stored, environment) in [
        (
            "last_homologation_number",
            "next_number",
            PROFILE_HOMOLOGATION,
        ),
        (
            "last_production_number",
            "next_production_number",
            PROFILE_PRODUCTION,
        ),
    ] {
        if let Some(next) = body[field]
            .as_i64()
            .and_then(|last| u64::try_from(last).ok())
            .map(|last| last + 1)
        {
            lines.push(format!(
                "{PROFILE_NEXT_IN} {environment}: {} → {}",
                shown(&current[stored]),
                grouped(next)
            ));
        }
    }
    lines
}

pub fn note(operation_id: &str) -> Option<&'static str> {
    match operation_id {
        MOVEMENT_REVERSE => Some("Desfaz o movimento no estoque (lança o movimento inverso)"),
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

fn flag_text(code: &str) -> &'static str {
    match code {
        "ticket_not_linkable" => "não pode entrar neste contrato",
        "ticket_not_linked" => "não está vinculado a este contrato",
        "ticket_billed" => "já está em outra medição",
        "ticket_without_moisture" => "sem umidade medida",
        "ticket_moisture_ambiguous" => {
            "há mais de um desconto marcado como umidade ou o valor está fora de 0 a 100%. Corrija na balança para cobrar a secagem."
        }
        _ => "não pode entrar na medição",
    }
}

pub fn statement_refusal(preview: &Value, asked: &Value) -> Option<Enriched> {
    let flagged = preview["flagged"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let ids = |value: &Value| -> Vec<String> {
        let mut ids: Vec<String> = value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|id| id.as_str().map(str::to_ascii_lowercase))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    };
    if flagged.is_empty() && ids(&preview["billable_ticket_ids"]) == ids(asked) {
        return None;
    }
    let code = flagged
        .first()
        .and_then(|flag| flag["code"].as_str())
        .unwrap_or("invalid");
    let lines = flagged
        .iter()
        .map(|flag| {
            let ticket = flag["scale_code"]
                .as_str()
                .or_else(|| flag["ticket_id"].as_str())
                .unwrap_or("?");
            format!(
                "Ticket {ticket}: {}",
                flag_text(flag["code"].as_str().unwrap_or_default())
            )
        })
        .collect();
    Some(Enriched {
        lines,
        blocked: Some(json!({
            "code": code,
            "message": STATEMENT_TICKETS_REFUSED,
            "hint": null,
        })),
        ..Enriched::default()
    })
}

pub fn statement_lines(contract: &Value, tickets: usize, total: i64) -> Vec<String> {
    vec![
        format!("Contrato nº {}", text(&contract["number"])),
        format!(
            "Cliente: {}",
            contract["partner_name"]
                .as_str()
                .unwrap_or("não encontrado")
        ),
        format!("Tickets: {tickets}"),
        format!("Total: {}", brl(total)),
    ]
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
    let count = match amounts.len() {
        1 => "1 item".to_owned(),
        n => format!("{n} itens"),
    };
    Some(format!("{what}: {} em {count}", brl(total)))
}

/// What the producer's note means for the Funrural once the purchase is saved: the answer the
/// body gives, else the `stored` one.
fn producer_note_line(body: &Value, stored: &Value) -> Option<&'static str> {
    let answer = body["producer_note"].as_str();
    let taxes_sent = !body["withholding_tax_ids"].is_null();
    match answer.or(stored.as_str()) {
        Some("without_note") => Some(WITHOUT_NOTE),
        Some(_) => {
            (answer.is_some() && stored == "without_note" && !taxes_sent).then_some(NOTE_BACK)
        }
        None if taxes_sent => Some(NOTE_MISSING),
        None => Some(NOTE_UNANSWERED),
    }
}

/// #149 AC-18: what a contract by value will be once saved. As in `finance`, an edit keeps what the
/// body leaves out, a `quantity` ends the value, and a new `pricing` brings its own price.
fn contract_value_lines(body: &Value, saved: &Value) -> Vec<String> {
    let agreed = body["agreed_value"]
        .as_i64()
        .or_else(|| saved["agreed_value"].as_i64())
        .filter(|_| body["quantity"].is_null());
    let Some(agreed) = agreed else {
        return Vec::new();
    };
    let typed = body["pricing"].as_str();
    let kind = body["kind"].as_str().or_else(|| saved["kind"].as_str());
    let price = match body.get("price_per_sack") {
        None if typed.is_none() => saved["price_per_sack"].as_i64(),
        price => price.and_then(Value::as_i64),
    };
    let premium = body.get("premium").unwrap_or(&saved["premium"]).as_i64();
    let loads = match (typed.or_else(|| saved["pricing"].as_str()), kind, price) {
        (Some("fixed"), _, Some(price)) => format!("Preço fixo: {} por saca.", brl(price)),
        (Some("board_price"), ..) | (Some("to_be_fixed"), Some("purchase"), _) => match premium {
            None | Some(0) => "Preço de cada carga: lousa do dia.".to_owned(),
            Some(premium) => format!(
                "Preço de cada carga: lousa do dia mais {} por saca.",
                brl(premium)
            ),
        },
        _ => "Preço de cada carga: falta informar.".to_owned(),
    };
    vec![
        format!(
            "Contrato por valor: {}, sem quantidade de sacas.",
            brl(agreed)
        ),
        loads,
    ]
}

/// A new purchase needs the answer even when it names its taxes. The note it is opened from is one.
fn register_note_line(body: &Value) -> Option<&'static str> {
    match producer_note_line(body, &Value::Null) {
        Some(NOTE_MISSING | NOTE_UNANSWERED) if !body["fiscal_invoice_id"].is_null() => None,
        Some(NOTE_MISSING) => Some(NOTE_UNANSWERED),
        line => line,
    }
}

/// The day the term counts from when an operation is priced now: the later of its day and today.
fn priced_today(on: &Value) -> String {
    let today = Utc::now().with_timezone(&Sao_Paulo).date_naive();
    today.to_string().max(text(on).to_owned())
}

/// A purchase priced without a contract and without installments: the only one whose due date can be
/// chosen.
fn single_spot_bill(body: &Value) -> bool {
    !body["spot_price"].is_null() && body["installments"].is_null()
}

/// Whether reversing the last payment closes the bill, its operation undone. A freight's never says
/// its operation was undone: there the API alone refuses.
pub fn closes_when_reversed(title: &Value) -> bool {
    title["origin_status"] == "reverted"
        && [
            "purchase",
            "input_purchase",
            "withdrawal",
            "sale",
            "sale_allocation",
        ]
        .iter()
        .any(|origin| title["origin"] == *origin)
}

/// The same where the reason is all there is: the API asks for 10 characters or more.
fn explained_lines(reason: &str) -> Result<Vec<String>, ToolFailure> {
    let lines = reason_lines(reason)?;
    if reason.trim().chars().count() < 10 {
        return Err(ToolFailure::new(
            "Escreva o motivo (pelo menos 10 caracteres).",
        ));
    }
    Ok(lines)
}

/// The reversal's reason as the member confirms it: quoted, on one line per `REASON_LINE_CHARS`,
/// its breaks as " / " and without invisible or direction characters, so none of it can pass for a
/// line of the system.
fn reason_lines(reason: &str) -> Result<Vec<String>, ToolFailure> {
    let visible = |part: &str| -> String {
        part.chars()
            .filter_map(|character| match character {
                '\t' => Some(' '),
                '"' | '\u{201c}' | '\u{201d}' => Some('\''),
                '\u{00ad}'
                | '\u{034f}'
                | '\u{061c}'
                | '\u{115f}'
                | '\u{1160}'
                | '\u{17b4}'
                | '\u{17b5}'
                | '\u{180b}'..='\u{180f}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{3164}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}'
                | '\u{ffa0}'
                | '\u{fff9}'..='\u{fffb}'
                | '\u{e0000}'..='\u{e0fff}' => None,
                other => (!other.is_control()).then_some(other),
            })
            .collect()
    };
    let breaks = [
        '\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
    ];
    let text = reason
        .split(breaks)
        .map(|part| visible(part).trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" / ");
    if text.is_empty() {
        return Err(ToolFailure::new("Informe o motivo."));
    }
    if text.len() > MAX_REASON_BYTES {
        return Err(ToolFailure::new(
            "O motivo é longo demais para a aprovação aqui. Faça isso pela tela do sistema.",
        ));
    }
    let characters: Vec<char> = text.chars().collect();
    let parts = characters.chunks(REASON_LINE_CHARS);
    let last = parts.len() - 1;
    Ok(parts
        .enumerate()
        .map(|(index, part)| {
            let opening = if index == 0 {
                "Motivo: \u{201c}"
            } else {
                "Motivo (continuação): "
            };
            let closing = if index == last { "\u{201d}" } else { "" };
            format!("{opening}{}{closing}", part.iter().collect::<String>())
        })
        .collect())
}

pub(crate) fn record_path(collection: &str, id: &Value) -> Result<String, ToolFailure> {
    id.as_str()
        .and_then(|id| Uuid::parse_str(id).ok())
        .map(|id| format!("/{collection}/{id}"))
        .ok_or_else(|| ToolFailure::new("Identificador inválido."))
}

const MAX_CENTS: i64 = 10_000_000_000_000;

pub(crate) fn capped(values: &[&Value]) -> Result<(), ToolFailure> {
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

pub(crate) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("?")
}

pub(crate) fn cents(value: &Value) -> i64 {
    value.as_i64().unwrap_or_default()
}

impl Assistant {
    pub(crate) async fn record(
        &self,
        identity: &Identity,
        employees: &Employees,
        path: &str,
    ) -> Result<Value, ToolFailure> {
        let operation = if path.starts_with("/titles/") {
            "finance_title_get"
        } else {
            ""
        };
        let mut body = self
            .state
            .api
            .get_json(identity, path)
            .await
            .map_err(|failure| failure.masked(employees))?;
        refuse_removed_contract(path, &body["data"])?;
        if employees.referenced_in(&body["data"])
            || employees.names_payroll(&body["data"])
            || privacy::is_payroll_record(&body["data"])
        {
            return Err(ToolFailure::new(privacy::UNAVAILABLE));
        }
        employees.mask(&mut body);
        privacy::apply_full(operation, &mut body).map_err(ToolFailure::new)?;
        Ok(body["data"].take())
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn enrich(
        &self,
        identity: &Identity,
        employees: &Employees,
        operation: &Operation,
        path_args: &Map<String, Value>,
        body: &Value,
        before: Option<&Value>,
        batch: &mut Batch,
    ) -> Result<Enriched, ToolFailure> {
        match operation.id.as_str() {
            SETTLEMENT_REGISTER => {
                self.settlement_register(identity, employees, body, batch)
                    .await
            }
            corrections::ACCOUNT_UPDATE => Ok(corrections::account_update(body, before)),
            SETTLEMENT_REMOVE => {
                self.settlement_remove(identity, employees, body, before)
                    .await
            }
            TRANSACTION_REMOVE => {
                let mut lines = vec![ENTRY_REVERSED.to_owned()];
                lines.extend(explained_lines(
                    body["reason"].as_str().unwrap_or_default(),
                )?);
                Ok(Enriched {
                    lines,
                    ..Enriched::default()
                })
            }
            CONTRACT_REMOVE => {
                let mut lines = vec![CONTRACT_REMOVED.to_owned()];
                lines.extend(explained_lines(
                    body["reason"].as_str().unwrap_or_default(),
                )?);
                Ok(Enriched {
                    lines,
                    ..Enriched::default()
                })
            }
            ACCOUNT_TRANSFER => {
                self.account_transfer(identity, employees, path_args, body)
                    .await
            }
            IMPORT_CONFIRM => {
                self.import_confirm(identity, employees, &path_args["id"], body)
                    .await
            }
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
                self.invoice_preview(identity, employees, &operation.id, path_args, body)
                    .await
            }
            INVOICE_CANCEL => Ok(Self::invoice_cancel(before, body)),
            INVOICE_UPDATE | INVOICE_REMOVE => Ok(self.closed_note(identity, before, body).await),
            crate::attach::DOCUMENT_LINK => self.document_link(identity, path_args, body).await,
            PURCHASE_REGISTER => {
                let mut enriched = self
                    .purchase_balance(identity, employees, body, batch)
                    .await;
                if enriched.blocked.is_some() {
                    return Ok(enriched);
                }
                enriched
                    .lines
                    .extend(self.purchase_moment_line(identity, employees, body).await);
                enriched
                    .lines
                    .extend(register_note_line(body).map(str::to_string));
                if !body["fiscal_invoice_id"].is_null() {
                    enriched
                        .lines
                        .push(self.purchase_note_line(identity, employees, body).await?);
                }
                if let Some(sent) = enriched.body.as_mut() {
                    let over = self
                        .purchase_over_contract(identity, employees, sent, &body["quantity"], batch)
                        .await;
                    enriched.lines.extend(over);
                    if single_spot_bill(body) {
                        let on = &body["purchased_on"];
                        let due = self
                            .due_line(identity, "purchase", on, text(on).to_owned(), sent)
                            .await;
                        enriched.lines.push(due);
                    }
                }
                Ok(enriched)
            }
            PURCHASE_UPDATE => {
                let mut sent = body.clone();
                let quantity = before.map_or(&Value::Null, |purchase| &purchase["quantity"]);
                let over = self
                    .purchase_over_contract(identity, employees, &mut sent, quantity, batch)
                    .await;
                let mut lines: Vec<String> = producer_note_line(
                    body,
                    before.map_or(&Value::Null, |purchase| &purchase["producer_note"]),
                )
                // An edit that answers nothing and names no tax leaves them as they are.
                .map(|line| {
                    if line == NOTE_UNANSWERED {
                        TAXES_KEPT
                    } else {
                        line
                    }
                })
                .map(str::to_string)
                .into_iter()
                .collect();
                lines.extend(over);
                if let Some(purchase) = before.filter(|_| single_spot_bill(body)) {
                    let on = &purchase["purchased_on"];
                    lines.push(
                        self.due_line(identity, "purchase", on, priced_today(on), &mut sent)
                            .await,
                    );
                }
                Ok(Enriched {
                    lines,
                    body: Some(sent),
                    ..Enriched::default()
                })
            }
            SALE_UPDATE | SALE_SPLIT => {
                let mut enriched = self
                    .sale_over_contract(identity, employees, body, before, batch)
                    .await;
                if let Some((sale, sent)) = before.zip(enriched.body.as_mut()) {
                    let due = if operation.id == SALE_UPDATE {
                        self.sale_due_line(identity, sale, body, sent).await
                    } else {
                        self.split_due_line(identity, sale, body).await
                    };
                    enriched.lines.extend(due);
                }
                Ok(enriched)
            }
            CONTRACT_REGISTER | CONTRACT_UPDATE => Ok(Enriched {
                lines: contract_value_lines(body, before.unwrap_or(&Value::Null)),
                ..Enriched::default()
            }),
            REQUEST_REGISTER => {
                self.request_task(identity, employees, &body["task_id"], batch)
                    .await
            }
            TITLE_REGISTER | INPUT_PURCHASE_REGISTER => {
                let mut enriched = self
                    .expense_request(identity, employees, &body["purchase_request_id"], batch)
                    .await?;
                enriched.lines.extend(
                    self.paid_card_line(identity, employees, batch, &body["paid_from"])
                        .await?,
                );
                if operation.id == TITLE_REGISTER {
                    let mut sent = body.clone();
                    enriched.lines.extend(
                        self.repeated_title(identity, employees, &mut sent, batch)
                            .await,
                    );
                    enriched.body = Some(sent);
                } else {
                    self.input_arrival(identity, body, &mut enriched).await;
                }
                Ok(enriched)
            }
            TRANSACTION_REGISTER => Ok(Enriched {
                lines: self
                    .paid_card_line(identity, employees, batch, body)
                    .await?
                    .into_iter()
                    .collect(),
                ..Enriched::default()
            }),
            MOVEMENT_REVERSE => movement_reverse(before, body),
            crate::harvest_record::REGISTER | crate::harvest_record::UPDATE => Ok(self
                .harvest_record(identity, employees, path_args, body, before, batch)
                .await),
            crate::ticket_weight::UPDATE => Ok(crate::ticket_weight::corrected(before, body)),
            crate::discount_mark::UPDATE => {
                self.discount_mark(identity, path_args, body, before).await
            }
            crate::do_not_post::MARK => {
                self.mark_do_not_post(identity, employees, path_args, body, before)
                    .await
            }
            crate::do_not_post::UNDO => self.undo_do_not_post(identity, employees, path_args).await,
            crate::do_not_post::REPOST => Ok(crate::do_not_post::reposted(before, body)),
            SERVICE_STATEMENT_REGISTER => self.statement_register(identity, employees, body).await,
            SHORTFALL_CHARGE_APPROVE | SHORTFALL_CHARGE_DISMISS => {
                Ok(shortfall_charge(&operation.id, before, body))
            }
            SETTINGS_UPDATE => Ok(Enriched {
                lines: settings_lines(body),
                ..Enriched::default()
            }),
            PROFILE_UPDATE => {
                let current = match before {
                    Some(before) => before.clone(),
                    None => self
                        .state
                        .api
                        .get_json(identity, "/fiscal-profile")
                        .await
                        .map(|mut answer| answer["data"].take())
                        .unwrap_or(Value::Null),
                };
                Ok(Enriched {
                    lines: fiscal_profile_lines(&current, body),
                    ..Enriched::default()
                })
            }
            _ => Ok(Enriched::default()),
        }
    }

    /// The task a purchase request is born in, read once per batch.
    async fn request_task(
        &self,
        identity: &Identity,
        employees: &Employees,
        task: &Value,
        batch: &mut Batch,
    ) -> Result<Enriched, ToolFailure> {
        if task.is_null() {
            return Ok(Enriched::default());
        }
        let path = record_path("tasks", task)?;
        let line = match batch.task_lines.get(&path) {
            Some(line) => line.clone(),
            None => {
                let mut read = self.state.api.get_json(identity, &path).await.ok();
                let task = read.as_mut().and_then(|body| {
                    privacy::filter_employees("tasks_task_get", body, employees).ok()?;
                    Some(&body["data"])
                });
                let line = task_line(task, path.trim_start_matches("/tasks/"));
                batch.task_lines.insert(path, line.clone());
                line
            }
        };
        Ok(Enriched {
            lines: vec![line],
            ..Enriched::default()
        })
    }

    /// The purchase request a new expense names, read once per batch.
    pub(crate) async fn expense_request(
        &self,
        identity: &Identity,
        employees: &Employees,
        request: &Value,
        batch: &mut Batch,
    ) -> Result<Enriched, ToolFailure> {
        if request.is_null() {
            return Ok(Enriched::default());
        }
        let path = record_path("purchase-requests", request)?;
        let line = match batch.purchase_request_lines.get(&path) {
            Some(line) => line.clone(),
            None => {
                let mut read = self.state.api.get_json(identity, &path).await.ok();
                let request = read.as_mut().and_then(|body| {
                    privacy::filter_employees("procurement_purchase_request_get", body, employees)
                        .ok()?;
                    Some(&body["data"])
                });
                let line =
                    purchase_request_line(request, path.trim_start_matches("/purchase-requests/"));
                batch.purchase_request_lines.insert(path, line.clone());
                line
            }
        };
        Ok(Enriched {
            lines: vec![line],
            ..Enriched::default()
        })
    }

    /// #107 AC-54: whether the goods came, asked only while the API lets a purchase wait for them.
    /// With the settings unread, the line still says what the body does.
    async fn input_arrival(&self, identity: &Identity, body: &Value, enriched: &mut Enriched) {
        let active = self
            .state
            .api
            .get_json(identity, crate::stock::SETTINGS_PATH)
            .await
            .ok()
            .and_then(|settings| settings["data"]["input_receipts_active"].as_bool());
        let awaits = body["awaits_delivery"].as_bool();
        if active == Some(false) {
            if awaits == Some(true) {
                enriched.blocked = Some(json!({
                    "code": "input_receipt_unavailable",
                    "message": "Ainda não é possível registrar uma compra que não chegou.",
                    "hint": null,
                }));
            }
            return;
        }
        match awaits {
            None if active == Some(true) => {
                enriched.blocked = Some(json!({
                    "code": "arrival_required",
                    "message": ARRIVAL_MISSING,
                    "hint": ASK_ARRIVAL,
                }));
            }
            Some(true) => enriched.lines.push(ENTERS_LATER.to_owned()),
            _ => enriched.lines.push(ENTERS_NOW.to_owned()),
        }
    }

    /// AC-10 of #157: what the producer has in the preview's company, less the items before it in
    /// the batch. An item refused here takes nothing from the ones after it.
    async fn purchase_balance(
        &self,
        identity: &Identity,
        employees: &Employees,
        body: &Value,
        batch: &mut Batch,
    ) -> Enriched {
        let mut enriched = Enriched {
            body: Some(body.clone()),
            ..Enriched::default()
        };
        let quantity = body["quantity"].as_i64().filter(|quantity| *quantity > 0);
        let key = uuid(&body["product_id"])
            .zip(uuid(&body["producer_id"]))
            .map(|(product, producer)| (product, producer, uuid(&body["harvest_id"])));
        let (Some(quantity), Some(key)) = (quantity, key) else {
            return enriched;
        };
        match self.producer_balance(identity, employees, key).await {
            Ok(balance) => {
                let left = balance.saturating_sub(batch.purchased(key));
                if quantity > left {
                    enriched.blocked = Some(above_balance(left, key.2));
                    return enriched;
                }
            }
            Err(()) => enriched
                .lines
                .push(self.unread_line(identity, employees, key.1).await),
        }
        batch.purchase(key, quantity);
        enriched
    }

    /// CON-P1: by how much a whole load, or each part of a split one, passes its contract. The
    /// model's `confirm_over_contract` is always dropped; it is set only with the lines. Items of
    /// one batch on the same contract count in sequence.
    async fn sale_over_contract(
        &self,
        identity: &Identity,
        employees: &Employees,
        body: &Value,
        before: Option<&Value>,
        batch: &mut Batch,
    ) -> Enriched {
        let mut sent = match body {
            Value::Object(fields) => fields.clone(),
            _ => Map::new(),
        };
        sent.remove(OVER_CONTRACT_FLAG);
        let quantity = before.and_then(|sale| sale["quantity"].as_i64());
        let parts: Vec<(Uuid, i64)> = before
            .and_then(|sale| sale["allocations"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|part| uuid(&part["contract_id"]).zip(part["quantity"].as_i64()))
            .collect();
        let split = body["allocations"].as_array();
        let targets: Vec<(Uuid, Option<i64>)> = match split {
            Some(split) => split
                .iter()
                .filter_map(|part| Some((uuid(&part["contract_id"])?, part["quantity"].as_i64())))
                .collect(),
            None => uuid(&body["contract_id"])
                .map(|contract| (contract, quantity))
                .into_iter()
                .collect(),
        };
        if split.is_some() || !targets.is_empty() || !body["price_per_sack"].is_null() {
            for (contract, part) in &parts {
                batch.load(*contract, part.saturating_neg());
            }
        }
        let mut lines = Vec::new();
        let mut unread = false;
        for (contract, added) in targets {
            if !added.is_some_and(|added| parts.contains(&(contract, added))) {
                let after = added.map(|added| batch.loaded(contract).saturating_add(added));
                match self.excess(identity, employees, contract, after).await {
                    Some((number, excess)) if excess > 0 => {
                        lines.push(over_contract_line(number.as_deref(), excess));
                    }
                    Some(_) => {}
                    None => unread = true,
                }
            }
            batch.load(contract, added.unwrap_or_default());
        }
        if unread {
            lines = vec![OVER_CONTRACT_UNREAD.to_owned()];
        } else if !lines.is_empty() {
            sent.insert(OVER_CONTRACT_FLAG.to_owned(), Value::Bool(true));
        }
        Enriched {
            lines,
            body: Some(Value::Object(sent)),
            ..Enriched::default()
        }
    }

    /// The contract's number and how far `added` takes it past its quantity (0 for a contract by
    /// value); `None` when it can't be read.
    async fn excess(
        &self,
        identity: &Identity,
        employees: &Employees,
        contract: Uuid,
        added: Option<i64>,
    ) -> Option<(Option<String>, i64)> {
        let contract = self
            .record(identity, employees, &format!("/contracts/{contract}"))
            .await
            .ok()?;
        let excess = match contract.get("quantity")? {
            Value::Null => 0,
            agreed => contract["delivered"]
                .as_i64()?
                .saturating_add(added?)
                .saturating_sub(agreed.as_i64()?),
        };
        Some((shown_name(&contract["number"]), excess))
    }

    /// The line of a purchase above its contract. The model's `confirm_over_contract` is always
    /// dropped; it is set only with the line, and `over_contract_quantity` only with two prices, as
    /// the line shows it. A contract that can't be read gets neither, and the API asks. Items of
    /// one batch on the same contract count in sequence.
    async fn purchase_over_contract(
        &self,
        identity: &Identity,
        employees: &Employees,
        sent: &mut Value,
        quantity: &Value,
        batch: &mut Batch,
    ) -> Option<String> {
        sent.as_object_mut()?.remove(OVER_CONTRACT_FLAG);
        let id = uuid(&sent["contract"]["contract_id"])?;
        let quantity = quantity.as_i64().filter(|quantity| *quantity > 0)?;
        let contract = self
            .record(identity, employees, &format!("/contracts/{id}"))
            .await
            .ok()?;
        let agreed = contract["quantity"].as_i64()?;
        let earlier = batch.contracted.entry(id).or_default();
        let excess = contract["delivered"]
            .as_i64()?
            .saturating_add(*earlier)
            .saturating_add(quantity)
            .saturating_sub(agreed);
        *earlier = earlier.saturating_add(quantity);
        if excess <= 0 {
            return None;
        }
        sent[OVER_CONTRACT_FLAG] = Value::Bool(true);
        let number = shown_name(&contract["number"]).map_or_else(String::new, |n| format!(" {n}"));
        let prices = contract["price_per_sack"]
            .as_i64()
            .zip(sent["price_per_sack"].as_i64())
            .filter(|(agreed, typed)| contract["pricing"] == "fixed" && agreed != typed)
            .map_or_else(String::new, |(agreed, typed)| {
                sent["over_contract_quantity"] = json!(excess.min(quantity));
                format!(" {}", two_prices_line(agreed, typed, quantity, excess))
            });
        Some(format!(
            "Acima do contrato{number}: esta compra passa a quantidade em {} sc.{prices} Ao confirmar, a compra é lançada mesmo assim.",
            sacks(excess)
        ))
    }

    /// The date a bill without a contract gets (FIN-02): by the company's term, counted from
    /// `counted_from`, or the operation's day without one. `None` when it can't be read.
    async fn default_due(
        &self,
        identity: &Identity,
        side: &str,
        on: &Value,
        counted_from: String,
    ) -> Option<Value> {
        let path = with_query("/finance/default-due", &[("on".to_owned(), counted_from)]);
        let read = self.state.api.get_json(identity, &path).await.ok()?;
        let due_on = Some(&read["data"][side]["due_on"]).filter(|due_on| !due_on.is_null());
        Some(due_on.unwrap_or(on).clone())
    }

    /// When the bill of a purchase or a sale without a contract is due. The date the API counts
    /// also goes in the body, so what is saved is what was shown.
    async fn due_line(
        &self,
        identity: &Identity,
        side: &str,
        on: &Value,
        counted_from: String,
        sent: &mut Value,
    ) -> String {
        if sent["due_on"].is_null() {
            let Some(due_on) = self.default_due(identity, side, on, counted_from).await else {
                return DUE_UNREAD.to_owned();
            };
            sent["due_on"] = due_on;
        }
        format!("Vencimento: {}", date(&sent["due_on"]))
    }

    /// The part of a split without a contract gets a receivable with a typed price and a buyer. As
    /// in the API, it keeps the date of the one it replaces: its own or the only one among the
    /// contracts that leave the sale.
    async fn split_due_line(
        &self,
        identity: &Identity,
        sale: &Value,
        body: &Value,
    ) -> Option<String> {
        if body["remainder_price_per_sack"].is_null() || sale["buyer_id"].is_null() {
            return None;
        }
        let lines = body["allocations"].as_array()?;
        let stays = |part: &Value| {
            lines
                .iter()
                .any(|line| uuid(&line["contract_id"]) == uuid(&part["contract_id"]))
        };
        let left: BTreeSet<&str> = sale["allocations"]
            .as_array()?
            .iter()
            .filter(|part| !stays(part))
            .filter_map(|part| part["title_next_due_on"].as_str())
            .collect();
        let own = sale["title_next_due_on"]
            .as_str()
            .filter(|_| sale["contract_id"].is_null());
        let due_on = match own.or_else(|| left.first().copied().filter(|_| left.len() == 1)) {
            Some(kept) => Some(json!(kept)),
            None => {
                let on = &sale["sold_on"];
                self.default_due(identity, "sale", on, priced_today(on))
                    .await
            }
        };
        Some(due_on.map_or_else(
            || DUE_UNREAD.to_owned(),
            |due_on| format!("Vencimento da parte sem contrato: {}", date(&due_on)),
        ))
    }

    /// A sale's receivable is born once it has a price and a buyer. The API takes a date only with
    /// a typed price: a sale that already had one only shows it.
    async fn sale_due_line(
        &self,
        identity: &Identity,
        sale: &Value,
        body: &Value,
        sent: &mut Value,
    ) -> Option<String> {
        let on = &sale["sold_on"];
        if !body["price_per_sack"].is_null() {
            if body["buyer_id"].is_null() && sale["buyer_id"].is_null() {
                return None;
            }
            return Some(
                self.due_line(identity, "sale", on, priced_today(on), sent)
                    .await,
            );
        }
        let waited_for_the_buyer = !body["buyer_id"].is_null()
            && body["contract_id"].is_null()
            && !sale["value"].is_null()
            && sale["allocations"].as_array().is_none_or(Vec::is_empty);
        if !waited_for_the_buyer {
            return None;
        }
        Some(
            self.due_line(identity, "sale", on, priced_today(on), &mut json!({}))
                .await,
        )
    }

    /// Without a time, the last lousa is promised only when it gives the price: not with an entry
    /// named or a price typed, nor with a contract that is fixed or can't be read.
    async fn purchase_moment_line(
        &self,
        identity: &Identity,
        employees: &Employees,
        body: &Value,
    ) -> Option<String> {
        if !body["purchased_at"].is_null() {
            let moment: DateTime<Utc> = body["purchased_at"].as_str()?.parse().ok()?;
            return Some(
                moment
                    .with_timezone(&Sao_Paulo)
                    .format("Compra feita em %d/%m/%Y às %H:%M")
                    .to_string(),
            );
        }
        if !body["price_per_sack"].is_null()
            || ["spot_price", "contract"]
                .iter()
                .any(|price| !body[price]["board_price_id"].is_null())
        {
            return None;
        }
        if !body["contract"].is_null() {
            let contract = uuid(&body["contract"]["contract_id"])?;
            let contract = self
                .record(identity, employees, &format!("/contracts/{contract}"))
                .await
                .ok()?;
            if contract["pricing"] != "to_be_fixed" {
                return None;
            }
        }
        Some("Sem hora: vale a última lousa lançada.".to_owned())
    }

    /// The note a purchase is opened from, which stays tied to it. Unread, there is no preview.
    async fn purchase_note_line(
        &self,
        identity: &Identity,
        employees: &Employees,
        body: &Value,
    ) -> Result<String, ToolFailure> {
        let path = record_path("invoices", &body["fiscal_invoice_id"])?;
        let note = self
            .record(identity, employees, &path)
            .await
            .map_err(|failure| ToolFailure {
                message: format!("{PURCHASE_NOTE_UNREAD} {}", failure.message),
                ..failure
            })?;
        Ok(format!(
            "Compra aberta a partir da nota {}, de {}, {}: a nota fica ligada a ela.",
            clean(&note["number"]),
            clean(&note["issuer_name"]),
            brl(cents(&note["total"]))
        ))
    }

    /// The unread balance's line, naming the producer when the partner's name
    /// can be read.
    async fn unread_line(
        &self,
        identity: &Identity,
        employees: &Employees,
        producer: Uuid,
    ) -> String {
        let producer = self
            .name_of(identity, employees, &format!("/partners/{producer}"))
            .await
            .ok();
        unread_balance_line(producer.as_deref())
    }

    /// The producer's balance of the product and harvest (zero without a row), as the API reads
    /// it for the company of the preview (`X-Company-Id`).
    async fn producer_balance(
        &self,
        identity: &Identity,
        employees: &Employees,
        key: (Uuid, Uuid, Option<Uuid>),
    ) -> Result<i64, ()> {
        let (product, producer, harvest) = key;
        let scope = match harvest {
            Some(harvest) => format!("harvest_id={harvest}"),
            None => "without_harvest=true".to_owned(),
        };
        let path = format!(
            "/stock-balances?product_id={product}&owner_id={producer}&{scope}&include_zero=true"
        );
        let rows = self
            .record(identity, employees, &path)
            .await
            .map_err(|_| ())?;
        Ok(balance_row(&rows, identity.company_id, key)?.map_or(0, |row| cents(&row["quantity"])))
    }

    /// The `name` of the record at `path`, in the preview's company; `Err`
    /// when it cannot be read or has none, so no placeholder reaches a line.
    pub(crate) async fn name_of(
        &self,
        identity: &Identity,
        employees: &Employees,
        path: &str,
    ) -> Result<String, ()> {
        let record = self
            .record(identity, employees, path)
            .await
            .map_err(|_| ())?;
        shown_name(&record["name"]).ok_or(())
    }

    async fn invoice_preview(
        &self,
        identity: &Identity,
        employees: &Employees,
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
            for field in ["recipient_document_id", "vehicles"] {
                if let Some(value) = body.get(field).filter(|value| !value.is_null()) {
                    asked.insert(field.to_owned(), value.clone());
                }
            }
            "/invoices/issue/preview".to_owned()
        };
        if let Some(info) = body.get("additional_info").filter(|info| !info.is_null()) {
            asked.insert("additional_info".to_owned(), info.clone());
        }
        let mut asked = Value::Object(asked);
        let mut response = self.state.api.post(identity, &path, &asked).await?;
        let mut second_note = None;
        if response.status == StatusCode::UNPROCESSABLE_ENTITY
            && let (Some(code), Some(warning)) = response.error()
            && code == SECOND_NOTE
        {
            asked[SECOND_NOTE_FLAG] = Value::Bool(true);
            response = self.state.api.post(identity, &path, &asked).await?;
            second_note = Some(warning);
        }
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
        sent.remove(SECOND_NOTE_FLAG);
        let Some((mut lines, total)) = note_lines(operation_id, &data) else {
            return Ok(environment_unknown());
        };
        if let Some(warning) = second_note {
            sent.insert(SECOND_NOTE_FLAG.to_owned(), Value::Bool(true));
            lines.insert(lines.len() - 1, warning);
        }
        let mut shown = data["document"].clone();
        employees.without_typed([body]).mask(&mut shown);
        if shown != data["document"] {
            lines.push(NOTE_MASKED.to_owned());
        }
        Ok(Enriched {
            lines,
            pinned: Some(total),
            detail: data,
            body: Some(Value::Object(sent)),
            ..Enriched::default()
        })
    }

    /// ADR 0034 D9.1: the statement is previewed with the assistant's contract and tickets only,
    /// and its `contract_version` and `total` go into the body that is confirmed.
    async fn statement_register(
        &self,
        identity: &Identity,
        employees: &Employees,
        body: &Value,
    ) -> Result<Enriched, ToolFailure> {
        let asked = json!({
            "service_contract_id": body["service_contract_id"],
            "ticket_ids": body["ticket_ids"],
        });
        let response = self
            .state
            .api
            .post(identity, STATEMENT_PREVIEW_PATH, &asked)
            .await?;
        if response.status == StatusCode::UNPROCESSABLE_ENTITY {
            let (code, message) = response.error();
            let message = message.unwrap_or_else(|| "A medição não pode ser montada.".to_owned());
            return Ok(Enriched {
                lines: vec![message.clone()],
                blocked: Some(json!({
                    "code": code.as_deref().unwrap_or("invalid"),
                    "message": message,
                    "hint": null,
                })),
                ..Enriched::default()
            });
        }
        let preview = response.json()?["data"].take();
        if let Some(refusal) = statement_refusal(&preview, &body["ticket_ids"]) {
            return Ok(refusal);
        }
        let (Some(version), Some(total)) = (
            preview["contract_version"].as_i64(),
            preview["total"].as_i64(),
        ) else {
            return Err(ToolFailure::new("O sistema respondeu algo inesperado."));
        };
        let contract = self
            .record(
                identity,
                employees,
                &record_path("service-contracts", &body["service_contract_id"])?,
            )
            .await?;
        let tickets = preview["billable_ticket_ids"]
            .as_array()
            .map_or(0, Vec::len);
        let mut sent = match body {
            Value::Object(fields) => fields.clone(),
            _ => Map::new(),
        };
        sent.insert("contract_version".to_owned(), json!(version));
        sent.insert("total".to_owned(), json!(total));
        Ok(Enriched {
            lines: statement_lines(&contract, tickets, total),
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

    /// A received note of a closed month is refused; a caller who cannot read the months
    /// gets the refusal only at the write.
    async fn closed_note(
        &self,
        identity: &Identity,
        before: Option<&Value>,
        body: &Value,
    ) -> Enriched {
        let Some(note) = before.filter(|note| note["direction"] == "received") else {
            return Enriched::default();
        };
        for date in [note["issued_on"].as_str(), body["issued_on"].as_str()]
            .into_iter()
            .flatten()
        {
            let (Some(year), Some(month)) = (date.get(..4), date.get(..7)) else {
                continue;
            };
            let path = format!("/period-closes/months?year={year}");
            if let Ok(listed) = self.state.api.get_json(identity, &path).await
                && let Some(refused) = closed_month(&listed["data"], month)
            {
                return refused;
            }
        }
        Enriched::default()
    }

    async fn settlement_remove(
        &self,
        identity: &Identity,
        employees: &Employees,
        body: &Value,
        before: Option<&Value>,
    ) -> Result<Enriched, ToolFailure> {
        let settlement = before.ok_or_else(|| ToolFailure::new("Baixa não encontrada."))?;
        let reason = body["reason"].as_str().unwrap_or_default();
        let no_money_moved = body["no_money_moved"] == true;
        let wrong_data = body["wrong_data"] == true;
        let reason = if no_money_moved || wrong_data {
            explained_lines(reason)?
        } else {
            reason_lines(reason)?
        };
        let title = self
            .record(
                identity,
                employees,
                &record_path("titles", &settlement["title_id"])?,
            )
            .await?;
        if closes_when_reversed(&title) && body["to_correct"].as_bool() != Some(false) {
            return Err(ToolFailure::new(REVERSAL_MUST_SAY));
        }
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
        let mut lines = vec![format!(
            "Estorna a baixa de {} de {partner} (parcela {number}, {})",
            brl(amount),
            text(&settlement["settled_on"])
        )];
        lines.extend(reason);
        if no_money_moved {
            lines.push(NO_MONEY_MOVED.to_owned());
        }
        if wrong_data {
            lines.push(WRONG_DATA.to_owned());
        }
        if title["origin"] == "employee_payment" {
            lines.push(corrections::SALARY_REOPENED.to_owned());
        }
        Ok(Enriched {
            lines,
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
        employees: &Employees,
        path_args: &Map<String, Value>,
        body: &Value,
    ) -> Result<Enriched, ToolFailure> {
        capped(&[&body["amount"]])?;
        let from = self
            .record(
                identity,
                employees,
                &record_path("accounts", &path_args["id"])?,
            )
            .await?;
        let to = self
            .record(
                identity,
                employees,
                &record_path("accounts", &body["to_account_id"])?,
            )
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
                "from": { "name": from["name"], "balance": from["balance"], "new_balance": cents(&from["balance"]).saturating_sub(amount) },
                "to": { "name": to["name"], "balance": to["balance"], "new_balance": cents(&to["balance"]).saturating_add(amount) },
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
    fn only_a_closed_month_blocks_the_preview_of_a_note() {
        let months = json!([
            { "month": "2026-09", "state": "closed" },
            { "month": "2026-10", "state": "reopened" },
        ]);

        let refused = closed_month(&months, "2026-09").unwrap();

        assert_eq!(refused.blocked.unwrap()["code"], "period_closed");
        assert!(closed_month(&months, "2026-10").is_none());
    }

    #[test]
    fn a_full_card_number_is_refused_before_the_preview() {
        for (operation, name_refusal) in [
            ("finance_account_register", ACCOUNT_NAME_REFUSED),
            ("finance_account_update", ACCOUNT_NAME_REFUSED),
            ("finance_card_register", CARD_NAME_REFUSED),
            ("finance_card_update", CARD_NAME_REFUSED),
        ] {
            for (field, refusal) in [
                ("name", name_refusal),
                ("brand", BRAND_WITH_DIGITS),
                ("last_digits", CARD_NUMBER_REFUSED),
            ] {
                let body = json!({ (field): "4111 1111-1111 1111" });
                assert_eq!(refused_early(operation, &body), Some(refusal));
            }
            assert_eq!(
                refused_early(
                    operation,
                    &json!({ "name": "Cartão", "last_digits": "1111" })
                ),
                None
            );
        }
        assert_eq!(
            refused_early(SETTLEMENT_REGISTER, &json!({ "name": "4111111111111111" })),
            None
        );
    }

    #[test]
    fn a_credit_card_and_someone_elses_card_wait_for_the_screens() {
        for (operation, kind, refusal) in [
            (
                "finance_card_register",
                "credit",
                Some(CREDIT_CARD_UNAVAILABLE),
            ),
            ("finance_card_register", "debit", None),
            (
                "finance_card_label_register",
                "",
                Some(CREDIT_CARD_UNAVAILABLE),
            ),
        ] {
            let body = json!({ "kind": kind, "name": "Cartão" });
            assert_eq!(
                refused_early(operation, &body),
                refusal,
                "{operation} {kind}"
            );
        }
    }

    #[test]
    fn a_card_number_is_found_as_the_api_finds_it() {
        for text in [
            "4111111111111111",
            "4111\u{a0}1111\u{2013}1111 1111",
            "4111.1111.1111.1111",
            "4111_1111_1111_1111",
            "４１１１ １１１１ １１１１ １１１１",
            "4111 1111 1111 1111 12/28",
            "4111 1111 1111 1111 1228",
            "4111 1111 1111 1111 123",
            "Cartão 1 - 4111 1111 1111 1111",
            "2026 4111 1111 1111 1111",
            "000041111111111111110000",
            "4111111111111111123",
            "14111111111111111",
            "4111 1111 1111 11111228",
            "41111111 11111111228",
            "4111\u{200b}1111\u{ad}1111\u{2060}1111",
            "4111\u{200c}1111\u{200d}1111\u{feff}1111",
        ] {
            assert!(holds_card_number(text), "{text}");
        }
        for text in [
            "Cartão Exemplo",
            "4111 1111 1111 1112",
            "3782822463100051",
            "12345678901234567",
            "11.222.333/0001-81",
            "(11) 90000-0000",
            "+55 11 90000-0000",
            "Ag. 0001 Conta 00012345-6",
        ] {
            assert!(!holds_card_number(text), "{text}");
        }
    }

    #[test]
    fn last_digits_are_exactly_four_before_the_preview() {
        let refusal =
            |value: Value| refused_early("finance_card_update", &json!({ "last_digits": value }));

        for value in [json!("0042"), json!(" 0042 "), Value::Null] {
            assert_eq!(refusal(value), None);
        }
        for value in [
            json!(""),
            json!("42"),
            json!("12a4"),
            json!(42),
            json!("１２３４"),
        ] {
            assert_eq!(refusal(value.clone()), Some(INVALID_LAST_DIGITS), "{value}");
        }
        for value in ["12345", "4111 1111 1111 1112"] {
            assert_eq!(refusal(json!(value)), Some(CARD_NUMBER_REFUSED), "{value}");
        }
    }

    #[test]
    fn a_withdrawals_fee_is_shown_on_the_grain_that_pays_it() {
        let line = |operation: &str, charged: i64| {
            withdrawal_fee_line(
                operation,
                &json!({ "fee_per_sack": 200 }),
                Some(&json!({ "charged_quantity": charged })),
            )
        };
        let record = json!({ "charge": { "fee_per_sack": 350, "value": 140_000 } });

        assert_eq!(
            line(WITHDRAWAL_UPDATE, 24_000_000).as_deref(),
            Some("R$ 2,00 sobre 400,00 sc = R$ 800,00")
        );
        assert_eq!(
            line(WITHDRAWAL_UPDATE, 0).as_deref(),
            Some("Nada a cobrar nesta retirada: a taxa fica em zero.")
        );
        assert_eq!(line(SHORTFALL_CHARGE_APPROVE, 24_000_000), None);
        assert_eq!(
            saved_value(record.as_object().unwrap(), "fee_per_sack"),
            350
        );
    }

    #[test]
    fn a_contract_by_value_shows_its_value_and_the_price_of_each_load() {
        let value = "Contrato por valor: R$ 100.000,00, sem quantidade de sacas.";
        for (kind, terms, loads) in [
            (
                "purchase",
                json!({ "pricing": "to_be_fixed" }),
                "Preço de cada carga: lousa do dia.",
            ),
            (
                "sale",
                json!({ "pricing": "board_price", "premium": 0 }),
                "Preço de cada carga: lousa do dia.",
            ),
            (
                "sale",
                json!({ "pricing": "board_price", "premium": 200 }),
                "Preço de cada carga: lousa do dia mais R$ 2,00 por saca.",
            ),
            (
                "purchase",
                json!({ "pricing": "fixed", "price_per_sack": 11_800 }),
                "Preço fixo: R$ 118,00 por saca.",
            ),
            (
                "sale",
                json!({ "pricing": "to_be_fixed" }),
                "Preço de cada carga: falta informar.",
            ),
            (
                "sale",
                json!({ "pricing": "fixed" }),
                "Preço de cada carga: falta informar.",
            ),
        ] {
            let mut body = terms.clone();
            body["kind"] = json!(kind);
            body["agreed_value"] = json!(10_000_000);

            assert_eq!(
                contract_value_lines(&body, &Value::Null),
                [value, loads],
                "{kind} {terms}"
            );
        }
        assert!(
            contract_value_lines(
                &json!({ "kind": "sale", "quantity": 60_000_000, "pricing": "to_be_fixed" }),
                &Value::Null
            )
            .is_empty()
        );
    }

    #[test]
    fn an_edited_contract_by_value_keeps_what_the_body_leaves_out() {
        let by_value = json!({
            "kind": "purchase", "quantity": null, "agreed_value": 10_000_000,
            "pricing": "fixed", "price_per_sack": 11_800, "premium": null,
        });
        let at_the_lousa = json!({
            "kind": "sale", "quantity": null, "agreed_value": 10_000_000,
            "pricing": "board_price", "price_per_sack": null, "premium": 200,
        });
        let by_quantity = json!({
            "kind": "sale", "quantity": 60_000_000, "agreed_value": null,
            "pricing": "fixed", "price_per_sack": 11_800, "premium": null,
        });
        let value = "Contrato por valor: R$ 100.000,00, sem quantidade de sacas.";
        for (saved, body, expected) in [
            (
                &by_value,
                json!({ "notes": "Entrega na sede" }),
                [value, "Preço fixo: R$ 118,00 por saca."],
            ),
            (
                &by_value,
                json!({ "agreed_value": 12_000_000, "quantity": null }),
                [
                    "Contrato por valor: R$ 120.000,00, sem quantidade de sacas.",
                    "Preço fixo: R$ 118,00 por saca.",
                ],
            ),
            (
                &by_value,
                json!({ "price_per_sack": 12_000 }),
                [value, "Preço fixo: R$ 120,00 por saca."],
            ),
            (
                &by_value,
                json!({ "pricing": "to_be_fixed" }),
                [value, "Preço de cada carga: lousa do dia."],
            ),
            (
                &by_value,
                json!({ "pricing": "fixed" }),
                [value, "Preço de cada carga: falta informar."],
            ),
            (
                &at_the_lousa,
                json!({ "notes": null }),
                [
                    value,
                    "Preço de cada carga: lousa do dia mais R$ 2,00 por saca.",
                ],
            ),
            (
                &at_the_lousa,
                json!({ "premium": null }),
                [value, "Preço de cada carga: lousa do dia."],
            ),
            (
                &by_quantity,
                json!({ "agreed_value": 10_000_000 }),
                [value, "Preço fixo: R$ 118,00 por saca."],
            ),
        ] {
            assert_eq!(contract_value_lines(&body, saved), expected, "{body}");
        }
        for (saved, body) in [
            (&by_value, json!({ "quantity": 60_000_000 })),
            (&by_quantity, json!({ "price_per_sack": 12_000 })),
        ] {
            assert!(contract_value_lines(&body, saved).is_empty(), "{body}");
        }
    }

    #[test]
    fn the_shareholder_switch_is_shown_in_words_only_when_sent() {
        assert_eq!(
            settings_lines(&json!({ "shareholder_withdrawals_fee_free": true })),
            ["Retiradas de sócios sem taxa: Ligado"]
        );
        assert_eq!(
            settings_lines(&json!({ "shareholder_withdrawals_fee_free": false })),
            ["Retiradas de sócios sem taxa: Desligado"]
        );
        assert!(settings_lines(&json!({ "shareholder_withdrawals_fee_free": null })).is_empty());
        assert!(settings_lines(&json!({ "drying_cleaning_fee_per_sack": 150 })).is_empty());
    }

    #[test]
    fn the_profile_preview_shows_the_series_and_each_counter_before_and_after() {
        let current = json!({ "series": 1, "next_number": 1234, "next_production_number": null });

        assert_eq!(
            fiscal_profile_lines(
                &current,
                &json!({ "series": 2, "last_homologation_number": 1999, "last_production_number": 0 })
            ),
            [
                "Série: 1 → 2",
                "Próximo número em homologação: 1.234 → 2.000",
                "Próximo número em produção: vazio → 1",
            ]
        );
        assert_eq!(
            fiscal_profile_lines(&Value::Null, &json!({ "series": 0 })),
            ["Série: vazio → 0"]
        );
        assert!(fiscal_profile_lines(&current, &json!({ "legal_name": "Outra" })).is_empty());
    }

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
        assert_eq!(
            total_line(SETTLEMENT_REMOVE, &items[..1]).unwrap(),
            "Total estornado: R$ 10,00 em 1 item"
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

    #[test]
    fn a_buyer_with_several_documents_is_asked_about_and_never_chosen_for() {
        let several = hint("recipient_document_required").unwrap();
        assert!(several.contains("Nunca escolha por ele"), "{several}");
        assert!(
            several.contains("(fiscal_invoice_issue_recipients)"),
            "{several}"
        );
    }

    #[test]
    fn a_contract_already_passed_leaves_only_the_typed_price() {
        assert_eq!(
            two_prices_line(11_000, 12_000, 6_000_000, 9_000_000),
            "As 100,00 sc ficam a R$ 120,00: total R$ 12.000,00."
        );
    }

    #[test]
    fn formats_sacks_with_two_decimals_half_up() {
        assert_eq!(sacks(0), "0,00");
        assert_eq!(sacks(1_800_000), "30,00");
        assert_eq!(sacks(60_000_000), "1.000,00");
        assert_eq!(sacks(90_000), "1,50");
        assert_eq!(sacks(299), "0,00");
        assert_eq!(sacks(300), "0,01");
        assert_eq!(sacks(59_700), "1,00");
        assert_eq!(sacks(-90_000), "-1,50");
        assert_eq!(sacks(i64::MIN), "-153.722.867.280.912,93");
        assert!(!has(PURCHASE_REGISTER));
    }

    #[test]
    fn a_purchase_above_the_balance_gets_the_apis_answer() {
        for (left, harvest, has) in [
            (
                6_000_000,
                Some(Uuid::nil()),
                "100,00 sc (6.000 kg) nesta safra",
            ),
            (33_442_500, None, "557,38 sc (33.442,5 kg) sem safra"),
            (-90_000, None, "0,00 sc (0 kg) sem safra"),
        ] {
            assert_eq!(
                above_balance(left, harvest),
                json!({
                    "code": "purchase_above_balance",
                    "message": format!("O produtor tem {has}. A compra não pode passar disso."),
                    "hint": null,
                })
            );
        }
        assert_eq!(
            unread_balance_line(Some("João")),
            "Não foi possível conferir o saldo de João agora. Se a compra passar do que ele tem, ela não será lançada."
        );
        assert_eq!(
            unread_balance_line(None),
            "Não foi possível conferir o saldo do produtor agora. Se a compra passar do que ele tem, ela não será lançada."
        );
    }

    #[test]
    fn the_balance_row_is_this_key_of_this_company_only() {
        let company = Uuid::from_u128(1);
        let (product, producer, harvest) =
            (Uuid::from_u128(2), Uuid::from_u128(3), Uuid::from_u128(4));
        let row = |company: Uuid, harvest: Option<Uuid>| {
            json!({ "company_id": company, "product_id": product, "owner_id": producer,
                "harvest_id": harvest, "quantity": 5 })
        };
        let key = (product, producer, Some(harvest));
        let rows = json!([row(company, Some(harvest))]);
        assert_eq!(
            balance_row(&rows, company, key).unwrap().unwrap()["quantity"],
            5
        );
        assert_eq!(balance_row(&json!([]), company, key), Ok(None));
        let other = json!([row(Uuid::from_u128(9), Some(harvest))]);
        assert!(balance_row(&other, company, key).is_err());
        let without = (product, producer, None);
        assert!(balance_row(&rows, company, without).is_err());
        let other_key = |field: &str| {
            let mut stray = row(company, Some(harvest));
            stray[field] = json!(Uuid::from_u128(8));
            json!([row(company, Some(harvest)), stray])
        };
        for field in ["product_id", "owner_id", "harvest_id"] {
            assert!(balance_row(&other_key(field), company, key).is_err());
            let mut alone = other_key(field);
            alone.as_array_mut().unwrap().remove(0);
            assert!(balance_row(&alone, company, key).is_err());
        }
        let no_harvest = json!([row(company, None)]);
        assert!(balance_row(&no_harvest, company, key).is_err());
        let rows = json!([row(company, None)]);
        assert_eq!(
            balance_row(&rows, company, without).unwrap().unwrap()["quantity"],
            5
        );
        let twice = json!([row(company, None), row(company, None)]);
        assert!(balance_row(&twice, company, without).is_err());
        assert!(balance_row(&json!({}), company, without).is_err());
    }
}
