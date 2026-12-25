use std::collections::HashSet;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::api::{Identity, ToolFailure};
use crate::enrichers::{Enriched, brl};
use crate::privacy::{self, Employees};
use crate::tools::Assistant;

const CHANGED: &str = "O lote mudou depois da análise. Gere uma nova prévia.";
const STILL_OPENING: &str = "O lote ainda está abrindo arquivos. Tente de novo em instantes.";
const CHECK_PDF: &str = "Confira os dados do PDF na página de envio.";
const UNKNOWN_FILE: &str = "Há um item para um arquivo que não está no lote.";
const MAX_TEXT: usize = 120;

pub(crate) fn is_invisible(character: char) -> bool {
    matches!(
        character,
        '\u{ad}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200d}'
            | '\u{2060}'..='\u{2064}'
            | '\u{206a}'..='\u{206f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

/// A free text as shown: control, bidi and invisible characters dropped, at most
/// `MAX_TEXT` characters, ending in "…" when cut.
pub(crate) fn clean(value: &Value) -> String {
    let kept: Vec<char> = value
        .as_str()
        .unwrap_or("?")
        .chars()
        .filter(|character| {
            !character.is_control()
                && !is_invisible(*character)
                && !matches!(
                    character,
                    '\u{061c}'
                        | '\u{200e}'
                        | '\u{200f}'
                        | '\u{2028}'..='\u{202e}'
                        | '\u{2066}'..='\u{2069}'
                )
        })
        .take(MAX_TEXT + 1)
        .collect();
    if kept.len() > MAX_TEXT {
        kept[..MAX_TEXT - 1].iter().chain(['…'].iter()).collect()
    } else {
        kept.into_iter().collect()
    }
}

fn flag(item: &Value, name: &str) -> bool {
    item[name].as_bool().unwrap_or(false)
}

fn name_of(row: &Value) -> String {
    match row["note"].as_object() {
        Some(note) => {
            let series = note
                .get("series")
                .and_then(Value::as_str)
                .map(|series| format!("/{}", clean(&Value::from(series))))
                .unwrap_or_default();
            let total = note
                .get("total")
                .and_then(Value::as_i64)
                .map(brl)
                .unwrap_or_else(|| "?".to_owned());
            format!(
                "NF {}{series} de {} ({total})",
                clean(&note["number"]),
                clean(&note["issuer"]["name"])
            )
        }
        None => clean(&row["original_name"]),
    }
}

fn result_of(row: &Value, item: &Value) -> Result<String, ToolFailure> {
    let code = row["result_code"].as_str().unwrap_or_default();
    let status = row["status"].as_str().unwrap_or_default();
    Ok(match (status, code) {
        ("refused", _) => format!("recusada: {}", clean(&row["message"])),
        (_, "pdf_pending") => return Err(ToolFailure::new(CHECK_PDF)),
        (_, "new") => "nova".to_owned(),
        (_, "new_attached") => clean(&row["message"]).to_lowercase(),
        (_, "already_imported") => "já importada".to_owned(),
        (_, "removed") if flag(item, "restore") => "removida: será restaurada".to_owned(),
        (_, "removed") => "removida: não será restaurada".to_owned(),
        (_, "signature_not_verified") if flag(item, "keep_unverified_signature") => {
            "assinatura não verificada: será importada a seu pedido".to_owned()
        }
        (_, "signature_not_verified") => {
            "assinatura não verificada: só importa se você confirmar".to_owned()
        }
        (_, "upgrade_available") if flag(item, "upgrade") => {
            "já cadastrada: o XML vai confirmar a nota".to_owned()
        }
        (_, "upgrade_available") => "já cadastrada: o XML não será usado".to_owned(),
        (_, "duplicate_in_batch") => "repetida no lote".to_owned(),
        (_, "pdf_ready") => "PDF com dados conferidos".to_owned(),
        (_, "pdf_with_xml") => "PDF: vai com o XML".to_owned(),
        _ => clean(&row["message"]),
    })
}

pub fn describe(batch: &Value, body: &Value) -> Result<Enriched, ToolFailure> {
    if batch["analysis_sha256"] != body["analysis_sha256"] || body["analysis_sha256"].is_null() {
        return Err(ToolFailure::new(CHANGED));
    }
    let rows: Vec<&Value> = batch["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| !matches!(row["status"].as_str(), Some("expanded" | "discarded")))
        .collect();
    if rows.iter().any(|row| row["status"] == "expanding") {
        return Err(ToolFailure::new(STILL_OPENING));
    }
    let items = body["items"].as_array().cloned().unwrap_or_default();
    let known: HashSet<&str> = rows.iter().filter_map(|row| row["id"].as_str()).collect();
    if items.iter().any(|item| {
        item["file_id"]
            .as_str()
            .is_none_or(|id| !known.contains(id))
    }) {
        return Err(ToolFailure::new(UNKNOWN_FILE));
    }

    let mut lines = Vec::new();
    let mut kept = Vec::new();
    let (mut import, mut skip) = (0_usize, 0_usize);
    for row in &rows {
        let Some(item) = items.iter().find(|item| item["file_id"] == row["id"]) else {
            continue;
        };
        let name = name_of(row);
        if item["action"] == "skip" {
            skip += 1;
            lines.push(format!("{name}: não será importada"));
            continue;
        }
        let result = result_of(row, item)?;
        if row["status"] != "refused" {
            import += 1;
        }
        if flag(item, "keep_unverified_signature") {
            kept.push(format!("{name}: {result}"));
        } else {
            lines.push(format!("{name}: {result}"));
        }
    }
    if !kept.is_empty() {
        lines.push("Importadas com assinatura não verificada, a pedido do membro:".to_owned());
        lines.extend(kept.iter().map(|line| format!("  {line}")));
    }
    lines.insert(
        0,
        format!(
            "Lote com {} arquivos: {import} a importar, {skip} fora do lote",
            rows.len()
        ),
    );
    Ok(Enriched {
        lines,
        detail: json!({
            "analysis_sha256": batch["analysis_sha256"],
            "counts": batch["counts"],
            "unverified_kept": kept.len(),
        }),
        amount: None,
        ..Enriched::default()
    })
}

impl Assistant {
    pub(crate) async fn import_confirm(
        &self,
        identity: &Identity,
        employees: &Employees,
        path_id: &Value,
        body: &Value,
    ) -> Result<Enriched, ToolFailure> {
        let id = path_id
            .as_str()
            .and_then(|id| Uuid::parse_str(id).ok())
            .ok_or_else(|| ToolFailure::new("Identificador inválido."))?;
        let mut response = self
            .state
            .api
            .get_json(identity, &format!("/invoice-imports/{id}"))
            .await?;
        employees.mask(&mut response);
        privacy::apply_full("fiscal_invoice_import_get", &mut response)
            .map_err(ToolFailure::new)?;
        describe(&response["data"], body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, status: &str, code: &str) -> Value {
        json!({
            "id": id, "status": status, "result_code": code, "media": "xml",
            "message": "Nova.", "original_name": "a.xml",
            "note": { "number": "10", "series": "1", "total": 150_000, "issuer": { "name": "Fornecedor\u{202e}X" } },
        })
    }

    fn batch(rows: Vec<Value>) -> Value {
        json!({ "analysis_sha256": "abc", "counts": { "total": rows.len() }, "files": rows })
    }

    fn item(id: &str, action: &str) -> Value {
        json!({ "file_id": id, "action": action })
    }

    #[test]
    fn it_lists_one_line_per_file_with_the_batch_counts() {
        let batch = batch(vec![
            row("f1", "analysed", "new"),
            row("f2", "analysed", "already_imported"),
            row("f3", "refused", "not_this_company"),
        ]);
        let body = json!({ "analysis_sha256": "abc", "items": [item("f1", "import"), item("f2", "skip"), item("f3", "skip")] });

        let enriched = describe(&batch, &body).unwrap();

        assert_eq!(
            enriched.lines[0],
            "Lote com 3 arquivos: 1 a importar, 2 fora do lote"
        );
        assert_eq!(
            enriched.lines[1],
            "NF 10/1 de FornecedorX (R$ 1.500,00): nova"
        );
        assert_eq!(enriched.detail["analysis_sha256"], "abc");
    }

    #[test]
    fn a_changed_or_missing_hash_refuses_the_preview() {
        let batch = batch(vec![row("f1", "analysed", "new")]);

        for body in [
            json!({ "analysis_sha256": "other", "items": [item("f1", "import")] }),
            json!({ "items": [item("f1", "import")] }),
        ] {
            assert_eq!(describe(&batch, &body).unwrap_err().message, CHANGED);
        }
    }

    #[test]
    fn unverified_signatures_kept_at_the_assistants_request_get_their_own_section() {
        let batch = batch(vec![
            row("f1", "analysed", "signature_not_verified"),
            row("f2", "analysed", "signature_not_verified"),
        ]);
        let body = json!({ "analysis_sha256": "abc", "items": [
            { "file_id": "f1", "action": "import", "keep_unverified_signature": true },
            item("f2", "import"),
        ] });

        let lines = describe(&batch, &body).unwrap().lines;

        assert!(
            lines
                .iter()
                .any(|line| line.ends_with("só importa se você confirmar"))
        );
        let section = lines
            .iter()
            .position(|line| line.starts_with("Importadas com assinatura não verificada"))
            .unwrap();
        assert!(lines[section + 1].contains("a seu pedido"));
    }

    #[test]
    fn a_removed_note_says_whether_it_comes_back() {
        let batch = batch(vec![row("f1", "analysed", "removed")]);
        let restored = json!({ "analysis_sha256": "abc", "items": [{ "file_id": "f1", "action": "import", "restore": true }] });
        let left = json!({ "analysis_sha256": "abc", "items": [item("f1", "import")] });

        assert!(
            describe(&batch, &restored).unwrap().lines[1].ends_with("removida: será restaurada")
        );
        assert!(
            describe(&batch, &left).unwrap().lines[1].ends_with("removida: não será restaurada")
        );
    }

    #[test]
    fn a_pdf_the_member_has_not_checked_is_refused_with_the_page_hint() {
        let batch = batch(vec![row("f1", "analysed", "pdf_pending")]);
        let body = json!({ "analysis_sha256": "abc", "items": [item("f1", "import")] });

        assert_eq!(describe(&batch, &body).unwrap_err().message, CHECK_PDF);
    }

    #[test]
    fn a_batch_still_opening_or_an_unknown_file_is_refused() {
        let opening = batch(vec![row("f1", "expanding", "new")]);
        let body = json!({ "analysis_sha256": "abc", "items": [item("f1", "import")] });
        assert_eq!(
            describe(&opening, &body).unwrap_err().message,
            STILL_OPENING
        );

        let ready = batch(vec![row("f1", "analysed", "new")]);
        let stray = json!({ "analysis_sha256": "abc", "items": [item("zzz", "import")] });
        assert_eq!(describe(&ready, &stray).unwrap_err().message, UNKNOWN_FILE);
    }

    #[test]
    fn names_lose_control_and_bidi_characters_and_are_capped() {
        let long = "a".repeat(300);
        assert_eq!(
            clean(&json!(format!("x\u{0}y\u{202e}z{long}")))
                .chars()
                .count(),
            MAX_TEXT
        );
        assert!(clean(&json!(long)).ends_with('…'));
        assert_eq!(clean(&json!("a".repeat(MAX_TEXT))), "a".repeat(MAX_TEXT));
        assert!(clean(&json!("x\u{2067}y\n")).eq("xy"));
        for hidden in [
            '\u{ad}',
            '\u{61c}',
            '\u{180e}',
            '\u{200b}',
            '\u{200c}',
            '\u{200d}',
            '\u{2060}',
            '\u{2061}',
            '\u{2064}',
            '\u{206a}',
            '\u{206f}',
            '\u{feff}',
            '\u{e0000}',
            '\u{e0041}',
            '\u{e007f}',
        ] {
            assert_eq!(clean(&json!(format!("São{hidden} João"))), "São João");
        }
        assert_eq!(clean(&json!("Sa\u{303}o")), "Sa\u{303}o");
    }
}
