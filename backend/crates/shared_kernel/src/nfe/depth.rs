pub const MAX_DEPTH: usize = 64;
pub const MAX_ATTRIBUTES: usize = 64;
pub const MAX_NAMESPACES_PER_ELEMENT: usize = 4;
pub const MAX_NAMESPACES: usize = 16;
/// The bytes of all the tags that declare a namespace: a parser compares its URI once for each pair
/// of attributes that use it.
pub const MAX_NAMESPACE_TAG_BYTES: usize = 4 * 1024;
pub const MAX_ELEMENTS: usize = 100_000;

#[derive(Clone, Copy)]
struct Limits {
    attributes: usize,
    namespace_tag_bytes: usize,
    namespaces_per_element: usize,
    namespaces: usize,
    elements: usize,
}

const STRICT: Limits = Limits {
    attributes: MAX_ATTRIBUTES,
    namespace_tag_bytes: MAX_NAMESPACE_TAG_BYTES,
    namespaces_per_element: MAX_NAMESPACES_PER_ELEMENT,
    namespaces: MAX_NAMESPACES,
    elements: MAX_ELEMENTS,
};

pub const MAX_SPREADSHEET_ELEMENTS: usize = 300_000;

const SPREADSHEET: Limits = Limits {
    namespace_tag_bytes: 8 * MAX_NAMESPACE_TAG_BYTES,
    namespaces_per_element: 64,
    namespaces: 256,
    elements: MAX_SPREADSHEET_ELEMENTS,
    ..STRICT
};

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn tag_end(markup: &[u8]) -> Option<usize> {
    let mut quote = None;
    for (index, byte) in markup.iter().enumerate() {
        match quote {
            Some(open) if *byte == open => quote = None,
            Some(_) => {}
            None if *byte == b'"' || *byte == b'\'' => quote = Some(*byte),
            None if *byte == b'>' => return Some(index),
            None => {}
        }
    }
    None
}

fn is_namespace(name: &[u8]) -> bool {
    name == b"xmlns" || name.starts_with(b"xmlns:")
}

fn attribute_counts(markup: &[u8]) -> (usize, usize) {
    let mut quote = None;
    let mut attributes = 0;
    let mut namespaces = 0;
    let mut word: Option<usize> = None;
    let mut last_word: &[u8] = &[];
    for (index, byte) in markup.iter().enumerate() {
        match quote {
            Some(open) if *byte == open => quote = None,
            Some(_) => {}
            None if *byte == b'"' || *byte == b'\'' => {
                quote = Some(*byte);
                word = None;
                last_word = &[];
            }
            None if *byte == b'=' => {
                let name = word.map_or(last_word, |start| &markup[start..index]);
                attributes += 1;
                if is_namespace(name) {
                    namespaces += 1;
                }
                word = None;
                last_word = &[];
            }
            None if byte.is_ascii_whitespace() || *byte == b'/' => {
                if let Some(start) = word.take() {
                    last_word = &markup[start..index];
                }
            }
            None => {
                word.get_or_insert(index);
            }
        }
    }
    (attributes, namespaces)
}

pub fn within_limit(bytes: &[u8]) -> bool {
    scan(bytes, None)
}

pub fn within_limits(bytes: &[u8]) -> bool {
    scan(bytes, Some(STRICT))
}

/// For a part of an `.xlsx`: Excel declares about ten namespaces on its roots and two for each data
/// bar, and 5,000 rows pass the elements of a NF-e.
pub fn within_spreadsheet_limits(bytes: &[u8]) -> bool {
    scan(bytes, Some(SPREADSHEET))
}

fn scan(bytes: &[u8], limits: Option<Limits>) -> bool {
    let mut depth = 0usize;
    let mut namespaces = 0usize;
    let mut namespace_tag_bytes = 0usize;
    let mut elements = 0usize;
    let mut rest = bytes;
    while let Some(open) = rest.iter().position(|byte| *byte == b'<') {
        let markup = &rest[open + 1..];
        let length = if markup.starts_with(b"!--") {
            find(&markup[3..], b"-->").map(|end| end + 6)
        } else if markup.starts_with(b"![CDATA[") {
            find(&markup[8..], b"]]>").map(|end| end + 11)
        } else if markup.starts_with(b"?") {
            find(&markup[1..], b"?>").map(|end| end + 3)
        } else if markup.starts_with(b"!") {
            return false;
        } else if markup.starts_with(b"/") {
            depth = depth.saturating_sub(1);
            tag_end(markup).map(|end| end + 1)
        } else {
            match tag_end(markup) {
                Some(end) => {
                    if let Some(limits) = limits {
                        let (attributes, declared) = attribute_counts(&markup[..end]);
                        namespaces += declared;
                        if declared > 0 {
                            namespace_tag_bytes += end;
                        }
                        elements += 1;
                        if elements > limits.elements
                            || attributes > limits.attributes
                            || declared > limits.namespaces_per_element
                            || namespaces > limits.namespaces
                            || namespace_tag_bytes > limits.namespace_tag_bytes
                        {
                            return false;
                        }
                    }
                    if !markup[..end].ends_with(b"/") {
                        depth += 1;
                        if depth > MAX_DEPTH {
                            return false;
                        }
                    }
                    Some(end + 1)
                }
                None => None,
            }
        };
        match length {
            Some(length) => rest = &markup[length..],
            None => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested(depth: usize) -> String {
        format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth))
    }

    #[test]
    fn a_note_as_deep_as_the_limit_passes_and_one_level_more_does_not() {
        assert!(within_limit(nested(MAX_DEPTH).as_bytes()));
        assert!(!within_limit(nested(MAX_DEPTH + 1).as_bytes()));
    }

    #[test]
    fn siblings_and_empty_elements_do_not_add_depth() {
        let wide = format!("<r>{}</r>", "<i/><j></j>".repeat(10_000));
        let empty = format!(
            "{}{}",
            "<a><b x=\"1\"/>".repeat(MAX_DEPTH),
            "</a>".repeat(MAX_DEPTH)
        );

        assert!(within_limit(wide.as_bytes()));
        assert!(within_limit(empty.as_bytes()));
    }

    #[test]
    fn markup_inside_comments_cdata_instructions_and_attributes_is_not_counted() {
        let hidden = "<a>".repeat(MAX_DEPTH + 10);
        let xml = format!(
            "<?xml version=\"1.0\"?><!--{hidden}--><r note=\"{}\" other='>'><![CDATA[{hidden}]]><?pi {hidden}?></r>",
            hidden.replace('<', "&lt;")
        );

        assert!(within_limit(xml.as_bytes()));
    }

    #[test]
    fn what_cannot_be_measured_is_refused() {
        for xml in [
            "<!DOCTYPE r [<!ENTITY a \"b\">]><r/>",
            "<r><!-- never closed",
            "<r><![CDATA[ never closed",
            "<?xml never closed",
            "<r attribute=\"never closed>",
            "<r",
        ] {
            assert!(!within_limit(xml.as_bytes()), "{xml}");
        }
    }

    fn random_document(seed: u64) -> String {
        let mut state = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let mut next = move |bound: u64| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) % bound
        };
        let target = 55 + next(14) as usize;
        let mut xml = String::from("<r>");
        let mut open = 1usize;
        let mut names = vec!["r".to_string()];
        for step in 0..400usize {
            match next(9) {
                0 | 1 if open < target + 4 => {
                    let name = format!("n{step}");
                    let attributes = match next(4) {
                        0 => " a=\"/\"",
                        1 => " a='>'",
                        2 => " a=\"x\" b='y'",
                        _ => "",
                    };
                    xml.push_str(&format!("<{name}{attributes}>"));
                    names.push(name);
                    open += 1;
                }
                2 if open > 1 => {
                    let name = names.pop().unwrap();
                    xml.push_str(&format!("</{name}>"));
                    open -= 1;
                }
                3 => xml.push_str("<e/>"),
                4 => xml.push_str("<f a=\"1\" />"),
                5 => xml.push_str("<!-- <x><y> -->"),
                6 => xml.push_str("<![CDATA[<z><z>]]>"),
                7 => xml.push_str("<?p <q> ?>"),
                _ => xml.push_str("text &amp; more "),
            }
        }
        while open > 0 {
            let name = names.pop().unwrap();
            xml.push_str(&format!("</{name}>"));
            open -= 1;
        }
        xml
    }

    fn real_depth(xml: &str) -> usize {
        let document = roxmltree::Document::parse(xml).unwrap();
        document
            .descendants()
            .filter(|node| node.is_element())
            .map(|node| node.ancestors().count() - 1)
            .max()
            .unwrap()
    }

    #[test]
    fn the_scan_never_lets_through_a_document_the_parser_sees_deeper_than_the_limit() {
        let mut deepest = 0;
        let mut refused = 0;
        for seed in 0..600 {
            let xml = random_document(seed);
            let depth = real_depth(&xml);
            deepest = deepest.max(depth);
            let passes = within_limit(xml.as_bytes());
            if depth <= MAX_DEPTH {
                assert!(passes, "seed {seed}, depth {depth}");
            }
            if depth > MAX_DEPTH + 1 {
                assert!(!passes, "seed {seed}, depth {depth}");
                refused += 1;
            }
        }
        assert!(deepest > MAX_DEPTH + 1);
        assert!(refused > 0);
    }

    #[test]
    fn an_element_with_more_attributes_than_the_limit_is_refused() {
        let attributes = |count: usize| -> String {
            (0..count).map(|index| format!(" a{index}=\"=\"")).collect()
        };
        let at_limit = format!(
            "<r{}><c{}/></r>",
            attributes(MAX_ATTRIBUTES),
            attributes(MAX_ATTRIBUTES)
        );
        let over = format!("<r><c{}/></r>", attributes(MAX_ATTRIBUTES + 1));
        let closing = format!("<r>{}</r>", "<i a='1' b=\"2\"/>".repeat(10_000));

        assert!(within_limits(at_limit.as_bytes()));
        assert!(within_limits(closing.as_bytes()));
        assert!(!within_limits(over.as_bytes()));
        assert!(within_limit(over.as_bytes()));
    }

    #[test]
    fn namespace_declarations_are_capped_per_element_and_per_document() {
        let declarations = |count: usize| -> String {
            (0..count)
                .map(|index| format!(" xmlns:n{index}=\"urn:{index}\""))
                .collect()
        };
        let per_element = format!("<r xmlns=\"urn:d\"{}/>", declarations(3));
        let too_many_on_one = format!("<r{}/>", declarations(5));
        let spread = |elements: usize| {
            format!(
                "<r>{}</r>",
                (0..elements)
                    .map(|index| format!("<c xmlns=\"urn:{index}\"/>"))
                    .collect::<String>()
            )
        };
        let spaced =
            "<r xmlns:a = \"1\" xmlns:b\n=\n'2' xmlns:c\t=\"3\" xmlns:d='4' xmlns:e=\"5\"/>";

        assert!(within_limits(per_element.as_bytes()));
        assert!(!within_limits(too_many_on_one.as_bytes()));
        assert!(within_limits(spread(MAX_NAMESPACES).as_bytes()));
        assert!(!within_limits(spread(MAX_NAMESPACES + 1).as_bytes()));
        assert!(!within_limits(spaced.as_bytes()));
        assert!(within_limit(spread(MAX_NAMESPACES + 1).as_bytes()));
    }

    #[test]
    fn a_long_namespace_is_refused_before_any_parse() {
        let uses: String = (0..60).map(|index| format!(" p:a{index}=\"\"")).collect();
        let hostile = |length: usize| {
            format!(
                "<r xmlns:p=\"{}\">{}</r>",
                "u".repeat(length),
                format!("<c{uses}/>").repeat(1_000)
            )
        };
        let tag = "r xmlns:p=\"\"".len();
        let spread =
            |length: usize| format!("<c xmlns=\"{}\"/>", "u".repeat(length)).repeat(MAX_NAMESPACES);
        let plain = format!("<r a=\"{}\"/>", "u".repeat(MAX_NAMESPACE_TAG_BYTES));

        assert!(within_limits(
            hostile(MAX_NAMESPACE_TAG_BYTES - tag).as_bytes()
        ));
        assert!(!within_limits(
            hostile(MAX_NAMESPACE_TAG_BYTES - tag + 1).as_bytes()
        ));
        assert!(!within_limits(hostile(500_000).as_bytes()));
        assert!(within_limits(spread(100).as_bytes()));
        assert!(!within_limits(spread(300).as_bytes()));
        assert!(within_limits(plain.as_bytes()));
    }

    #[test]
    fn the_number_of_elements_is_capped() {
        let elements = |count: usize| format!("<r>{}</r>", "<i/>".repeat(count - 1));

        assert!(within_limits(elements(MAX_ELEMENTS).as_bytes()));
        assert!(!within_limits(elements(MAX_ELEMENTS + 1).as_bytes()));
        assert!(within_limit(elements(MAX_ELEMENTS + 1).as_bytes()));
    }

    #[test]
    fn a_spreadsheet_takes_more_namespaces_and_elements_and_nothing_else() {
        let declarations: String = (0..10)
            .map(|index| format!(" xmlns:n{index}=\"urn:{index}\""))
            .collect();
        let sheet = |count: usize| format!("<r{declarations}>{}</r>", "<i/>".repeat(count - 1));

        assert!(!within_limits(sheet(2).as_bytes()));
        assert!(within_spreadsheet_limits(
            sheet(MAX_SPREADSHEET_ELEMENTS).as_bytes()
        ));
        assert!(!within_spreadsheet_limits(
            sheet(MAX_SPREADSHEET_ELEMENTS + 1).as_bytes()
        ));
        let namespace = |length: usize| format!("<r xmlns=\"{}\"/>", "u".repeat(length));
        assert!(within_spreadsheet_limits(namespace(32_000).as_bytes()));
        assert!(!within_spreadsheet_limits(namespace(32_800).as_bytes()));
        let spread = |count: usize| format!("<r>{}</r>", "<c xmlns=\"urn:c\"/>".repeat(count));
        assert!(within_spreadsheet_limits(spread(256).as_bytes()));
        assert!(!within_spreadsheet_limits(spread(257).as_bytes()));
        assert!(!within_spreadsheet_limits(nested(MAX_DEPTH + 1).as_bytes()));
        assert!(!within_spreadsheet_limits(
            b"<!DOCTYPE r [<!ENTITY a \"b\">]><r/>"
        ));
    }

    #[test]
    fn values_and_ordinary_attributes_that_mention_xmlns_are_not_declarations() {
        let xml = "<r a=\"xmlns:x=1\" xmlnsx=\"1\" b='xmlns=2' c=\"3\" d=\"4\" e=\"5\"/>";

        assert_eq!(attribute_counts(&xml.as_bytes()[1..xml.len() - 1]), (6, 0));
        assert!(within_limits(xml.as_bytes()));
    }

    #[test]
    fn plain_text_and_an_empty_input_have_no_depth() {
        assert!(within_limit(b""));
        assert!(within_limit(b"not xml > at all"));
    }
}
