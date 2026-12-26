//! Attaching documents through the assistant (ADR 0023): the upload link tool
//! `attachment_upload_link` (Decision 4) and the preview of
//! `finance_document_link` (Decision 6). Texts: `assistant-texts.md` 15.2, 15.3.

use std::collections::HashSet;

use reqwest::StatusCode;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::api::{Identity, ToolFailure};
use crate::enrichers::{Enriched, brl, date};
use crate::import_confirm::clean;
use crate::privacy::{self, Employees};
use crate::tools::Assistant;

pub const TOOL: &str = "attachment_upload_link";
pub const TITLE: &str = "Criar link para anexar documento";
pub const DESCRIPTION: &str = "Makes a link to the attach page for 1 to 50 targets of one kind in the active company: \
accounts (payable or receivable), settlements, one purchase or sale contract (its signed copy), or one document \
template (an image that is not in its library yet). It stores nothing. \
Files never pass through the chat: never ask the member to send the file in the conversation and never try to send a \
file's content. Before making the link, name the target exactly; when the request matches more than one target, list \
the candidates and ask (never pick one). After the member says they are done, read the target's documents and say \
which files are there; never say a file was attached without that read. Suggest the document type when it is clear \
from the request (\"comprovante do PIX\" → `comprovante`); the member can change it on the page. Answer the member \
with the `message` of the result, as it comes.";
pub const DOCUMENT_LINK: &str = "finance_document_link";

pub const NOT_FOUND: &str = "Não encontrei essa conta, baixa ou contrato nesta empresa.";
const DOCUMENT_NOT_FOUND: &str = "Não encontrei esse documento nesta empresa.";
const OPEN: &str =
    "Abra o link, escolha o arquivo e toque em Anexar. O arquivo não passa pelo chat.";
const OPEN_CONTRACT: &str = "Abra o link, escolha o PDF ou a foto do contrato assinado e toque em Anexar. O arquivo não passa pelo chat.";
const OFFSET_HAS_NO_PAYMENT: &str =
    "Compensação na troca não tem pagamento; o comprovante é o próprio contrato ou a nota.";
pub const LINK_UNCONFIRMED: &str =
    "Não consegui confirmar se o documento foi ligado. Vou conferir.";
const UNEXPECTED: &str = "O sistema respondeu algo inesperado.";
const NO_PAYEE: &str = "Sem favorecido";
const MAX_IDS: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Title,
    Settlement,
    Contract,
    TemplateImage,
}

impl Kind {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "title" => Some(Self::Title),
            "settlement" => Some(Self::Settlement),
            "contract" => Some(Self::Contract),
            "template_image" => Some(Self::TemplateImage),
            _ => None,
        }
    }

    fn api(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Settlement => "settlement",
            Self::Contract => "contract",
            Self::TemplateImage => "template_image",
        }
    }

    fn noun(self, count: usize) -> &'static str {
        match (self, count) {
            (Self::Title, 1) => "conta",
            (Self::Title, _) => "contas",
            (Self::Settlement, 1) => "baixa",
            (Self::Settlement, _) => "baixas",
            (Self::Contract, 1) => "contrato",
            (Self::Contract, _) => "contratos",
            (Self::TemplateImage, 1) => "modelo",
            (Self::TemplateImage, _) => "modelos",
        }
    }

    /// Whether a document of this type may sit on this kind of target.
    fn accepts(self, doc_type: &str) -> bool {
        match self {
            Self::Title => matches!(
                doc_type,
                "nota_fiscal" | "boleto" | "cupom" | "contrato" | "pedido" | "outro"
            ),
            Self::Settlement => matches!(doc_type, "comprovante" | "recibo" | "outro"),
            Self::Contract | Self::TemplateImage => false,
        }
    }
}

const DOC_TYPES: [(&str, &str); 8] = [
    ("nota_fiscal", "Nota fiscal"),
    ("boleto", "Boleto"),
    ("cupom", "Notinha/cupom"),
    ("contrato", "Contrato"),
    ("pedido", "Pedido"),
    ("comprovante", "Comprovante de pagamento"),
    ("recibo", "Recibo"),
    ("outro", "Outro"),
];

fn type_label(doc_type: &str) -> Option<&'static str> {
    DOC_TYPES
        .iter()
        .find(|(key, _)| *key == doc_type)
        .map(|(_, label)| *label)
}

fn mismatch(doc_type: &str) -> Option<&'static str> {
    Some(match doc_type {
        "comprovante" => "Um comprovante de pagamento só pode ficar em baixas.",
        "recibo" => "Um recibo só pode ficar em baixas.",
        "nota_fiscal" => "Uma nota fiscal só pode ficar em contas.",
        "boleto" => "Um boleto só pode ficar em contas.",
        "cupom" => "Uma notinha ou cupom só pode ficar em contas.",
        "contrato" => "Um contrato só pode ficar em contas.",
        "pedido" => "Um pedido só pode ficar em contas.",
        _ => return None,
    })
}

/// The arguments of the link tool, checked before any API call (Decision 4, step 1).
#[derive(Debug, PartialEq)]
pub struct LinkRequest {
    pub kind: Kind,
    pub ids: Vec<Uuid>,
    pub suggested: Option<&'static str>,
}

pub fn parse_request(arguments: &Map<String, Value>) -> Result<LinkRequest, ToolFailure> {
    let fail = |message: &str| Err(ToolFailure::new(message));
    let Some(kind) = arguments
        .get("target")
        .and_then(Value::as_str)
        .and_then(Kind::parse)
    else {
        return fail("target deve ser title, settlement, contract ou template_image.");
    };
    let Some(given) = arguments.get("ids").and_then(Value::as_array) else {
        return fail("Informe ids: de 1 a 50 identificadores.");
    };
    if given.len() > MAX_IDS {
        return fail("Informe ids: de 1 a 50 identificadores.");
    }
    let mut seen = HashSet::with_capacity(given.len());
    let mut ids: Vec<Uuid> = Vec::with_capacity(given.len());
    for id in given {
        let Some(id) = id.as_str().and_then(|id| Uuid::parse_str(id).ok()) else {
            return fail("Cada id deve ser um UUID.");
        };
        if seen.insert(id) {
            ids.push(id);
        }
    }
    if ids.is_empty() || ids.len() > MAX_IDS {
        return fail("Informe ids: de 1 a 50 identificadores.");
    }
    if kind == Kind::Contract && ids.len() != 1 {
        return fail("Um link de contrato leva um só contrato.");
    }
    if kind == Kind::TemplateImage && ids.len() != 1 {
        return fail("Um link de imagem leva um só modelo.");
    }
    let suggested = match arguments.get("suggested_type") {
        None | Some(Value::Null) => None,
        Some(value) => {
            if kind == Kind::Contract {
                return fail("Um contrato não leva suggested_type.");
            }
            if kind == Kind::TemplateImage {
                return fail("Uma imagem de modelo não leva suggested_type.");
            }
            let Some(known) = value
                .as_str()
                .and_then(|text| DOC_TYPES.iter().find(|(key, _)| *key == text))
            else {
                return fail("suggested_type não é um tipo de documento conhecido.");
            };
            Some(known.0)
        }
    };
    Ok(LinkRequest {
        kind,
        ids,
        suggested,
    })
}

pub fn input_schema() -> Value {
    json!({
        "type": "object",
        "required": ["target", "ids"],
        "properties": {
            "target": {
                "enum": ["title", "settlement", "contract", "template_image"],
                "description": "title = conta (a pagar ou a receber), settlement = baixa, contract = contrato de compra ou venda (a cópia assinada), template_image = modelo de documento (uma imagem para usar nele).",
            },
            "ids": {
                "type": "array",
                "minItems": 1,
                "maxItems": MAX_IDS,
                "items": { "type": "string", "format": "uuid" },
                "description": "De 1 a 50 alvos do mesmo tipo; exatamente 1 para contract e template_image.",
            },
            "suggested_type": {
                "enum": DOC_TYPES.iter().map(|(key, _)| *key).collect::<Vec<_>>(),
                "description": "Tipo de documento sugerido, quando o pedido deixa claro; nunca para contract nem template_image.",
            },
        },
    })
}

fn partner(label: &Value) -> String {
    match label.get("partner_name") {
        Some(Value::Null) => NO_PAYEE.to_owned(),
        Some(name) => clean(name),
        None => "?".to_owned(),
    }
}

/// A target in words, as the page shows it (15.2).
fn target_text(kind: Kind, label: &Value) -> String {
    match kind {
        Kind::Title => format!(
            "{} {} · {}",
            if label["kind"] == "receivable" {
                "Conta a receber"
            } else {
                "Conta a pagar"
            },
            clean(&label["description"]),
            partner(label)
        ),
        Kind::Settlement => format!(
            "Baixa de {} de {} · parcela {} · {} · {}",
            brl(label["net"].as_i64().unwrap_or_default()),
            date(&label["settled_on"]),
            label["installment_number"].as_i64().unwrap_or_default(),
            clean(&label["title_description"]),
            partner(label)
        ),
        Kind::Contract => format!(
            "Contrato de {} {} · {}",
            if label["kind"] == "purchase" {
                "compra"
            } else {
                "venda"
            },
            clean(&label["number"]),
            partner(label)
        ),
        Kind::TemplateImage => "Modelo de documento".to_owned(),
    }
}

fn same_id(value: &Value, id: Uuid) -> bool {
    value
        .as_str()
        .and_then(|text| Uuid::parse_str(text).ok())
        .is_some_and(|found| found == id)
}

/// The route's entry for each id, in the order asked; a missing one fails closed.
fn entries<'a>(data: &'a Value, ids: &[Uuid]) -> Result<Vec<&'a Value>, ToolFailure> {
    let listed = data["targets"]
        .as_array()
        .ok_or_else(|| ToolFailure::new(UNEXPECTED))?;
    ids.iter()
        .map(|id| {
            listed
                .iter()
                .find(|target| same_id(&target["id"], *id))
                .ok_or_else(|| ToolFailure::new(UNEXPECTED))
        })
        .collect()
}

/// Not found, of an employee partner (A5), or a payroll title or one of its settlements
/// (AC-8c): the same text, no hint.
/// A found target without a `partner_ids` list fails closed (an empty list is valid).
fn hidden(target: &Value, employees: &Employees) -> Result<bool, ToolFailure> {
    match target["state"].as_str() {
        Some("not_found") => Ok(true),
        Some("ok" | "reversed" | "full") if employees.names_payroll(target) => Ok(true),
        Some("ok" | "reversed" | "full") => {
            let partners = target
                .get("partner_ids")
                .and_then(Value::as_array)
                .ok_or_else(|| ToolFailure::new(UNEXPECTED))?;
            Ok(partners
                .iter()
                .any(|id| id.as_str().is_none_or(|id| employees.has_id(id))))
        }
        _ => Err(ToolFailure::new(UNEXPECTED)),
    }
}

/// The route's message of a reversed or full target.
fn refusal(target: &Value) -> Option<String> {
    matches!(target["state"].as_str(), Some("reversed" | "full")).then(|| {
        target["message"]
            .as_str()
            .map_or_else(|| UNEXPECTED.to_owned(), str::to_owned)
    })
}

/// `GET /attach-targets` for one kind; the API's 403 and 422 messages come back as they are.
async fn targets(
    assistant: &Assistant,
    identity: &Identity,
    kind: Kind,
    ids: &[Uuid],
    suggested: Option<&str>,
) -> Result<Result<Value, ToolFailure>, ToolFailure> {
    let mut query = vec![
        ("target".to_owned(), kind.api().to_owned()),
        (
            "ids".to_owned(),
            ids.iter()
                .map(Uuid::to_string)
                .collect::<Vec<_>>()
                .join(","),
        ),
    ];
    if let Some(doc_type) = suggested {
        query.push(("type".to_owned(), doc_type.to_owned()));
    }
    let response = assistant
        .state
        .api
        .get(identity, "/attach-targets", &query)
        .await?;
    if response.status == StatusCode::FORBIDDEN {
        return Ok(Err(response
            .json()
            .err()
            .unwrap_or_else(|| ToolFailure::new(UNEXPECTED))));
    }
    response.json().map(Ok)
}

/// The page link from the API: `https` only, with no whitespace or control characters.
pub(crate) fn accepted_url(url: &str) -> bool {
    url.starts_with("https://")
        && url.len() > "https://".len()
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn link_message(
    company: &str,
    request: &LinkRequest,
    url: &str,
    texts: &[String],
    suggested: Option<&str>,
) -> String {
    let count = texts.len();
    let mut lines = vec![
        if request.kind == Kind::Contract {
            OPEN_CONTRACT
        } else {
            OPEN
        }
        .to_owned(),
        url.to_owned(),
        format!("Empresa: {company}"),
    ];
    if count == 1 {
        lines.push(format!("Onde fica: {}", texts[0]));
    } else {
        let noun = request.kind.noun(count);
        lines.push(format!("Onde fica: {count} {noun}"));
        lines.extend(texts.iter().cloned());
        lines.push(format!("Cada arquivo fica ligado às {count} {noun}."));
    }
    if let Some(label) = suggested.and_then(type_label) {
        lines.push(format!("Tipo sugerido: {label}"));
    }
    lines.join("\n")
}

impl Assistant {
    /// The link tool (Decision 4). The shape and the company pick ran before.
    pub(crate) async fn attachment_upload_link(
        &self,
        identity: &Identity,
        company: &str,
        request: &LinkRequest,
    ) -> Result<Value, ToolFailure> {
        if let (Kind::TemplateImage, [id]) = (request.kind, request.ids.as_slice()) {
            let url = self.template_image_link(identity, *id).await?;
            return Ok(json!({
                "url": url,
                "target": request.kind.api(),
                "targets": [{ "id": id, "text": target_text(request.kind, &Value::Null) }],
                "suggested_type": null,
                "message": format!("{}\n{url}\nEmpresa: {company}", crate::templates::OPEN_IMAGE),
            }));
        }
        let employees = self.employees(identity).await?;
        let mut body = targets(
            self,
            identity,
            request.kind,
            &request.ids,
            request.suggested,
        )
        .await??;
        let data = &body["data"];
        let found = entries(data, &request.ids)?;
        for target in &found {
            if hidden(target, &employees)? {
                return Err(ToolFailure::new(NOT_FOUND));
            }
            if let Some(message) = refusal(target) {
                return Err(ToolFailure::new(message));
            }
        }
        let url = data["attach_url"]
            .as_str()
            .filter(|url| accepted_url(url))
            .ok_or_else(|| ToolFailure::new(UNEXPECTED))?
            .to_owned();
        let suggested = request.suggested.filter(|doc_type| {
            data["types"]
                .as_array()
                .is_some_and(|types| types.iter().any(|kept| kept == doc_type))
        });
        privacy::apply("finance_attach_target_list", &mut body, &employees)
            .map_err(ToolFailure::new)?;
        let found = entries(&body["data"], &request.ids)?;
        let texts: Vec<String> = found
            .iter()
            .map(|target| target_text(request.kind, &target["label"]))
            .collect();
        let message = link_message(company, request, &url, &texts, suggested);
        let shown: Vec<Value> = request
            .ids
            .iter()
            .zip(&texts)
            .map(|(id, text)| json!({ "id": id, "text": text }))
            .collect();
        let mut answer = json!({
            "url": url,
            "target": request.kind.api(),
            "targets": shown,
            "suggested_type": suggested,
            "message": message,
        });
        privacy::apply_full("", &mut answer).map_err(ToolFailure::new)?;
        Ok(answer)
    }

    /// The preview of `finance_document_link` (Decision 6, texts 15.3).
    pub(crate) async fn document_link(
        &self,
        identity: &Identity,
        path_args: &Map<String, Value>,
        body: &Value,
    ) -> Result<Enriched, ToolFailure> {
        let document_id = path_args
            .get("id")
            .and_then(Value::as_str)
            .and_then(|id| Uuid::parse_str(id).ok())
            .ok_or_else(|| ToolFailure::new("Identificador inválido."))?;
        let links = requested_links(body)?;
        let response = self
            .state
            .api
            .get(identity, &format!("/documents/{document_id}"), &[])
            .await?;
        if response.status == StatusCode::NOT_FOUND {
            return Ok(blocked("not_found", DOCUMENT_NOT_FOUND));
        }
        let mut document = response.json()?;
        let employees = self.employees(identity).await?;
        privacy::apply("finance_document_get", &mut document, &employees)
            .map_err(ToolFailure::new)?;
        let document = document["data"].take();
        let doc_type = document["type"].as_str().unwrap_or_default().to_owned();
        let mut answers: Vec<(Kind, Value)> = Vec::with_capacity(2);
        for kind in [Kind::Title, Kind::Settlement] {
            let ids: Vec<Uuid> = links
                .iter()
                .filter(|(found, _)| *found == kind)
                .map(|(_, id)| *id)
                .collect();
            if ids.is_empty() {
                continue;
            }
            match targets(self, identity, kind, &ids, None).await? {
                Ok(answer) => answers.push((kind, answer)),
                Err(refused) => return Ok(blocked("forbidden", &refused.message)),
            }
        }
        let mut rows = Vec::with_capacity(links.len());
        for (kind, id) in &links {
            let data = answers
                .iter()
                .find(|(found, _)| found == kind)
                .map(|(_, answer)| &answer["data"])
                .ok_or_else(|| ToolFailure::new(UNEXPECTED))?;
            let target = entries(data, &[*id])?[0].clone();
            rows.push(Row {
                kind: *kind,
                id: *id,
                linked: already_linked(&document, *kind, *id),
                target,
            });
        }
        if let Some(check) = check_rows(&rows, &doc_type, &employees)? {
            return Ok(check);
        }
        let mut lines = vec![document_line(&document)];
        for row in &rows {
            let mut label = row.target["label"].clone();
            let mut wrapped = json!({ "data": { "label": label.take() } });
            privacy::apply("finance_attach_target_list", &mut wrapped, &employees)
                .map_err(ToolFailure::new)?;
            let text = target_text(row.kind, &wrapped["data"]["label"]);
            lines.push(if row.linked {
                format!("{text} (já ligado; fica como está)")
            } else {
                text
            });
        }
        let kinds: Vec<Kind> = rows.iter().map(|row| row.kind).collect();
        let new: Vec<&Row> = rows.iter().filter(|row| !row.linked).collect();
        lines.push(last_line(&kinds, new.len()));
        let sent: Vec<Value> = new
            .iter()
            .map(|row| json!({ "target": row.kind.api(), "id": row.id }))
            .collect();
        Ok(Enriched {
            lines,
            body: Some(json!({ "links": sent })),
            ..Enriched::default()
        })
    }
}

struct Row {
    kind: Kind,
    id: Uuid,
    linked: bool,
    target: Value,
}

fn requested_links(body: &Value) -> Result<Vec<(Kind, Uuid)>, ToolFailure> {
    let invalid = || ToolFailure::new("links deve ter de 1 a 50 alvos { target, id }.");
    let given = body["links"].as_array().ok_or_else(invalid)?;
    if given.len() > MAX_IDS {
        return Err(invalid());
    }
    let mut seen = HashSet::with_capacity(given.len());
    let mut links: Vec<(Kind, Uuid)> = Vec::with_capacity(given.len());
    for link in given {
        let kind = link["target"]
            .as_str()
            .and_then(Kind::parse)
            .filter(|kind| matches!(kind, Kind::Title | Kind::Settlement))
            .ok_or_else(invalid)?;
        let id = link["id"]
            .as_str()
            .and_then(|id| Uuid::parse_str(id).ok())
            .ok_or_else(invalid)?;
        if seen.insert((kind, id)) {
            links.push((kind, id));
        }
    }
    if links.is_empty() || links.len() > MAX_IDS {
        return Err(invalid());
    }
    Ok(links)
}

fn already_linked(document: &Value, kind: Kind, id: Uuid) -> bool {
    document["links"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|link| match kind {
            Kind::Title => link["target"] == "title" && same_id(&link["title_id"], id),
            Kind::Settlement => same_id(&link["settlement_id"], id),
            Kind::Contract | Kind::TemplateImage => false,
        })
}

/// The blocks of Decision 6 step 2, in its order; reversed, full, type and
/// offset apply only to the new links (an existing one stays as is).
fn check_rows(
    rows: &[Row],
    doc_type: &str,
    employees: &Employees,
) -> Result<Option<Enriched>, ToolFailure> {
    for row in rows {
        if hidden(&row.target, employees)? {
            return Ok(Some(blocked("not_found", NOT_FOUND)));
        }
    }
    let new = || rows.iter().filter(|row| !row.linked);
    for row in new() {
        if let Some(message) = refusal(&row.target) {
            let code = if row.target["state"] == "reversed" {
                "settlement_reversed"
            } else {
                "attachment_limit"
            };
            return Ok(Some(blocked(code, &message)));
        }
    }
    for row in new() {
        if !row.kind.accepts(doc_type) {
            let message = mismatch(doc_type).ok_or_else(|| ToolFailure::new(UNEXPECTED))?;
            return Ok(Some(blocked("type_mismatch", message)));
        }
    }
    for row in new() {
        if row.target["offset"] == true && matches!(doc_type, "comprovante" | "recibo") {
            return Ok(Some(blocked(
                "offset_has_no_payment",
                OFFSET_HAS_NO_PAYMENT,
            )));
        }
    }
    if new().next().is_none() {
        let kinds: Vec<Kind> = rows.iter().map(|row| row.kind).collect();
        let message = format!(
            "O documento já está em todas essas {}.",
            plural_of(&kinds, 2)
        );
        return Ok(Some(blocked("already_linked", &message)));
    }
    Ok(None)
}

fn blocked(code: &str, message: &str) -> Enriched {
    Enriched {
        lines: vec![message.to_owned()],
        blocked: Some(json!({ "code": code, "message": message, "hint": null })),
        ..Enriched::default()
    }
}

/// "baixas", "contas", or "contas e baixas" when both kinds are listed.
fn plural_of(kinds: &[Kind], count: usize) -> String {
    let titles = kinds.contains(&Kind::Title);
    let settlements = kinds.contains(&Kind::Settlement);
    match (titles, settlements) {
        (true, true) => "contas e baixas".to_owned(),
        (true, false) => Kind::Title.noun(count).to_owned(),
        _ => Kind::Settlement.noun(count).to_owned(),
    }
}

/// "O mesmo arquivo fica ligado a {N} {baixas} ({k} novas); nada é copiado."
/// N counts every listed target, k the new ones; no parentheses when all are new.
fn last_line(kinds: &[Kind], new: usize) -> String {
    let all = kinds.len();
    let noun = plural_of(kinds, all);
    if new == all {
        format!("O mesmo arquivo fica ligado a {all} {noun}; nada é copiado.")
    } else {
        let novas = if new == 1 { "nova" } else { "novas" };
        format!("O mesmo arquivo fica ligado a {all} {noun} ({new} {novas}); nada é copiado.")
    }
}

/// "Documento: {Tipo} · {nome ao baixar} · {nome original} · {data} · {valor}".
fn document_line(document: &Value) -> String {
    let fields = &document["fields"];
    let doc_type = document["type"].as_str().unwrap_or_default();
    let mut parts = vec![type_label(doc_type).unwrap_or("Documento").to_owned()];
    let file_name = clean(&document["file_name"]);
    parts.push(file_name.clone());
    if document["original_name"].is_string() {
        let original = clean(&document["original_name"]);
        if original != file_name {
            parts.push(original);
        }
    }
    let day = ["issued_on", "paid_on"]
        .iter()
        .map(|key| &fields[*key])
        .find(|value| value.is_string())
        .unwrap_or(&document["current_version"]["uploaded_at"]);
    if day.is_string() {
        parts.push(date(day));
    }
    if let Some(amount) = ["amount", "total"]
        .iter()
        .find_map(|key| fields[*key].as_i64())
    {
        parts.push(brl(amount));
    }
    format!("Documento: {}", parts.join(" · "))
}

/// The document id of a `POST /documents/{id}/links` path.
pub fn linked_document(path: &str) -> Option<Uuid> {
    let path = path.split_once('?').map_or(path, |(path, _)| path);
    let id = path.strip_prefix("/documents/")?.strip_suffix("/links")?;
    Uuid::parse_str(id).ok()
}

/// "Pronto: o documento ficou ligado a mais {k} baixas." from the confirmed body,
/// which carries only the new links.
pub fn linked_message(body: &Value) -> String {
    let kinds: Vec<Kind> = body["links"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|link| link["target"].as_str().and_then(Kind::parse))
        .collect();
    format!(
        "Pronto: o documento ficou ligado a mais {} {}.",
        kinds.len(),
        plural_of(&kinds, kinds.len())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    const A: &str = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f55";
    const B: &str = "6a7b8c9d-0e1f-4a2b-9c3d-4e5f6a7b8c9d";

    #[test]
    fn the_shape_is_checked_and_duplicates_dropped() {
        let ok = parse_request(&args(json!({
            "target": "settlement", "ids": [A, A.to_uppercase(), B], "suggested_type": "comprovante",
        })))
        .unwrap();
        assert_eq!(ok.ids.len(), 2);
        assert_eq!(ok.suggested, Some("comprovante"));
        for bad in [
            json!({ "target": "account", "ids": [A] }),
            json!({ "target": "title", "ids": [] }),
            json!({ "target": "title", "ids": ["x"] }),
            json!({ "target": "title" }),
            json!({ "target": "contract", "ids": [A, B] }),
            json!({ "target": "contract", "ids": [A], "suggested_type": "contrato" }),
            json!({ "target": "title", "ids": [A], "suggested_type": "foto" }),
        ] {
            assert!(parse_request(&args(bad)).is_err());
        }
        let many: Vec<String> = (0..51).map(|_| Uuid::now_v7().to_string()).collect();
        assert!(parse_request(&args(json!({ "target": "title", "ids": many }))).is_err());
        let fifty: Vec<String> = (0..50).map(|_| Uuid::now_v7().to_string()).collect();
        assert!(parse_request(&args(json!({ "target": "title", "ids": fifty }))).is_ok());
    }

    #[test]
    fn targets_read_as_the_page_shows_them() {
        let settlement = json!({
            "net": 5_000_000, "settled_on": "2026-10-03", "installment_number": 2,
            "title_description": "Venda soja RK", "partner_name": "RK",
        });
        assert_eq!(
            target_text(Kind::Settlement, &settlement),
            "Baixa de R$ 50.000,00 de 03/10/2026 · parcela 2 · Venda soja RK · RK"
        );
        assert_eq!(
            target_text(
                Kind::Title,
                &json!({ "kind": "payable", "description": "Energia", "partner_name": null })
            ),
            "Conta a pagar Energia · Sem favorecido"
        );
        assert_eq!(
            target_text(
                Kind::Contract,
                &json!({ "kind": "sale", "number": "004/2026", "partner_name": "Agro\u{202e} Comércio" })
            ),
            "Contrato de venda 004/2026 · Agro Comércio"
        );
    }

    #[test]
    fn the_message_follows_15_2() {
        let one = LinkRequest {
            kind: Kind::Settlement,
            ids: vec![Uuid::nil()],
            suggested: Some("comprovante"),
        };
        assert_eq!(
            link_message(
                "Fazenda Boa Vista",
                &one,
                "https://app/anexar",
                &["Baixa X".to_owned()],
                Some("comprovante")
            ),
            "Abra o link, escolha o arquivo e toque em Anexar. O arquivo não passa pelo chat.\nhttps://app/anexar\nEmpresa: Fazenda Boa Vista\nOnde fica: Baixa X\nTipo sugerido: Comprovante de pagamento"
        );
        let two = LinkRequest {
            ids: vec![Uuid::nil(), Uuid::max()],
            ..one
        };
        let text = link_message("F", &two, "u", &["a".to_owned(), "b".to_owned()], None);
        assert!(text.contains("Onde fica: 2 baixas\na\nb\nCada arquivo fica ligado às 2 baixas."));
        assert!(!text.contains("Tipo sugerido"));
        let contract = LinkRequest {
            kind: Kind::Contract,
            ids: vec![Uuid::nil()],
            suggested: None,
        };
        assert!(
            link_message("F", &contract, "u", &["c".to_owned()], None).starts_with(OPEN_CONTRACT)
        );
    }

    #[test]
    fn the_last_line_counts_every_listed_target_and_the_new_ones() {
        let s = Kind::Settlement;
        assert_eq!(
            last_line(&[s, s, s], 2),
            "O mesmo arquivo fica ligado a 3 baixas (2 novas); nada é copiado."
        );
        assert_eq!(
            last_line(&[s, s], 2),
            "O mesmo arquivo fica ligado a 2 baixas; nada é copiado."
        );
        assert_eq!(
            last_line(&[s], 1),
            "O mesmo arquivo fica ligado a 1 baixa; nada é copiado."
        );
        assert_eq!(
            last_line(&[Kind::Title, s], 1),
            "O mesmo arquivo fica ligado a 2 contas e baixas (1 nova); nada é copiado."
        );
        assert_eq!(
            linked_message(&json!({ "links": [{ "target": "settlement", "id": A }] })),
            "Pronto: o documento ficou ligado a mais 1 baixa."
        );
        assert_eq!(
            linked_message(
                &json!({ "links": [{ "target": "title", "id": A }, { "target": "title", "id": B }] })
            ),
            "Pronto: o documento ficou ligado a mais 2 contas."
        );
    }

    #[test]
    fn the_document_line_leaves_out_a_repeated_name() {
        let line = document_line(&json!({
            "type": "comprovante", "file_name": "comprovante-rk-2026-10-03.pdf",
            "original_name": "pix-rk-0310.pdf",
            "fields": { "paid_on": "2026-10-03", "amount": 5_000_000 },
        }));
        assert_eq!(
            line,
            "Documento: Comprovante de pagamento · comprovante-rk-2026-10-03.pdf · pix-rk-0310.pdf · 03/10/2026 · R$ 50.000,00"
        );
        let line = document_line(&json!({
            "type": "outro", "file_name": "a.pdf", "original_name": "a.pdf", "fields": null,
            "current_version": { "uploaded_at": "2026-11-01T10:00:00Z" },
        }));
        assert_eq!(line, "Documento: Outro · a.pdf · 01/11/2026");
    }

    #[test]
    fn only_an_https_link_is_accepted() {
        assert!(accepted_url("https://app.example.com/anexar?empresa=x"));
        for url in [
            "http://app.example.com/anexar",
            "https://",
            "javascript:alert(1)",
            "https://app.example.com/anexar\nx",
            "https://app.example.com/a b",
        ] {
            assert!(!accepted_url(url), "{url}");
        }
    }

    #[test]
    fn more_than_fifty_ids_or_links_are_refused_before_the_loop() {
        let big: Vec<Value> = (0..100_000).map(|_| json!(A)).collect();
        assert!(parse_request(&args(json!({ "target": "title", "ids": big.clone() }))).is_err());
        let fifty_dupes: Vec<Value> = (0..50).map(|_| json!(A)).collect();
        assert_eq!(
            parse_request(&args(json!({ "target": "title", "ids": fifty_dupes })))
                .unwrap()
                .ids
                .len(),
            1
        );
        let links: Vec<Value> = (0..100_000)
            .map(|_| json!({ "target": "settlement", "id": A }))
            .collect();
        assert!(requested_links(&json!({ "links": links })).is_err());
        let distinct: Vec<Value> = (0..50)
            .map(|_| json!({ "target": "settlement", "id": Uuid::now_v7() }))
            .collect();
        assert_eq!(
            requested_links(&json!({ "links": distinct }))
                .unwrap()
                .len(),
            50
        );
    }

    #[test]
    fn the_link_path_names_its_document() {
        assert_eq!(
            linked_document(&format!("/documents/{A}/links")),
            Uuid::parse_str(A).ok()
        );
        assert_eq!(linked_document(&format!("/documents/{A}")), None);
        assert_eq!(linked_document("/documents/x/links"), None);
    }
}
