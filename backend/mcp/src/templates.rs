//! Document templates through the assistant (ADR 0035 A3.9): what a template says is checked
//! whole before anything of it is shown or written, and a change of a draft is previewed whole or
//! refused, never shortened.

use std::collections::{HashMap, HashSet};

use reqwest::StatusCode;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::api::{ApiError, Identity, ToolFailure};
use crate::catalog::Operation;
use crate::enrichers::Enriched;
use crate::import_confirm::clean;
use crate::privacy::{Employees, UNAVAILABLE};
use crate::tools::Assistant;

pub const CREATE: &str = "printable_forms_template_create";
pub const DRAFT_START: &str = "printable_forms_template_draft_start";
pub const DRAFT_EDIT: &str = "printable_forms_template_draft_edit";
#[cfg(test)]
pub const DRAFT_EDIT_PREVIEW: &str = "printable_forms_template_draft_edit_preview";
const LIST: &str = "printable_forms_template_list";
const IMAGE_LIST: &str = "printable_forms_image_list";
const FIXED: [&str; 2] = ["printable_forms_limits", "printable_forms_document_catalog"];
const ON_THE_SCREEN: [&str; 3] = [
    "printable_forms_template_publish",
    "printable_forms_template_issue_preview",
    "printable_forms_issued_form_issue",
];
const COLLECTION: &str = "/printable-forms/templates";
const TEXTS: &str = "/printable-forms/assistant/template-texts";
const IMAGES: &str = "/printable-forms/images";
const PAGE: usize = 100;

pub const NO_PUBLISHING: &str =
    "O assistente não publica nem emite documentos. Faça isso na tela do modelo.";
pub const TOO_MANY_CHANGES: &str = "São mudanças demais para conferir de uma vez. Peça em partes.";
pub const TEXT_TOO_LONG: &str =
    "Este texto é grande demais para conferir aqui. Mude na tela do modelo.";
pub const DRAFT_CHANGED: &str = "O rascunho mudou depois da prévia. Nada foi salvo. Leia o modelo de novo e gere uma nova prévia.";
pub const OPEN_IMAGE: &str =
    "Abra o link, envie a imagem e volte aqui. O arquivo não passa pelo chat.";
pub const NO_LINK: &str =
    "O link para enviar a imagem está indisponível. Envie a imagem pela tela do modelo.";
pub const NOT_YET: &str = "O assistente ainda não muda modelos. Faça isso na tela do modelo.";
const NEW_LOOK: &str = "Este modelo vai usar o novo visual. As versões já publicadas e os documentos emitidos não mudam.";
const ONLY_DOCUMENTS: &str = "O assistente só cria modelos de documento.";
const BAD_PAGE: &str = "page começa em 1 e per_page vai de 1 a 100.";
pub const DRAFT_OPEN: &str = "Este modelo já tem um rascunho. Leia o modelo e mude esse rascunho.";
const UNEXPECTED: &str = "O sistema respondeu algo inesperado.";

pub fn is_template_operation(operation_id: &str) -> bool {
    operation_id.starts_with("printable_forms_")
}

pub fn is_template_write(operation_id: &str) -> bool {
    matches!(operation_id, CREATE | DRAFT_START | DRAFT_EDIT)
}

pub fn belongs_on_the_screen(operation_id: &str) -> bool {
    ON_THE_SCREEN.contains(&operation_id)
}

fn unexpected() -> ToolFailure {
    ToolFailure::new(UNEXPECTED)
}

fn unavailable() -> ToolFailure {
    ToolFailure::new(UNAVAILABLE)
}

/// The template of a write's path; `None` for the creation.
fn written_template(path: &str) -> Option<&str> {
    path.strip_prefix(COLLECTION)?
        .strip_prefix('/')?
        .split('/')
        .next()
}

pub fn is_draft_edit(method: &str, path: &str) -> bool {
    method == "PATCH" && written_template(path).is_some() && path.ends_with("/draft")
}

fn image_ids(value: &Value, found: &mut HashSet<String>) {
    match value {
        Value::Object(fields) => {
            for (key, field) in fields {
                match (key.as_str(), field.as_str()) {
                    ("image_id" | "logo_id", Some(id)) => {
                        found.insert(id.to_owned());
                    }
                    _ => image_ids(field, found),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| image_ids(item, found)),
        _ => {}
    }
}

fn page_number(
    query: &Map<String, Value>,
    name: &str,
    default: usize,
) -> Result<usize, ToolFailure> {
    let given = match query.get(name) {
        None | Some(Value::Null) => return Ok(default),
        Some(Value::String(text)) => text.parse().ok(),
        Some(value) => value.as_u64().and_then(|value| usize::try_from(value).ok()),
    };
    given
        .filter(|number| *number > 0)
        .ok_or_else(|| ToolFailure::new(BAD_PAGE))
}

impl Assistant {
    /// Which of these templates may be seen: the ones whose every text came back and names no
    /// employee. The API answers what fits; the rest is asked for again until nothing more fits.
    async fn readable_templates(
        &self,
        identity: &Identity,
        employees: &Employees,
        ids: Vec<String>,
    ) -> Result<HashSet<String>, ToolFailure> {
        let mut readable = HashSet::new();
        let mut pending = ids;
        while !pending.is_empty() {
            let query = [("ids".to_owned(), pending.join(","))];
            let answer = self.state.api.get(identity, TEXTS, &query).await?.json()?;
            let found = answer["data"].as_array().ok_or_else(unexpected)?;
            let mut later = Vec::new();
            for id in &pending {
                let Some(template) = found.iter().find(|template| template["id"] == id.as_str())
                else {
                    continue;
                };
                match template["texts"].as_array() {
                    Some(texts) if texts.iter().all(Value::is_string) => {
                        if !employees.written_in(&template["texts"]) {
                            readable.insert(id.clone());
                        }
                    }
                    Some(_) => {}
                    None => later.push(id.clone()),
                }
            }
            if later.len() == pending.len() {
                break;
            }
            pending = later;
        }
        Ok(readable)
    }

    async fn check_template(
        &self,
        identity: &Identity,
        employees: &Employees,
        id: &str,
    ) -> Result<(), ToolFailure> {
        let id = Uuid::parse_str(id).map_err(|_| unavailable())?.to_string();
        if self
            .readable_templates(identity, employees, vec![id.clone()])
            .await?
            .contains(&id)
        {
            Ok(())
        } else {
            Err(unavailable())
        }
    }

    /// A read of the module, checked over the API's own answer, before any other filter.
    pub(crate) async fn read_template(
        &self,
        identity: &Identity,
        employees: &Employees,
        operation: &Operation,
        path_args: &Map<String, Value>,
        query_args: &Map<String, Value>,
    ) -> Result<Value, ToolFailure> {
        if matches!(operation.id.as_str(), LIST | IMAGE_LIST) {
            return self
                .visible_page(identity, employees, operation, query_args)
                .await;
        }
        let (path, query) = operation
            .build_request(path_args, query_args)
            .map_err(ToolFailure::new)?;
        if FIXED.contains(&operation.id.as_str()) {
            return self.state.api.get(identity, &path, &query).await?.json();
        }
        let id = path_args
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(unavailable)?;
        self.check_template(identity, employees, id).await?;
        let body = self.state.api.get(identity, &path, &query).await?.json()?;
        if employees.written_in(&body) {
            return Err(unavailable());
        }
        Ok(body)
    }

    /// A page of what the assistant may see: the pages are made here, after the check, so that
    /// neither a total nor a shorter page tells that something was left out.
    async fn visible_page(
        &self,
        identity: &Identity,
        employees: &Employees,
        operation: &Operation,
        query_args: &Map<String, Value>,
    ) -> Result<Value, ToolFailure> {
        let page = page_number(query_args, "page", 1)?;
        let per_page = page_number(query_args, "per_page", 20)?;
        if per_page > PAGE {
            return Err(ToolFailure::new(BAD_PAGE));
        }
        let wanted = page.saturating_mul(per_page);
        let mut asked = query_args.clone();
        asked.insert("per_page".to_owned(), json!(PAGE));
        let mut visible: Vec<Value> = Vec::new();
        for number in 1_u32.. {
            asked.insert("page".to_owned(), json!(number));
            let (path, query) = operation
                .build_request(&Map::new(), &asked)
                .map_err(ToolFailure::new)?;
            let mut answer = self.state.api.get(identity, &path, &query).await?.json()?;
            let Value::Array(rows) = answer["data"].take() else {
                return Err(unexpected());
            };
            let count = rows.len();
            let readable = if operation.id == LIST {
                let ids = rows
                    .iter()
                    .filter_map(|row| row["id"].as_str().map(str::to_owned))
                    .collect();
                Some(self.readable_templates(identity, employees, ids).await?)
            } else {
                None
            };
            visible.extend(rows.into_iter().filter(|row| {
                let known = readable
                    .as_ref()
                    .is_none_or(|ids| row["id"].as_str().is_some_and(|id| ids.contains(id)));
                known && !employees.written_in(row)
            }));
            if count < PAGE || visible.len() > wanted {
                break;
            }
        }
        let has_more = visible.len() > wanted;
        let data: Vec<Value> = visible
            .into_iter()
            .skip(wanted - per_page)
            .take(per_page)
            .collect();
        Ok(json!({
            "data": data,
            "meta": { "page": page, "per_page": per_page, "has_more": has_more },
        }))
    }

    /// The names of the images that `value` uses; one that isn't in the library is refused.
    async fn image_names(
        &self,
        identity: &Identity,
        employees: &Employees,
        value: &Value,
    ) -> Result<HashMap<String, String>, ToolFailure> {
        let mut wanted = HashSet::new();
        image_ids(value, &mut wanted);
        let mut names = HashMap::new();
        for number in 1_u32.. {
            if wanted.is_empty() {
                break;
            }
            let query = [
                ("page".to_owned(), number.to_string()),
                ("per_page".to_owned(), PAGE.to_string()),
            ];
            let answer = self.state.api.get(identity, IMAGES, &query).await?.json()?;
            let rows = answer["data"].as_array().ok_or_else(unexpected)?;
            for row in rows {
                if let (Some(id), Some(name)) = (row["id"].as_str(), row["name"].as_str())
                    && wanted.remove(id)
                {
                    if employees.written_in(&row["name"]) {
                        return Err(unavailable());
                    }
                    names.insert(id.to_owned(), name.to_owned());
                }
            }
            if rows.len() < PAGE {
                break;
            }
        }
        if wanted.is_empty() {
            Ok(names)
        } else {
            Err(unavailable())
        }
    }

    async fn wait_for_the_design(&self, identity: &Identity) -> Result<(), ToolFailure> {
        let limits = self
            .state
            .api
            .get_json(identity, "/printable-forms/limits")
            .await?;
        if limits["data"]["designed_format"] == true {
            Ok(())
        } else {
            Err(ToolFailure::new(NOT_YET))
        }
    }

    pub(crate) async fn template_write(
        &self,
        identity: &Identity,
        employees: &Employees,
        operation_id: &str,
        path_args: &Map<String, Value>,
        body: &Value,
    ) -> Result<Enriched, ToolFailure> {
        if operation_id != DRAFT_START {
            self.wait_for_the_design(identity).await?;
        }
        if operation_id == CREATE {
            if body["kind"] != "document" {
                return Err(ToolFailure::new(ONLY_DOCUMENTS));
            }
            let name = body["name"].as_str().unwrap_or_default();
            return Ok(Enriched {
                lines: written("Modelo novo", &[Token::Text(name)]),
                ..Enriched::default()
            });
        }
        let id = path_args
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(unavailable)?;
        self.check_template(identity, employees, id).await?;
        let path = format!("{COLLECTION}/{id}");
        let template = self.state.api.get_json(identity, &path).await?["data"].take();
        if employees.written_in(&template) {
            return Err(unavailable());
        }
        let mut lines = written(
            "Modelo",
            &[Token::Text(template["name"].as_str().unwrap_or_default())],
        );
        if operation_id == DRAFT_START {
            if !template["draft"].is_null() {
                return Err(ToolFailure::new(DRAFT_OPEN));
            }
            if let Some(version) = template["published_version"].as_i64() {
                lines.push(format!("O rascunho começa igual à versão {version}"));
            }
            return Ok(Enriched {
                lines,
                ..Enriched::default()
            });
        }
        let mut preview = match self
            .state
            .api
            .post(
                identity,
                &format!("{path}/draft/edit-preview"),
                &json!({ "changes": body["changes"] }),
            )
            .await
        {
            Ok(response) if response.status == StatusCode::UNPROCESSABLE_ENTITY => {
                let refused: Value = serde_json::from_slice(&response.body).unwrap_or_default();
                return Err(refused_changes(&refused["error"], employees));
            }
            Ok(response) => response.json()?["data"].take(),
            Err(ApiError::TooLarge) => return Err(ToolFailure::new(TOO_MANY_CHANGES)),
            Err(error) => return Err(error.into()),
        };
        if preview["updated_by_another"] != true
            || employees.written_in(&preview["updated_by_name"])
        {
            preview["updated_by_name"] = Value::Null;
        }
        if employees.written_in(&preview) {
            return Err(unavailable());
        }
        let stored = &template["draft"];
        if ["number", "row_version"]
            .iter()
            .any(|part| stored[part].is_null() || stored[part] != preview["draft"][part])
        {
            return Err(ToolFailure::new(DRAFT_CHANGED));
        }
        let catalog = self
            .state
            .api
            .get_json(identity, "/printable-forms/document-catalog")
            .await?;
        let images = self.image_names(identity, employees, &preview).await?;
        let words = Words::new(&catalog["data"], &stored["definition"], &preview, images);
        lines.extend(edit_lines(
            &preview,
            &body["changes"],
            &stored["definition"],
            &words,
        )?);
        Ok(Enriched {
            lines,
            body: Some(json!({ "draft": preview["draft"], "changes": body["changes"] })),
            ..Enriched::default()
        })
    }

    /// The same check, again before the writes of a confirmation: an employee may have been
    /// registered after the preview.
    pub(crate) async fn check_template_writes(
        &self,
        identity: &Identity,
        employees: &Employees,
        items: &[Value],
    ) -> Result<(), ToolFailure> {
        for item in items {
            let path = item["path"].as_str().unwrap_or_default();
            if !path.starts_with(COLLECTION) {
                continue;
            }
            if employees.written_in(&item["body"]) {
                return Err(unavailable());
            }
            self.image_names(identity, employees, &item["body"]).await?;
            if let Some(id) = written_template(path) {
                self.check_template(identity, employees, id).await?;
            }
        }
        Ok(())
    }

    pub(crate) async fn template_image_link(
        &self,
        identity: &Identity,
        id: Uuid,
    ) -> Result<String, ToolFailure> {
        let employees = self.employees(identity).await?;
        self.check_template(identity, &employees, &id.to_string())
            .await?;
        let link = self
            .state
            .api
            .get_json(identity, &format!("{COLLECTION}/{id}/image-link"))
            .await?;
        link["data"]["url"]
            .as_str()
            .filter(|url| crate::attach::accepted_url(url))
            .map(str::to_owned)
            .ok_or_else(|| ToolFailure::new(NO_LINK))
    }
}

/// What the API says of each change it refuses.
fn refused_changes(error: &Value, employees: &Employees) -> ToolFailure {
    if employees.written_in(error) {
        return unavailable();
    }
    let mut message = error["message"].as_str().unwrap_or(UNEXPECTED).to_owned();
    for detail in error["details"].as_array().into_iter().flatten() {
        if let (Some(path), Some(text)) = (detail["path"].as_str(), detail["message"].as_str()) {
            message.push_str(&format!(" {path}: {text}"));
        }
    }
    ToolFailure {
        status: Some(StatusCode::UNPROCESSABLE_ENTITY),
        message,
    }
}

const LINE_CHARS: usize = 1000;
const MORE: &str = "(continua) ";

/// `Text` is what a person typed, always between quotes; `Plain` is what this server says.
#[derive(Debug, Clone, PartialEq)]
enum Token<'a> {
    Plain(String),
    Text(&'a str),
}

fn shown(character: char) -> String {
    match character {
        '\'' => "'".to_owned(),
        '\u{a0}' => " ".to_owned(),
        other => other.escape_debug().collect(),
    }
}

fn quoted(text: &str) -> String {
    let inside: String = text.chars().map(shown).collect();
    format!("\"{inside}\"")
}

/// The tokens after `label`, in as many lines as they need, none of them cut.
fn written(label: &str, tokens: &[Token<'_>]) -> Vec<String> {
    let start = label
        .find(" · ")
        .map_or("", |end| &label[..end + " · ".len()]);
    let mut lines = Vec::new();
    let mut line = format!("{label}: ");
    let mut count = line.chars().count();
    let mut open = false;
    let mut empty = true;
    for token in tokens {
        let pieces: Vec<String> = match token {
            Token::Plain(text) => vec![text.clone()],
            Token::Text(text) => text.chars().map(shown).collect(),
        };
        let text = matches!(token, Token::Text(_));
        for piece in pieces {
            empty = false;
            if open && !text {
                line.push('"');
                count += 1;
                open = false;
            }
            let size = piece.chars().count();
            if count + size + 3 > LINE_CHARS {
                if open {
                    line.push('"');
                    open = false;
                }
                lines.push(std::mem::replace(&mut line, format!("{start}{MORE}")));
                count = line.chars().count();
            }
            if !open {
                if !line.ends_with(' ') {
                    line.push(' ');
                    count += 1;
                }
                if text {
                    line.push('"');
                    count += 1;
                    open = true;
                }
            }
            line.push_str(&piece);
            count += size;
        }
    }
    if open {
        line.push('"');
    }
    if empty {
        line.push_str("(vazio)");
    }
    lines.push(line);
    lines
}

type Labels = HashMap<String, String>;

/// The names of one side of the change: the draft as it was, or as it will be.
struct Side {
    role: Option<String>,
    fields: Labels,
}

struct Words {
    variables: HashMap<String, (Option<String>, String)>,
    roles: Labels,
    images: Labels,
    before: Side,
    after: Side,
}

fn keyed(list: &Value, key: &str) -> Labels {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            Some((
                item[key].as_str()?.to_owned(),
                item["label"].as_str()?.to_owned(),
            ))
        })
        .collect()
}

impl Words {
    fn new(catalog: &Value, stored: &Value, preview: &Value, images: Labels) -> Self {
        let mut variables = HashMap::new();
        for group in catalog["groups"].as_array().into_iter().flatten() {
            let name = group["label"].as_str().map(str::to_owned);
            for (key, label) in keyed(&group["variables"], "key") {
                variables.insert(key, (name.clone(), label));
            }
        }
        let role = |of: &Value| of["partner_role"].as_str().map(str::to_owned);
        let before = Side {
            role: role(stored),
            fields: keyed(&stored["free_fields"], "id"),
        };
        let mut after = Side {
            role: before.role.clone(),
            fields: before.fields.clone(),
        };
        for change in preview["changes"].as_array().into_iter().flatten() {
            let new = &change["after"];
            if new.get("partner_role").is_some() {
                after.role = role(new);
            }
            if let (Some(id), Some(label)) = (new["id"].as_str(), new["label"].as_str()) {
                after.fields.insert(id.to_owned(), label.to_owned());
            }
        }
        Self {
            variables,
            roles: keyed(&catalog["partner_roles"], "key"),
            images,
            before,
            after,
        }
    }

    fn role(&self, side: &Side) -> String {
        side.role
            .as_ref()
            .and_then(|role| self.roles.get(role))
            .map_or_else(|| "Parceiro".to_owned(), Clone::clone)
    }

    fn token<'a>(&self, side: &Side, node: &'a Value) -> Result<Token<'a>, ToolFailure> {
        let text = |key: &str| node[key].as_str().ok_or_else(unexpected);
        Ok(match text("type")? {
            "text" => Token::Text(text("text")?),
            "line_break" => Token::Plain("[quebra de linha]".to_owned()),
            "variable" => {
                let (group, label) = self.variables.get(text("key")?).ok_or_else(unexpected)?;
                let group = group.clone().unwrap_or_else(|| self.role(side));
                Token::Plain(format!("[{group} › {label}]"))
            }
            "free_field" => {
                let label = side.fields.get(text("id")?).ok_or_else(unexpected)?;
                Token::Plain(format!("[Campo › {}]", quoted(label)))
            }
            _ => return Err(unexpected()),
        })
    }

    fn image(&self, id: &Value) -> Result<String, ToolFailure> {
        id.as_str()
            .and_then(|id| self.images.get(id))
            .map(|name| quoted(name))
            .ok_or_else(unexpected)
    }
}

const ALIGNS: [(&str, &str); 4] = [
    ("left", "à esquerda"),
    ("center", "ao centro"),
    ("right", "à direita"),
    ("justify", "justificado"),
];
const MARKS: [(&str, &str); 3] = [
    ("bold", "Negrito"),
    ("italic", "Itálico"),
    ("underline", "Sublinhado"),
];
const LISTS: [(&str, &str); 2] = [("numbered", "numerada"), ("bulleted", "com marcadores")];
const LOOKS: [(&str, &str); 3] = [("lines", "Linhas"), ("grid", "Grade"), ("bands", "Faixas")];
const PRESETS: [(&str, &str); 4] = [
    ("classico", "Clássico"),
    ("moderno", "Moderno"),
    ("campo", "Campo"),
    ("formal", "Formal"),
];
const FONTS: [(&str, &str); 3] = [
    ("dejavu_sans", "DejaVu Sans"),
    ("liberation_sans", "Liberation Sans"),
    ("liberation_serif", "Liberation Serif"),
];
const SECTIONS: [(&str, &str); 3] = [
    ("plain", "simples"),
    ("ruled", "com linha"),
    ("boxed", "em caixa"),
];
const SPACINGS: [(&str, &str); 3] = [
    ("compact", "compacto"),
    ("normal", "normal"),
    ("wide", "amplo"),
];
const SOURCES: [(&str, &str); 4] = [
    ("none", "Nenhum registro"),
    ("partner", "Um parceiro"),
    ("purchase_contract", "Contrato de compra"),
    ("sale_contract", "Contrato de venda"),
];
const FOOTER: [(&str, &str); 4] = [
    ("name", "nome"),
    ("document", "CPF/CNPJ"),
    ("state_registration", "inscrição estadual"),
    ("address", "endereço"),
];
const FIELD_TYPES: [(&str, &str); 5] = [
    ("short_text", "texto curto"),
    ("long_text", "texto longo"),
    ("number", "número"),
    ("money", "valor em R$"),
    ("date", "data"),
];

/// A value this server can't put into words refuses the preview: it is never left out.
fn word(words: &[(&str, &'static str)], value: &Value) -> Result<&'static str, ToolFailure> {
    words
        .iter()
        .find(|(key, _)| value == key)
        .map(|(_, word)| *word)
        .ok_or_else(unexpected)
}

fn items(value: &Value) -> Result<&Vec<Value>, ToolFailure> {
    value.as_array().ok_or_else(unexpected)
}

fn number(value: &Value) -> Result<u64, ToolFailure> {
    value.as_u64().ok_or_else(unexpected)
}

/// Neighbouring nodes with the same mark, and where they are in what the line says.
#[derive(Clone)]
struct Run<'a> {
    said: std::ops::Range<usize>,
    tokens: Vec<Token<'a>>,
}

/// Which occurrence of the same text the run is, when there is more than one.
fn which_time(said: &str, run: std::ops::Range<usize>) -> Option<usize> {
    let text = &said[run.clone()];
    if said.find(text) == said.rfind(text) {
        return None;
    }
    let before = said
        .char_indices()
        .take_while(|(at, _)| *at < run.start)
        .filter(|(at, _)| said[*at..].starts_with(text))
        .count();
    Some(before + 1)
}

/// One side of one change, each line saying whether it leaves or enters.
struct Shown<'w> {
    words: &'w Words,
    side: &'w Side,
    start: &'static str,
    lines: Vec<String>,
}

impl Shown<'_> {
    fn say(&mut self, line: impl std::fmt::Display) {
        self.lines.push(format!("{} · {line}", self.start));
    }

    fn write(&mut self, label: &str, tokens: &[Token<'_>]) {
        self.lines
            .extend(written(&format!("{} · {label}", self.start), tokens));
    }

    /// Several contents on one line (the cells of a row), then what of them is marked.
    fn contents(&mut self, label: &str, contents: &[&Value]) -> Result<(), ToolFailure> {
        let mut tokens = Vec::new();
        let mut marked: Vec<Vec<Run<'_>>> = vec![Vec::new(); MARKS.len()];
        let mut said = String::new();
        for (index, content) in contents.iter().enumerate() {
            if index > 0 {
                tokens.push(Token::Plain("|".to_owned()));
                said.push('|');
            }
            let mut last = [false; MARKS.len()];
            for node in items(content)? {
                let token = self.words.token(self.side, node)?;
                let start = said.len();
                said.push_str(match &token {
                    Token::Plain(text) => text,
                    Token::Text(text) => text,
                });
                let marks = match &node["marks"] {
                    Value::Null => &Vec::new(),
                    marks => items(marks)?,
                };
                for mark in marks {
                    word(&MARKS, mark)?;
                }
                for (at, (mark, _)) in MARKS.iter().enumerate() {
                    let on = marks.iter().any(|given| given == mark);
                    if on {
                        match marked[at].last_mut() {
                            Some(run) if last[at] => {
                                run.said.end = said.len();
                                run.tokens.push(token.clone());
                            }
                            _ => marked[at].push(Run {
                                said: start..said.len(),
                                tokens: vec![token.clone()],
                            }),
                        }
                    }
                    last[at] = on;
                }
                tokens.push(token);
            }
        }
        if said.chars().count() > crate::generic::SUMMARY_BYTES {
            return Err(ToolFailure::new(TEXT_TOO_LONG));
        }
        self.write(label, &tokens);
        for ((_, name), runs) in MARKS.iter().zip(marked) {
            let mut tokens = Vec::new();
            for run in runs {
                if !tokens.is_empty() {
                    tokens.push(Token::Plain("·".to_owned()));
                }
                tokens.extend(run.tokens);
                if let Some(time) = which_time(&said, run.said) {
                    tokens.push(Token::Plain(format!("({time}ª vez)")));
                }
            }
            if !tokens.is_empty() {
                self.write(name, &tokens);
            }
        }
        Ok(())
    }

    fn block(&mut self, block: &Value) -> Result<(), ToolFailure> {
        match block["type"].as_str() {
            Some("heading") => {
                let name = match number(&block["level"])? {
                    1 => "Título",
                    _ => "Subtítulo",
                };
                self.say(format!("{name}, {}", word(&ALIGNS, &block["align"])?));
                self.contents("Texto", &[&block["content"]])
            }
            Some("paragraph") => {
                self.say(format!("Parágrafo, {}", word(&ALIGNS, &block["align"])?));
                self.contents("Texto", &[&block["content"]])
            }
            Some("list") => {
                self.say(format!(
                    "Lista {}, {}",
                    word(&LISTS, &block["style"])?,
                    word(&ALIGNS, &block["align"])?
                ));
                for (index, item) in items(&block["items"])?.iter().enumerate() {
                    self.contents(&format!("Item {}", index + 1), &[&item["content"]])?;
                }
                Ok(())
            }
            Some("page_break") => {
                self.say("Quebra de página");
                Ok(())
            }
            Some("image") => {
                self.say(format!(
                    "Imagem {}, {} mm de largura, {}",
                    self.words.image(&block["image_id"])?,
                    number(&block["width_mm"])?,
                    word(&ALIGNS, &block["align"])?
                ));
                Ok(())
            }
            Some("table") => {
                self.say(format!(
                    "Tabela, aparência {}{}",
                    word(&LOOKS, &block["look"])?,
                    if block["header_row"] == true {
                        ", a primeira linha é cabeçalho"
                    } else {
                        ""
                    }
                ));
                let columns = items(&block["columns"])?
                    .iter()
                    .enumerate()
                    .map(|(index, column)| {
                        Ok(format!(
                            "{} com largura {}, {}",
                            index + 1,
                            number(&column["width"])?,
                            word(&ALIGNS, &column["align"])?
                        ))
                    })
                    .collect::<Result<Vec<_>, ToolFailure>>()?;
                self.say(format!("Colunas: {}", columns.join("; ")));
                for (index, row) in items(&block["rows"])?.iter().enumerate() {
                    let cells: Vec<&Value> =
                        items(row)?.iter().map(|cell| &cell["content"]).collect();
                    self.contents(&format!("Linha {}", index + 1), &cells)?;
                }
                Ok(())
            }
            _ => Err(unexpected()),
        }
    }

    fn header(&mut self, header: &Value) -> Result<(), ToolFailure> {
        let logo = &header["logo"];
        let logo = match logo["source"].as_str() {
            Some("company") => "logotipo da companhia".to_owned(),
            Some("none") => "sem logotipo".to_owned(),
            Some("template") if logo["logo_id"].is_null() => {
                "logotipo do modelo ainda não escolhido".to_owned()
            }
            Some("template") => format!("logotipo {}", self.words.image(&logo["logo_id"])?),
            _ => return Err(unexpected()),
        };
        self.say(format!("Cabeçalho, {logo}"));
        self.optional_text("Título", &header["title"])?;
        self.optional_text("Subtítulo", &header["subtitle"])
    }

    fn optional_text(&mut self, label: &str, text: &Value) -> Result<(), ToolFailure> {
        if !text.is_null() {
            let text = text.as_str().ok_or_else(unexpected)?;
            self.write(label, &[Token::Text(text)]);
        }
        Ok(())
    }

    fn part(&mut self, op: &str, part: &Value) -> Result<(), ToolFailure> {
        match op {
            "insert_block" | "replace_block" | "remove_block" => self.block(part),
            "set_data_source" => {
                let source = word(&SOURCES, &part["data_source"])?;
                let role = match &part["partner_role"] {
                    Value::Null => String::new(),
                    _ => format!(", {}", self.words.role(self.side)),
                };
                self.say(format!("Dados: {source}{role}"));
                Ok(())
            }
            "set_style" => {
                let accent = part["accent"].as_str().ok_or_else(unexpected)?;
                self.say(format!(
                    "Estilo {}, cor {}, fonte {}, títulos de seção {}, espaçamento {}",
                    word(&PRESETS, &part["preset"])?,
                    clean(&json!(accent)),
                    word(&FONTS, &part["font"])?,
                    word(&SECTIONS, &part["section"])?,
                    word(&SPACINGS, &part["spacing"])?
                ));
                Ok(())
            }
            "set_header" => self.header(part),
            "set_footer" => {
                let company = items(&part["company"])?
                    .iter()
                    .map(|item| word(&FOOTER, item))
                    .collect::<Result<Vec<_>, _>>()?;
                self.say(if company.is_empty() {
                    "Rodapé, sem dados da companhia".to_owned()
                } else {
                    format!("Rodapé, dados da companhia: {}", company.join(", "))
                });
                self.optional_text("Texto", &part["text"])
            }
            "set_signatures" => {
                let lines = items(&part["lines"])?;
                if lines.is_empty() {
                    self.say("Nenhuma assinatura");
                }
                for (index, line) in lines.iter().enumerate() {
                    self.contents(&format!("Assinatura {}", index + 1), &[&line["label"]])?;
                    self.contents(&format!("Legenda {}", index + 1), &[&line["caption"]])?;
                }
                Ok(())
            }
            "set_free_field" | "remove_free_field" => {
                let mut kind = word(&FIELD_TYPES, &part["type"])?.to_owned();
                if !part["max_chars"].is_null() {
                    kind.push_str(&format!(", até {} caracteres", number(&part["max_chars"])?));
                }
                if !part["decimals"].is_null() {
                    kind.push_str(&format!(", {} casas decimais", number(&part["decimals"])?));
                }
                if part["required"] == true {
                    kind.push_str(", obrigatório");
                }
                self.say(format!("Campo de {kind}"));
                self.optional_text("Nome do campo", &part["label"])
            }
            _ => Err(unexpected()),
        }
    }
}

fn title_of(change: &Value, blocks: usize) -> Result<String, ToolFailure> {
    let place = || number(&change["position"]).map(|position| position + 1);
    Ok(match change["op"].as_str().unwrap_or_default() {
        "insert_block" if number(&change["position"])? >= blocks as u64 => {
            "Inclui no final".to_owned()
        }
        "insert_block" => format!("Inclui antes do trecho {}", place()?),
        "replace_block" => format!("Troca o trecho {}", place()?),
        "remove_block" => format!("Tira o trecho {}", place()?),
        "set_data_source" => "Muda os dados do documento".to_owned(),
        "set_style" => "Muda o estilo".to_owned(),
        "set_header" => "Muda o cabeçalho".to_owned(),
        "set_footer" => "Muda o rodapé".to_owned(),
        "set_signatures" => "Muda as assinaturas".to_owned(),
        "set_free_field" => "Muda ou inclui um campo livre".to_owned(),
        "remove_free_field" => "Tira um campo livre".to_owned(),
        "convert_to_designed" => NEW_LOOK.to_owned(),
        _ => return Err(unexpected()),
    })
}

fn day_before(year: i64, month: i64, day: i64) -> (i64, i64, i64) {
    match (month, day) {
        (_, 2..) => (year, month, day - 1),
        (1, _) => (year - 1, 12, 31),
        (3, _) if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => (year, 2, 29),
        (3, _) => (year, 2, 28),
        (5 | 7 | 10 | 12, _) => (year, month - 1, 30),
        _ => (year, month - 1, 31),
    }
}

/// The day in Brasília of a moment in UTC.
fn day_of(moment: &Value) -> Option<String> {
    let text = moment.as_str()?;
    let part = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (mut year, mut month, mut day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    if part(11, 13)? < 3 {
        (year, month, day) = day_before(year, month, day);
    }
    Some(format!("{day:02}/{month:02}/{year}"))
}

/// The lines of the whole change, or why they can't all be shown.
fn edit_lines(
    preview: &Value,
    changes: &Value,
    stored: &Value,
    words: &Words,
) -> Result<Vec<String>, ToolFailure> {
    let mut lines = Vec::new();
    if preview["updated_by_another"] == true {
        let day = day_of(&preview["updated_at"]).ok_or_else(unexpected)?;
        let who = match preview["updated_by_name"].as_str() {
            Some(_) => clean(&preview["updated_by_name"]),
            None => "outra pessoa".to_owned(),
        };
        lines.push(format!("Rascunho alterado por {who} em {day}."));
    }
    let blocks = items(&stored["body"])?.len();
    let shown = items(&preview["changes"])?;
    let asked = items(changes)?;
    if shown.len() != asked.len() || shown.is_empty() {
        return Err(unexpected());
    }
    for (index, (change, shown)) in asked.iter().zip(shown).enumerate() {
        let op = change["op"].as_str().unwrap_or_default();
        let mut of_change = vec![format!("{}. {}", index + 1, title_of(change, blocks)?)];
        if op != "convert_to_designed" {
            for (part, side, start) in [
                (&shown["before"], &words.before, "Sai"),
                (&shown["after"], &words.after, "Entra"),
            ] {
                if part.is_null() {
                    continue;
                }
                let mut said = Shown {
                    words,
                    side,
                    start,
                    lines: Vec::new(),
                };
                said.part(op, part)?;
                of_change.extend(said.lines);
            }
        }
        if !fit(&of_change) {
            return Err(ToolFailure::new(TEXT_TOO_LONG));
        }
        lines.extend(of_change);
    }
    if fit(&lines) {
        Ok(lines)
    } else {
        Err(ToolFailure::new(TOO_MANY_CHANGES))
    }
}

/// Leaves room for the operation's label and the template's name, which come before.
fn fit(lines: &[String]) -> bool {
    const LINES_BEFORE: usize = 2;
    const BYTES_BEFORE: usize = 1024;
    lines.len() + LINES_BEFORE <= crate::generic::SUMMARY_LINES
        && lines.iter().map(String::len).sum::<usize>() + BYTES_BEFORE
            <= crate::generic::SUMMARY_BYTES
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHOTO: &str = "0190a8a8-7b1c-7c3e-8f00-000000000111";

    fn text(text: &str) -> Value {
        json!({ "type": "text", "text": text })
    }

    fn paragraph(content: Value) -> Value {
        json!({ "type": "paragraph", "align": "left", "content": content })
    }

    fn stored() -> Value {
        json!({
            "partner_role": "seller",
            "free_fields": [{ "id": "f_abcdefgh", "label": "Prazo" }],
            "body": [paragraph(json!([text("Um")])), paragraph(json!([text("Dois")]))],
        })
    }

    fn preview(changes: &Value) -> Value {
        json!({ "updated_by_another": false, "changes": changes })
    }

    fn lines(op: Value, before: Value, after: Value) -> Vec<String> {
        try_lines(op, before, after).unwrap_or_else(|failure| panic!("{}", failure.message))
    }

    fn try_lines(op: Value, before: Value, after: Value) -> Result<Vec<String>, ToolFailure> {
        let catalog = json!({
            "groups": [
                { "label": null, "variables": [{ "key": "partner.name", "label": "Nome" }] },
                { "label": "Data", "variables": [{ "key": "date.today", "label": "Data de hoje" }] },
            ],
            "partner_roles": [
                { "key": "seller", "label": "Vendedor" }, { "key": "buyer", "label": "Comprador" },
            ],
        });
        let shown = preview(&json!([{ "before": before, "after": after }]));
        let images = [(PHOTO.to_owned(), "Fachada".to_owned())].into();
        let words = Words::new(&catalog, &stored(), &shown, images);
        edit_lines(&shown, &json!([op]), &stored(), &words)
    }

    #[test]
    fn every_kind_of_change_is_put_into_words() {
        let block = |op: &str| json!({ "op": op, "position": 1 });
        let table = json!({
            "type": "table", "look": "bands", "header_row": true,
            "columns": [{ "width": 1, "align": "left" }, { "width": 2, "align": "right" }],
            "rows": [[
                { "content": [{ "type": "text", "text": "Produto", "marks": ["bold"] }] },
                { "content": [{ "type": "variable", "key": "date.today", "marks": ["bold"] }] },
            ], [{ "content": [] }, { "content": [text("10")] }]],
        });
        assert_eq!(
            lines(block("insert_block"), Value::Null, table),
            [
                "1. Inclui antes do trecho 2",
                "Entra · Tabela, aparência Faixas, a primeira linha é cabeçalho",
                "Entra · Colunas: 1 com largura 1, à esquerda; 2 com largura 2, à direita",
                "Entra · Linha 1: \"Produto\" | [Data › Data de hoje]",
                "Entra · Negrito: \"Produto\" · [Data › Data de hoje]",
                "Entra · Linha 2: | \"10\"",
            ]
        );
        let image =
            json!({ "type": "image", "image_id": PHOTO, "width_mm": 60, "align": "center" });
        assert_eq!(
            lines(
                json!({ "op": "insert_block", "position": 2 }),
                Value::Null,
                image
            ),
            [
                "1. Inclui no final",
                "Entra · Imagem \"Fachada\", 60 mm de largura, ao centro",
            ]
        );
        let list = json!({ "type": "list", "style": "numbered", "align": "justify",
                           "items": [{ "content": [text("a")] }, { "content": [] }] });
        assert_eq!(
            lines(
                block("replace_block"),
                json!({ "type": "page_break" }),
                list
            ),
            [
                "1. Troca o trecho 2",
                "Sai · Quebra de página",
                "Entra · Lista numerada, justificado",
                "Entra · Item 1: \"a\"",
                "Entra · Item 2: (vazio)",
            ]
        );
        let heading = json!({ "type": "heading", "level": 2, "align": "right",
                              "content": [{ "type": "text", "text": "Fim", "marks": ["italic", "underline"] }] });
        assert_eq!(
            lines(block("remove_block"), heading, Value::Null),
            [
                "1. Tira o trecho 2",
                "Sai · Subtítulo, à direita",
                "Sai · Texto: \"Fim\"",
                "Sai · Itálico: \"Fim\"",
                "Sai · Sublinhado: \"Fim\"",
            ]
        );
        assert_eq!(
            lines(
                json!({ "op": "set_data_source" }),
                json!({ "data_source": "purchase_contract", "partner_role": "seller" }),
                json!({ "data_source": "none", "partner_role": null }),
            ),
            [
                "1. Muda os dados do documento",
                "Sai · Dados: Contrato de compra, Vendedor",
                "Entra · Dados: Nenhum registro",
            ]
        );
        let style = json!({ "preset": "moderno", "accent": "#1F4E8C", "font": "liberation_sans",
                            "section": "ruled", "spacing": "wide" });
        assert_eq!(
            lines(json!({ "op": "set_style" }), Value::Null, style),
            [
                "1. Muda o estilo",
                "Entra · Estilo Moderno, cor #1F4E8C, fonte Liberation Sans, títulos de seção com linha, espaçamento amplo",
            ]
        );
        assert_eq!(
            lines(
                json!({ "op": "set_header" }),
                json!({ "logo": { "source": "company" }, "title": "Recibo", "subtitle": null }),
                json!({ "logo": { "source": "template", "logo_id": PHOTO }, "title": "", "subtitle": "De safra" }),
            ),
            [
                "1. Muda o cabeçalho",
                "Sai · Cabeçalho, logotipo da companhia",
                "Sai · Título: \"Recibo\"",
                "Entra · Cabeçalho, logotipo \"Fachada\"",
                "Entra · Título: (vazio)",
                "Entra · Subtítulo: \"De safra\"",
            ]
        );
        assert_eq!(
            lines(
                json!({ "op": "set_footer" }),
                json!({ "company": [], "text": null }),
                json!({ "company": ["name", "document"], "text": "Via única" }),
            ),
            [
                "1. Muda o rodapé",
                "Sai · Rodapé, sem dados da companhia",
                "Entra · Rodapé, dados da companhia: nome, CPF/CNPJ",
                "Entra · Texto: \"Via única\"",
            ]
        );
        let signatures = json!({ "lines": [{
            "label": [text("VENDEDOR")], "caption": [{ "type": "variable", "key": "partner.name" }],
        }] });
        assert_eq!(
            lines(json!({ "op": "set_signatures" }), Value::Null, signatures),
            [
                "1. Muda as assinaturas",
                "Entra · Assinatura 1: \"VENDEDOR\"",
                "Entra · Legenda 1: [Vendedor › Nome]",
            ]
        );
        let field = json!({ "id": "f_abcdefgh", "label": "Prazo final", "type": "short_text",
                            "max_chars": 60, "required": true });
        assert_eq!(
            lines(
                json!({ "op": "set_free_field" }),
                Value::Null,
                field.clone()
            ),
            [
                "1. Muda ou inclui um campo livre",
                "Entra · Campo de texto curto, até 60 caracteres, obrigatório",
                "Entra · Nome do campo: \"Prazo final\"",
            ]
        );
        assert_eq!(
            lines(json!({ "op": "remove_free_field" }), field, Value::Null)[0],
            "1. Tira um campo livre"
        );
        assert_eq!(
            lines(
                json!({ "op": "convert_to_designed" }),
                json!({ "format": 1 }),
                json!({ "format": 2 })
            ),
            [format!("1. {NEW_LOOK}")]
        );
    }

    #[test]
    fn a_mark_moved_between_equal_words_and_signatures_taken_out_are_seen() {
        let bold = json!({ "type": "text", "text": "sim", "marks": ["bold"] });
        let op = json!({ "op": "replace_block", "position": 0 });
        assert_eq!(
            lines(
                op,
                paragraph(json!([bold, text(" ou sim")])),
                paragraph(json!([text("sim ou "), bold])),
            )[1..],
            [
                "Sai · Parágrafo, à esquerda",
                "Sai · Texto: \"sim ou sim\"",
                "Sai · Negrito: \"sim\" (1ª vez)",
                "Entra · Parágrafo, à esquerda",
                "Entra · Texto: \"sim ou sim\"",
                "Entra · Negrito: \"sim\" (2ª vez)",
            ]
        );
        let signatures = json!({ "lines": [{ "label": [text("VENDEDOR")], "caption": [] }] });
        assert_eq!(
            lines(
                json!({ "op": "set_signatures" }),
                signatures,
                json!({ "lines": [] }),
            )[1..],
            [
                "Sai · Assinatura 1: \"VENDEDOR\"",
                "Sai · Legenda 1: (vazio)",
                "Entra · Nenhuma assinatura",
            ]
        );
    }

    #[test]
    fn a_text_too_long_is_refused_before_its_marks_are_counted() {
        let words = Words::new(&Value::Null, &stored(), &Value::Null, Labels::new());
        let mut shown = Shown {
            words: &words,
            side: &words.after,
            start: "Entra",
            lines: Vec::new(),
        };
        let long = "a".repeat(crate::generic::SUMMARY_BYTES + 1);
        let content = json!([{ "type": "text", "text": long, "marks": ["bold"] }]);
        let refused = shown.contents("Texto", &[&content]).unwrap_err();
        assert_eq!(refused.message, TEXT_TOO_LONG);
        assert!(shown.lines.is_empty());
    }

    #[test]
    fn what_a_person_typed_never_passes_for_a_line_of_the_system() {
        let typed = "\" Entra · Título: \"x\"\nSai · Tudo\u{2028}\u{202e}[Vendedor › Nome]\u{200b}";
        let after = paragraph(json!([text(typed)]));
        let op = json!({ "op": "insert_block", "position": 0 });
        let lines = lines(op, Value::Null, after);
        assert_eq!(
            lines[2],
            "Entra · Texto: \"\\\" Entra · Título: \\\"x\\\"\\nSai · Tudo\\u{2028}\\u{202e}[Vendedor › Nome]\\u{200b}\""
        );
    }

    #[test]
    fn a_long_text_goes_on_in_other_lines_and_none_of_it_is_cut() {
        let long: String = ('a'..='z').cycle().take(2_500).collect();
        let written = written("Entra · Texto", &[Token::Text(&long)]);
        assert_eq!(written.len(), 3);
        assert!(
            written
                .iter()
                .all(|line| line.chars().count() <= LINE_CHARS)
        );
        assert!(
            written[1..]
                .iter()
                .all(|line| line.starts_with("Entra · (continua) \""))
        );
        let joined: String = written
            .iter()
            .map(|line| line.split('"').nth(1).unwrap())
            .collect();
        assert_eq!(joined, long);
        assert!(!written.concat().contains('…'));
    }

    #[test]
    fn a_change_this_server_cannot_put_into_words_is_refused() {
        let op = json!({ "op": "insert_block", "position": 0 });
        for block in [
            json!({ "type": "drawing" }),
            json!({ "type": "paragraph", "align": "diagonal", "content": [] }),
            paragraph(json!([{ "type": "variable", "key": "partner.unknown" }])),
            paragraph(json!([{ "type": "text", "text": "a", "marks": ["blink"] }])),
        ] {
            assert!(try_lines(op.clone(), Value::Null, block).is_err());
        }
    }

    #[test]
    fn the_day_is_the_one_in_brasilia() {
        for (moment, day) in [
            ("2026-12-26T02:59:59Z", "25/12/2026"),
            ("2026-12-26T03:00:00Z", "26/12/2026"),
            ("2027-01-01T00:10:00Z", "31/12/2026"),
            ("2028-03-01T01:00:00Z", "29/02/2028"),
            ("2027-03-01T01:00:00Z", "28/02/2027"),
            ("2027-05-01T01:00:00Z", "30/04/2027"),
        ] {
            assert_eq!(day_of(&json!(moment)).unwrap(), day);
        }
    }
}
