//! The partner naming rule (ADR 0018, "The partner naming rule"; ADR 0016 Amendment 4).
//!
//! [`suggest`] turns a legal name as it arrives from an NF-e `xNome` or from a Receita
//! lookup (usually all capitals, usually without accents) into the display name a member
//! would expect to see. It is pure and deterministic. It only **suggests**: stored names
//! are never rewritten and a name the member typed is always kept as typed.
//!
//! Rule, in order:
//!
//! 1. Clean: Unicode NFC, control/bidi/zero-width characters removed, whitespace
//!    collapsed and trimmed, cut at 200 characters on a word boundary.
//! 2. Text that has both upper- and lower-case letters is kept as written, except for
//!    the legal forms of step 5. Only all-capitals or all-lower-case text is re-cased.
//! 3. Re-case word by word. Inside a word, parts are split on any non-alphanumeric
//!    character (`-`, `/`, `'`, `.`...). Each part gets an upper-case first letter and
//!    the rest lower case.
//! 4. Connectives stay lower case unless they are the first word.
//! 5. (Companies only, not CPF partners.) Legal forms get canonical spellings (`Ltda`, `S.A.`, `ME`, `EPP`, `Eireli`, `MEI`,
//!    `S/S`, `Cia.`). `Ltda`, `S.A.`, `ME`, `S/S` are recognised only in the trailing run
//!    of legal forms and dashes (`... Ltda - ME`).
//! 6. Kept in capitals: parts without a vowel, Roman numerals II to XX, parts with
//!    digits, and the 27 UF codes as standalone two-letter words.
//! 7. Accents are never removed. Missing accents are restored only from the fixed
//!    [`dictionary`], never guessed.

mod dictionary;
#[cfg(test)]
mod tests;

use unicode_normalization::UnicodeNormalization;

/// Whose name is being suggested; decided by the partner's document (CPF or CNPJ).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NameKind {
    /// A natural person (CPF): no legal-form rule.
    Person,
    /// A company (CNPJ): every rule.
    Company,
}

/// Longest suggestion, in characters (counted before re-casing).
const MAX_CHARS: usize = 200;

const CONNECTIVES: &[&str] = &[
    "a", "à", "ao", "aos", "as", "às", "com", "da", "das", "de", "do", "dos", "e", "em", "na",
    "nas", "no", "nos", "o", "os", "para", "per", "por", "sob", "sobre",
];

const UF_CODES: &[&str] = &[
    "AC", "AL", "AM", "AP", "BA", "CE", "DF", "ES", "GO", "MA", "MG", "MS", "MT", "PA", "PB", "PE",
    "PI", "PR", "RJ", "RN", "RO", "RR", "RS", "SC", "SE", "SP", "TO",
];

const ROMAN: &[&str] = &[
    "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "XIV", "XV",
    "XVI", "XVII", "XVIII", "XIX", "XX",
];

/// Suggests a display name for a legal (razão social) name. See the module docs.
///
/// `kind` is `Company` for a CNPJ (all rules apply) and `Person` for a CPF (an individual,
/// e.g. a rural producer): then the legal forms of step 5 are NOT applied,
/// because `SA`, `ME`, `SS`, `MEI` can be parts of a person's name (`JOAO DE SA`); casing,
/// connectives, accents and acronyms still are. The output is always NFC.
#[must_use]
pub fn suggest(raw: &str, kind: NameKind) -> String {
    let legal_forms = kind == NameKind::Company;
    let cleaned = clean(raw);
    if cleaned.is_empty() {
        return cleaned;
    }
    let has_upper = cleaned.chars().any(char::is_uppercase);
    let has_lower = cleaned.chars().any(char::is_lowercase);
    let mixed = has_upper && has_lower;

    let words: Vec<&str> = cleaned.split(' ').collect();
    let tail_start = if legal_forms {
        legal_tail_start(&words, mixed)
    } else {
        words.len()
    };
    let rendered: Vec<String> = words
        .iter()
        .enumerate()
        .map(|(index, word)| {
            let form = if legal_forms {
                legal_form(word, index >= tail_start, mixed)
            } else {
                None
            };
            if let Some(form) = form {
                form.to_string()
            } else if mixed {
                (*word).to_string()
            } else {
                recase_word(word, index == 0)
            }
        })
        .collect();
    rendered.join(" ").nfc().collect()
}

fn clean(raw: &str) -> String {
    // Strip invisible characters first, then compose, so the result is always NFC even
    // when a stripped character sat between a base letter and its combining mark.
    let mapped: String = raw
        .chars()
        .filter_map(|c| {
            if c.is_whitespace() {
                Some(' ')
            } else if c.is_control() || is_invisible_format(c) {
                None
            } else {
                Some(c)
            }
        })
        .collect::<String>()
        .nfc()
        .collect();
    let collapsed = mapped.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_on_word(&collapsed)
}

/// Bidi controls, zero-width characters, BOM and word joiner.
fn is_invisible_format(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206F}'
            | '\u{FEFF}'
    )
}

fn truncate_on_word(text: &str) -> String {
    if text.chars().count() <= MAX_CHARS {
        return text.to_string();
    }
    let cut: String = text.chars().take(MAX_CHARS).collect();
    let next_is_space = text.chars().nth(MAX_CHARS) == Some(' ');
    if next_is_space {
        return cut;
    }
    match cut.rfind(' ') {
        Some(position) => cut[..position].trim_end().to_string(),
        None => cut,
    }
}

fn is_dash(word: &str) -> bool {
    matches!(word, "-" | "\u{2013}" | "\u{2014}")
}

/// Index where the trailing run of legal forms and dashes starts (`words.len()` if none).
fn legal_tail_start(words: &[&str], mixed: bool) -> usize {
    let mut start = words.len();
    while start > 0 {
        let word = words[start - 1];
        if is_dash(word) || legal_form(word, true, mixed).is_some() {
            start -= 1;
        } else {
            break;
        }
    }
    start
}

/// Canonical spelling of a legal form, when `word` is one.
///
/// `in_tail` allows the forms recognised only at the end of the name. In text that is
/// already mixed case, the short ambiguous words (`SA`, `ME`, `MEI`, `SS`) count only
/// when written in capitals.
fn legal_form(word: &str, in_tail: bool, mixed: bool) -> Option<&'static str> {
    let key = word.to_uppercase();
    let all_caps = word == key;
    match key.as_str() {
        "EPP" | "E.P.P." | "E.P.P" => Some("EPP"),
        "EIRELI" => Some("Eireli"),
        "CIA" | "CIA." => Some("Cia."),
        "MEI" if all_caps || !mixed => Some("MEI"),
        "LTDA" | "LTDA." | "LIMITADA" if in_tail => Some("Ltda"),
        "S/A" | "S.A." | "S.A" if in_tail => Some("S.A."),
        "SA" if in_tail && (all_caps || !mixed) => Some("S.A."),
        "ME" | "M.E." | "M.E" if in_tail && (all_caps || !mixed) => Some("ME"),
        "S/S" if in_tail => Some("S/S"),
        "SS" if in_tail && (all_caps || !mixed) => Some("S/S"),
        _ => None,
    }
}

fn recase_word(word: &str, first: bool) -> String {
    let lower = word.to_lowercase();
    // A whole word that is a connective stays lower case unless it opens the name.
    if !first && CONNECTIVES.contains(&lower.as_str()) {
        return lower;
    }
    // Standalone UF code, even when wrapped in punctuation such as "(MT)".
    let core = word.trim_matches(|c: char| !c.is_alphanumeric());
    if core.chars().count() == 2 && UF_CODES.contains(&core.to_uppercase().as_str()) {
        return word.to_uppercase();
    }

    let mut out = String::with_capacity(word.len());
    let chars: Vec<char> = word.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index].is_alphanumeric() {
            let end = chars[index..]
                .iter()
                .position(|c| !c.is_alphanumeric())
                .map_or(chars.len(), |offset| index + offset);
            let part: String = chars[index..end].iter().collect();
            let after_apostrophe = index > 0 && is_apostrophe(chars[index - 1]);
            let ends_word = end == chars.len();
            out.push_str(&recase_part(&part, after_apostrophe && ends_word));
            index = end;
        } else {
            out.push(chars[index]);
            index += 1;
        }
    }
    out
}

fn is_apostrophe(c: char) -> bool {
    matches!(c, '\'' | '\u{2019}' | '\u{00B4}' | '`')
}

fn recase_part(part: &str, possessive_s: bool) -> String {
    let upper = part.to_uppercase();
    let lower = part.to_lowercase();
    if possessive_s && lower == "s" {
        return lower;
    }
    if part.chars().any(|c| c.is_ascii_digit()) {
        return upper;
    }
    if ROMAN.contains(&upper.as_str()) {
        return upper;
    }
    if !lower.chars().any(is_vowel) {
        return upper;
    }
    match dictionary::restore(&lower) {
        Some(accented) => capitalize(accented),
        None => capitalize(&lower),
    }
}

fn is_vowel(c: char) -> bool {
    matches!(
        c,
        'a' | 'e'
            | 'i'
            | 'o'
            | 'u'
            | 'á'
            | 'à'
            | 'â'
            | 'ã'
            | 'é'
            | 'ê'
            | 'í'
            | 'ó'
            | 'ô'
            | 'õ'
            | 'ú'
            | 'ü'
    )
}

fn capitalize(lower: &str) -> String {
    let mut chars = lower.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}
