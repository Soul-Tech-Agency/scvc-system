use crate::enterprise::entities::import::{MAX_IMPORT_ROWS, Problem};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Latin1,
}

impl Encoding {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Latin1 => "latin-1",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub encoding: Encoding,
    pub separator: char,
    pub header: Vec<String>,
    pub rows: Vec<(u32, Vec<String>)>,
}

pub fn decode(bytes: &[u8]) -> (String, Encoding) {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => (text.to_string(), Encoding::Utf8),
        Err(_) => (
            bytes.iter().map(|byte| char::from(*byte)).collect(),
            Encoding::Latin1,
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

fn records(text: &str, separator: char) -> Vec<(u32, Vec<String>)> {
    let mut records = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut line: u32 = 1;
    let mut start_line: u32 = 1;
    let mut chars = text.chars().peekable();
    let mut finish = |record: &mut Vec<String>, field: &mut String, start: u32| {
        record.push(std::mem::take(field));
        let fields = std::mem::take(record);
        if fields.iter().any(|value| !value.trim().is_empty()) {
            records.push((start, fields));
        }
    };
    while let Some(character) = chars.next() {
        match character {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if field.trim().is_empty() => {
                field.clear();
                quoted = true;
            }
            '\n' if !quoted => {
                finish(&mut record, &mut field, start_line);
                line += 1;
                start_line = line;
            }
            '\r' if !quoted => {}
            character if character == separator && !quoted => {
                record.push(std::mem::take(&mut field));
            }
            character => {
                if character == '\n' {
                    line += 1;
                }
                field.push(character);
            }
        }
    }
    finish(&mut record, &mut field, start_line);
    records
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
    let mut rows = records(&text, separator).into_iter();
    let Some((_, header)) = rows.next() else {
        return Err(Problem::error(
            None,
            None,
            "file_empty",
            "O arquivo não tem linhas.".to_string(),
        ));
    };
    let rows: Vec<(u32, Vec<String>)> = rows.collect();
    if rows.len() > MAX_IMPORT_ROWS {
        return Err(Problem::error(
            None,
            None,
            "too_many_rows",
            format!(
                "O arquivo passa de {MAX_IMPORT_ROWS} linhas. Divida a folha em arquivos menores."
            ),
        ));
    }
    Ok(Table {
        encoding,
        separator,
        header: header
            .into_iter()
            .map(|name| name.trim().to_string())
            .collect(),
        rows,
    })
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

        assert_eq!(table.separator, ';');
        assert_eq!(table.encoding, Encoding::Utf8);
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
        assert_eq!(latin.encoding, Encoding::Latin1);
        assert_eq!(latin.separator, ',');
        assert_eq!(latin.rows[0].1[0], "Operador de máquinas");

        let tabs = parse("cpf\tvalor\n1\t2\n".as_bytes()).unwrap();
        assert_eq!(tabs.separator, '\t');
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
    }
}
