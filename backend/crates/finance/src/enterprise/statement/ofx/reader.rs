use super::Unreadable;
use super::decode::Syntax;

pub const MAX_DEPTH: usize = 32;
pub const MAX_TAG_BYTES: usize = 32;
pub const MAX_VALUE_BYTES: usize = 1024;
const MAX_MARKUP_BYTES: usize = 256;

const AGGREGATES: [&str; 40] = [
    "OFX",
    "SIGNONMSGSRSV1",
    "SONRS",
    "STATUS",
    "FI",
    "SIGNUPMSGSRSV1",
    "BANKMSGSRSV1",
    "CREDITCARDMSGSRSV1",
    "INVSTMTMSGSRSV1",
    "STMTTRNRS",
    "STMTRS",
    "CCSTMTTRNRS",
    "CCSTMTRS",
    "STMTENDTRNRS",
    "STMTENDRS",
    "BANKACCTFROM",
    "BANKACCTTO",
    "CCACCTFROM",
    "CCACCTTO",
    "BANKTRANLIST",
    "STMTTRN",
    "PAYEE",
    "CURRENCY",
    "ORIGCURRENCY",
    "LEDGERBAL",
    "AVAILBAL",
    "BALLIST",
    "BAL",
    "MKTGINFO",
    "CLOSING",
    "IMAGEDATA",
    "EXTBANKDESC",
    "MSGSETLIST",
    "MSGSETCORE",
    "SIGNONINFOLIST",
    "SIGNONINFO",
    "ACCTINFORS",
    "ACCTINFO",
    "BANKACCTINFO",
    "PROFRS",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Node<'a> {
    Open(&'a str),
    Close(&'a str),
    Leaf {
        name: &'a str,
        value: String,
        line: usize,
    },
}

enum Token<'a> {
    Open { name: &'a str, empty: bool },
    Close(&'a str),
    Text(&'a str),
}

pub(super) struct Reader<'a> {
    text: &'a str,
    position: usize,
    line: usize,
    syntax: Syntax,
    stack: Vec<&'a str>,
    pending: Option<(Token<'a>, usize)>,
}

impl<'a> Reader<'a> {
    pub(super) fn new(text: &'a str, first_line: usize, syntax: Syntax) -> Self {
        Self {
            text,
            position: 0,
            line: first_line,
            syntax,
            stack: Vec::new(),
            pending: None,
        }
    }

    pub(super) fn stack(&self) -> &[&'a str] {
        &self.stack
    }

    pub(super) fn next_node(&mut self) -> Result<Option<Node<'a>>, Unreadable> {
        loop {
            let Some((token, line)) = self.next_token()? else {
                if !self.stack.is_empty() {
                    return Err(Unreadable::Malformed);
                }
                return Ok(None);
            };
            match token {
                Token::Text(text) => {
                    if !text.trim().is_empty() {
                        return Err(Unreadable::Malformed);
                    }
                }
                Token::Close(name) => {
                    if self.stack.last() != Some(&name) {
                        return Err(Unreadable::Malformed);
                    }
                    self.stack.pop();
                    return Ok(Some(Node::Close(name)));
                }
                Token::Open { name, empty: true } => {
                    return Ok(Some(Node::Leaf {
                        name,
                        value: String::new(),
                        line,
                    }));
                }
                Token::Open { name, empty: false } => return self.after_open(name, line).map(Some),
            }
        }
    }

    fn after_open(&mut self, name: &'a str, line: usize) -> Result<Node<'a>, Unreadable> {
        let text = match self.next_token()? {
            Some((Token::Text(text), _)) => text,
            Some(other) => {
                self.pending = Some(other);
                ""
            }
            None => "",
        };
        let closes_here = match self.peek_token()? {
            Some((Token::Close(closing), _)) => *closing == name,
            _ => false,
        };
        if closes_here {
            self.pending = None;
            return self.leaf(name, text, line);
        }
        if !text.trim().is_empty() {
            return self.leaf(name, text, line);
        }
        if self.syntax == Syntax::Sgml && !AGGREGATES.contains(&name) {
            return self.leaf(name, "", line);
        }
        self.stack.push(name);
        if self.stack.len() > MAX_DEPTH {
            return Err(Unreadable::Malformed);
        }
        Ok(Node::Open(name))
    }

    fn leaf(&self, name: &'a str, raw: &str, line: usize) -> Result<Node<'a>, Unreadable> {
        let raw = raw.trim_end_matches(['\r', '\n']);
        if raw.len() > MAX_VALUE_BYTES {
            return Err(Unreadable::Malformed);
        }
        Ok(Node::Leaf {
            name,
            value: entities(raw, self.syntax)?,
            line,
        })
    }

    fn peek_token(&mut self) -> Result<Option<&(Token<'a>, usize)>, Unreadable> {
        if self.pending.is_none() {
            self.pending = self.scan()?;
        }
        Ok(self.pending.as_ref())
    }

    fn next_token(&mut self) -> Result<Option<(Token<'a>, usize)>, Unreadable> {
        match self.pending.take() {
            Some(token) => Ok(Some(token)),
            None => self.scan(),
        }
    }

    fn advance(&mut self, length: usize) {
        let consumed = &self.text[self.position..self.position + length];
        self.line += consumed.matches('\n').count();
        self.position += length;
    }

    fn scan(&mut self) -> Result<Option<(Token<'a>, usize)>, Unreadable> {
        loop {
            let rest = &self.text[self.position..];
            if rest.is_empty() {
                return Ok(None);
            }
            let line = self.line;
            if !rest.starts_with('<') {
                let length = rest.find('<').unwrap_or(rest.len());
                let text = &rest[..length];
                self.advance(length);
                return Ok(Some((Token::Text(text), line)));
            }
            if rest.starts_with("<?") {
                let end = rest.find("?>").ok_or(Unreadable::Malformed)?;
                self.advance(end + 2);
                continue;
            }
            if rest.starts_with("<!--") && self.syntax == Syntax::Xml {
                let end = rest.find("-->").ok_or(Unreadable::Malformed)?;
                self.advance(end + 3);
                continue;
            }
            if rest.starts_with("<!") {
                return Err(Unreadable::Malformed);
            }
            let end = rest.as_bytes()[..rest.len().min(MAX_MARKUP_BYTES)]
                .iter()
                .position(|byte| *byte == b'>')
                .ok_or(Unreadable::Malformed)?;
            let inside = &rest[1..end];
            self.advance(end + 1);
            let token = match inside.strip_prefix('/') {
                Some(name) => Token::Close(tag_name(name.trim())?),
                None => {
                    let (inside, empty) = match inside.strip_suffix('/') {
                        Some(inside) if self.syntax == Syntax::Xml => (inside, true),
                        _ => (inside, false),
                    };
                    let name_end = inside
                        .find(|c: char| c.is_ascii_whitespace())
                        .unwrap_or(inside.len());
                    if self.syntax == Syntax::Sgml && name_end != inside.len() {
                        return Err(Unreadable::Malformed);
                    }
                    Token::Open {
                        name: tag_name(&inside[..name_end])?,
                        empty,
                    }
                }
            };
            return Ok(Some((token, line)));
        }
    }
}

fn tag_name(name: &str) -> Result<&str, Unreadable> {
    let valid = !name.is_empty()
        && name.len() <= MAX_TAG_BYTES
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
    if valid {
        Ok(name)
    } else {
        Err(Unreadable::Malformed)
    }
}

fn entities(raw: &str, syntax: Syntax) -> Result<String, Unreadable> {
    if !raw.contains('&') {
        return Ok(raw.to_string());
    }
    let mut value = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        value.push_str(&rest[..at]);
        rest = &rest[at..];
        let reference = rest
            .find(';')
            .filter(|end| *end <= 12)
            .map(|end| &rest[1..end]);
        let decoded = reference.and_then(entity);
        match (decoded, reference) {
            (Some(character), Some(name)) => {
                value.push(character);
                rest = &rest[name.len() + 2..];
            }
            _ if syntax == Syntax::Xml => return Err(Unreadable::Malformed),
            _ => {
                value.push('&');
                rest = &rest[1..];
            }
        }
    }
    value.push_str(rest);
    Ok(value)
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nodes(text: &str, syntax: Syntax) -> Result<Vec<Node<'_>>, Unreadable> {
        let mut reader = Reader::new(text, 1, syntax);
        let mut nodes = Vec::new();
        while let Some(node) = reader.next_node()? {
            nodes.push(node);
        }
        Ok(nodes)
    }

    fn leaf(name: &str, value: &str, line: usize) -> Node<'static> {
        Node::Leaf {
            name: Box::leak(name.to_string().into_boxed_str()),
            value: value.to_string(),
            line,
        }
    }

    #[test]
    fn reads_closed_and_open_leaves_alike() {
        let closed = nodes("<OFX>\n<B>1</B>\n<C>x </C>\n</OFX>", Syntax::Sgml).unwrap();
        let open = nodes("<OFX>\n<B>1\n<C>x \n</OFX>", Syntax::Sgml).unwrap();
        assert_eq!(
            closed,
            vec![
                Node::Open("OFX"),
                leaf("B", "1", 2),
                leaf("C", "x ", 3),
                Node::Close("OFX")
            ]
        );
        assert_eq!(open, closed);
    }

    #[test]
    fn refuses_an_unclosed_or_crossed_aggregate() {
        assert_eq!(
            nodes("<OFX>\n<STMTRS>\n<C>1</C>\n</OFX>", Syntax::Sgml),
            Err(Unreadable::Malformed)
        );
        assert_eq!(
            nodes("<OFX>\n<B>1</B>\n", Syntax::Sgml),
            Err(Unreadable::Malformed)
        );
        assert_eq!(nodes("</OFX>", Syntax::Sgml), Err(Unreadable::Malformed));
    }

    #[test]
    fn counts_depth_by_aggregates_only() {
        let deep = |depth: usize| {
            format!(
                "{}<L>1{}",
                "<OFX>\n".repeat(depth),
                "</OFX>\n".repeat(depth)
            )
        };
        assert!(nodes(&deep(MAX_DEPTH), Syntax::Sgml).is_ok());
        assert_eq!(
            nodes(&deep(MAX_DEPTH + 1), Syntax::Sgml),
            Err(Unreadable::Malformed)
        );
    }

    #[test]
    fn limits_tag_names_and_values() {
        let tag = "T".repeat(MAX_TAG_BYTES);
        assert!(nodes(&format!("<OFX><{tag}>1</{tag}></OFX>"), Syntax::Sgml).is_ok());
        let long = "T".repeat(MAX_TAG_BYTES + 1);
        assert_eq!(
            nodes(&format!("<OFX><{long}>1</{long}></OFX>"), Syntax::Sgml),
            Err(Unreadable::Malformed)
        );
        let value = "v".repeat(MAX_VALUE_BYTES);
        assert!(nodes(&format!("<OFX><B>{value}</B></OFX>"), Syntax::Sgml).is_ok());
        let over = "v".repeat(MAX_VALUE_BYTES + 1);
        assert_eq!(
            nodes(&format!("<OFX><B>{over}</B></OFX>"), Syntax::Sgml),
            Err(Unreadable::Malformed)
        );
    }

    #[test]
    fn reads_an_empty_open_leaf_as_an_empty_value() {
        assert_eq!(
            nodes("<OFX>\n<MEMO>\n<NAME>X</NAME>\n</OFX>", Syntax::Sgml).unwrap(),
            vec![
                Node::Open("OFX"),
                leaf("MEMO", "", 2),
                leaf("NAME", "X", 3),
                Node::Close("OFX")
            ]
        );
    }

    #[test]
    fn refuses_a_doctype_and_unknown_entities_in_xml() {
        assert_eq!(
            nodes("<!DOCTYPE x [<!ENTITY e \"y\">]><OFX></OFX>", Syntax::Xml),
            Err(Unreadable::Malformed)
        );
        assert_eq!(
            nodes("<OFX><B>&e;</B></OFX>", Syntax::Xml),
            Err(Unreadable::Malformed)
        );
        assert_eq!(
            nodes("<OFX><B>a &amp; b &#67;&#x43;</B></OFX>", Syntax::Xml).unwrap()[1],
            leaf("B", "a & b CC", 1)
        );
    }

    #[test]
    fn keeps_an_unknown_ampersand_in_sgml() {
        assert_eq!(
            nodes("<OFX><B>A & B &amp; C</B></OFX>", Syntax::Sgml).unwrap()[1],
            leaf("B", "A & B & C", 1)
        );
    }

    #[test]
    fn skips_processing_instructions_and_xml_comments() {
        assert_eq!(
            nodes("<?OFX x?><!-- c --><OFX><B/></OFX>", Syntax::Xml).unwrap(),
            vec![Node::Open("OFX"), leaf("B", "", 1), Node::Close("OFX")]
        );
    }
}
