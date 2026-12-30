//! The first visible sheet of an `.xlsx`, as the rows its text file would give. Nothing in it is
//! run or fetched: a formula is the value Excel saved. The caller checks the archive with
//! `office_type` before.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use chrono::{Days, NaiveDate};
use roxmltree::{Document, Node};
use shared_kernel::nfe::depth;
use zip::ZipArchive;

use super::csv::{MAX_FIELDS, Table, too_many_columns, too_many_rows};
use crate::enterprise::entities::import::{MAX_IMPORT_BYTES, MAX_IMPORT_ROWS, Problem};

const MAX_PART_BYTES: u64 = 10 * 1024 * 1024;

type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    General,
    Decimals(i32),
    Percent,
    Date,
}

struct Workbook {
    sheet: String,
    strings: Vec<String>,
    formats: Vec<Format>,
    epoch: NaiveDate,
}

pub fn unreadable() -> Problem {
    Problem::error(
        None,
        None,
        "file_unreadable",
        "Não foi possível ler a planilha. Ela pode estar danificada, ter macros ou ser grande demais. Deixe só a folha na primeira aba e salve como .xlsx, ou salve como .csv."
            .to_string(),
    )
}

fn cell_problem(code: &str, message: &str) -> Problem {
    Problem::error(None, None, code, message.to_string())
}

fn part(archive: &mut Archive<'_>, name: &str) -> Option<String> {
    let mut xml = Vec::new();
    archive
        .by_name(name)
        .ok()?
        .take(MAX_PART_BYTES + 1)
        .read_to_end(&mut xml)
        .ok()?;
    if xml.len() as u64 > MAX_PART_BYTES || !depth::within_spreadsheet_limits(&xml) {
        return None;
    }
    String::from_utf8(xml).ok()
}

fn document(xml: &str) -> Option<Document<'_>> {
    Document::parse(xml.trim_start_matches('\u{feff}')).ok()
}

fn children<'a, 'i: 'a>(
    node: Node<'a, 'i>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children()
        .filter(move |child| child.has_tag_name(name))
}

fn child<'a, 'i: 'a>(node: Node<'a, 'i>, name: &'static str) -> Option<Node<'a, 'i>> {
    children(node, name).next()
}

/// The text of a `si` or an `is`: whole, or in formatted runs; the phonetic guide is left out.
fn rich_text(node: Node<'_, '_>) -> String {
    children(node, "t")
        .chain(children(node, "r").flat_map(|run| children(run, "t")))
        .filter_map(|text| text.text())
        .collect()
}

fn format_of(code: &str) -> Format {
    let mut plain = String::new();
    let mut characters = code.chars();
    while let Some(character) = characters.next() {
        match character {
            ';' => break,
            '"' => {
                characters.by_ref().find(|next| *next == '"');
            }
            '[' => {
                characters.by_ref().find(|next| *next == ']');
            }
            '\\' | '_' | '*' => {
                characters.next();
            }
            other => plain.push(other.to_ascii_lowercase()),
        }
    }
    if plain.contains('%') {
        Format::Percent
    } else if plain.contains(['y', 'd']) {
        Format::Date
    } else if plain.contains("e+") || !plain.contains(['0', '#']) {
        Format::General
    } else {
        let decimals = plain.split_once('.').map_or(0, |(_, after)| {
            after
                .chars()
                .take_while(|digit| matches!(digit, '0' | '#' | '?'))
                .take(9)
                .count()
        });
        Format::Decimals(decimals as i32)
    }
}

fn built_in_format(id: u32) -> Format {
    match id {
        14..=17 | 22 => Format::Date,
        9 | 10 => Format::Percent,
        1 | 3 | 5 | 6 | 37 | 38 | 41 | 42 => Format::Decimals(0),
        2 | 4 | 7 | 8 | 39 | 40 | 43 | 44 => Format::Decimals(2),
        _ => Format::General,
    }
}

fn formats(xml: &str) -> Option<Vec<Format>> {
    let document = document(xml)?;
    let root = document.root_element();
    let mut custom = HashMap::new();
    for format in child(root, "numFmts")
        .into_iter()
        .flat_map(|list| children(list, "numFmt"))
    {
        custom.insert(
            format.attribute("numFmtId")?.parse::<u32>().ok()?,
            format_of(format.attribute("formatCode")?),
        );
    }
    child(root, "cellXfs")
        .into_iter()
        .flat_map(|list| children(list, "xf"))
        .map(|style| {
            let id: u32 = style.attribute("numFmtId").unwrap_or("0").parse().ok()?;
            Some(
                custom
                    .get(&id)
                    .copied()
                    .unwrap_or_else(|| built_in_format(id)),
            )
        })
        .collect()
}

/// Excel shows and keeps 15 digits; the rest is noise of the binary number.
fn fifteen_digits(value: f64) -> f64 {
    format!("{value:.14e}").parse().unwrap_or(value)
}

/// With a decimal comma, so that `30.125` is never read as thousands.
fn brazilian(value: f64) -> String {
    // Adding zero turns -0 into 0.
    (value + 0.0).to_string().replace('.', ",")
}

fn rounded(value: f64, decimals: i32) -> f64 {
    let scale = 10_f64.powi(decimals);
    fifteen_digits(fifteen_digits(value * scale).round() / scale)
}

fn month(date: NaiveDate) -> String {
    date.format("%m/%Y").to_string()
}

/// `C12` → 2.
fn column_index(reference: &str) -> Option<usize> {
    reference
        .bytes()
        .take_while(u8::is_ascii_uppercase)
        .take(4)
        .fold(0usize, |total, letter| {
            total * 26 + usize::from(letter - b'A') + 1
        })
        .checked_sub(1)
}

/// 2 → `C`.
fn column_name(index: usize) -> String {
    let last = char::from(b'A' + (index % 26) as u8);
    match index / 26 {
        0 => last.to_string(),
        rest => format!("{}{last}", column_name(rest - 1)),
    }
}

impl Workbook {
    fn open(archive: &mut Archive<'_>) -> Option<Self> {
        let xml = part(archive, "xl/workbook.xml")?;
        let book = document(&xml)?;
        let root = book.root_element();
        let sheet = children(child(root, "sheets")?, "sheet")
            .find(|sheet| !matches!(sheet.attribute("state"), Some("hidden" | "veryHidden")))?;
        let sheet_id = sheet
            .attributes()
            .find(|attribute| attribute.name() == "id" && attribute.namespace().is_some())?
            .value();
        let since_1904 = child(root, "workbookPr")
            .and_then(|properties| properties.attribute("date1904"))
            .is_some_and(|value| matches!(value, "1" | "true"));

        let xml = part(archive, "xl/_rels/workbook.xml.rels")?;
        let relations = document(&xml)?;
        let target = |wanted: &dyn Fn(&Node<'_, '_>) -> bool| {
            children(relations.root_element(), "Relationship")
                .find(|relation| wanted(relation))
                .and_then(|relation| relation.attribute("Target"))
                .map(|target| match target.strip_prefix('/') {
                    Some(absolute) => absolute.to_string(),
                    None => format!("xl/{target}"),
                })
        };
        let of_type = |kind: &str| {
            target(&|relation| {
                relation
                    .attribute("Type")
                    .is_some_and(|name| name.ends_with(kind))
            })
        };

        let strings = match of_type("/sharedStrings") {
            Some(name) => {
                let xml = part(archive, &name)?;
                let document = document(&xml)?;
                children(document.root_element(), "si")
                    .map(rich_text)
                    .collect()
            }
            None => Vec::new(),
        };
        let formats = match of_type("/styles") {
            Some(name) => formats(&part(archive, &name)?)?,
            None => Vec::new(),
        };
        let sheet = target(&|relation| relation.attribute("Id") == Some(sheet_id))?;
        Some(Self {
            sheet: part(archive, &sheet)?,
            strings,
            formats,
            epoch: if since_1904 {
                NaiveDate::from_ymd_opt(1904, 1, 1)?
            } else {
                NaiveDate::from_ymd_opt(1899, 12, 30)?
            },
        })
    }

    fn number(&self, raw: &str, style: Option<&str>) -> Option<String> {
        let value: f64 = raw.parse().ok().filter(|value: &f64| value.is_finite())?;
        let value = fifteen_digits(value);
        let format = match style {
            Some(style) => self.formats.get(style.parse::<usize>().ok()?).copied(),
            None => None,
        }
        .unwrap_or(Format::General);
        match format {
            Format::General => Some(brazilian(value)),
            // Cents hidden by the cell's format are kept.
            Format::Decimals(decimals) => Some(brazilian(rounded(value, decimals.max(2)))),
            Format::Percent => Some(format!("{}%", brazilian(fifteen_digits(value * 100.0)))),
            Format::Date => self
                .epoch
                .checked_add_days(Days::new(value.floor() as u64))
                .map(month),
        }
    }

    fn text(&self, cell: Node<'_, '_>) -> Result<String, Problem> {
        let raw = child(cell, "v").map(|value| value.text().unwrap_or_default());
        let kind = cell.attribute("t").unwrap_or("n");
        if kind == "inlineStr" {
            return Ok(child(cell, "is").map(rich_text).unwrap_or_default());
        }
        if kind == "str"
            && let Some(raw) = raw
        {
            return Ok(raw.to_string());
        }
        let raw = raw.unwrap_or_default().trim();
        if raw.is_empty() {
            return if child(cell, "f").is_some() {
                Err(cell_problem(
                    "formula_without_value",
                    "a fórmula não tem resultado salvo. Abra o arquivo no Excel, salve e envie de novo.",
                ))
            } else {
                Ok(String::new())
            };
        }
        match kind {
            "n" => self.number(raw, cell.attribute("s")),
            "s" => raw
                .parse::<usize>()
                .ok()
                .and_then(|index| self.strings.get(index).cloned()),
            "b" => Some(if raw == "1" { "VERDADEIRO" } else { "FALSO" }.to_string()),
            "d" => raw
                .get(..10)
                .and_then(|date| date.parse::<NaiveDate>().ok())
                .map(month),
            "e" => {
                return Err(cell_problem(
                    "cell_error",
                    "o Excel mostra um erro. Corrija a fórmula ou digite o valor.",
                ));
            }
            _ => None,
        }
        .ok_or_else(unreadable)
    }

    fn rows(&self) -> Result<Vec<(u32, Vec<String>)>, Problem> {
        let document = document(&self.sheet).ok_or_else(unreadable)?;
        let data = child(document.root_element(), "sheetData").ok_or_else(unreadable)?;
        let mut rows: Vec<(u32, Vec<String>)> = Vec::new();
        let mut last = 0u32;
        let mut size = 0usize;
        for row in children(data, "row") {
            last = match row.attribute("r") {
                Some(number) => number.parse().ok(),
                None => last.checked_add(1),
            }
            .filter(|number| *number > last)
            .ok_or_else(unreadable)?;
            let mut values = Vec::new();
            let mut next = 0;
            for cell in children(row, "c") {
                let index = match cell.attribute("r") {
                    Some(reference) => column_index(reference),
                    None => Some(next),
                }
                .filter(|index| *index >= next)
                .ok_or_else(unreadable)?;
                next = index + 1;
                let value = self.text(cell).map_err(|problem| Problem {
                    row: Some(last),
                    message: format!("Célula {}{last}: {}", column_name(index), problem.message),
                    ..problem
                })?;
                // A shared text repeats for free in the file, but not here.
                size += value.len();
                if size as u64 > MAX_IMPORT_BYTES {
                    return Err(unreadable());
                }
                if value.trim().is_empty() {
                    continue;
                }
                if index >= MAX_FIELDS {
                    return Err(too_many_columns(last));
                }
                values.resize(index, String::new());
                values.push(value);
            }
            if values.is_empty() {
                continue;
            }
            if rows.len() > MAX_IMPORT_ROWS {
                return Err(too_many_rows());
            }
            rows.push((last, values));
        }
        Ok(rows)
    }
}

pub fn parse(bytes: &[u8]) -> Result<Table, Problem> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| unreadable())?;
    let book = Workbook::open(&mut archive).ok_or_else(unreadable)?;
    Table::new(None, None, book.rows()?)
}

#[cfg(test)]
#[path = "xlsx_tests.rs"]
pub(crate) mod tests;
