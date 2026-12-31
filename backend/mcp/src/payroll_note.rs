//! A report the API answers without the payroll (`payroll_left_out`, or an expense report with no
//! `personnel`) says so in words, or its smaller total would be read as the whole one. So does a
//! sócio's position without the totals that count the payroll.

use serde_json::Value;

const LEFT_OUT: &str = "Valores sem a folha e sem os pagamentos a funcionários: o assistente só os vê em meses inteiros já encerrados.";
const DRYING: &str = "O custo, o custo por saca e a diferença para a taxa também estão sem eles.";
const NO_ACCESS: &str = "Valores sem a folha e sem os pagamentos a funcionários: o seu acesso no sistema não mostra esses valores.";
const POSITION: &str = "Esta posição pode ter conta da folha, que o assistente não vê. Os totais que contam com ela ficam de fora, e a soma das linhas daqui não é o total: confira na tela Posição do sócio.";
const POSITIONS: &str = "Os totais de cada sócio não vêm nesta lista, porque podem contar contas da folha. Consulte a posição de cada um.";

pub fn note(operation_id: &str, body: &Value) -> Option<String> {
    let data = &body["data"];
    let left_out = |place: &Value| place["payroll_left_out"] == true;
    match operation_id {
        "finance_category_report" => left_out(body).then(|| LEFT_OUT.to_owned()),
        "drying_cost_report" => left_out(data).then(|| format!("{LEFT_OUT} {DRYING}")),
        "finance_expense_report_get" if left_out(&data["period"]) => Some(LEFT_OUT.to_owned()),
        "finance_expense_report_get" if data["personnel"].is_null() => Some(NO_ACCESS.to_owned()),
        "finance_expense_report_get" => {
            let compared: Vec<&str> = [
                ("previous", "no período anterior"),
                ("year_before", "no mesmo período do ano anterior"),
            ]
            .into_iter()
            .filter(|(range, _)| left_out(&data[*range]))
            .map(|(_, name)| name)
            .collect();
            (!compared.is_empty()).then(|| {
                format!(
                    "A folha e os pagamentos a funcionários entram no período pedido, mas não {}: não compare os totais.",
                    compared.join(" nem ")
                )
            })
        }
        "finance_shareholder_position_get" if data["net"].is_null() => Some(POSITION.to_owned()),
        "finance_shareholder_position_list" if data[0].is_object() && data[0]["net"].is_null() => {
            Some(POSITIONS.to_owned())
        }
        _ => None,
    }
}
