use std::collections::HashSet;

use crate::enterprise::entities::import::{MAX_IMPORT_ROWS, Problem};

pub const MAX_FIELDS: usize = 64;

const WINDOWS_1252: [char; 32] = [
    '\u{20AC}', '\u{FFFD}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{FFFD}', '\u{017D}', '\u{FFFD}',
    '\u{FFFD}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{FFFD}', '\u{017E}', '\u{0178}',
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Windows1252,
}

impl Encoding {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Windows1252 => "windows-1252",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// `None`, as the separator, when the file is an Excel sheet.
    pub encoding: Option<Encoding>,
    pub separator: Option<char>,
    pub header: Vec<String>,
    pub rows: Vec<(u32, Vec<String>)>,
    /// What the person must know about an Excel sheet, besides its cells.
    pub warnings: Vec<Problem>,
    /// The number and column of each cell Excel shows with leading zeros its number doesn't have.
    pub lost_zeros: HashSet<(u32, usize)>,
}

impl Table {
    pub fn new(
        encoding: Option<Encoding>,
        separator: Option<char>,
        records: Vec<(u32, Vec<String>)>,
    ) -> Result<Self, Problem> {
        let mut rows = records.into_iter();
        let Some((_, header)) = rows.next() else {
            return Err(Problem::error(
                None,
                None,
                "file_empty",
                "O arquivo não tem linhas.".to_string(),
            ));
        };
        Ok(Self {
            encoding,
            separator,
            header: header
                .into_iter()
                .map(|name| name.trim().to_string())
                .collect(),
            rows: rows.collect(),
            warnings: Vec::new(),
            lost_zeros: HashSet::new(),
        })
    }
}

fn windows_1252(byte: u8) -> char {
    match byte {
        0x80..=0x9F => WINDOWS_1252[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

pub fn decode(bytes: &[u8]) -> (String, Encoding) {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_string(), Encoding::Utf8),
        Err(_) => (
            bytes.iter().map(|byte| windows_1252(*byte)).collect(),
            Encoding::Windows1252,
        ),
    }
}

fn detect_separator(text: &str) -> char {
    let mut counts = [(';', 0usize), ('\t', 0), (',', 0)];
    let mut quoted = false;
    for character in text.chars() {
        match character {
            '"' => quoted = !quoted,
            '\n' | '\r' if !quoted => break,
            _ if !quoted => {
                for (separator, count) in counts.iter_mut() {
                    if character == *separator {
                        *count += 1;
                    }
                }
            }
            _ => {}
        }
    }
    counts
        .iter()
        .rev()
        .max_by_key(|(_, count)| *count)
        .filter(|(_, count)| *count > 0)
        .map_or(';', |(separator, _)| *separator)
}

pub(super) fn too_many_rows() -> Problem {
    Problem::error(
        None,
        None,
        "too_many_rows",
        format!("O arquivo passa de {MAX_IMPORT_ROWS} linhas. Divida a folha em arquivos menores."),
    )
}

pub(super) fn too_many_columns(row: u32) -> Problem {
    Problem::error(
        Some(row),
        None,
        "too_many_columns",
        format!("A linha tem mais de {MAX_FIELDS} colunas. Use o modelo da folha."),
    )
}

struct Reader {
    records: Vec<(u32, Vec<String>)>,
    record: Vec<String>,
    field: String,
    start_line: u32,
}

impl Reader {
    fn push_field(&mut self) -> Result<(), Problem> {
        if self.record.len() >= MAX_FIELDS {
            return Err(too_many_columns(self.start_line));
        }
        self.record.push(std::mem::take(&mut self.field));
        Ok(())
    }

    fn finish(&mut self) -> Result<(), Problem> {
        self.push_field()?;
        let fields = std::mem::take(&mut self.record);
        if fields.iter().any(|value| !value.trim().is_empty()) {
            if self.records.len() > MAX_IMPORT_ROWS {
                return Err(too_many_rows());
            }
            self.records.push((self.start_line, fields));
        }
        Ok(())
    }
}

fn records(text: &str, separator: char) -> Result<Vec<(u32, Vec<String>)>, Problem> {
    let mut reader = Reader {
        records: Vec::new(),
        record: Vec::new(),
        field: String::new(),
        start_line: 1,
    };
    let mut quoted = false;
    let mut line: u32 = 1;
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                reader.field.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if reader.field.trim().is_empty() => {
                reader.field.clear();
                quoted = true;
            }
            '\n' if !quoted => {
                reader.finish()?;
                line += 1;
                reader.start_line = line;
            }
            '\r' if !quoted => {}
            character if character == separator && !quoted => reader.push_field()?,
            character => {
                if character == '\n' {
                    line += 1;
                }
                reader.field.push(character);
            }
        }
    }
    reader.finish()?;
    Ok(reader.records)
}

pub fn parse(bytes: &[u8]) -> Result<Table, Problem> {
    let (text, encoding) = decode(bytes);
    if text.contains('\0') {
        return Err(Problem::error(
            None,
            None,
            "file_unreadable",
            "O arquivo não parece um CSV. Use o modelo da folha.".to_string(),
        ));
    }
    let separator = detect_separator(&text);
    Table::new(Some(encoding), Some(separator), records(&text, separator)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_the_separator_and_reads_quotes_and_line_numbers() {
        let table = parse(
            b"cpf;nome;valor\r\n52998224725;\"Silva; Jo\"\"\xc3\xa3o\";1.234,56\r\n\r\n;;\n11144477735;Ana;10\n",
        )
        .unwrap();

        assert_eq!(table.separator, Some(';'));
        assert_eq!(table.encoding, Some(Encoding::Utf8));
        assert_eq!(table.header, ["cpf", "nome", "valor"]);
        assert_eq!(
            table.rows,
            [
                (
                    2,
                    vec![
                        "52998224725".to_string(),
                        "Silva; Jo\"ão".to_string(),
                        "1.234,56".to_string()
                    ]
                ),
                (
                    5,
                    vec![
                        "11144477735".to_string(),
                        "Ana".to_string(),
                        "10".to_string()
                    ]
                ),
            ]
        );
    }

    #[test]
    fn falls_back_to_latin1_and_detects_commas_and_tabs() {
        let latin = parse(b"cargo,valor\nOperador de m\xe1quinas,10.5\n").unwrap();
        assert_eq!(latin.encoding, Some(Encoding::Windows1252));
        assert_eq!(latin.separator, Some(','));
        assert_eq!(latin.rows[0].1[0], "Operador de máquinas");

        let tabs = parse("cpf\tvalor\n1\t2\n".as_bytes()).unwrap();
        assert_eq!(tabs.separator, Some('\t'));
    }

    #[test]
    fn refuses_an_empty_file_binary_content_and_too_many_rows() {
        assert_eq!(parse(b"").unwrap_err().code, "file_empty");
        assert_eq!(parse(b"a\0b").unwrap_err().code, "file_unreadable");
        let mut big = String::from("cpf\n");
        for _ in 0..=MAX_IMPORT_ROWS {
            big.push_str("1\n");
        }
        assert_eq!(parse(big.as_bytes()).unwrap_err().code, "too_many_rows");
        let wide = format!("{}\n", ";".repeat(MAX_FIELDS));
        assert_eq!(parse(wide.as_bytes()).unwrap_err().code, "too_many_columns");
        let exact = format!("{}\n", ";".repeat(MAX_FIELDS - 1));
        assert!(parse(format!("a{exact}").as_bytes()).is_ok());
    }

    #[test]
    fn windows_1252_punctuation_is_decoded() {
        let table = parse(b"cargo;valor\nOpera\xe7\xe3o \x96 \x93turno\x94;1\n").unwrap();

        assert_eq!(table.encoding, Some(Encoding::Windows1252));
        assert_eq!(
            table.rows[0].1[0],
            "Operação \u{2013} \u{201C}turno\u{201D}"
        );
    }
}
