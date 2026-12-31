use std::collections::{HashMap, HashSet};
use std::ops::Range;

use serde_json::{Map, Value, json};
use uuid::Uuid;

pub const UNAVAILABLE: &str = "Este registro não está disponível para o assistente.";
pub const EMPLOYEE_DATA: &str = "Dados de funcionários, ponto e folha de pagamento ficam fora do assistente: ele não lê nem altera. Use as telas do sistema.";
/// What the assistant reads over an employee's full name, CPF or CNPJ inside a text, and over the
/// helper of a dryer's shift (AC-8c).
pub const MARK: &str = "[funcionário]";
pub const MARKED: &str = "O texto tem \"[funcionário]\", que fica no lugar de um dado que o assistente não lê. Para manter o texto original, altere este campo pela tela do sistema.";
/// A one-word name is an ordinary word too, so a text keeps it.
const MASKED_WORDS: usize = 2;
const DOCUMENT_DIGITS: [usize; 2] = [11, 14];
/// Bank statements write a CPF with 14 digits.
const CPF_PADDING: &str = "000";
const MAX_SEPARATOR: usize = 3;
/// The fields that name the partner of their sibling `*_id`.
pub(crate) const PARTNER_NAMES: [&str; 13] = [
    "partner_name",
    "owner_name",
    "producer_name",
    "buyer_name",
    "seller_name",
    "customer_name",
    "supplier_name",
    "carrier_name",
    "broker_name",
    "counterparty_name",
    "payee_name",
    "contract_partner_name",
    "recipient_name",
];
/// The query fields that search texts, and in each list that has one, the answered fields it looks
/// into, at any depth; an empty name is the item itself.
/// `printable_forms_issued_form_list` isn't open to the assistant; its line is reviewed before
/// it opens.
const SEARCHES: [&str; 2] = ["q", "search"];
const SEARCHED: [(&str, &[&str]); 25] = [
    ("drying_dryer_list", &["name"]),
    ("drying_silo_list", &["name"]),
    ("farming_field_list", &["name"]),
    ("farming_machine_list", &["identification", "name"]),
    ("farming_property_list", &["name"]),
    ("finance_contract_advance_linkable", &["description"]),
    ("finance_document_list", &["description", "original_name"]),
    ("finance_payable_list", &["card_name", "description"]),
    ("finance_title_list", &["description"]),
    ("inventory_product_list", &["name"]),
    ("party_member_list_names", &["name"]),
    (
        "party_partner_list",
        &["name", "document", "matched_document", "phone", "phones"],
    ),
    (
        "printable_forms_issued_form_list",
        &["number", "number_text", "record_label"],
    ),
    (
        "printable_forms_template_contract_list",
        &["number", "partner_name"],
    ),
    ("printable_forms_template_list", &["name"]),
    ("procurement_purchase_request_list", &["item", "number"]),
    ("procurement_purchase_request_person_names", &[""]),
    ("procurement_quote_store_names", &[""]),
    ("tasks_sector_list", &["name"]),
    ("tasks_task_list", &["number", "title"]),
    ("tasks_task_people", &["name"]),
    ("weighing_discount_alias_list", &["external_id", "name"]),
    ("weighing_participant_alias_list", &["external_id", "name"]),
    ("weighing_product_alias_list", &["external_id", "name"]),
    (
        "weighing_ticket_list",
        &[
            "external_id",
            "name",
            "number",
            "partner_name",
            "product_name",
            "scale_code",
            "source_document",
            "tractor_plate",
            "trailer_plates",
        ],
    ),
];
const RUNNING_BALANCE: &str = "balance_after";
const EMPLOYEE_OPERATIONS: [&str; 4] = [
    "staff_",
    "payroll_",
    "finance_employee_payment_",
    "finance_repeating_salary_lines_",
];
const WITHOUT_EMPLOYEE_DATA: [&str; 2] =
    ["payroll_charge_profile_list", "payroll_cost_center_list"];
const EMPLOYEE_ACTIONS: [&str; 3] = ["staff.", "payroll.", "finance.employee_payment."];
const EMPLOYEE_ROUTES: [&str; 7] = [
    "/absences",
    "/employees",
    "/employee-payments",
    "/payroll",
    "/repeating-salary-lines",
    "/time-punches",
    "/time-sheets",
];
const BLOCKED: &str = "A resposta foi bloqueada por conter um dado sigiloso.";

/// Employees' data, the time clock and the payroll stay out of the assistant in every scope
/// (AC-8c), whatever `assistant-operations.txt` says. The company's charge profiles and cost
/// centers name no employee.
pub fn is_employee_operation(operation_id: &str) -> bool {
    EMPLOYEE_OPERATIONS
        .iter()
        .any(|prefix| operation_id.starts_with(prefix))
        && !WITHOUT_EMPLOYEE_DATA.contains(&operation_id)
}

#[derive(Debug, Default)]
pub struct Employees {
    ids: HashSet<String>,
    /// Names as words, by their first one: an employee's (`true`), or one that another partner
    /// has too (`false`).
    names: HashMap<String, HashSet<(Vec<String>, bool)>>,
    documents: HashSet<String>,
    payroll: HashSet<Uuid>,
    payroll_titles: bool,
    payroll_categories: HashSet<Uuid>,
}

/// A combining accent or an invisible format character: part of the word it follows, and left
/// out of the comparison.
fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{300}'..='\u{36f}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}'
            | '\u{e0100}'..='\u{e01ef}'
    )
}

fn folded(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| !is_invisible(*c))
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// The words of a text, with case and accents folded, each with its place in it.
fn words(text: &str) -> Vec<(Range<usize>, String)> {
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut open = false;
    for (start, c) in text.char_indices() {
        let end = start + c.len_utf8();
        if open && (c.is_alphanumeric() || is_invisible(c)) {
            if let Some(word) = found.last_mut() {
                word.end = end;
            }
        } else {
            open = c.is_alphanumeric();
            if open {
                found.push(start..end);
            }
        }
    }
    found
        .into_iter()
        .map(|place| {
            let word = folded(&text[place.clone()]);
            (place, word)
        })
        .collect()
}

fn as_words(name: &str) -> Vec<String> {
    words(name).into_iter().map(|(_, word)| word).collect()
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

fn canonical(id: &str) -> String {
    Uuid::parse_str(id).map_or_else(|_| id.to_owned(), |id| id.to_string())
}

impl Employees {
    pub fn add(&mut self, employees: &[Value]) {
        for employee in employees {
            self.insert(employee);
        }
    }

    /// The company's payroll titles, the input purchases that generated them and their
    /// settlements (`payroll_record_ids`), whether a title is among them
    /// (`has_payroll_titles`), and its payroll categories (`payroll_category_ids`), as
    /// `GET /assistant/employees` gives them.
    pub fn set_payroll(&mut self, records: HashSet<Uuid>, titles: bool, categories: HashSet<Uuid>) {
        self.payroll = records;
        self.payroll_titles = titles;
        self.payroll_categories = categories;
    }

    fn is_payroll(&self, id: &str) -> bool {
        Uuid::parse_str(id).is_ok_and(|id| self.payroll.contains(&id))
    }

    /// The names of the company's other partners that hold an employee's, as
    /// `GET /assistant/employees` gives them: a homonym is never hidden.
    pub fn add_namesakes(&mut self, names: &[Value]) {
        for name in names.iter().filter_map(Value::as_str) {
            self.know(name, false);
        }
    }

    fn know(&mut self, name: &str, employee: bool) {
        let name = as_words(name);
        if let Some(first) = name.first().cloned() {
            self.names
                .entry(first)
                .or_default()
                .insert((name, employee));
        }
    }

    /// Whether any text at any depth of `value` holds the id of a payroll title or of one of
    /// its settlements, alone or among other words (AC-8c).
    pub fn names_payroll(&self, value: &Value) -> bool {
        match value {
            Value::Object(fields) => fields.values().any(|value| self.names_payroll(value)),
            Value::Array(items) => items.iter().any(|item| self.names_payroll(item)),
            Value::String(text) => {
                self.is_payroll(text)
                    || text
                        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                        .any(|word| self.is_payroll(word))
            }
            _ => false,
        }
    }

    /// A document with at least one link to a payroll title or settlement, or to a payment of a
    /// card's bill with the payroll in it, whatever else it is linked to, or whose links are not
    /// all readable: missing, none of either kind, without a title, or without the id of the link
    /// to a bill's payment. Only an answer without `card_bill_payments` at all has none of these.
    pub fn withholds_document(&self, value: &Value) -> bool {
        let links = readable(&value["links"], "title_id");
        let payments = value
            .get("card_bill_payments")
            .map_or(Some(0), |payments| readable(payments, "id"));
        is_document(value)
            && (!matches!((links, payments), (Some(links), Some(payments)) if links + payments > 0)
                || self.names_payroll(&value["links"])
                || self.names_payroll(&value["card_bill_payments"]))
    }

    /// Leaves out the documents withheld, and the items of the others' `warnings.duplicates`
    /// that name a payroll title or settlement.
    fn drop_payroll_documents(&self, value: &mut Value) {
        match value {
            Value::Array(items) => {
                items.retain(|item| !self.withholds_document(item));
                items
                    .iter_mut()
                    .for_each(|item| self.drop_payroll_documents(item));
            }
            Value::Object(fields) => {
                fields.retain(|_, field| !self.withholds_document(field));
                if let Some(duplicates) = fields
                    .get_mut("warnings")
                    .and_then(|warnings| warnings.get_mut("duplicates"))
                    .and_then(Value::as_array_mut)
                {
                    duplicates.retain(|item| !self.names_payroll(&item["targets"]));
                }
                fields
                    .values_mut()
                    .for_each(|field| self.drop_payroll_documents(field));
            }
            _ => {}
        }
    }

    /// Drops, at any depth, every array item that names a payroll title or one of its
    /// settlements (a planting's expenses, a list's records), after pruning its own arrays.
    fn drop_payroll(&self, value: &mut Value) {
        match value {
            Value::Array(items) => {
                items.iter_mut().for_each(|item| self.drop_payroll(item));
                items.retain(|item| !self.names_payroll(item));
            }
            Value::Object(fields) => fields
                .values_mut()
                .for_each(|field| self.drop_payroll(field)),
            _ => {}
        }
    }

    /// A write that touches the payroll (AC-8c): one naming a payroll title or settlement in
    /// its path or body, one that sets a category's `is_payroll`, or a title, an
    /// input purchase, a transaction or a drying cost item in a payroll category.
    pub fn payroll_write(&self, path: &str, path_args: &Map<String, Value>, body: &Value) -> bool {
        let collection = path.trim_start_matches('/').split('/').next();
        let mut places = body["items"].as_array().into_iter().flatten().chain([body]);
        (collection == Some("categories") && body.get("is_payroll").is_some())
            || (matches!(
                collection,
                Some("titles" | "input-purchases" | "transactions" | "drying")
            ) && places.any(|place| self.in_payroll_category(place)))
            || path_args.values().any(|value| self.names_payroll(value))
            || self.names_payroll(body)
    }

    fn in_payroll_category(&self, place: &Value) -> bool {
        place["category_id"]
            .as_str()
            .and_then(|id| Uuid::parse_str(id).ok())
            .is_some_and(|id| self.payroll_categories.contains(&id))
    }

    fn insert(&mut self, partner: &Value) {
        if let Some(id) = partner["id"].as_str() {
            self.ids.insert(canonical(id));
        }
        if let Some(name) = partner["name"].as_str() {
            self.know(name, true);
        }
        self.documents.extend(
            partner["document"]
                .as_str()
                .map(digits)
                .filter(|document| !document.is_empty()),
        );
    }

    pub fn mentioned_in(&self, args: &Map<String, Value>) -> bool {
        args.values().any(|value| match value {
            Value::Array(items) => items.iter().any(|item| self.mentions(item)),
            value => self.mentions(value),
        })
    }

    fn mentions(&self, value: &Value) -> bool {
        let text = match value {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            _ => return false,
        };
        self.is_id(&text)
            || !self.found_in(&text, 1).is_empty()
            || self.documents.contains(&digits(&text))
    }

    /// The places of a text that hold an employee's name of at least `shortest` words, as whole
    /// words, or CPF or CNPJ, with or without punctuation; in order of start.
    fn found_in(&self, text: &str, shortest: usize) -> Vec<Range<usize>> {
        let mut found = self.names_in(text, shortest);
        for length in DOCUMENT_DIGITS {
            found.extend(self.documents_in(text, length));
        }
        found.sort_by_key(|place| place.start);
        found
    }

    /// At each word the longest known name counts, and one that another partner also has is the
    /// partner's.
    fn names_in(&self, text: &str, shortest: usize) -> Vec<Range<usize>> {
        if self.names.is_empty() {
            return Vec::new();
        }
        let words = words(text);
        let mut found = Vec::new();
        let mut at = 0;
        while let Some((place, word)) = words.get(at) {
            let longest = self
                .names
                .get(word)
                .into_iter()
                .flatten()
                .filter(|(name, _)| {
                    words
                        .get(at..at + name.len())
                        .is_some_and(|window| window.iter().map(|(_, word)| word).eq(name))
                })
                .max_by_key(|(name, employee)| (name.len(), !employee));
            let count = longest.map_or(1, |(name, _)| name.len());
            if count >= shortest && longest.is_some_and(|(_, employee)| *employee) {
                found.push(place.start..words[at + count - 1].0.end);
            }
            at += count;
        }
        found
    }

    fn documents_in(&self, text: &str, length: usize) -> Vec<Range<usize>> {
        if self.documents.is_empty() {
            return Vec::new();
        }
        let places: Vec<(usize, char)> = text
            .char_indices()
            .filter(|(_, c)| c.is_ascii_digit())
            .collect();
        places
            .windows(length)
            .enumerate()
            .filter(|(at, window)| {
                let (first, last) = (window[0].0, window[length - 1].0);
                let joined = at
                    .checked_sub(1)
                    .is_some_and(|at| places[at].0 + 1 == first)
                    || places
                        .get(at + length)
                        .is_some_and(|(next, _)| last + 1 == *next);
                !joined
                    && self.is_document(&window.iter().map(|(_, digit)| digit).collect::<String>())
                    && window.windows(2).all(|pair| {
                        let between = &text[pair[0].0 + 1..pair[1].0];
                        between.chars().count() <= MAX_SEPARATOR
                            && !between.chars().any(char::is_alphanumeric)
                    })
            })
            .map(|(_, window)| window[0].0..window[length - 1].0 + 1)
            .collect()
    }

    fn is_document(&self, digits: &str) -> bool {
        self.documents.contains(digits)
            || digits
                .strip_prefix(CPF_PADDING)
                .is_some_and(|cpf| self.documents.contains(cpf))
    }

    /// `text` with `MARK` over what identifies an employee.
    pub fn masked(&self, text: &str) -> String {
        let mut masked = String::with_capacity(text.len());
        let mut shown_to = 0;
        for place in self.found_in(text, MASKED_WORDS) {
            if place.start >= shown_to {
                masked.push_str(&text[shown_to..place.start]);
                masked.push_str(MARK);
            }
            shown_to = shown_to.max(place.end);
        }
        masked.push_str(&text[shown_to..]);
        masked
    }

    /// Masks every text of `value`, at any depth, but the name of a partner who is no employee
    /// (`names_another`).
    pub fn mask(&self, value: &mut Value) {
        match value {
            Value::Object(fields) => {
                let kept: Vec<String> = fields
                    .keys()
                    .filter(|key| self.names_another(fields, key))
                    .cloned()
                    .collect();
                fields
                    .iter_mut()
                    .filter(|(key, _)| !kept.contains(key))
                    .for_each(|(_, field)| self.mask(field));
            }
            Value::Array(items) => items.iter_mut().for_each(|item| self.mask(item)),
            Value::String(text) => *text = self.masked(text),
            _ => {}
        }
    }

    /// The names and documents, but what the assistant typed: it is no news to it, and a preview
    /// shows it as it will be saved.
    pub fn without_typed<'a>(&self, typed: impl IntoIterator<Item = &'a Value>) -> Self {
        let mut unknown = Self {
            ids: self.ids.clone(),
            names: self.names.clone(),
            documents: self.documents.clone(),
            ..Self::default()
        };
        typed
            .into_iter()
            .for_each(|typed| unknown.forget_typed(typed));
        unknown
    }

    fn forget_typed(&mut self, typed: &Value) {
        match typed {
            Value::Object(fields) => fields.values().for_each(|field| self.forget_typed(field)),
            Value::Array(items) => items.iter().for_each(|item| self.forget_typed(item)),
            Value::String(text) => {
                for place in self.found_in(text, MASKED_WORDS) {
                    let found = &text[place];
                    self.know(found, false);
                    self.documents
                        .retain(|document| !digits(found).ends_with(document));
                }
            }
            _ => {}
        }
    }

    /// The fields of `record` the employee filter removes for their own value.
    pub fn removed_fields(&self, record: &Value) -> Vec<String> {
        record
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(key, value)| self.hides(key, value))
            .map(|(key, _)| key.clone())
            .collect()
    }

    /// Whether `key` holds the whole name of a partner whose id is beside it and is no
    /// employee's: one of `PARTNER_NAMES`, or the `name` of a partner record or of an item with
    /// `partner_id` and neither `partner_name` nor `external_id`. A name equal to an employee's
    /// is never one.
    fn names_another(&self, fields: &Map<String, Value>, key: &str) -> bool {
        let id = match key {
            "name" if fields.contains_key("partner_id") => fields.get("partner_id").filter(|_| {
                !["partner_name", "external_id"]
                    .iter()
                    .any(|key| fields.contains_key(*key))
            }),
            "name" if fields.get("types").is_some_and(Value::is_array) => fields.get("id"),
            key if PARTNER_NAMES.contains(&key) => key
                .strip_suffix("name")
                .and_then(|prefix| fields.get(&format!("{prefix}id"))),
            _ => None,
        };
        id.and_then(Value::as_str).is_some_and(|id| !self.is_id(id))
            && !fields[key].as_str().is_some_and(|name| self.is_named(name))
    }

    fn is_id(&self, text: &str) -> bool {
        self.ids.contains(&canonical(text))
    }

    /// Whether `text` is an employee partner's id, in any UUID spelling.
    pub fn has_id(&self, text: &str) -> bool {
        self.is_id(text)
    }

    /// Whether any text at any depth of `value` holds an employee's id, alone or among other
    /// words (a preview line).
    pub fn referenced_in(&self, value: &Value) -> bool {
        match value {
            Value::Object(fields) => fields.values().any(|value| self.referenced_in(value)),
            Value::Array(items) => items.iter().any(|item| self.referenced_in(item)),
            Value::String(text) => {
                self.is_id(text)
                    || text
                        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                        .any(|word| !word.is_empty() && self.is_id(word))
            }
            _ => false,
        }
    }

    /// Whether any value at any depth has an employee's name, CPF, CNPJ or id.
    pub fn named_in(&self, value: &Value) -> bool {
        match value {
            Value::Object(fields) => fields.values().any(|value| self.named_in(value)),
            Value::Array(items) => items.iter().any(|item| self.named_in(item)),
            value => self.mentions(value) || self.referenced_in(value),
        }
    }

    fn is_one(&self, value: &Value) -> bool {
        value["id"].as_str().is_some_and(|id| self.is_id(id))
    }

    fn names_only_one(&self, value: &Value) -> bool {
        let Some(fields) = value.as_object() else {
            return false;
        };
        value["partner_id"]
            .as_str()
            .is_some_and(|id| self.is_id(id))
            && fields.keys().all(|key| {
                key.starts_with("partner_")
                    || matches!(key.as_str(), "name" | "document" | "principal")
            })
    }

    fn is_named(&self, text: &str) -> bool {
        let name = as_words(text);
        let Some(known) = name.first().and_then(|first| self.names.get(first)) else {
            return false;
        };
        known.contains(&(name.clone(), true)) && !known.contains(&(name, false))
    }

    fn hides(&self, key: &str, value: &Value) -> bool {
        let Some(text) = value.as_str() else {
            return self.is_one(value);
        };
        self.is_id(text)
            || ((key.ends_with("name") || key.ends_with("_by")) && self.is_named(text))
            || ((key == "document" || key.ends_with("_document"))
                && self.documents.contains(&digits(text)))
    }

    fn redact(&self, value: &mut Value) {
        match value {
            Value::Object(fields) => {
                let hidden: Vec<String> = fields
                    .iter()
                    .filter(|(key, value)| self.hides(key, value))
                    .map(|(key, _)| key.clone())
                    .collect();
                for key in hidden {
                    fields.remove(&key);
                    if let Some(prefix) = key.strip_suffix("_id") {
                        let prefix = format!("{prefix}_");
                        fields.retain(|key, _| !key.starts_with(&prefix));
                    }
                }
                fields.values_mut().for_each(|value| self.redact(value));
            }
            Value::Array(items) => {
                items.retain(|item| {
                    !self.is_one(item)
                        && !self.names_only_one(item)
                        && !item
                            .as_str()
                            .is_some_and(|text| self.is_id(text) || self.is_named(text))
                });
                items.iter_mut().for_each(|item| self.redact(item));
            }
            _ => {}
        }
    }
}

fn collect_texts(value: &Value, fields: &[&str], inside: bool, texts: &mut Vec<String>) {
    match value {
        Value::Object(object) => object.iter().for_each(|(key, field)| {
            collect_texts(field, fields, fields.contains(&key.as_str()), texts);
        }),
        Value::Array(items) => items
            .iter()
            .for_each(|item| collect_texts(item, fields, inside, texts)),
        Value::String(text) if inside => texts.push(text.clone()),
        Value::Number(number) if inside => texts.push(number.to_string()),
        _ => {}
    }
}

/// Whether a text still shown holds the term, outside `MARK`, with the words folded and separated
/// by one space, as the searches compare them.
fn shows(text: &str, term: &str) -> bool {
    let (wanted, number) = (as_words(term).join(" "), digits(term));
    text.split(MARK).any(|part| {
        (!wanted.is_empty() && as_words(part).join(" ").contains(&wanted))
            || (!number.is_empty()
                && !term.chars().any(char::is_alphabetic)
                && digits(part).contains(&number))
    })
}

#[cfg(test)]
pub fn searched_operations() -> Vec<&'static str> {
    SEARCHED.iter().map(|(id, _)| *id).collect()
}

/// The terms of a text search, from the request as it goes to the API.
pub fn search_terms(query: &[(String, String)]) -> Vec<&str> {
    query
        .iter()
        .filter(|(key, term)| SEARCHES.contains(&key.as_str()) && !term.trim().is_empty())
        .map(|(_, term)| term.as_str())
        .collect()
}

/// Leaves out of a searched list the items that match only in what `filter_employees` takes out
/// of the fields searched. Runs before it, over the answer as the API gave it.
pub fn drop_hidden_matches(
    operation_id: &str,
    terms: &[&str],
    body: &mut Value,
    employees: &Employees,
) {
    let Some(items) = body["data"].as_array_mut().filter(|_| !terms.is_empty()) else {
        return;
    };
    let fields = SEARCHED
        .iter()
        .find(|(id, _)| *id == operation_id)
        .map_or(&[][..], |(_, fields)| fields);
    let texts = |item: &Value| {
        let mut texts = Vec::new();
        collect_texts(item, fields, fields.contains(&""), &mut texts);
        texts
    };
    items.retain(|item| {
        let mut shown = json!({ "data": [item] });
        if filter_employees(operation_id, &mut shown, employees).is_err() {
            return true;
        }
        let left = texts(&shown["data"]);
        left == texts(item)
            || terms
                .iter()
                .all(|term| left.iter().any(|text| shows(text, term)))
    });
}

/// The employee filter (A5, AC-8c): runs in every scope, before anything else is shown.
pub fn filter_employees(
    operation_id: &str,
    body: &mut Value,
    employees: &Employees,
) -> Result<(), &'static str> {
    mask_helpers(body);
    drop_employees(operation_id, body, employees)?;
    employees.mask(body);
    Ok(())
}

/// Who helped in a dryer's shift is an employee typed by hand, in any spelling.
fn mask_helpers(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (key, field) in fields.iter_mut() {
                if key == "helper_name" && field.is_string() {
                    *field = MARK.into();
                } else {
                    mask_helpers(field);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(mask_helpers),
        _ => {}
    }
}

fn drop_employees(
    operation_id: &str,
    body: &mut Value,
    employees: &Employees,
) -> Result<(), &'static str> {
    if is_employee_operation(operation_id) {
        return Err(EMPLOYEE_DATA);
    }
    if employees.is_one(&body["data"]) {
        return Err(UNAVAILABLE);
    }
    drop_fields(body, is_running_balance);
    if operation_id.starts_with("finance_") {
        if is_payroll_record(&body["data"]) {
            return Err(UNAVAILABLE);
        }
        if let Some(items) = body["data"].as_array_mut() {
            items.retain(|record| {
                !is_payroll_record(record) && !is_payroll_record(&record["title"])
            });
        }
        match operation_id {
            "finance_card_bill_get" => restrict_bill_lines(&mut body["data"], employees),
            "finance_shareholder_position_get" => {
                drop_position_totals(&mut body["data"], employees);
            }
            "finance_shareholder_position_list" if employees.payroll_titles => {
                drop_fields(&mut body["data"], |key| {
                    matches!(key, "company_owes_total" | "shareholder_owes_total" | "net")
                });
            }
            _ => {}
        }
        if lists_titles(operation_id)
            && employees.payroll_titles
            && let Some(meta) = body["meta"].as_object_mut()
        {
            meta.remove("totals");
        }
    }
    if operation_id.starts_with("audit_") {
        let data = &body["data"];
        if is_employee_record(data, employees)
            || (data.is_object() && employees.names_payroll(data))
        {
            return Err(UNAVAILABLE);
        }
        if let Some(items) = body["data"].as_array_mut() {
            items.retain(|record| {
                !is_employee_record(record, employees) && !employees.names_payroll(record)
            });
        }
    }
    if employees.withholds_document(&body["data"]) {
        return Err(UNAVAILABLE);
    }
    employees.drop_payroll_documents(body);
    employees.drop_payroll(body);
    if employees.names_payroll(body) {
        return Err(UNAVAILABLE);
    }
    hide_former_member_names(body);
    if operation_id == "tasks_task_people" {
        drop_employee_items(body);
    } else if operation_id.starts_with("tasks_") {
        hide_employee_objects(body);
        if operation_id == "tasks_task_summary" {
            hidden_lines_last(body);
        }
    }
    employees.redact(body);
    match operation_id {
        "party_partner_list" => {
            if let Some(items) = body["data"].as_array_mut() {
                items.retain(|partner| !is_employee(partner));
            }
        }
        "party_partner_get" if is_employee(&body["data"]) => return Err(UNAVAILABLE),
        "party_member_get" => drop_fields(body, |key| matches!(key, "email" | "phone")),
        _ => {}
    }
    Ok(())
}

/// A preview shown in any scope: refused when the employee filter would drop something of it or
/// when any of its texts holds an employee's id (AC-8c: a write whose target or partner is an
/// employee is refused before any preview). A name inside a text refuses nothing: it is masked,
/// unless the assistant typed it in the write.
pub fn check_preview(shown: &mut Value, employees: &Employees) -> Result<(), &'static str> {
    let mut filtered = shown.clone();
    drop_employees("", &mut filtered, employees)?;
    if filtered != *shown || employees.referenced_in(shown) || employees.names_payroll(shown) {
        return Err(UNAVAILABLE);
    }
    let typed = shown["items"].as_array().into_iter().flatten();
    let unknown = employees.without_typed(typed.map(|entry| &entry["after"]));
    unknown.mask(shown);
    Ok(())
}

/// Whether the path, the query or the body of a request carries `MARK`.
pub fn any_mark(args: [&Map<String, Value>; 2], body: Option<&Value>) -> bool {
    args.iter().any(|args| args.values().any(carries_mark)) || body.is_some_and(carries_mark)
}

/// Whether a text sent by the assistant carries `MARK`, at any depth, in any case or spacing or
/// escaped as Markdown: saving it would erase what the mark covers.
pub fn carries_mark(value: &Value) -> bool {
    match value {
        Value::Object(fields) => fields.values().any(carries_mark),
        Value::Array(items) => items.iter().any(carries_mark),
        Value::String(text) => folded(text)
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '\\')
            .collect::<String>()
            .contains(&folded(MARK)),
        _ => false,
    }
}

/// Whether a write replaces a text of the record with `MARK` among other words: what the mark
/// covers would be lost unseen. A field that is only the mark is replaced as asked.
pub fn replaces_mark(body: &Value, current: &Value) -> bool {
    body.as_object()
        .into_iter()
        .flatten()
        .any(|(key, _)| current[key] != MARK && carries_mark(&current[key]))
}

/// A payroll title (an employee's pay, or a title of a payroll category; finance's
/// `payroll_titles`), or a record that says it belongs to one (AC-8c).
pub fn is_payroll_record(record: &Value) -> bool {
    record["origin"] == "employee_payment" || record["payroll"] == true
}

/// A finance document, in any answer, by the fields only it has.
fn is_document(value: &Value) -> bool {
    ["links_count", "locked_fields", "fields_source"]
        .iter()
        .any(|key| value.get(key).is_some())
}

/// How many `items` there are, when it is a list and every one has a text in `key`.
fn readable(items: &Value, key: &str) -> Option<usize> {
    let items = items.as_array()?;
    items
        .iter()
        .all(|item| item[key].is_string())
        .then_some(items.len())
}

/// The lists of titles: `finance_payable_list` follows every rule of `finance_title_list`
/// (ADR 0053).
pub fn lists_titles(operation_id: &str) -> bool {
    matches!(operation_id, "finance_title_list" | "finance_payable_list")
}

/// A card's bill with a payroll purchase keeps only its figures (ADR 0053): none of its lines
/// is shown, as the ones left would tell which one is missing.
fn restrict_bill_lines(bill: &mut Value, employees: &Employees) {
    let lines = &bill["lines"];
    let flagged = |line: &Value| line["payroll"] == true;
    if (employees.names_payroll(lines) || lines.as_array().is_some_and(|l| l.iter().any(flagged)))
        && let Some(fields) = bill.as_object_mut()
    {
        fields.insert("lines".to_owned(), Value::Null);
        fields.insert("lines_restricted".to_owned(), Value::Bool(true));
    }
}

/// Whether a list of the block, at any depth, was cut at its ceiling (`truncated`).
fn is_cut(block: &Value) -> bool {
    block
        .as_object()
        .into_iter()
        .flatten()
        .any(|(key, value)| (key.ends_with("truncated") && value == true) || is_cut(value))
}

/// A sócio's position with a payroll line, which leaves the answer: every block that holds the
/// line loses its total, and the position its net. In a company with a payroll title, a list cut
/// at its ceiling counts as holding one, which may be among the lines left out.
fn drop_position_totals(block: &mut Value, employees: &Employees) {
    if (employees.names_payroll(block) || (employees.payroll_titles && is_cut(block)))
        && let Some(fields) = block.as_object_mut()
    {
        fields.retain(|key, _| !matches!(key.as_str(), "total" | "net"));
        fields
            .values_mut()
            .for_each(|field| drop_position_totals(field, employees));
    }
}

/// A title list asking for the employees' pay or the payroll (AC-8c).
pub fn asks_for_payroll(operation_id: &str, query: &Map<String, Value>) -> bool {
    lists_titles(operation_id)
        && (query.get("origin").and_then(Value::as_str) == Some("employee_payment")
            || matches!(query.get("payroll"), Some(value) if value == true || value == "true"))
}

/// An audit record of employees' data, the time clock or the payroll, or about an employee.
fn is_employee_record(record: &Value, employees: &Employees) -> bool {
    let Some(fields) = record.as_object() else {
        return false;
    };
    let action = fields.get("action").and_then(Value::as_str);
    let route = fields.get("route").and_then(Value::as_str);
    action.is_some_and(|action| {
        EMPLOYEE_ACTIONS
            .iter()
            .any(|prefix| action.starts_with(prefix))
    }) || route.is_some_and(|route| {
        EMPLOYEE_ROUTES.iter().any(|prefix| {
            route
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?']))
        })
    }) || fields
        .get("entity_id")
        .and_then(Value::as_str)
        .is_some_and(|id| employees.is_id(id))
        || fields
            .get("params")
            .is_some_and(|params| employees.referenced_in(params))
        || [&record["before"], &record["after"]]
            .into_iter()
            .any(|state| employees.in_payroll_category(state))
}

pub fn apply(
    operation_id: &str,
    body: &mut Value,
    employees: &Employees,
) -> Result<(), &'static str> {
    filter_employees(operation_id, body, employees)?;
    minimize(operation_id, body)
}

/// What a connection without the full access never sees, besides the employees.
pub fn minimize(operation_id: &str, body: &mut Value) -> Result<(), &'static str> {
    drop_fields(body, is_payment_account);
    if let Some(data) = body.get_mut("data") {
        drop_phone_labels(data);
    }
    name_payee_less_titles(operation_id, body);
    if let Some(items) = body.get_mut("data").and_then(Value::as_array_mut) {
        items
            .iter_mut()
            .for_each(|item| drop_fields(item, is_personal));
    }
    if holds_secret(body) {
        return Err(BLOCKED);
    }
    Ok(())
}

fn name_payee_less_titles(operation_id: &str, body: &mut Value) {
    match operation_id {
        "finance_title_list" => {
            if let Some(items) = body["data"].as_array_mut() {
                items.iter_mut().for_each(name_missing_payee);
            }
        }
        "finance_payable_list" => {
            if let Some(items) = body["data"].as_array_mut() {
                items
                    .iter_mut()
                    .for_each(|item| name_missing_payee(&mut item["title"]));
            }
        }
        "finance_title_get" => name_missing_payee(&mut body["data"]),
        _ => {}
    }
}

fn is_hidden_employee(object: &Map<String, Value>) -> bool {
    object.get("kind").and_then(Value::as_str) == Some("employee")
}

fn drop_employee_items(body: &mut Value) {
    if let Some(items) = body.get_mut("data").and_then(Value::as_array_mut) {
        items.retain(|item| {
            item.as_object()
                .is_none_or(|item| !is_hidden_employee(item))
        });
    }
}

/// Every person answered with `member: false`, at any depth, keeps the id and has a `null` name.
/// Runs in every operation, since a write's answer is filtered without its operation id.
fn hide_former_member_names(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            if fields.get("member") == Some(&Value::Bool(false))
                && let Some(name) = fields.get_mut("name")
            {
                *name = Value::Null;
            }
            fields.values_mut().for_each(hide_former_member_names);
        }
        Value::Array(items) => items.iter_mut().for_each(hide_former_member_names),
        _ => {}
    }
}

/// Every object with `kind == "employee"`, at any depth, becomes a placeholder with no id and no
/// name. A summary line keeps its counts.
fn hide_employee_objects(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            if is_hidden_employee(fields) {
                let figures = fields.remove("figures");
                fields.clear();
                fields.insert("kind".to_string(), Value::from("employee"));
                fields.insert("hidden".to_string(), Value::Bool(true));
                if let Some(figures) = figures {
                    fields.insert("figures".to_string(), figures);
                }
            } else {
                fields.values_mut().for_each(hide_employee_objects);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(hide_employee_objects),
        _ => {}
    }
}

const NO_PAYEE: &str = "Sem favorecido";

fn name_missing_payee(title: &mut Value) {
    if let Value::Object(fields) = title
        && fields.get("partner_id").is_some_and(Value::is_null)
    {
        fields.insert(
            "partner_name".to_owned(),
            Value::String(NO_PAYEE.to_owned()),
        );
    }
}

fn is_hidden_line(line: &Value) -> bool {
    line["hidden"] == Value::Bool(true)
}

fn count_of(line: &Value, key: &str) -> i64 {
    line["figures"][key].as_i64().unwrap_or(0)
}

/// Hidden lines go after every visible one, ordered by their counts (never by name).
fn hidden_lines_last(body: &mut Value) {
    let Some(lines) = body["data"]["responsibles"].as_array_mut() else {
        return;
    };
    let (mut hidden, visible): (Vec<Value>, Vec<Value>) =
        std::mem::take(lines).into_iter().partition(is_hidden_line);
    hidden.sort_by_key(|line| {
        std::cmp::Reverse(
            [
                "open",
                "overdue",
                "due_today",
                "created_in_month",
                "concluded_in_month",
            ]
            .map(|key| count_of(line, key)),
        )
    });
    *lines = visible;
    lines.extend(hidden);
}

pub fn apply_full(operation_id: &str, body: &mut Value) -> Result<(), &'static str> {
    drop_fields(body, is_running_balance);
    if let Some(data) = body.get_mut("data") {
        drop_phone_labels(data);
    }
    name_payee_less_titles(operation_id, body);
    if let Some(items) = body.get_mut("data").and_then(Value::as_array_mut) {
        items
            .iter_mut()
            .for_each(|item| drop_fields(item, is_personal));
    }
    if holds_secret(body) {
        return Err(BLOCKED);
    }
    Ok(())
}

fn is_employee(partner: &Value) -> bool {
    partner["types"]
        .as_array()
        .is_some_and(|types| types.iter().any(|kind| kind == "employee"))
}

fn is_personal(key: &str) -> bool {
    ["document", "phone", "phones", "email", "address"]
        .iter()
        .any(|name| key == *name || key.ends_with(&format!("_{name}")))
        || matches!(key, "street" | "zip" | "state_registration")
}

fn drop_phone_labels(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (key, child) in fields.iter_mut() {
                if key == "phones"
                    && let Value::Array(phones) = child
                {
                    for phone in phones.iter_mut() {
                        if let Value::Object(phone) = phone {
                            phone.remove("label");
                        }
                    }
                } else {
                    drop_phone_labels(child);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(drop_phone_labels),
        _ => {}
    }
}

fn is_payment_account(key: &str) -> bool {
    key.contains("payment_account")
}

/// A lançamento's running balance (Security F-5, user 2026-12-12): two consecutive ones would
/// show each payroll lançamento the filter hides. The list's `period_balances` stay.
fn is_running_balance(key: &str) -> bool {
    key == RUNNING_BALANCE
}

fn drop_fields(value: &mut Value, drops: fn(&str) -> bool) {
    match value {
        Value::Object(fields) => {
            fields.retain(|key, _| !drops(key));
            fields
                .values_mut()
                .for_each(|value| drop_fields(value, drops));
        }
        Value::Array(items) => items.iter_mut().for_each(|item| drop_fields(item, drops)),
        _ => {}
    }
}

fn holds_secret(value: &Value) -> bool {
    match value {
        Value::String(text) => looks_like_secret(text),
        Value::Object(fields) => fields.values().any(holds_secret),
        Value::Array(items) => items.iter().any(holds_secret),
        _ => false,
    }
}

fn looks_like_secret(text: &str) -> bool {
    ["sca_", "scr_", "scc_"]
        .iter()
        .any(|prefix| text.contains(prefix))
        || text
            .split_once('.')
            .is_some_and(|(id, secret)| secret.len() >= 16 && Uuid::parse_str(id).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAYROLL_TITLE: Uuid = uuid::uuid!("0190a8a8-7b1c-7c3e-8f00-0000000000a1");

    fn with_a_payroll_title() -> Employees {
        let mut employees = employees();
        employees.set_payroll(HashSet::from([PAYROLL_TITLE]), true, HashSet::new());
        employees
    }

    fn partner_id() -> &'static str {
        "0192f0aa-0000-7000-8000-00000000aaaa"
    }

    fn with_the_employee() -> Employees {
        let mut employees = Employees::default();
        employees.add(&[json!({ "id": partner_id(), "name": "Luiz Funcionário" })]);
        employees
    }

    fn employee_responsible() -> Value {
        json!({ "kind": "employee", "id": partner_id(), "user_id": null,
                "name": "Luiz Funcionário", "member": true, "access": false, "status": "active" })
    }

    #[test]
    fn a_task_shows_an_employee_responsible_as_a_placeholder_never_dropped() {
        let mut body = json!({ "data": { "number": 12, "responsibles": [
            { "kind": "member", "id": "0192f0aa-0000-7000-8000-00000000bbbb", "name": "Ana" },
            employee_responsible(),
        ] } });
        apply("tasks_task_get", &mut body, &with_the_employee()).unwrap();
        assert_eq!(
            body["data"]["responsibles"],
            json!([
                { "kind": "member", "id": "0192f0aa-0000-7000-8000-00000000bbbb", "name": "Ana" },
                { "kind": "employee", "hidden": true },
            ])
        );
    }

    #[test]
    fn a_sector_shows_an_employee_caretaker_as_a_placeholder() {
        let member = json!({ "kind": "member", "id": "0192f0aa-0000-7000-8000-00000000bbbb",
            "user_id": "0192f0aa-0000-7000-8000-00000000bbbb", "name": "Ana", "member": true,
            "access": true, "status": "active" });
        let sector = |caretakers: Value| {
            json!({ "id": "0192f0aa-0000-7000-8000-00000000cccc", "name": "Oficina",
                "area": { "id": "0192f0aa-0000-7000-8000-00000000dddd", "name": "Barracão" },
                "caretakers": caretakers })
        };
        let mut got = json!({ "data": sector(json!([employee_responsible(), member.clone()])) });
        let mut listed = json!({ "data": [sector(json!([employee_responsible()]))] });

        apply("tasks_sector_get", &mut got, &with_the_employee()).unwrap();
        apply("tasks_sector_list", &mut listed, &with_the_employee()).unwrap();

        assert_eq!(
            got["data"]["caretakers"],
            json!([{ "kind": "employee", "hidden": true }, member])
        );
        assert_eq!(
            listed["data"][0]["caretakers"],
            json!([{ "kind": "employee", "hidden": true }])
        );
        assert!(!got.to_string().contains("Luiz"));
        assert!(!got.to_string().contains(partner_id()));
    }

    #[test]
    fn only_an_employee_is_left_as_one_placeholder_not_an_empty_list() {
        let mut body = json!({ "data": [ { "responsibles": [employee_responsible()] } ] });
        apply("tasks_task_list", &mut body, &with_the_employee()).unwrap();
        assert_eq!(
            body["data"][0]["responsibles"],
            json!([{ "kind": "employee", "hidden": true }])
        );
    }

    #[test]
    fn summary_lines_keep_counts_and_hidden_ones_go_last_ordered_by_counts() {
        let line = |name: &str, open: i64| json!({ "kind": "member", "id": name, "name": name, "figures": { "open": open } });
        let hidden = |name: &str, open: i64| {
            json!({ "kind": "employee", "id": partner_id(), "name": name,
                    "figures": { "open": open } })
        };
        let mut body = json!({ "data": { "responsibles": [
            line("Ana", 1), hidden("Beto", 5), line("Cassio", 4), hidden("Alex", 2),
        ] } });
        apply("tasks_task_summary", &mut body, &with_the_employee()).unwrap();
        assert_eq!(
            body["data"]["responsibles"],
            json!([
                { "kind": "member", "id": "Ana", "name": "Ana", "figures": { "open": 1 } },
                { "kind": "member", "id": "Cassio", "name": "Cassio", "figures": { "open": 4 } },
                { "kind": "employee", "hidden": true, "figures": { "open": 5 } },
                { "kind": "employee", "hidden": true, "figures": { "open": 2 } },
            ])
        );
    }

    #[test]
    fn any_tasks_operation_is_covered_even_nested_in_an_observation() {
        let mut body = json!({ "data": [ { "opened_task": {
            "responsibles": [employee_responsible()] } } ] });
        apply("tasks_observation_list", &mut body, &with_the_employee()).unwrap();
        assert_eq!(
            body["data"][0]["opened_task"]["responsibles"],
            json!([{ "kind": "employee", "hidden": true }])
        );
    }

    #[test]
    fn the_people_picker_drops_employees_and_keeps_members() {
        let mut body = json!({ "data": [
            { "kind": "member", "id": "0192f0aa-0000-7000-8000-00000000bbbb", "name": "Ana", "access": true },
            { "kind": "employee", "id": partner_id(), "name": "Luiz Funcionário", "access": false },
        ] });
        apply("tasks_task_people", &mut body, &with_the_employee()).unwrap();
        assert_eq!(body["data"].as_array().unwrap().len(), 1);
        assert_eq!(body["data"][0]["kind"], "member");
    }

    fn full(
        operation_id: &str,
        body: &mut Value,
        employees: &Employees,
    ) -> Result<(), &'static str> {
        filter_employees(operation_id, body, employees)?;
        apply_full(operation_id, body)
    }

    #[test]
    fn a_former_member_has_no_name_in_a_read_nor_in_a_write_answer_in_any_scope() {
        let former = "0192f0aa-0000-7000-8000-00000000eeee";
        let ana = json!({ "user_id": "0192f0aa-0000-7000-8000-00000000bbbb", "name": "Ana",
            "member": true });
        let person = |name: Value| {
            json!({ "kind": "member", "id": former, "user_id": former, "name": name,
                "member": false, "access": false, "status": "removed" })
        };
        let body = |name: Value| {
            json!({ "data": { "number": 7, "requester": ana.clone(),
                "responsibles": [person(name.clone())],
                "observations": [{ "author": { "user_id": former, "name": name, "member": false } }] } })
        };
        for operation_id in ["tasks_task_get", ""] {
            for filter in [apply, full] {
                let mut answer = body(json!("Beto da Conta"));
                filter(operation_id, &mut answer, &with_the_employee()).unwrap();
                assert_eq!(answer, body(Value::Null), "{operation_id}");
            }
        }
    }

    #[test]
    fn a_full_scope_hides_the_employee_responsible_too() {
        let mut task = json!({ "data": { "number": 12, "caller_is_responsible": true,
            "responsibles": [employee_responsible()] } });
        let mut people = json!({ "data": [
            { "kind": "employee", "id": partner_id(), "name": "Luiz Funcionário", "access": false },
        ] });
        full("tasks_task_get", &mut task, &with_the_employee()).unwrap();
        full("tasks_task_people", &mut people, &with_the_employee()).unwrap();
        assert_eq!(
            task["data"]["responsibles"],
            json!([{ "kind": "employee", "hidden": true }])
        );
        assert_eq!(people["data"], json!([]));
    }

    #[test]
    fn a_full_scope_drops_a_partner_who_is_also_an_employee() {
        let mut employees = Employees::default();
        employees
            .add(&[json!({ "id": partner_id(), "name": "Ana Ambos", "document": "11144477735" })]);
        let mut list = json!({ "data": [
            { "id": "p1", "name": "Produtor", "types": ["producer"] },
            { "id": partner_id(), "name": "Ana Ambos", "types": ["producer"] },
            { "id": "p2", "name": "Outro", "types": ["producer", "employee"] },
        ] });
        full("party_partner_list", &mut list, &employees).unwrap();
        assert_eq!(
            list["data"],
            json!([{ "id": "p1", "name": "Produtor", "types": ["producer"] }])
        );

        let mut one =
            json!({ "data": { "id": partner_id(), "name": "Ana Ambos", "types": ["producer"] } });
        assert_eq!(
            full("party_partner_get", &mut one, &employees),
            Err(UNAVAILABLE)
        );
    }

    #[test]
    fn a_full_scope_drops_an_employees_title_partner_keeping_the_amount() {
        let mut body = json!({ "data": [{ "id": "t1", "amount": 150000,
            "partner_id": "e1", "partner_name": "José da Silva" }] });
        full("finance_title_list", &mut body, &employees()).unwrap();
        assert_eq!(body["data"], json!([{ "id": "t1", "amount": 150000 }]));
    }

    #[test]
    fn payroll_titles_are_dropped_in_every_scope_even_with_another_payee() {
        let list = json!({ "data": [
            { "id": "t1", "origin": "manual", "payroll": false, "partner_id": "p1" },
            { "id": "t2", "origin": "employee_payment", "payroll": true, "partner_id": "p1" },
            { "id": "t3", "origin": "manual", "payroll": true, "partner_id": "p2" },
        ] });
        let mut in_full = list.clone();
        full("finance_title_list", &mut in_full, &employees()).unwrap();
        let mut in_read = list.clone();
        apply("finance_title_list", &mut in_read, &employees()).unwrap();
        for body in [in_full, in_read] {
            assert_eq!(body["data"].as_array().unwrap().len(), 1, "{body}");
            assert_eq!(body["data"][0]["id"], "t1");
        }
        let mut one = json!({ "data": { "id": "t3", "origin": "manual", "payroll": true } });
        assert_eq!(
            full("finance_title_get", &mut one, &employees()),
            Err(UNAVAILABLE)
        );
        let query = |pairs: Value| pairs.as_object().unwrap().clone();
        assert!(asks_for_payroll(
            "finance_title_list",
            &query(json!({ "origin": "employee_payment" }))
        ));
        assert!(asks_for_payroll(
            "finance_title_list",
            &query(json!({ "payroll": true }))
        ));
        assert!(!asks_for_payroll(
            "finance_title_list",
            &query(json!({ "payroll": false }))
        ));
    }

    #[test]
    fn contas_a_pagar_follows_the_rules_of_the_title_list() {
        let employees = with_a_payroll_title();
        let bill = json!({ "type": "card_bill", "title": null,
            "bill": { "id": "b1", "card_name": "Cartão Exemplo", "open_amount": 900 } });
        let mut body = json!({
            "data": [
                { "type": "title", "bill": null,
                  "title": { "id": "t1", "partner_id": null, "partner_name": null } },
                { "type": "title", "bill": null, "title": { "id": PAYROLL_TITLE } },
                { "type": "title", "bill": null, "title": { "id": "t3", "payroll": true } },
                bill,
            ],
            "meta": { "total": 4, "totals": { "open_amount": 1 } }
        });

        apply("finance_payable_list", &mut body, &employees).unwrap();

        assert_eq!(body["data"].as_array().unwrap().len(), 2, "{body}");
        assert_eq!(body["data"][0]["title"]["partner_name"], NO_PAYEE);
        assert_eq!(body["data"][1], bill);
        assert!(body["meta"].get("totals").is_none());
        let query = json!({ "payroll": true });
        assert!(asks_for_payroll(
            "finance_payable_list",
            query.as_object().unwrap()
        ));
    }

    #[test]
    fn a_bill_with_a_payroll_purchase_keeps_only_its_figures() {
        let employees = with_a_payroll_title();
        let bill = |title: &str| {
            json!({ "data": {
                "id": "b1", "total": 900, "payments": [{ "id": "y1", "amount": 100 }],
                "lines": [
                    { "entry_id": "n1", "title_id": "t1", "amount": 400 },
                    { "entry_id": "n2", "title_id": title, "amount": 500 }
                ]
            } })
        };
        let mut hidden = bill(&PAYROLL_TITLE.to_string());
        let mut shown = bill("t3");

        apply("finance_card_bill_get", &mut hidden, &employees).unwrap();
        apply("finance_card_bill_get", &mut shown, &employees).unwrap();

        assert_eq!(
            hidden["data"],
            json!({ "id": "b1", "total": 900, "payments": [{ "id": "y1", "amount": 100 }],
                    "lines": null, "lines_restricted": true })
        );
        assert_eq!(shown, bill("t3"));

        let mut flagged = bill("t3");
        flagged["data"]["lines"][1]["payroll"] = json!(true);
        apply("finance_card_bill_get", &mut flagged, &employees).unwrap();
        assert_eq!(flagged, hidden);
    }

    #[test]
    fn the_payroll_and_whole_record_rules_run_before_the_texts_are_masked() {
        let mut body = json!({ "data": [
            { "id": PAYROLL_TITLE, "description": "José da Silva" },
            { "id": "t2", "origin": "employee_payment", "description": "José da Silva" },
            { "id": "t3", "partner_id": "e1", "partner_name": "José da Silva",
              "description": "Vale de José da Silva" },
        ] });
        full("finance_title_list", &mut body, &with_a_payroll_title()).unwrap();
        assert_eq!(
            body["data"],
            json!([{ "id": "t3", "description": "Vale de [funcionário]" }])
        );
    }

    #[test]
    fn employees_the_time_clock_and_the_payroll_are_never_read_in_any_scope() {
        for id in [
            "staff_employee_list",
            "staff_employee_get",
            "staff_time_punch_list",
            "staff_time_sheet_get",
            "staff_time_sheet_day",
            "staff_time_sheet_notices",
            "payroll_run_get",
            "payroll_charges_get",
            "finance_employee_payment_list",
            "finance_repeating_salary_lines_get",
        ] {
            assert!(is_employee_operation(id), "{id}");
            let mut body = json!({ "data": [] });
            assert_eq!(
                full(id, &mut body, &Employees::default()),
                Err(EMPLOYEE_DATA),
                "{id}"
            );
            assert_eq!(
                apply(id, &mut body, &Employees::default()),
                Err(EMPLOYEE_DATA),
                "{id}"
            );
        }
        assert!(!is_employee_operation("finance_title_list"));
        assert!(!is_employee_operation("payroll_cost_center_list"));
        assert!(!is_employee_operation("payroll_charge_profile_list"));
    }

    #[test]
    fn audit_records_of_employees_punches_and_payroll_are_dropped() {
        let mut changes = json!({ "data": [
            { "id": "c1", "action": "party.partner.update", "entity_id": "p1" },
            { "id": "c2", "action": "staff.time_punch.register", "entity_id": "x" },
            { "id": "c3", "action": "payroll.run.record", "entity_id": "x" },
            { "id": "c4", "action": "finance.employee_payment.register", "entity_id": "x" },
            { "id": "c5", "action": "party.partner.update", "entity_id": "e1" },
        ] });
        full("audit_change_record_list", &mut changes, &employees()).unwrap();
        assert_eq!(
            changes["data"],
            json!([{ "id": "c1", "action": "party.partner.update", "entity_id": "p1" }])
        );
        let mut requests = json!({ "data": [
            { "id": "r1", "route": "/partners/{id}", "params": { "id": "p1" } },
            { "id": "r2", "route": "/time-punches", "params": {} },
            { "id": "r3", "route": "/employees/{id}", "params": {} },
            { "id": "r4", "route": "/partners/{id}", "params": { "id": "e1" } },
            { "id": "r5", "route": "/employeesx", "params": {} },
            { "id": "r6", "route": "/absences/{id}", "params": {} },
        ] });
        full("audit_request_record_list", &mut requests, &employees()).unwrap();
        let kept: Vec<&str> = requests["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|record| record["id"].as_str().unwrap())
            .collect();
        assert_eq!(kept, ["r1", "r5"]);
        let mut one = json!({ "data": { "id": "c2", "action": "staff.employee.update" } });
        assert_eq!(
            full("audit_change_record_get", &mut one, &employees()),
            Err(UNAVAILABLE)
        );
    }

    #[test]
    fn a_change_record_with_a_payroll_category_before_or_after_is_dropped() {
        let (payroll, energy) = (Uuid::from_u128(7), Uuid::from_u128(8));
        let mut employees = Employees::default();
        employees.set_payroll(HashSet::new(), false, HashSet::from([payroll]));
        let record = |id: &str, before: Option<Uuid>, after: Option<Uuid>| {
            let title = |category: Uuid| json!({ "category_id": category, "description": "Conta" });
            json!({ "id": id, "action": "finance.title.purge", "entity_id": "x",
                    "before": before.map(title), "after": after.map(title) })
        };
        let mut body = json!({ "data": [
            record("c1", Some(payroll), None),
            record("c2", Some(energy), Some(payroll)),
            record("c3", Some(energy), Some(energy)),
        ] });

        full("audit_change_record_list", &mut body, &employees).unwrap();

        assert_eq!(
            body["data"],
            json!([record("c3", Some(energy), Some(energy))])
        );
        let mut one = json!({ "data": record("c1", Some(payroll), None) });
        assert_eq!(
            full("audit_change_record_get", &mut one, &employees),
            Err(UNAVAILABLE)
        );
    }

    #[test]
    fn a_position_with_a_payroll_line_loses_every_total_that_counts_it() {
        let employees = with_a_payroll_title();
        let lines =
            || json!([{ "title_id": "t1", "amount": 200 }, { "title_id": "t2", "amount": 300 }]);
        let position = json!({ "data": {
            "company_owes": { "total": 500, "open_payables": lines() },
            "shareholder_owes": {
                "total": 1_000,
                "paid_bills": { "total": 500, "items": lines() },
                "open_receivables": { "total": 500, "items": lines() },
                "grain_debts": { "total_value": 0, "items": [] },
            },
            "net": { "amount": -500, "grain_value_missing": false },
        } });

        let mut shown = position.clone();
        full("finance_shareholder_position_get", &mut shown, &employees).unwrap();
        assert_eq!(shown, position);

        for (list, blocks) in [
            (
                "/data/company_owes/open_payables",
                &["/data/company_owes"][..],
            ),
            (
                "/data/shareholder_owes/paid_bills/items",
                &[
                    "/data/shareholder_owes",
                    "/data/shareholder_owes/paid_bills",
                ][..],
            ),
            (
                "/data/shareholder_owes/open_receivables/items",
                &[
                    "/data/shareholder_owes",
                    "/data/shareholder_owes/open_receivables",
                ][..],
            ),
        ] {
            let mut body = position.clone();
            body.pointer_mut(list).unwrap()[1]["title_id"] = json!(PAYROLL_TITLE);
            let mut expected = position.clone();
            expected
                .pointer_mut(list)
                .unwrap()
                .as_array_mut()
                .unwrap()
                .pop();
            for (block, key) in blocks
                .iter()
                .map(|block| (*block, "total"))
                .chain([("/data", "net")])
            {
                expected
                    .pointer_mut(block)
                    .unwrap()
                    .as_object_mut()
                    .unwrap()
                    .remove(key);
            }

            full("finance_shareholder_position_get", &mut body, &employees).unwrap();
            assert_eq!(body, expected, "{list}");
        }
    }

    #[test]
    fn a_list_cut_at_its_ceiling_counts_as_a_payroll_line_in_a_company_with_one() {
        let position = |bills_cut: bool, payables_cut: bool| {
            json!({ "data": {
                "company_owes": {
                    "total": 200,
                    "open_payables": [{ "title_id": "t1", "amount": 200 }],
                    "open_payables_truncated": payables_cut,
                },
                "shareholder_owes": {
                    "total": 500,
                    "paid_bills": { "total": 200, "truncated": bills_cut, "items": [] },
                    "open_receivables": { "total": 300, "truncated": false, "items": [] },
                },
                "net": { "amount": -300, "grain_value_missing": false },
            } })
        };
        let left_out = |mut shown: Value, employees: &Employees| {
            full("finance_shareholder_position_get", &mut shown, employees).unwrap();
            [
                "/data/net",
                "/data/company_owes/total",
                "/data/shareholder_owes/total",
                "/data/shareholder_owes/paid_bills/total",
                "/data/shareholder_owes/open_receivables/total",
            ]
            .into_iter()
            .filter(|total| shown.pointer(total).is_none())
            .collect::<Vec<_>>()
        };
        let payroll = with_a_payroll_title();

        assert_eq!(
            left_out(position(true, false), &payroll),
            [
                "/data/net",
                "/data/shareholder_owes/total",
                "/data/shareholder_owes/paid_bills/total"
            ]
        );
        assert_eq!(
            left_out(position(false, true), &payroll),
            ["/data/net", "/data/company_owes/total"]
        );
        assert!(left_out(position(false, false), &payroll).is_empty());
        assert!(left_out(position(true, true), &employees()).is_empty());
    }

    #[test]
    fn a_preview_that_holds_an_employee_anywhere_is_refused() {
        let in_a_line = json!({ "items": [{ "lines": ["Id da conta a pagar/receber: e1"] }] });
        let by_id = json!({ "items": [{ "after": { "title_id": "t1", "partner_id": "e1" } }] });
        let by_name = json!({ "items": [{ "after": { "partner_name": "José da Silva" } }] });
        let clean = json!({ "summary": ["Cadastrar parceiro (1)"], "items": [
            { "lines": ["Empresa: Fazenda"], "after": { "name": "Produtor Silva" } } ] });
        for mut preview in [in_a_line, by_id, by_name] {
            assert_eq!(
                check_preview(&mut preview, &employees()),
                Err(UNAVAILABLE),
                "{preview}"
            );
        }
        let mut shown = clean.clone();
        assert_eq!(check_preview(&mut shown, &employees()), Ok(()));
        assert_eq!(shown, clean);
    }

    #[test]
    fn a_preview_hides_the_names_it_read_and_keeps_those_typed_in_the_write() {
        let mut employees = employees();
        employees.add(&[json!({ "id": "e2", "name": "Ana Souza", "document": "52998224725" })]);
        let typed = "Vale de Ana Souza, CPF 529.982.247-25";
        let item = |before: &str| {
            json!({ "lines": [format!("Descrição: {before} → {typed}")],
                "before": { "description": before }, "after": { "description": typed } })
        };
        let mut shown = json!({ "items": [item("Vale de José da Silva")] });
        assert_eq!(check_preview(&mut shown, &employees), Ok(()));
        assert_eq!(shown["items"], json!([item("Vale de [funcionário]")]));
    }

    #[test]
    fn a_write_that_sends_the_mark_or_replaces_a_text_that_has_it_is_found() {
        for text in [
            "Vale de [funcionário]",
            "\\[Funcionario\\]",
            "[ FUNCIONÁRIO ]",
        ] {
            assert!(
                carries_mark(&json!({ "items": [{ "notes": text }] })),
                "{text}"
            );
        }
        assert!(!carries_mark(&json!("Vale do funcionário")));
        let current =
            json!({ "notes": "[funcionário] avisou", "helper_name": MARK, "title": "Frete" });
        assert!(replaces_mark(&json!({ "notes": "Avisou" }), &current));
        assert!(!replaces_mark(
            &json!({ "helper_name": "Maria", "title": "Outro" }),
            &current
        ));
    }

    #[test]
    fn a_text_keeps_its_words_without_the_employees_name_or_document_in_every_scope() {
        for filter in [apply, full] {
            let mut body = json!({ "data": {
                "description": "Reembolso do jose DA silva (safra 25/26)",
                "notes": "CPF 111.444.777-35; PIX 00011144477735.",
                "original_name": "NF_José_da_Silva.pdf",
                "comments": [{ "text": "Falar com José  da Silva, amanhã" }],
                "before": { "reason": "José da Silva avisou" },
                "amount": 11144477735_u64,
            } });
            filter("tasks_task_get", &mut body, &employees()).unwrap();
            assert_eq!(
                body["data"],
                json!({
                    "description": "Reembolso do [funcionário] (safra 25/26)",
                    "notes": "CPF [funcionário]; PIX [funcionário].",
                    "original_name": "NF_[funcionário].pdf",
                    "comments": [{ "text": "Falar com [funcionário], amanhã" }],
                    "before": { "reason": "[funcionário] avisou" },
                    "amount": 11144477735_u64,
                })
            );
        }
    }

    #[test]
    fn case_accents_punctuation_and_invisible_characters_do_not_hide_a_name_or_a_document() {
        for (text, expected) in [
            ("Jose\u{301} DA Silva!", "[funcionário]!"),
            (
                "\u{2068}José\u{2069} da\nSil\u{200b}va.",
                "\u{2068}[funcionário].",
            ),
            (
                "José-da-Silva, José da Silva",
                "[funcionário], [funcionário]",
            ),
            ("CPF:11144477735", "CPF:[funcionário]"),
            ("000.111.444.777 - 35 e 10", "[funcionário] e 10"),
        ] {
            assert_eq!(employees().masked(text), expected, "{text:?}");
        }
    }

    #[test]
    fn a_longer_word_or_number_and_a_one_word_name_stay_in_a_text() {
        let mut employees = employees();
        employees.add(&[json!({ "id": "e2", "name": "Ana", "document": null })]);
        for text in [
            "José da Silvana",
            "Joséda Silva",
            "José Silva",
            "Ana e Mariana",
            "111444777350",
            "911144477735",
            "",
        ] {
            assert_eq!(employees.masked(text), text);
        }
    }

    #[test]
    fn a_name_that_another_partner_also_has_is_never_hidden() {
        let search = |text: &str| Map::from_iter([("q".to_owned(), json!(text))]);
        let mut employees = employees();
        employees.add_namesakes(&[json!("José da Silva Filho")]);
        assert_eq!(
            employees.masked("José da Silva Filho e José da Silva"),
            "José da Silva Filho e [funcionário]"
        );
        assert!(!employees.mentioned_in(&search("jose da silva filho")));
        assert!(employees.mentioned_in(&search("José da Silva")));

        employees.add_namesakes(&[json!("JOSE DA SILVA")]);
        let mut body = json!({ "data": [
            { "id": "t1", "description": "Milho de José da Silva", "partner_id": "p1",
              "partner_name": "José da Silva" },
            { "id": "t2", "partner_id": "e1", "partner_name": "José da Silva" },
        ] });
        full("finance_title_list", &mut body, &employees).unwrap();
        assert_eq!(
            body["data"],
            json!([
                { "id": "t1", "description": "Milho de José da Silva", "partner_id": "p1",
                  "partner_name": "José da Silva" },
                { "id": "t2" },
            ])
        );
        assert!(!employees.mentioned_in(&search("José da Silva")));
    }

    #[test]
    fn a_partner_who_is_no_employee_keeps_the_whole_name() {
        let mut body = json!({ "data": {
            "partner_id": "p1", "partner_name": "José da Silva Santos",
            "buyer_id": null, "buyer_name": "José da Silva Santos",
            "seller_name": "José da Silva Santos",
            "account_id": "a1", "account_name": "Conta José da Silva",
            "category_id": "c1", "category_name": "Vale José da Silva",
            "original_name": "José da Silva.pdf",
            "description": "José da Silva Santos",
            "buyers": [{ "partner_id": "p1", "name": "José da Silva Santos" }],
            "product": { "id": "d1", "name": "Ração José da Silva" },
        } });
        full("finance_title_get", &mut body, &employees()).unwrap();
        assert_eq!(
            body["data"],
            json!({
                "partner_id": "p1", "partner_name": "José da Silva Santos",
                "buyer_id": null, "buyer_name": "[funcionário] Santos",
                "seller_name": "[funcionário] Santos",
                "account_id": "a1", "account_name": "Conta [funcionário]",
                "category_id": "c1", "category_name": "Vale [funcionário]",
                "original_name": "[funcionário].pdf",
                "description": "[funcionário] Santos",
                "buyers": [{ "partner_id": "p1", "name": "José da Silva Santos" }],
                "product": { "id": "d1", "name": "Ração [funcionário]" },
            })
        );
        let mut partners = json!({ "data": [
            { "id": "p1", "types": ["producer"], "name": "José da Silva Santos",
              "notes": "Irmão de José da Silva" },
        ] });
        full("party_partner_list", &mut partners, &employees()).unwrap();
        assert_eq!(partners["data"][0]["name"], "José da Silva Santos");
        assert_eq!(partners["data"][0]["notes"], "Irmão de [funcionário]");
    }

    #[test]
    fn a_name_equal_to_an_employees_or_typed_beside_the_partners_is_masked() {
        let mut body = json!([
            { "partner_id": "p1", "partner_name": "José da Silva" },
            { "partner_id": "p1", "partner_name": "Produtor", "name": "José da Silva Santos" },
            { "partner_id": "p1", "external_id": "7", "name": "José da Silva Santos" },
            { "recipient_id": "p1", "recipient_name": "José da Silva Santos" },
            { "contract_partner_id": "p1", "contract_partner_name": "José da Silva Santos" },
        ]);
        employees().mask(&mut body);
        assert_eq!(
            body,
            json!([
                { "partner_id": "p1", "partner_name": "[funcionário]" },
                { "partner_id": "p1", "partner_name": "Produtor", "name": "[funcionário] Santos" },
                { "partner_id": "p1", "external_id": "7", "name": "[funcionário] Santos" },
                { "recipient_id": "p1", "recipient_name": "José da Silva Santos" },
                { "contract_partner_id": "p1", "contract_partner_name": "José da Silva Santos" },
            ])
        );
    }

    #[test]
    fn the_helper_of_a_dryers_shift_is_hidden_in_every_scope() {
        for filter in [apply, full] {
            let list = |helper: &str| {
                json!({ "data": [
                    { "id": "s1", "operator_name": "Maria", "helper_name": helper },
                    { "id": "s2", "operator_name": "Maria", "helper_name": null },
                    { "id": "c1", "before": { "helper_name": helper } },
                ] })
            };
            let mut body = list("Zé da moega");
            filter("drying_shift_list", &mut body, &Employees::default()).unwrap();
            assert_eq!(body, list("[funcionário]"));
        }
    }

    #[test]
    fn a_member_comes_without_email_and_phone() {
        let mut body = json!({ "data": { "id": "m1", "name": "Maria", "role": "member",
            "email": "maria@example.com", "phone": "+5514988887777" } });
        full("party_member_get", &mut body, &employees()).unwrap();
        assert_eq!(
            body["data"],
            json!({ "id": "m1", "name": "Maria", "role": "member" })
        );
    }

    #[test]
    fn the_callers_flag_stays_while_the_employee_becomes_a_placeholder() {
        let mut body = json!({ "data": [{ "opened_task": { "number": 3,
            "caller_is_responsible": true, "responsibles": [employee_responsible()] } }] });
        apply("tasks_observation_list", &mut body, &with_the_employee()).unwrap();
        assert_eq!(
            body["data"][0]["opened_task"],
            json!({ "number": 3, "caller_is_responsible": true,
                "responsibles": [{ "kind": "employee", "hidden": true }] })
        );
    }

    #[test]
    fn i1_a_member_who_was_once_an_employee_keeps_his_user_id_and_loses_his_name() {
        let former = "0192f0aa-0000-7000-8000-00000000cccc";
        let mut employees = Employees::default();
        employees.add(&[json!({ "id": partner_id(), "name": "Cassio Antigo" })]);
        let mut body = json!({ "data": { "responsibles": [
            { "kind": "member", "id": former, "user_id": former, "name": "Cassio Antigo",
              "member": true, "access": true, "status": "active" },
        ] } });
        apply("tasks_task_get", &mut body, &employees).unwrap();
        let line = &body["data"]["responsibles"][0];
        assert_eq!(line["kind"], "member");
        assert_eq!(line["user_id"], former);
        assert!(!body.to_string().contains("Cassio Antigo"), "{body}");
    }

    #[test]
    fn drops_employees_from_partner_lists() {
        let mut body = json!({ "data": [
            { "name": "Produtor", "types": ["producer"] },
            { "name": "Funcionário", "types": ["employee"] },
            { "name": "Ambos", "types": ["producer", "employee"] },
        ], "meta": { "page": 1 } });
        apply("party_partner_list", &mut body, &Employees::default()).unwrap();
        assert_eq!(
            body["data"],
            json!([{ "name": "Produtor", "types": ["producer"] }])
        );
    }

    #[test]
    fn refuses_an_employee_partner_details() {
        let mut body = json!({ "data": { "name": "Funcionário", "types": ["employee"] } });
        assert_eq!(
            apply("party_partner_get", &mut body, &Employees::default()),
            Err(UNAVAILABLE)
        );
    }

    #[test]
    fn lists_drop_documents_phones_emails_and_addresses() {
        let mut body = json!({ "data": [{
            "name": "Produtor",
            "document": "52998224725",
            "phone": "+5514988887777",
            "phones": [{ "phone": "+5514988887777", "label": "Celular", "is_main": true }],
            "email": "a@b.com",
            "address": { "street": "Rua" },
            "state_registration": "123",
            "partner_document": "52998224725",
            "user_phone": "+5514988887777",
            "nested": { "issuer_document": "11222333000181", "kept": 1 },
            "document_kind": "cpf",
        }], "meta": {} });
        apply("finance_title_list", &mut body, &Employees::default()).unwrap();
        assert_eq!(
            body["data"],
            json!([{ "name": "Produtor", "nested": { "kept": 1 }, "document_kind": "cpf" }])
        );
    }

    #[test]
    fn partner_lists_never_show_any_phone() {
        let mut body = json!({ "data": [{
            "name": "Produtor",
            "types": ["producer"],
            "phone": "+5514988887777",
            "phones": [
                { "phone": "+5514988887777", "label": null, "is_main": true },
                { "phone": "+551432221111", "label": "Fazenda", "is_main": false },
            ],
        }], "meta": {} });
        apply("party_partner_list", &mut body, &Employees::default()).unwrap();
        assert_eq!(
            body["data"],
            json!([{ "name": "Produtor", "types": ["producer"] }])
        );
    }

    #[test]
    fn one_partner_keeps_its_phones_without_their_labels() {
        let phones = json!([
            { "phone": "+5514988887777", "label": "Celular", "is_main": true },
            { "phone": "+551432221111", "label": "Casa da mãe", "is_main": false },
        ]);
        let unlabeled = json!([
            { "phone": "+5514988887777", "is_main": true },
            { "phone": "+551432221111", "is_main": false },
        ]);
        for full in [false, true] {
            let mut body = json!({ "data": {
                "name": "Produtor", "types": ["producer"],
                "phone": "+5514988887777", "phones": phones,
            } });
            if full {
                apply_full("party_partner_get", &mut body).unwrap();
            } else {
                apply("party_partner_get", &mut body, &Employees::default()).unwrap();
            }
            assert_eq!(body["data"]["phone"], "+5514988887777", "{full}");
            assert_eq!(body["data"]["phones"], unlabeled, "{full}");
            assert!(!body.to_string().contains("Casa da mãe"));
        }
    }

    #[test]
    fn a_label_outside_the_phones_of_a_record_is_kept() {
        let mut body = json!({ "data": { "label": "Conta", "tags": [{ "label": "x" }] } });
        apply("tasks_task_get", &mut body, &Employees::default()).unwrap();
        assert_eq!(
            body["data"],
            json!({ "label": "Conta", "tags": [{ "label": "x" }] })
        );
        let mut preview = json!({ "items": [{ "label": "Editar parceiro", "after": {
            "phones": [{ "phone": "1", "label": "Celular", "is_main": true }]
        } }] });
        let unchanged = preview.clone();
        apply("", &mut preview, &Employees::default()).unwrap();
        assert_eq!(preview, unchanged);
    }

    #[test]
    fn one_record_keeps_what_the_screen_shows() {
        let mut body = json!({ "data": { "name": "Produtor", "document": "52998224725", "types": ["producer"] } });
        apply("party_partner_get", &mut body, &Employees::default()).unwrap();
        assert_eq!(body["data"]["document"], "52998224725");
    }

    #[test]
    fn blocks_token_shaped_values() {
        for secret in [
            "sca_abc",
            "scr_abc",
            "0190a8a8-7b1c-7c3e-8f00-000000000000.abcdefghijklmnopqrstuvwxyz",
        ] {
            let mut body = json!({ "data": { "note": secret } });
            assert!(
                apply("tasks_task_get", &mut body, &Employees::default()).is_err(),
                "{secret}"
            );
        }
        let mut body = json!({ "data": { "note": "Ok. Tudo certo." } });
        assert!(apply("tasks_task_get", &mut body, &Employees::default()).is_ok());
    }

    #[test]
    fn employees_the_time_clock_and_the_payroll_are_employee_operations() {
        for id in [
            "staff_employee_list",
            "staff_employee_get",
            "staff_employee_register",
            "staff_time_punch_list",
            "staff_time_punch_add",
            "staff_time_sheet_get",
            "staff_time_sheet_day",
            "staff_time_sheet_notices",
            "payroll_run_get",
            "payroll_charges_get",
            "finance_employee_payment_list",
            "finance_repeating_salary_lines_get",
        ] {
            assert!(is_employee_operation(id), "{id}");
        }
        for id in [
            "finance_title_list",
            "payroll_cost_center_list",
            "payroll_charge_profile_list",
        ] {
            assert!(!is_employee_operation(id), "{id}");
        }
    }

    fn employees() -> Employees {
        let mut employees = Employees::default();
        employees.add(&[
            json!({ "id": "e1", "name": "José  da Silva", "document": "11144477735", "types": ["employee"] }),
        ]);
        employees
    }

    #[test]
    fn an_employee_among_a_contracts_buyers_leaves_no_empty_item() {
        let mut body = json!({ "data": { "id": "c1", "additional_buyers_count": 2, "buyers": [
            { "partner_id": "p1", "name": "Comprador", "document": "11222333000181", "principal": true },
            { "partner_id": "e1", "name": "José da Silva", "document": "11144477735", "principal": false },
        ] } });
        apply("finance_contract_get", &mut body, &employees()).unwrap();
        assert_eq!(
            body["data"]["buyers"],
            json!([{ "partner_id": "p1", "name": "Comprador", "document": "11222333000181", "principal": true }])
        );
    }

    #[test]
    fn titles_of_an_employee_keep_the_amounts_without_the_partner() {
        let mut body = json!({ "data": [
            { "id": "t1", "amount": "100.00", "partner_id": "e1", "partner_name": "José da Silva", "category_name": "Salário" },
            { "id": "t2", "amount": "50.00", "partner_id": "p1", "partner_name": "Produtor" },
        ] });
        apply("finance_title_list", &mut body, &employees()).unwrap();
        assert_eq!(
            body["data"][0],
            json!({ "id": "t1", "amount": "100.00", "category_name": "Salário" })
        );
        assert_eq!(body["data"][1]["partner_name"], "Produtor");
    }

    #[test]
    fn a_title_without_a_payee_is_listed_as_sem_favorecido() {
        let mut body = json!({ "data": [
            { "id": "t1", "amount": "850.00", "partner_id": null, "partner_name": null },
            { "id": "t2", "amount": "50.00", "partner_id": "p1", "partner_name": "Produtor" },
        ] });
        apply("finance_title_list", &mut body, &employees()).unwrap();
        assert_eq!(body["data"][0]["partner_name"], "Sem favorecido");
        assert_eq!(body["data"][0]["partner_id"], Value::Null);
        assert_eq!(body["data"][1]["partner_name"], "Produtor");

        let mut one = json!({ "data": { "id": "t1", "partner_id": null, "partner_name": null } });
        apply("finance_title_get", &mut one, &employees()).unwrap();
        assert_eq!(one["data"]["partner_name"], "Sem favorecido");
    }

    #[test]
    fn a_full_scope_read_also_names_a_title_without_a_payee() {
        let mut body = json!({ "data": [
            { "id": "t1", "partner_id": null, "partner_name": null },
            { "id": "t2", "partner_id": "p1", "partner_name": "Produtor" },
        ] });
        apply_full("finance_title_list", &mut body).unwrap();
        assert_eq!(body["data"][0]["partner_name"], "Sem favorecido");
        assert_eq!(body["data"][1]["partner_name"], "Produtor");
        let mut one = json!({ "data": { "id": "t1", "partner_id": null, "partner_name": null } });
        apply_full("finance_title_get", &mut one).unwrap();
        assert_eq!(one["data"]["partner_name"], "Sem favorecido");
    }

    #[test]
    fn hides_employee_names_ids_and_documents_anywhere() {
        let mut body = json!({ "data": {
            "contract_partner_name": "JOSÉ DA SILVA",
            "recipient_document": "11144477735",
            "choices": { "producer": "e1", "carrier": "p1" },
            "participants": [{ "partner_id": "e1", "partner_name": "x", "partner_type": "employee", "name": "José da Silva", "own_stock": false }],
            "people": [{ "id": "e1", "name": "José da Silva" }, { "id": "p1", "name": "Produtor" }],
        } });
        apply("weighing_ticket_get", &mut body, &employees()).unwrap();
        assert_eq!(
            body["data"],
            json!({
                "choices": { "carrier": "p1" },
                "participants": [{ "own_stock": false }],
                "people": [{ "id": "p1", "name": "Produtor" }],
            })
        );
    }

    #[test]
    fn refuses_a_record_that_is_an_employee() {
        let mut body =
            json!({ "data": { "id": "e1", "name": "José da Silva", "types": ["producer"] } });
        assert_eq!(
            apply("party_partner_get", &mut body, &employees()),
            Err(UNAVAILABLE)
        );
    }

    #[test]
    fn finds_an_employee_in_the_arguments() {
        let employees = employees();
        assert!(employees.mentioned_in(json!({ "id": "e1" }).as_object().unwrap()));
        assert!(employees.mentioned_in(json!({ "ids": ["p1", "e1"] }).as_object().unwrap()));
        assert!(!employees.mentioned_in(json!({ "id": "p1" }).as_object().unwrap()));
    }

    #[test]
    fn finds_an_employee_id_in_any_spelling_name_or_document_in_the_arguments() {
        let mut employees = Employees::default();
        let id = "0190a8a8-7b1c-7c3e-8f00-000000000004";
        employees.add(&[
            json!({ "id": id, "name": "José da Silva", "document": "111.444.777-35", "types": ["employee"] }),
        ]);
        for value in [
            json!(id.to_uppercase()),
            json!(id.replace('-', "")),
            json!(format!("urn:uuid:{id}")),
            json!("jose DA silva"),
            json!("contrato de José da Silva"),
            json!("11144477735"),
            json!(11144477735_u64),
            json!(["p1", "111.444.777-35"]),
        ] {
            assert!(
                employees.mentioned_in(json!({ "q": value }).as_object().unwrap()),
                "{value}"
            );
        }
        for value in ["Maria", "Josédasilva", "José da Silvana"] {
            assert!(
                !employees.mentioned_in(json!({ "q": value }).as_object().unwrap()),
                "{value}"
            );
        }
    }

    #[test]
    fn a_name_in_the_arguments_matches_whole_words_only() {
        let mut employees = Employees::default();
        employees.add(&[json!({ "id": "e1", "name": "Ana", "types": ["employee"] })]);
        for (value, refused) in [("Ana Souza", true), ("ana", true), ("Santana", false)] {
            let args = json!({ "q": value });
            assert_eq!(
                employees.mentioned_in(args.as_object().unwrap()),
                refused,
                "{value}"
            );
        }
    }

    #[test]
    fn hides_accented_names_requesters_and_formatted_documents() {
        let mut body = json!({ "data": [{
            "id": "r1",
            "requested_by": "JOSE DA SILVA",
            "bought_by": "Maria",
            "partner_name": "jose da silva",
            "document": "111.444.777-35",
            "names": ["José da Silva", "Maria", "e1"],
        }] });
        apply("procurement_purchase_request_list", &mut body, &employees()).unwrap();
        assert_eq!(
            body["data"],
            json!([{ "id": "r1", "bought_by": "Maria", "names": ["Maria"] }])
        );
    }

    #[test]
    fn drops_payment_accounts_from_every_answer() {
        let mut body = json!({ "data": {
            "id": "t1",
            "amount": "100.00",
            "partner_payment_account": { "pix_key": "x", "holder": "y" },
        } });
        apply("finance_title_get", &mut body, &employees()).unwrap();
        assert_eq!(body["data"], json!({ "id": "t1", "amount": "100.00" }));
    }

    #[test]
    fn drops_every_running_balance_at_any_depth_in_every_scope_and_keeps_the_period_balances() {
        let answer = json!({
            "data": [
                { "id": "t2", "amount": 200, "balance_after": 1_300 },
                { "id": "t1", "amount": 500, "balance_after": 1_500, "nested": [{ "balance_after": 1 }] },
            ],
            "meta": { "total": 2 },
            "period_balances": [{ "account_id": "a1", "opening": 1_000, "closing": 1_300 }],
        });
        let expected = json!({
            "data": [
                { "id": "t2", "amount": 200 },
                { "id": "t1", "amount": 500, "nested": [{}] },
            ],
            "meta": { "total": 2 },
            "period_balances": [{ "account_id": "a1", "opening": 1_000, "closing": 1_300 }],
        });

        let mut body = answer.clone();
        apply("finance_transaction_list", &mut body, &employees()).unwrap();
        assert_eq!(body, expected);

        let mut body = answer.clone();
        filter_employees("finance_transaction_list", &mut body, &employees()).unwrap();
        apply_full("finance_transaction_list", &mut body).unwrap();
        assert_eq!(body, expected);

        let mut body = answer;
        apply_full("", &mut body).unwrap();
        assert_eq!(body, expected);
    }

    #[test]
    fn a_preview_holding_a_running_balance_is_refused() {
        let mut shown = json!({ "items": [{ "detail": { "balance_after": 1 } }] });
        assert_eq!(check_preview(&mut shown, &employees()), Err(UNAVAILABLE));
    }

    #[test]
    fn the_employees_data_refusal_has_the_user_s_text() {
        assert_eq!(
            EMPLOYEE_DATA,
            "Dados de funcionários, ponto e folha de pagamento ficam fora do assistente: ele não lê nem altera. Use as telas do sistema."
        );
    }

    #[test]
    fn blocks_a_token_anywhere_in_a_text() {
        for text in ["token sca_abc", "x scr_abc", "(scc_abc)"] {
            let mut body = json!({ "data": { "note": text } });
            assert!(apply("x_get", &mut body, &employees()).is_err(), "{text}");
        }
    }

    #[test]
    fn b5_a_partner_without_document_keeps_its_incomplete_flags_and_never_fails_the_answer() {
        let incomplete = json!({
            "id": "0192f0aa-0000-7000-8000-00000000bbbb", "name": "Produtor sem CPF",
            "document": null, "person_kind": "individual", "phone": null, "phones": [],
            "incomplete": true, "missing_fields": ["document", "phone"], "types": ["producer"],
        });
        let mut list = json!({ "data": [incomplete.clone()], "meta": { "page": 1 } });
        apply("party_partner_list", &mut list, &with_the_employee()).unwrap();
        let item = &list["data"][0];
        assert!(
            item.get("document").is_none() && item.get("phone").is_none(),
            "{list}"
        );
        assert_eq!(item["incomplete"], true);
        assert_eq!(item["missing_fields"], json!(["document", "phone"]));
        assert_eq!(item["person_kind"], "individual");

        let mut one = json!({ "data": incomplete.clone() });
        apply("party_partner_get", &mut one, &with_the_employee()).unwrap();
        assert_eq!(one["data"], incomplete);
    }

    #[test]
    fn b5_an_employee_without_document_is_still_hidden_by_id_and_name_and_matches_no_blank_document()
     {
        let mut employees = Employees::default();
        employees
            .add(&[json!({ "id": partner_id(), "name": "Luiz Funcionário", "document": null })]);
        assert!(employees.documents.is_empty());

        let mut body = json!({ "data": [
            { "id": partner_id(), "name": "Luiz Funcionário", "document": null },
            { "id": "0192f0aa-0000-7000-8000-00000000bbbb", "name": "Produtor", "document": null,
              "partner_document": null },
        ], "meta": { "page": 1 } });
        apply("finance_title_list", &mut body, &employees).unwrap();
        assert_eq!(
            body["data"],
            json!([{ "id": "0192f0aa-0000-7000-8000-00000000bbbb", "name": "Produtor" }])
        );

        let mut one =
            json!({ "data": { "name": "Produtor", "document": null, "buyer_document": null } });
        apply("party_partner_get", &mut one, &employees).unwrap();
        assert_eq!(
            one["data"],
            json!({ "name": "Produtor", "document": null, "buyer_document": null })
        );
        let args = Map::from_iter([("search".to_owned(), json!("sem documento"))]);
        assert!(!employees.mentioned_in(&args));
    }
}
