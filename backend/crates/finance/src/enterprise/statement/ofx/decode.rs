use super::Unreadable;

const MAX_HEADER_LINES: usize = 32;
const MAX_PROLOG_BYTES: usize = 1024;

const KNOWN_CHARSETS: [&str; 21] = [
    "USASCII",
    "UTF-8",
    "UNICODE",
    "NONE",
    "1252",
    "ISO-8859-1",
    "ISO-8859-15",
    "437",
    "850",
    "860",
    "863",
    "865",
    "1250",
    "1251",
    "1253",
    "1254",
    "1255",
    "1256",
    "1257",
    "1258",
    "UTF-16",
];

const WINDOWS_1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Syntax {
    Sgml,
    Xml,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Charset {
    Windows1252,
    Utf8,
}

pub(super) struct Decoded {
    pub syntax: Syntax,
    pub body: String,
    pub first_line: usize,
}

pub(super) fn decode(bytes: &[u8]) -> Result<Decoded, Unreadable> {
    let start = leading_noise(bytes);
    let content = &bytes[start..];
    if content.starts_with(b"<?xml") {
        xml(content)
    } else if starts_with_ignore_case(content, b"OFXHEADER") {
        sgml(content)
    } else {
        Err(Unreadable::NotOfx)
    }
}

fn leading_noise(bytes: &[u8]) -> usize {
    let start = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        3
    } else {
        0
    };
    start
        + bytes[start..]
            .iter()
            .take_while(|byte| byte.is_ascii_whitespace())
            .count()
}

fn starts_with_ignore_case(bytes: &[u8], prefix: &[u8]) -> bool {
    bytes.len() >= prefix.len() && bytes[..prefix.len()].eq_ignore_ascii_case(prefix)
}

fn known(name: &str) -> Option<&'static str> {
    KNOWN_CHARSETS
        .iter()
        .find(|known| known.eq_ignore_ascii_case(name))
        .copied()
}

fn sgml(content: &[u8]) -> Result<Decoded, Unreadable> {
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut offset = 0;
    let mut line = 1;
    loop {
        let Some(length) = content[offset..].iter().position(|byte| *byte == b'\n') else {
            return Err(Unreadable::NotOfx);
        };
        let raw = content[offset..offset + length].trim_ascii();
        if raw.starts_with(b"<") {
            break;
        }
        offset += length + 1;
        line += 1;
        if raw.is_empty() {
            if fields.is_empty() {
                continue;
            }
            break;
        }
        let text = std::str::from_utf8(raw).map_err(|_| Unreadable::NotOfx)?;
        let (key, value) = text.split_once(':').ok_or(Unreadable::NotOfx)?;
        fields.push((key.trim().to_ascii_uppercase(), value.trim().to_string()));
        if fields.len() > MAX_HEADER_LINES {
            return Err(Unreadable::NotOfx);
        }
    }
    let field = |key: &str| {
        fields
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    };
    let version_ok = field("VERSION").is_some_and(|version| {
        version.len() == 3
            && version.starts_with('1')
            && version.bytes().all(|b| b.is_ascii_digit())
    });
    if field("OFXHEADER") != Some("100")
        || !field("DATA").is_some_and(|data| data.eq_ignore_ascii_case("OFXSGML"))
        || !version_ok
    {
        return Err(Unreadable::NotOfx);
    }
    if field("COMPRESSION").is_some_and(|compression| !compression.eq_ignore_ascii_case("NONE")) {
        return Err(Unreadable::Compressed);
    }
    let encoding = field("ENCODING").unwrap_or("").to_ascii_uppercase();
    let charset = field("CHARSET").unwrap_or("").to_ascii_uppercase();
    let chosen = match (encoding.as_str(), charset.as_str()) {
        ("USASCII", "1252" | "ISO-8859-1") => Charset::Windows1252,
        ("UTF-8", "NONE" | "UTF-8") => Charset::Utf8,
        ("USASCII" | "UTF-8", other) => return Err(Unreadable::UnsupportedEncoding(known(other))),
        (other, _) => return Err(Unreadable::UnsupportedEncoding(known(other))),
    };
    Ok(Decoded {
        syntax: Syntax::Sgml,
        body: decode_with(chosen, &content[offset..])?,
        first_line: line,
    })
}

fn xml(content: &[u8]) -> Result<Decoded, Unreadable> {
    let window = &content[..content.len().min(MAX_PROLOG_BYTES)];
    let end = window
        .windows(2)
        .position(|pair| pair == b"?>")
        .ok_or(Unreadable::NotOfx)?;
    let prolog = std::str::from_utf8(&content[..end]).map_err(|_| Unreadable::NotOfx)?;
    let chosen = match attribute(prolog, "encoding") {
        None => Charset::Utf8,
        Some(name) => match name.to_ascii_uppercase().as_str() {
            "UTF-8" | "UTF8" => Charset::Utf8,
            "WINDOWS-1252" | "CP1252" | "1252" | "ISO-8859-1" | "LATIN1" | "US-ASCII" => {
                Charset::Windows1252
            }
            other => return Err(Unreadable::UnsupportedEncoding(known(other))),
        },
    };
    let rest = &content[end + 2..];
    Ok(Decoded {
        syntax: Syntax::Xml,
        body: decode_with(chosen, rest)?,
        first_line: 1 + prolog.matches('\n').count(),
    })
}

fn attribute<'a>(prolog: &'a str, name: &str) -> Option<&'a str> {
    let at = prolog.find(name)?;
    let rest = prolog[at + name.len()..].trim_start().strip_prefix('=')?;
    let rest = rest.trim_start();
    let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let inner = &rest[1..];
    inner.find(quote).map(|close| &inner[..close])
}

fn decode_with(charset: Charset, bytes: &[u8]) -> Result<String, Unreadable> {
    match charset {
        Charset::Utf8 => String::from_utf8(bytes.to_vec()).map_err(|_| Unreadable::BadEncoding),
        Charset::Windows1252 => Ok(bytes.iter().map(|byte| windows_1252(*byte)).collect()),
    }
}

fn windows_1252(byte: u8) -> char {
    match byte {
        0x80..=0x9F => WINDOWS_1252_HIGH[usize::from(byte - 0x80)],
        other => char::from(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_every_windows_1252_byte_to_its_character() {
        assert_eq!(windows_1252(0xC7), 'Ç');
        assert_eq!(windows_1252(0xE3), 'ã');
        assert_eq!(windows_1252(0x80), '€');
        assert_eq!(windows_1252(0x96), '–');
        assert_eq!(windows_1252(b'A'), 'A');
    }

    #[test]
    fn reads_the_encoding_of_an_xml_prolog() {
        assert_eq!(
            attribute("<?xml version=\"1.0\" encoding='UTF-8'", "encoding"),
            Some("UTF-8")
        );
        assert_eq!(attribute("<?xml version=\"1.0\"", "encoding"), None);
    }

    #[test]
    fn names_only_known_charsets() {
        assert_eq!(known("437"), Some("437"));
        assert_eq!(known("iso-8859-1"), Some("ISO-8859-1"));
        assert_eq!(known("CPF 123"), None);
    }
}
