use super::*;
use crate::enterprise::statement::ofx::fields::memo_display;

const SAMPLE: &[u8] =
    include_bytes!("../../../../tests/fixtures/ofx/sicredi-2026-07-single-fee.ofx");

const LEAVES: [&str; 22] = [
    "CODE", "SEVERITY", "DTSERVER", "LANGUAGE", "ORG", "FID", "TRNUID", "CURDEF", "BANKID",
    "ACCTID", "ACCTTYPE", "DTSTART", "DTEND", "TRNTYPE", "DTPOSTED", "TRNAMT", "FITID", "REFNUM",
    "MEMO", "BALAMT", "DTASOF", "BRANCHID",
];

const TRANSACTION: &str = "<STMTTRN>\n<TRNTYPE>DEBIT</TRNTYPE>\n<DTPOSTED>20260727000000[-3:GMT]</DTPOSTED>\n<TRNAMT>-52.00</TRNAMT>\n<FITID>22948916623</FITID>\n<REFNUM>22948916623</REFNUM>\n<MEMO>CESTA DE RELACIONAMENTO-          </MEMO>\n</STMTTRN>\n";

fn sample() -> String {
    String::from_utf8(SAMPLE.to_vec()).unwrap()
}

fn edited(from: &str, to: &str) -> Vec<u8> {
    let text = sample();
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1).into_bytes()
}

fn day(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn with_transactions(count: usize) -> Vec<u8> {
    let mut list = String::new();
    for index in 0..count {
        list.push_str(&TRANSACTION.replace("22948916623", &format!("F{index}")));
    }
    edited(TRANSACTION, &list)
}

fn open_leaves(text: &str) -> String {
    LEAVES.iter().fold(text.to_string(), |text, leaf| {
        text.replace(&format!("</{leaf}>"), "")
    })
}

#[test]
fn p1_reads_the_sicredi_sample() {
    let statement = parse(SAMPLE).unwrap();
    assert_eq!(statement.account.bank_id, "748");
    assert_eq!(statement.account.branch_id, None);
    assert_eq!(statement.period_start, day("2026-07-01"));
    assert_eq!(statement.period_end, day("2026-07-31"));
    assert_eq!(statement.transactions_in_file, 1);
    assert_eq!(statement.lines.len(), 1);
    let line = &statement.lines[0];
    assert_eq!(line.posted_on, day("2026-07-27"));
    assert_eq!(line.amount, -5_200);
    assert_eq!(line.fitid, "22948916623");
    assert_eq!(
        line.memo,
        format!("CESTA DE RELACIONAMENTO-{}", " ".repeat(10))
    );
    assert_eq!(memo_display(&line.memo), "CESTA DE RELACIONAMENTO");
    assert_eq!(
        statement.ledger,
        Some(LedgerBalance {
            amount: 39_500,
            as_of: day("2026-07-31")
        })
    );
    assert_eq!((statement.zero_amounts, statement.duplicates), (0, 0));
}

#[test]
fn p1_keeps_the_masked_account_digits_for_the_identity_check() {
    let statement = parse(SAMPLE).unwrap();
    assert_eq!(statement.account.account_id, "0000000000000000");
}

#[test]
fn p4_decodes_windows_1252_memos() {
    let mut bytes = edited("CESTA DE RELACIONAMENTO", "CESTA X");
    let at = bytes.windows(7).position(|w| w == b"CESTA X").unwrap() + 6;
    bytes[at] = 0xC7;
    let statement = parse(&bytes).unwrap();
    assert!(statement.lines[0].memo.starts_with("CESTA Ç"));
}

#[test]
fn p5_accepts_iso_8859_1_and_utf_8_only() {
    assert!(parse(&edited("CHARSET:1252", "CHARSET:ISO-8859-1")).is_ok());
    let utf8 = sample()
        .replacen("ENCODING:USASCII", "ENCODING:UTF-8", 1)
        .replacen("CHARSET:1252", "CHARSET:NONE", 1);
    assert!(parse(utf8.as_bytes()).is_ok());
    assert_eq!(
        parse(&edited("CHARSET:1252", "CHARSET:437")),
        Err(Unreadable::UnsupportedEncoding(Some("437")))
    );
    let mut invalid = utf8.into_bytes();
    let at = invalid.windows(5).position(|w| w == b"CESTA").unwrap();
    invalid[at] = 0xC3;
    invalid[at + 1] = 0x28;
    assert_eq!(parse(&invalid), Err(Unreadable::BadEncoding));
}

#[test]
fn p5_never_echoes_an_unknown_charset() {
    let refused = parse(&edited("CHARSET:1252", "CHARSET:529.982.247-25")).unwrap_err();
    assert_eq!(refused, Unreadable::UnsupportedEncoding(None));
    assert_eq!(
        refused.message(),
        "Não foi possível ler o extrato: codificação não suportada (desconhecida)."
    );
}

#[test]
fn p6_reads_open_leaves_and_crlf_alike() {
    let expected = parse(SAMPLE).unwrap();
    assert_eq!(parse(open_leaves(&sample()).as_bytes()).unwrap(), expected);
    assert_eq!(
        parse(sample().replace('\n', "\r\n").as_bytes()).unwrap(),
        expected
    );
    assert_eq!(
        parse(open_leaves(&sample()).replace('\n', "\r\n").as_bytes()).unwrap(),
        expected
    );
}

#[test]
fn p7_takes_the_posting_date_in_brasilia() {
    let cases = [
        ("20260727", Some("2026-07-27")),
        ("20260727000000", Some("2026-07-27")),
        ("20260727000000.000[-3:GMT]", Some("2026-07-27")),
        ("20260727020000[0:GMT]", Some("2026-07-26")),
        ("20260728020000[0:GMT]", Some("2026-07-27")),
        ("20260230000000", None),
        ("20260727000000[-15:GMT]", None),
    ];
    for (raw, expected) in cases {
        let bytes = edited(
            "<DTPOSTED>20260727000000[-3:GMT]</DTPOSTED>",
            &format!("<DTPOSTED>{raw}</DTPOSTED>"),
        );
        match expected {
            Some(expected) => assert_eq!(parse(&bytes).unwrap().lines[0].posted_on, day(expected)),
            None => assert_eq!(parse(&bytes), Err(Unreadable::InvalidDate(45)), "{raw}"),
        }
    }
}

#[test]
fn p8_refuses_a_file_without_its_period() {
    assert_eq!(
        parse(&edited("<DTSTART>20260701000000[-3:GMT]</DTSTART>\n", "")),
        Err(Unreadable::NoPeriod)
    );
    assert_eq!(
        parse(&edited("<DTEND>20260731000000[-3:GMT]</DTEND>\n", "")),
        Err(Unreadable::NoPeriod)
    );
}

#[test]
fn p8_reads_an_end_before_the_last_day_for_the_month_check() {
    let statement = parse(&edited("<DTEND>20260731", "<DTEND>20260730")).unwrap();
    assert_eq!(statement.period_end, day("2026-07-30"));
}

#[test]
fn p9_reads_the_ledger_balance_with_one_grammar() {
    let cases = [
        ("395", Some(39_500)),
        ("395.5", Some(39_550)),
        ("395,50", Some(39_550)),
        ("-12", Some(-1_200)),
        ("1.234,56", None),
        ("395.505", None),
        ("99999999999999", None),
    ];
    for (raw, expected) in cases {
        let bytes = edited("<BALAMT>395</BALAMT>", &format!("<BALAMT>{raw}</BALAMT>"));
        match expected {
            Some(cents) => assert_eq!(parse(&bytes).unwrap().ledger.unwrap().amount, cents),
            None => assert_eq!(parse(&bytes), Err(Unreadable::InvalidAmount(53)), "{raw}"),
        }
    }
}

#[test]
fn p10_skips_and_counts_a_zero_amount() {
    let statement = parse(&edited("<TRNAMT>-52.00", "<TRNAMT>0.00")).unwrap();
    assert!(statement.lines.is_empty());
    assert_eq!(statement.zero_amounts, 1);
    assert_eq!(statement.transactions_in_file, 1);
}

#[test]
fn p10_takes_the_sign_from_the_amount_never_the_type() {
    let statement = parse(&edited("<TRNTYPE>DEBIT", "<TRNTYPE>CREDIT")).unwrap();
    assert_eq!(statement.lines[0].amount, -5_200);
}

#[test]
fn p10_refuses_an_invalid_transaction_amount_naming_its_line() {
    assert_eq!(
        parse(&edited("<TRNAMT>-52.00", "<TRNAMT>-52.0.0")),
        Err(Unreadable::InvalidAmount(46))
    );
}

#[test]
fn p11_drops_and_counts_a_repeated_transaction() {
    let statement = parse(&edited(TRANSACTION, &TRANSACTION.repeat(2))).unwrap();
    assert_eq!(statement.lines.len(), 1);
    assert_eq!(statement.duplicates, 1);
    assert_eq!(statement.transactions_in_file, 2);
}

#[test]
fn p11_refuses_a_repeated_fitid_with_another_value() {
    let other = TRANSACTION.replace("-52.00", "-53.00");
    assert_eq!(
        parse(&edited(TRANSACTION, &format!("{TRANSACTION}{other}"))),
        Err(Unreadable::FitidRepeated(52))
    );
}

#[test]
fn p11_refuses_a_transaction_without_fitid() {
    assert_eq!(
        parse(&edited("<FITID>22948916623</FITID>\n", "")),
        Err(Unreadable::MissingFitid(44))
    );
    assert_eq!(
        parse(&edited("<FITID>22948916623</FITID>", "<FITID>  </FITID>")),
        Err(Unreadable::MissingFitid(44))
    );
}

#[test]
fn p12_cleans_and_cuts_the_memo() {
    let long = "M".repeat(300);
    let statement = parse(&edited("CESTA DE RELACIONAMENTO-          ", &long)).unwrap();
    assert_eq!(statement.lines[0].memo, "M".repeat(255));
    let hidden = sample()
        .replacen("ENCODING:USASCII", "ENCODING:UTF-8", 1)
        .replacen("CHARSET:1252", "CHARSET:NONE", 1)
        .replacen("CESTA DE", "CESTA\u{202E} \u{0007}DE", 1);
    let statement = parse(hidden.as_bytes()).unwrap();
    assert_eq!(
        statement.lines[0].memo,
        format!("CESTA DE RELACIONAMENTO-{}", " ".repeat(10))
    );
}

#[test]
fn p12_uses_the_name_when_there_is_no_memo() {
    let statement = parse(&edited(
        "<MEMO>CESTA DE RELACIONAMENTO-          </MEMO>",
        "<NAME>TARIFA</NAME>",
    ))
    .unwrap();
    assert_eq!(statement.lines[0].memo, "TARIFA");
}

#[test]
fn p13_reads_a_file_without_ledger_balance() {
    let statement = parse(&edited(
        "<LEDGERBAL>\n<BALAMT>395</BALAMT>\n<DTASOF>20260731000000</DTASOF>\n</LEDGERBAL>\n",
        "",
    ))
    .unwrap();
    assert_eq!(statement.ledger, None);
    let earlier = parse(&edited("<DTASOF>20260731", "<DTASOF>20260730")).unwrap();
    assert_eq!(earlier.ledger.unwrap().as_of, day("2026-07-30"));
}

#[test]
fn p14_refuses_another_currency_a_bank_error_and_compression() {
    assert_eq!(
        parse(&edited("<CURDEF>BRL", "<CURDEF>USD")),
        Err(Unreadable::NotBrl)
    );
    assert_eq!(
        parse(&edited(
            "<TRNUID>1</TRNUID>\n<STATUS>\n<CODE>0</CODE>",
            "<TRNUID>1</TRNUID>\n<STATUS>\n<CODE>2000</CODE>"
        )),
        Err(Unreadable::BankError)
    );
    assert_eq!(
        parse(&edited("COMPRESSION:NONE", "COMPRESSION:Z")),
        Err(Unreadable::Compressed)
    );
    assert_eq!(Unreadable::NotBrl.reason(), "o extrato não está em reais");
    assert_eq!(
        Unreadable::BankError.reason(),
        "o banco informou erro no arquivo"
    );
}

#[test]
fn p14_ignores_a_sign_on_status_outside_the_statement() {
    let statement = parse(&edited(
        "<SONRS>\n<STATUS>\n<CODE>0</CODE>",
        "<SONRS>\n<STATUS>\n<CODE>15000</CODE>",
    ));
    assert!(statement.is_ok());
}

#[test]
fn p15_reads_5000_transactions_and_refuses_5001() {
    assert_eq!(
        parse(&with_transactions(MAX_TRANSACTIONS))
            .unwrap()
            .lines
            .len(),
        MAX_TRANSACTIONS
    );
    assert_eq!(
        parse(&with_transactions(MAX_TRANSACTIONS + 1)),
        Err(Unreadable::TooManyTransactions)
    );
    assert_eq!(
        Unreadable::TooManyTransactions.message(),
        "Não foi possível ler o extrato: o arquivo passa de 5.000 lançamentos."
    );
}

#[test]
fn p15_refuses_a_value_above_1024_bytes() {
    let memo = |length: usize| edited("CESTA DE RELACIONAMENTO-          ", &"M".repeat(length));
    assert!(parse(&memo(1024)).is_ok());
    assert_eq!(parse(&memo(1025)), Err(Unreadable::Malformed));
}

#[test]
fn p15_refuses_aggregate_depth_33() {
    let nest = |depth: usize| edited("<FI>", &format!("{}<FI>", "<BAL>\n".repeat(depth)));
    let close = |bytes: Vec<u8>, depth: usize| {
        String::from_utf8(bytes)
            .unwrap()
            .replacen("</FI>", &format!("</FI>{}", "</BAL>\n".repeat(depth)), 1)
            .into_bytes()
    };
    let base_depth = 4;
    assert!(parse(&close(nest(32 - base_depth), 32 - base_depth)).is_ok());
    assert_eq!(
        parse(&close(nest(33 - base_depth), 33 - base_depth)),
        Err(Unreadable::Malformed)
    );
}

#[test]
fn p15_refuses_a_doctype_in_an_xml_file() {
    let body = sample();
    let body = &body[body.find("<OFX>").unwrap()..];
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<?OFX OFXHEADER=\"200\" VERSION=\"220\"?>\n{body}"
    );
    assert_eq!(parse(xml.as_bytes()).unwrap(), parse(SAMPLE).unwrap());
    let hostile = xml.replacen(
        "<OFX>",
        "<!DOCTYPE OFX [<!ENTITY x SYSTEM \"file:///etc/passwd\">]>\n<OFX>",
        1,
    );
    assert_eq!(parse(hostile.as_bytes()), Err(Unreadable::Malformed));
}

#[test]
fn p15_refuses_a_file_above_2_mb() {
    let mut bytes = SAMPLE.to_vec();
    bytes.resize(MAX_FILE_BYTES + 1, b' ');
    assert_eq!(parse(&bytes), Err(Unreadable::TooLarge));
    assert_eq!(
        Unreadable::TooLarge.message(),
        "Não foi possível ler o extrato: o arquivo passa de 2 MB."
    );
}

#[test]
fn refuses_a_file_that_is_not_an_ofx() {
    for bytes in [
        &b""[..],
        b"%PDF-1.7",
        b"OFXHEADER:200\nDATA:OFXSGML\nVERSION:102\n\n<OFX></OFX>",
        b"OFXHEADER:100\nDATA:OFXSGML\nVERSION:211\n\n<OFX></OFX>",
    ] {
        assert_eq!(parse(bytes), Err(Unreadable::NotOfx));
    }
}

#[test]
fn refuses_more_than_one_account() {
    let second = "</STMTRS>\n<STMTRS>\n<CURDEF>BRL</CURDEF>\n</STMTRS>";
    assert_eq!(
        parse(&edited("</STMTRS>", second)),
        Err(Unreadable::MoreThanOneAccount)
    );
    assert_eq!(
        parse(&edited(
            "</BANKACCTFROM>",
            "</BANKACCTFROM>\n<BANKACCTFROM>\n<BANKID>1</BANKID>\n</BANKACCTFROM>"
        )),
        Err(Unreadable::MoreThanOneAccount)
    );
}

#[test]
fn refuses_a_file_without_transaction_list() {
    let text = sample();
    let start = text.find("<BANKTRANLIST>").unwrap();
    let end = text.find("</BANKTRANLIST>\n").unwrap() + "</BANKTRANLIST>\n".len();
    let without = format!("{}{}", &text[..start], &text[end..]);
    assert_eq!(
        parse(without.as_bytes()),
        Err(Unreadable::NoTransactionList)
    );
}

#[test]
fn p16_no_refusal_message_carries_file_content() {
    let secrets = [
        "22948916623",
        "CESTA",
        "0000000000000000",
        "-52.00",
        "395",
        "748",
    ];
    let refusals = [
        parse(&edited("<TRNAMT>-52.00", "<TRNAMT>-52.0.0")),
        parse(&edited("<DTPOSTED>20260727", "<DTPOSTED>20260799")),
        parse(&edited("<BALAMT>395", "<BALAMT>3,95.0")),
        parse(&edited("<FITID>22948916623</FITID>\n", "")),
        parse(&edited(
            TRANSACTION,
            &format!("{TRANSACTION}{}", TRANSACTION.replace("-52.00", "-1.00")),
        )),
        parse(&edited("CHARSET:1252", "CHARSET:CESTA")),
        parse(&edited("<CURDEF>BRL", "<CURDEF>CESTA")),
        parse(&edited(
            "<CODE>0</CODE>\n<SEVERITY>INFO</SEVERITY>\n</STATUS>\n<STMTRS>",
            "<CODE>22948916623</CODE>\n<SEVERITY>INFO</SEVERITY>\n</STATUS>\n<STMTRS>",
        )),
    ];
    for refusal in refusals {
        let message = refusal.unwrap_err().message();
        for secret in secrets {
            assert!(!message.contains(secret), "{message}");
        }
    }
}

const PALETTE: &[u8] = b"<>/&;:[]\n\r-.,0";

struct Noise(u64);

impl Noise {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % (bound.max(1) as u64)).unwrap()
    }

    fn bytes(&mut self, length: usize) -> Vec<u8> {
        (0..length).map(|_| (self.next() & 0xFF) as u8).collect()
    }
}

fn mutated(seed: &[u8], noise: &mut Noise) -> Vec<u8> {
    let mut bytes = seed.to_vec();
    for _ in 0..=noise.below(8) {
        let at = noise.below(bytes.len() + 1);
        match noise.below(6) {
            0 if at < bytes.len() => bytes[at] = (noise.next() & 0xFF) as u8,
            1 if at < bytes.len() => {
                bytes.remove(at);
            }
            2 => bytes.insert(at, PALETTE[noise.below(PALETTE.len())]),
            3 => bytes.truncate(at),
            4 => {
                let length = noise.below(64);
                let piece = noise.bytes(length);
                bytes.splice(at..at, piece);
            }
            _ => {
                let from = noise.below(bytes.len());
                let to = (from + noise.below(80)).min(bytes.len());
                let copy = bytes[from..to].to_vec();
                bytes.splice(at.min(bytes.len())..at.min(bytes.len()), copy);
            }
        }
    }
    bytes
}

fn bounded(input: &[u8], statement: &OfxStatement) {
    assert!(statement.lines.len() <= input.len());
    let text: usize = statement
        .lines
        .iter()
        .map(|line| line.memo.len() + line.fitid.len())
        .sum();
    assert!(text <= input.len() * 4);
}

#[test]
fn p17_never_panics_on_arbitrary_bytes() {
    let mut noise = Noise(0x9E37_79B9_7F4A_7C15);
    for _ in 0..3_000 {
        let length = noise.below(512);
        let bytes = noise.bytes(length);
        if let Ok(statement) = parse(&bytes) {
            bounded(&bytes, &statement);
        }
        let mut headed =
            b"OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\nENCODING:USASCII\nCHARSET:1252\n\n<OFX>"
                .to_vec();
        headed.extend_from_slice(&bytes);
        if let Ok(statement) = parse(&headed) {
            bounded(&headed, &statement);
        }
    }
}

#[test]
fn p17_never_panics_on_mutations_of_the_sample() {
    let seeds = [
        SAMPLE.to_vec(),
        open_leaves(&sample()).into_bytes(),
        sample().replace('\n', "\r\n").into_bytes(),
    ];
    let mut noise = Noise(0xD1B5_4A32_D192_ED03);
    for round in 0..6_000 {
        let bytes = mutated(&seeds[round % seeds.len()], &mut noise);
        if let Ok(statement) = parse(&bytes) {
            bounded(&bytes, &statement);
        }
    }
}

fn xml_sample() -> String {
    let body = sample();
    let body = &body[body.find("<OFX>").unwrap()..];
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<?OFX OFXHEADER=\"200\" VERSION=\"220\"?>\n{body}"
    )
}

#[test]
fn reads_an_ofx_2_file_decoding_the_predefined_entities_and_character_references() {
    let xml = xml_sample().replace(
        "CESTA DE RELACIONAMENTO-          ",
        "A &amp; B &lt;C&gt; &#231;&#xE7;",
    );
    let statement = parse(xml.as_bytes()).unwrap();
    assert_eq!(statement.lines[0].memo, "A & B <C> çç");
}

#[test]
fn refuses_an_undefined_or_nested_entity_in_an_ofx_2_file_without_expanding_it() {
    for memo in [
        "&lol;",
        "&lol1;&lol1;",
        "&amp",
        "&#99999999999;",
        "&#xD800;",
    ] {
        let xml = xml_sample().replace("CESTA DE RELACIONAMENTO-          ", memo);
        assert_eq!(parse(xml.as_bytes()), Err(Unreadable::Malformed), "{memo}");
    }
}

#[test]
fn refuses_an_entity_declaration_in_any_position_of_an_ofx_2_file() {
    let xml = xml_sample().replacen("<?OFX", "<!ENTITY lol \"lol\"><?OFX", 1);
    assert_eq!(parse(xml.as_bytes()), Err(Unreadable::Malformed));
}

#[test]
fn refuses_an_ofx_2_prolog_with_an_unsupported_encoding_or_invalid_utf_8() {
    let utf16 = xml_sample().replacen("UTF-8", "UTF-16", 1);
    assert_eq!(
        parse(utf16.as_bytes()),
        Err(Unreadable::UnsupportedEncoding(Some("UTF-16")))
    );
    let unknown = xml_sample().replacen("UTF-8", "CESTA-1", 1);
    assert_eq!(
        parse(unknown.as_bytes()),
        Err(Unreadable::UnsupportedEncoding(None))
    );
    let mut bytes = xml_sample().into_bytes();
    let at = bytes
        .windows(5)
        .position(|window| window == b"CESTA")
        .unwrap();
    bytes[at] = 0xC7;
    assert_eq!(parse(&bytes), Err(Unreadable::BadEncoding));
}

#[test]
fn refuses_non_ascii_digits_and_signs_in_amounts_naming_only_the_line() {
    for amount in ["\u{2212}52.00", "５２.00", "-52.00\u{200B}x", "٥٢.00"] {
        let refused = parse(&edited("-52.00", amount)).unwrap_err();
        assert!(matches!(refused, Unreadable::InvalidAmount(_)), "{amount}");
    }
}

#[test]
fn takes_the_ledger_date_in_brasilia_when_utc_is_already_the_next_day() {
    let statement = parse(&edited(
        "<DTASOF>20260731000000",
        "<DTASOF>20260801020000[0:GMT]",
    ))
    .unwrap();
    assert_eq!(statement.ledger.unwrap().as_of, day("2026-07-31"));
    let later = parse(&edited(
        "<DTASOF>20260731000000",
        "<DTASOF>20260801030000[0:GMT]",
    ))
    .unwrap();
    assert_eq!(later.ledger.unwrap().as_of, day("2026-08-01"));
}

#[test]
fn cuts_a_multibyte_memo_on_a_character_boundary() {
    let long = "ç".repeat(300);
    let utf8 = utf8_seed(&sample()).replace("CESTA DE RELACIONAMENTO-          ", &long);
    let statement = parse(utf8.as_bytes()).unwrap();
    assert_eq!(statement.lines[0].memo.chars().count(), 255);
    assert!(statement.lines[0].memo.chars().all(|c| c == 'ç'));
}

#[test]
fn a_zero_amount_never_conflicts_with_a_later_line_of_the_same_fitid() {
    let zero = TRANSACTION.replace("-52.00", "0.00");
    let statement = parse(&edited(TRANSACTION, &format!("{zero}{TRANSACTION}"))).unwrap();
    assert_eq!(statement.zero_amounts, 1);
    assert_eq!(statement.lines.len(), 1);
    assert_eq!(statement.transactions_in_file, 2);
    assert_eq!(statement.lines[0].position, 1);
}

#[test]
fn reads_the_memo_of_a_name_only_transaction_and_ignores_a_blank_memo() {
    let blank = TRANSACTION.replace(
        "<MEMO>CESTA DE RELACIONAMENTO-          </MEMO>",
        "<MEMO>   </MEMO>\n<NAME>TARIFA</NAME>",
    );
    let statement = parse(&edited(TRANSACTION, &blank)).unwrap();
    assert_eq!(statement.lines[0].memo, "TARIFA");
}

#[test]
fn refuses_a_file_with_text_between_tags_or_a_second_root() {
    assert_eq!(
        parse(&edited("<BANKID>748", "stray<BANKID>748")),
        Err(Unreadable::Malformed)
    );
    let second = format!("{}<OFX>\n<X>1</X>\n</OFX>", sample());
    assert_eq!(parse(second.as_bytes()), Err(Unreadable::NotOfx));
}

#[test]
fn refuses_a_header_that_never_ends_or_has_too_many_lines() {
    let many = format!("OFXHEADER:100\n{}\n<OFX></OFX>", "X:1\n".repeat(40));
    assert_eq!(parse(many.as_bytes()), Err(Unreadable::NotOfx));
    assert_eq!(
        parse(b"OFXHEADER:100\nDATA:OFXSGML\nVERSION:102"),
        Err(Unreadable::NotOfx)
    );
}

#[test]
fn a_utf_8_byte_order_mark_and_leading_blank_lines_are_tolerated() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF, b'\r', b'\n', b' '];
    bytes.extend_from_slice(SAMPLE);
    assert_eq!(parse(&bytes).unwrap(), parse(SAMPLE).unwrap());
}

#[test]
fn a_utf_16_file_is_not_an_ofx() {
    let mut bytes = vec![0xFF, 0xFE];
    for unit in String::from_utf8_lossy(SAMPLE).encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    assert_eq!(parse(&bytes), Err(Unreadable::NotOfx));
}

#[test]
fn the_period_may_end_the_day_after_the_month_or_start_before_it() {
    let statement = parse(&edited("<DTEND>20260731000000", "<DTEND>20260801000000")).unwrap();
    assert_eq!(statement.period_end, day("2026-08-01"));
    let early = parse(&edited("<DTSTART>20260701", "<DTSTART>20260620")).unwrap();
    assert_eq!(early.period_start, day("2026-06-20"));
}

#[test]
fn the_fitid_dedupe_ignores_surrounding_blanks_and_hidden_characters() {
    let padded = TRANSACTION.replace("<FITID>22948916623", "<FITID> 2294\u{200B}8916623 ");
    let text = utf8_seed(&sample()).replacen(TRANSACTION, &format!("{TRANSACTION}{padded}"), 1);
    let statement = parse(text.as_bytes()).unwrap();
    assert_eq!(statement.lines.len(), 1);
    assert_eq!(statement.duplicates, 1);
}

fn utf8_seed(text: &str) -> String {
    text.replace("ENCODING:USASCII", "ENCODING:UTF-8")
        .replace("CHARSET:1252", "CHARSET:NONE")
}

fn char_mutated(seed: &str, noise: &mut Noise) -> String {
    const PIECES: [&str; 14] = [
        "ç", "日本", "\u{202E}", "😀", "&", "&#", "<", ">", "[", "]", ".", "-", "\r\n", "é;",
    ];
    let mut text = seed.to_string();
    for _ in 0..=noise.below(6) {
        let mut at = noise.below(text.len() + 1);
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        if noise.below(3) == 0 {
            let mut to = (at + noise.below(24)).min(text.len());
            while !text.is_char_boundary(to) {
                to += 1;
            }
            text.replace_range(at..to, "");
        } else {
            text.insert_str(at, PIECES[noise.below(PIECES.len())]);
        }
    }
    text
}

#[test]
fn p17_never_panics_on_multibyte_mutations_of_utf_8_and_xml_files() {
    let sgml = utf8_seed(&sample());
    let xml = xml_sample();
    let seeds = [sgml.clone(), open_leaves(&sgml), xml];
    let mut noise = Noise(0xA5A5_5A5A_1234_8765);
    for round in 0..6_000 {
        let text = char_mutated(&seeds[round % seeds.len()], &mut noise);
        if let Ok(statement) = parse(text.as_bytes()) {
            bounded(text.as_bytes(), &statement);
        }
    }
}

#[test]
fn refuses_a_fitid_above_255_characters_instead_of_cutting_it() {
    let long = "9".repeat(256);
    assert_eq!(
        parse(&edited(
            "<FITID>22948916623</FITID>",
            &format!("<FITID>{long}</FITID>")
        )),
        Err(Unreadable::FitidTooLong(44))
    );
    let limit = "9".repeat(255);
    let statement = parse(&edited(
        "<FITID>22948916623</FITID>",
        &format!("<FITID>{limit}</FITID>"),
    ))
    .unwrap();
    assert_eq!(statement.lines[0].fitid, limit);
    assert_eq!(
        Unreadable::FitidTooLong(44).message(),
        "Não foi possível ler o extrato: identificador com mais de 255 caracteres na linha 44."
    );
}

#[test]
fn reads_an_empty_open_memo_as_empty_and_falls_back_to_the_name() {
    let statement = parse(&edited(
        "<MEMO>CESTA DE RELACIONAMENTO-          </MEMO>",
        "<MEMO>\n<NAME>TARIFA</NAME>",
    ))
    .unwrap();
    assert_eq!(statement.lines[0].memo, "TARIFA");
    let empty = parse(&edited(
        "<MEMO>CESTA DE RELACIONAMENTO-          </MEMO>",
        "<MEMO>",
    ))
    .unwrap();
    assert_eq!(empty.lines[0].memo, "");
}

#[test]
fn p12_normalizes_the_memo_and_the_fitid_removing_hidden_characters_before_composing() {
    let text = sample()
        .replacen("ENCODING:USASCII", "ENCODING:UTF-8", 1)
        .replacen("CHARSET:1252", "CHARSET:NONE", 1)
        .replacen(
            "CESTA DE RELACIONAMENTO-          ",
            "JOA\u{200B}\u{0303}O\u{0007} DA SILVA",
            1,
        )
        .replacen(
            "<FITID>22948916623</FITID>",
            "<FITID>F\u{200B}A\u{FEFF}\u{0301}1</FITID>",
            1,
        );

    let statement = parse(text.as_bytes()).unwrap();

    assert_eq!(statement.lines[0].memo, "JO\u{00C3}O DA SILVA");
    assert_eq!(statement.lines[0].fitid, "F\u{00C1}1");
}
