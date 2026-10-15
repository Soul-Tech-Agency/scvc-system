pub const MAX_DEPTH: usize = 64;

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

pub fn within_limit(bytes: &[u8]) -> bool {
    let mut depth = 0usize;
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
    fn plain_text_and_an_empty_input_have_no_depth() {
        assert!(within_limit(b""));
        assert!(within_limit(b"not xml > at all"));
    }
}
