//! #82 S2 (ADR 0031 D4, D5; spec AC-14 to AC-24a): the texts and pure rules
//! of an assistant stock batch. The stock movements of a preview are checked
//! by `POST /movements/batch/preview` and travel as one `POST /movements/batch`.

use serde_json::{Value, json};

pub const REGISTER: &str = "inventory_movement_register";
pub const BATCH_REGISTER: &str = "inventory_movement_batch_register";
pub const BATCH_PATH: &str = "/movements/batch";
pub const PREVIEW_PATH: &str = "/movements/batch/preview";
pub const MOVEMENT_PATH: &str = "/movements";
pub const MIXED: &str =
    "Movimentos de estoque vão numa prévia só deles. Separe os outros lançamentos.";
pub const DIRECT: &str = "Registre cada movimento de estoque com inventory_movement_register: a prévia junta os movimentos num lote só.";
pub const CONTENTION_CODE: &str = "contention";
pub const CONTENTION: &str =
    "Outra operação estava usando os saldos. Gere uma nova prévia e confirme de novo.";
pub const UNAVAILABLE: &str =
    "Não foi possível conferir os movimentos agora. Tente de novo em instantes.";
pub const MOVED: &str = "Os saldos mudaram. Gere uma nova prévia.";
pub const SETTINGS_PATH: &str = "/finance/settings";
pub const SHAREHOLDER_FEE_FREE: &str = "Retirada de sócio: sem taxa de secagem e limpeza.";
pub const SWAP: &str = "Isso parece uma troca entre parceiros. Uma transferência de correção registra a troca num só movimento.";

/// AC-14: the answer of an item the undone batch did not write.
pub fn not_applied(failed: usize) -> String {
    format!("Não aplicado: o lote foi desfeito porque o item {failed} falhou.")
}

/// AC-22: a partner's balance the movement leaves below zero; #145 AC-12:
/// the company's own balance (`owner` `None`).
pub fn negative_line(
    owner: Option<&str>,
    product: &str,
    harvest: Option<&str>,
    current: i64,
    resulting: i64,
    unit: &str,
) -> String {
    let shown = |value: i64| match (owner, unit) {
        (None, "kilogram") => format!("{} sc", crate::enrichers::sacks(value)),
        _ => quantity(value, unit),
    };
    let current = shown(current);
    let resulting = shown(resulting);
    match (owner, harvest) {
        (Some(partner), Some(harvest)) => format!(
            "Saldo negativo: este lançamento deixa o saldo de {partner} em {product}, safra {harvest}, em {resulting} (hoje: {current}). Ao confirmar, ele é lançado mesmo assim."
        ),
        (Some(partner), None) => format!(
            "Saldo negativo: este lançamento deixa o saldo de {partner} em {product}, sem safra, em {resulting} (hoje: {current}). Ao confirmar, ele é lançado mesmo assim."
        ),
        (None, Some(harvest)) => format!(
            "Saldo negativo: este lançamento deixa o estoque da companhia em {product}, safra {harvest}, em {resulting} (hoje: {current}). Ao confirmar, ele é lançado mesmo assim."
        ),
        (None, None) => format!(
            "Saldo negativo: este lançamento deixa o estoque da companhia em {product}, sem safra, em {resulting} (hoje: {current}). Ao confirmar, ele é lançado mesmo assim."
        ),
    }
}

/// AC-22 first bullet (ADR 0031 D5.1): a balance a line takes from that stays
/// at zero or above.
pub fn balance_line(
    owner: Option<&str>,
    product: &str,
    harvest: Option<&str>,
    current: i64,
    resulting: i64,
    unit: &str,
) -> String {
    let owner = match owner {
        Some(name) => format!("Saldo de {name}"),
        None => "Saldo da companhia".to_owned(),
    };
    let harvest = match harvest {
        Some(harvest) => format!("safra {harvest}"),
        None => "sem safra".to_owned(),
    };
    format!(
        "{owner} em {product}, {harvest}: {} → {}.",
        quantity(current, unit),
        quantity(resulting, unit),
    )
}

/// Peneira N-1: a record whose name cannot be read is shown by its id, so the
/// AC-22 line of every taking line is still shown.
pub fn unknown_name(id: &str) -> String {
    format!("{id} (nome não disponível)")
}

/// AC-24a: the line for a member without `stock_balance:read`.
pub fn hidden_line(partner: Option<&str>) -> String {
    format!(
        "Não foi possível conferir o saldo {} com a sua permissão. Se o lançamento deixar o saldo negativo, ele não será lançado.",
        of(partner)
    )
}

/// #145 AC-12 (AC-24a): the line for a member without `stock_balance:read`
/// whose movement takes from the company's own stock.
pub const COMPANY_HIDDEN: &str = "Não foi possível conferir o saldo do estoque da companhia com a sua permissão. Se o lançamento deixar o saldo negativo, ele não será lançado.";

/// #145 AC-12 (AC-24): the line when the names of the company's negative
/// balance cannot be read; the item then carries no confirmation.
pub const COMPANY_UNREAD: &str = "Não foi possível conferir o saldo do estoque da companhia agora. Se o lançamento deixar o saldo negativo, ele não será lançado.";

/// AC-24: the line when the names of a negative balance cannot be read; the
/// item then carries no confirmation.
pub fn unread_line(partner: Option<&str>) -> String {
    format!(
        "Não foi possível conferir o saldo {} agora. Se o lançamento deixar o saldo negativo, ele não será lançado.",
        of(partner)
    )
}

fn of(partner: Option<&str>) -> String {
    match partner {
        Some(name) => format!("de {name}"),
        None => "do parceiro".to_owned(),
    }
}

fn grouped(whole: u64) -> String {
    let digits = whole.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    grouped
}

/// A quantity in the product's smallest unit, shown in pt-BR in its unit:
/// kg and L with two decimals (half up), units whole.
pub fn quantity(value: i64, unit: &str) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let magnitude = value.unsigned_abs();
    let symbol = match unit {
        "kilogram" => "kg",
        "liter" => "L",
        _ => return format!("{sign}{} un", grouped(magnitude)),
    };
    let hundredths = (u128::from(magnitude) * 100 + 500) / 1_000;
    format!(
        "{sign}{},{:02} {symbol}",
        grouped(u64::try_from(hundredths / 100).unwrap_or(u64::MAX)),
        hundredths % 100
    )
}

fn decreases(body: &Value) -> bool {
    match body["kind"].as_str() {
        Some("adjustment") => body["direction"] == "decrease",
        Some("exit" | "loss" | "transfer") => true,
        _ => false,
    }
}

/// The balance the movement's origin line takes from, if any: `Some(None)`
/// is the company's own stock.
pub fn takes_from_balance(body: &Value) -> Option<Option<&str>> {
    decreases(body).then(|| body["lines"][0]["owner_id"].as_str())
}

/// The partner whose balance the movement's origin line takes from, if any.
pub fn takes_from_partner(body: &Value) -> Option<&str> {
    takes_from_balance(body).flatten()
}

/// ADR 0039 D7 (AC-14): the manual exits that take from a sócio's balance
/// while the company's Settings (`GET /finance/settings`) has
/// `shareholder_withdrawals_fee_free` on; a forecast, the withdrawal follows
/// the Settings when it is created.
pub fn shareholder_exits(bodies: &[Value], settings: &Value) -> Vec<usize> {
    if settings["shareholder_withdrawals_fee_free"] != true {
        return Vec::new();
    }
    let shareholders: Vec<&str> = settings["shareholders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|shareholder| shareholder["partner_id"].as_str())
        .collect();
    bodies
        .iter()
        .enumerate()
        .filter(|(_, body)| body["kind"] == "exit")
        .filter(|(_, body)| {
            takes_from_partner(body)
                .is_some_and(|owner| shareholders.iter().any(|id| id.eq_ignore_ascii_case(owner)))
        })
        .map(|(index, _)| index)
        .collect()
}

fn adjustment_key(body: &Value) -> Option<(&str, &str, Value, Value, Value)> {
    if body["kind"] != "adjustment" {
        return None;
    }
    let line = &body["lines"][0];
    Some((
        body["direction"].as_str()?,
        line["owner_id"].as_str()?,
        line["product_id"].clone(),
        line["harvest_id"].clone(),
        line["quantity"].clone(),
    ))
}

/// AC-20: the decrease adjustment that, with an increase adjustment of the
/// same product, harvest and quantity on another partner, looks like a swap.
pub fn swap_index(bodies: &[Value]) -> Option<usize> {
    bodies.iter().enumerate().find_map(|(index, body)| {
        let ("decrease", owner, product, harvest, quantity) = adjustment_key(body)? else {
            return None;
        };
        bodies
            .iter()
            .filter_map(adjustment_key)
            .any(|(direction, other, product_b, harvest_b, quantity_b)| {
                direction == "increase"
                    && other != owner
                    && product_b == product
                    && harvest_b == harvest
                    && quantity_b == quantity
            })
            .then_some(index)
    })
}

/// The per-movement results of an undone batch: the refused item keeps its
/// error, every other says it was not applied.
pub fn refused(count: usize, failed: usize, code: Option<&str>, message: &str) -> Vec<Value> {
    (0..count)
        .map(|index| {
            if index == failed {
                let mut item =
                    json!({ "index": index, "status": "failed", "code": code, "message": message });
                if code == Some(crate::enrichers::NEGATIVE_UNCONFIRMED) {
                    item["hint"] = json!(MOVED);
                }
                item
            } else {
                json!({ "index": index, "status": "failed", "message": not_applied(failed) })
            }
        })
        .collect()
}

/// The same answer for every movement of the batch.
pub fn every(count: usize, item: &Value) -> Vec<Value> {
    (0..count)
        .map(|index| {
            let mut item = item.clone();
            item["index"] = json!(index);
            item
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantities_show_in_the_products_unit_in_pt_br() {
        assert_eq!(quantity(-1_000_000, "kilogram"), "-1.000,00 kg");
        assert_eq!(quantity(-76_926_040, "kilogram"), "-76.926,04 kg");
        assert_eq!(quantity(1_005, "liter"), "1,01 L");
        assert_eq!(quantity(0, "kilogram"), "0,00 kg");
        assert_eq!(quantity(-1_234, "unit"), "-1.234 un");
        assert_eq!(
            quantity(i64::MIN, "kilogram"),
            "-9.223.372.036.854.775,81 kg"
        );
    }

    #[test]
    fn the_company_negative_line_shows_sacas_and_the_partner_line_its_unit() {
        assert_eq!(
            negative_line(
                None,
                "Milho",
                Some("2026"),
                112_498_310,
                -24_414_130,
                "kilogram"
            ),
            "Saldo negativo: este lançamento deixa o estoque da companhia em Milho, safra 2026, em -406,90 sc (hoje: 1.874,97 sc). Ao confirmar, ele é lançado mesmo assim."
        );
        assert_eq!(
            negative_line(
                Some("X"),
                "Milho",
                None,
                -1_000_000,
                -61_000_000,
                "kilogram"
            ),
            "Saldo negativo: este lançamento deixa o saldo de X em Milho, sem safra, em -61.000,00 kg (hoje: -1.000,00 kg). Ao confirmar, ele é lançado mesmo assim."
        );
    }

    #[test]
    fn only_a_shareholders_exit_with_the_switch_on_is_told_fee_free() {
        let exit = |kind: &str, owner: Option<&str>| json!({ "kind": kind, "lines": [{ "owner_id": owner, "product_id": "p", "quantity": 5 }] });
        let bodies = [
            exit("exit", Some("a")),
            exit("exit", Some("b")),
            exit("loss", Some("a")),
            exit("exit", None),
            exit("entry", Some("a")),
        ];
        let settings = |on: Value| json!({ "shareholder_withdrawals_fee_free": on, "shareholders": [{ "partner_id": "a", "partner_name": null }] });

        assert_eq!(shareholder_exits(&bodies, &settings(json!(true))), [0]);
        assert!(shareholder_exits(&bodies, &settings(json!(false))).is_empty());
        assert!(shareholder_exits(&bodies, &settings(Value::Null)).is_empty());
        assert!(shareholder_exits(&bodies, &Value::Null).is_empty());
    }

    #[test]
    fn a_swap_is_a_decrease_and_an_increase_of_the_same_key_and_quantity_on_two_partners() {
        let adjustment = |direction: &str, owner: &str, quantity: i64| json!({ "kind": "adjustment", "direction": direction, "lines": [{ "owner_id": owner, "product_id": "p", "harvest_id": "h", "quantity": quantity }] });

        assert_eq!(
            swap_index(&[
                adjustment("increase", "b", 5),
                adjustment("decrease", "a", 5)
            ]),
            Some(1)
        );
        assert_eq!(
            swap_index(&[
                adjustment("decrease", "a", 5),
                adjustment("increase", "a", 5)
            ]),
            None
        );
        assert_eq!(
            swap_index(&[
                adjustment("decrease", "a", 5),
                adjustment("increase", "b", 6)
            ]),
            None
        );
    }
}
