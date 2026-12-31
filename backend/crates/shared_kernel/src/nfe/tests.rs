use std::time::{Duration, Instant};

use chrono::NaiveDate;

use super::fixtures::*;
use super::*;

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn unreadable(result: Result<NfeData, DomainError>) -> bool {
    matches!(result, Err(DomainError::Invalid { field: "xml", .. }))
}

fn the_key() -> String {
    nfe_key(ISSUER_CNPJ, 1234)
}

fn document(text: &str) -> Document {
    Document::new(text).unwrap()
}

#[test]
fn reads_every_field_of_a_processed_nfe() {
    let key = the_key();

    let data = read(processed(&key).as_bytes()).unwrap();

    assert_eq!(data.kind, NfeKind::Nfe);
    assert_eq!(data.model, 55);
    assert_eq!(data.environment, Environment::Production);
    assert_eq!(data.direction, NoteDirection::Outbound);
    assert_eq!(data.access_key.as_str(), key);
    assert_eq!(data.number, "1234");
    assert_eq!(data.series.as_deref(), Some("1"));
    assert_eq!(data.issued_on, day("2026-10-01"));
    assert_eq!(
        data.issued_at.unwrap().to_rfc3339(),
        "2026-10-01T22:30:00-03:00"
    );
    assert_eq!(data.total, 2_196_050);
    assert_eq!(
        data.issuer,
        Party {
            document: document(ISSUER_CNPJ),
            name: "Cerealista Boa Safra Ltda".to_string(),
            trade_name: Some("Boa Safra".to_string()),
            state_registration: Some("9012345678".to_string()),
            address: Some(RawAddress {
                street: Some("Rua das Flores".to_string()),
                number: Some("100".to_string()),
                complement: Some("Sala 2".to_string()),
                district: Some("Centro".to_string()),
                city: Some("Curitiba".to_string()),
                city_code: Some("4106902".to_string()),
                state: Some("PR".to_string()),
                zip: Some("80010000".to_string()),
            }),
            phone: Some("4133334444".to_string()),
        }
    );
    let recipient = data.recipient.unwrap();
    assert_eq!(recipient.document, document(RECIPIENT_CNPJ));
    assert_eq!(recipient.name, "Fazenda Dois Irmãos");
    assert_eq!(recipient.state_registration.as_deref(), Some("ISENTO"));
    assert_eq!(recipient.address.unwrap().zip, None);
    assert_eq!(recipient.phone, None);
    assert_eq!(
        data.duplicatas,
        Duplicatas::Read(vec![
            Duplicata {
                position: 1,
                number: Some("001".to_string()),
                due_on: day("2026-11-01"),
                amount: 1_098_025,
            },
            Duplicata {
                position: 2,
                number: Some("002".to_string()),
                due_on: day("2026-12-01"),
                amount: 1_098_025,
            },
        ])
    );
    let protocol = data.protocol.unwrap();
    assert_eq!(protocol.status, 100);
    assert_eq!(protocol.number.as_deref(), Some("141260000012345"));
    assert_eq!(
        protocol.received_at.unwrap().to_rfc3339(),
        "2026-10-01T22:31:00-03:00"
    );
    assert!(protocol.digest_matches && protocol.key_matches && protocol.is_shown());
}

#[test]
fn a_bare_nfe_reads_without_a_protocol() {
    let data = read(bare(&the_key()).as_bytes()).unwrap();

    assert_eq!(data.number, "1234");
    assert_eq!(data.protocol, None);
}

#[test]
fn reads_the_fields_of_a_cte() {
    let key = cte_key(77);

    let data = read(cte(&key).as_bytes()).unwrap();

    assert_eq!(data.kind, NfeKind::Cte);
    assert_eq!(data.model, 57);
    assert_eq!(data.number, "77");
    assert_eq!(data.total, 150_000);
    assert_eq!(data.issuer.name, "Transportes Rápidos");
    assert!(data.recipient.is_none());
    assert_eq!(data.duplicatas, Duplicatas::None);
    assert_eq!(data.items, NoteItems::None);
    assert_eq!(data.protocol, None);
}

#[test]
fn the_model_is_the_one_printed_on_the_note() {
    let xml = processed(&the_key()).replace("<mod>55</mod>", "<mod>65</mod>");

    let data = read(xml.as_bytes()).unwrap();

    assert_eq!(data.model, 65);
    assert_eq!(data.access_key.model(), 55);
}

#[test]
fn reads_the_environment_and_the_direction_printed_on_the_note() {
    let xml = processed(&the_key())
        .replace("<tpAmb>1</tpAmb></ide>", "<tpAmb>2</tpAmb></ide>")
        .replace("<tpNF>1</tpNF>", "<tpNF>0</tpNF>");

    let data = read(xml.as_bytes()).unwrap();

    assert_eq!(data.environment, Environment::Homologation);
    assert_eq!(data.direction, NoteDirection::Inbound);
}

#[test]
fn reads_a_key_with_an_alphanumeric_cnpj() {
    let issuer = "12ABC34501DE35";
    let key = nfe_key(issuer, 1234);
    let xml = processed(&key).replace(
        &format!("<CNPJ>{ISSUER_CNPJ}</CNPJ>"),
        &format!("<CNPJ>{issuer}</CNPJ>"),
    );

    let data = read(xml.as_bytes()).unwrap();

    assert_eq!(data.access_key.as_str(), key);
    assert_eq!(data.access_key.parts().issuer, issuer);
    assert_eq!(data.issuer.document, document(issuer));
}

#[test]
fn a_note_without_recipient_series_address_or_duplicatas_still_reads() {
    let key = the_key();
    let start = info(&key).find("<dest>").unwrap();
    let end = info(&key).find("</dest>").unwrap() + "</dest>".len();
    let without_dest = info(&key).replace(&info(&key)[start..end], "");
    let start = without_dest.find("<cobr>").unwrap();
    let end = without_dest.find("</cobr>").unwrap() + "</cobr>".len();
    let bare_info = without_dest
        .replace(&without_dest[start..end].to_string(), "")
        .replace("<serie>1</serie>", "");
    let xml = processed(&key).replace(&info(&key), &bare_info);

    let data = read(xml.as_bytes()).unwrap();

    assert!(data.recipient.is_none());
    assert_eq!(data.series, None);
    assert_eq!(data.duplicatas, Duplicatas::None);
}

#[test]
fn a_foreign_recipient_without_cpf_or_cnpj_is_no_recipient() {
    let xml = processed(&the_key()).replace(
        &format!("<CNPJ>{RECIPIENT_CNPJ}</CNPJ>"),
        "<idEstrangeiro>A123</idEstrangeiro>",
    );

    assert!(read(xml.as_bytes()).unwrap().recipient.is_none());
}

#[test]
fn a_bad_duplicata_never_refuses_the_note() {
    let valid = processed(&the_key());
    for broken in [
        valid.replace("<dVenc>2026-11-01</dVenc>", "<dVenc>amanhã</dVenc>"),
        valid.replace("<dVenc>2026-11-01</dVenc>", ""),
        valid.replace("<vDup>10980.25</vDup>", "<vDup>0.00</vDup>"),
        valid.replace("<vDup>10980.25</vDup>", "<vDup>-1</vDup>"),
        valid.replace("<vDup>10980.25</vDup>", ""),
        valid.replace(
            "<nDup>001</nDup>",
            &format!("<nDup>{}</nDup>", "9".repeat(61)),
        ),
    ] {
        let data = read(broken.as_bytes()).unwrap();
        assert_eq!(data.duplicatas, Duplicatas::Unreadable, "{broken}");
        assert_eq!(data.total, 2_196_050);
    }
}

fn with_items(items: &str) -> NfeData {
    let xml = processed(&the_key()).replace("<total>", &format!("{items}<total>"));
    read(xml.as_bytes()).unwrap()
}

#[test]
fn one_item_s_code_tells_which_note_of_a_future_delivery_it_is() {
    let trip = Some(FutureDelivery::Trip);
    let invoice = Some(FutureDelivery::Invoice);
    for (codes, expected) in [
        (&["5922"][..], invoice),
        (&["6922"][..], invoice),
        (&["5116"][..], trip),
        (&["5117"][..], trip),
        (&["6116"][..], trip),
        (&["6117"][..], trip),
        (&["5102", "6117", "5101"][..], trip),
        (&["5117", "5922"][..], invoice),
        (&["5101", "5102", "6107"][..], None),
        (&[][..], None),
    ] {
        let items: String = codes
            .iter()
            .map(|code| format!("<det><prod><cProd>1</cProd><CFOP>{code}</CFOP></prod></det>"))
            .collect();

        assert_eq!(with_items(&items).future_delivery, expected, "{codes:?}");
    }
}

#[test]
fn an_odd_item_never_refuses_the_note_nor_makes_it_a_future_delivery() {
    for items in [
        "<det/>",
        "<det>5922</det>",
        "<det><prod/></det>",
        "<det><prod><CFOP/></prod></det>",
        "<det><prod><CFOP>5.922</CFOP></prod></det>",
        "<det><prod><CFOP>entrega futura</CFOP></prod></det>",
        "<det><prod><CFOP>59<!-- -->22</CFOP></prod></det>",
        "<det><prod><CFOP><b>5922</b></CFOP></prod></det>",
        "<det><prod><CFOP>5922</CFOP><CFOP>5102</CFOP></prod></det>",
        "<det><prod><CFOP>5922</CFOP></prod><prod><CFOP>5922</CFOP></prod></det>",
        "<det><imposto><CFOP>5922</CFOP></imposto></det>",
        r#"<det xmlns="http://example.com"><prod><CFOP>5922</CFOP></prod></det>"#,
    ] {
        let data = with_items(items);

        assert_eq!(data.future_delivery, None, "{items}");
        assert_eq!(data.total, 2_196_050, "{items}");
    }
}

#[test]
fn a_complementary_note_is_neither_note_of_a_future_delivery() {
    let trip = Some(FutureDelivery::Trip);
    let invoice = Some(FutureDelivery::Invoice);
    for (purpose, code, expected) in [
        (1, "5922", invoice),
        (1, "5117", trip),
        (2, "5922", None),
        (2, "5117", None),
        (6, "5922", invoice),
    ] {
        let xml = processed(&the_key())
            .replace("</ide>", &format!("<finNFe>{purpose}</finNFe></ide>"))
            .replace(
                "<total>",
                &format!("<det><prod><CFOP>{code}</CFOP></prod></det><total>"),
            );

        let data = read(xml.as_bytes()).unwrap();

        assert_eq!(data.future_delivery, expected, "finNFe {purpose}, {code}");
    }
}

fn names_of(purpose: &str, inside_ide: &str) -> Vec<String> {
    let xml = processed(&the_key()).replace("</ide>", &format!("{purpose}{inside_ide}</ide>"));
    named_notes(xml.as_bytes())
        .iter()
        .map(|key| key.as_str().to_string())
        .collect()
}

fn names(inside_ide: &str) -> Vec<String> {
    names_of("<finNFe>1</finNFe>", inside_ide)
}

#[test]
fn only_a_normal_note_tells_the_notes_it_names() {
    let key = nfe_key(ISSUER_CNPJ, 11);
    let named = format!("<NFref><refNFe>{key}</refNFe></NFref>");

    assert_eq!(names(&named), [key]);
    for purpose in [
        "",
        "<finNFe/>",
        "<finNFe>2</finNFe>",
        "<finNFe>3</finNFe>",
        "<finNFe>4</finNFe>",
        "<finNFe>5</finNFe>",
        "<finNFe>6</finNFe>",
        "<finNFe>1</finNFe><finNFe>1</finNFe>",
    ] {
        assert!(names_of(purpose, &named).is_empty(), "{purpose}");
    }
}

#[test]
fn the_notes_it_names_come_in_the_file_s_order_and_each_once() {
    let [first, second, third] = [11, 12, 13].map(|number| nfe_key(ISSUER_CNPJ, number));
    let named = format!(
        "<NFref><refNFe>{second}</refNFe></NFref><NFref><refNFe>{first}</refNFe></NFref>\
         <gPagAntecipado><refNFe>{second}</refNFe><refNFe>{third}</refNFe></gPagAntecipado>"
    );

    assert_eq!(names(&named), [second, first, third]);
    assert!(names("").is_empty());
}

#[test]
fn an_odd_key_is_left_out_and_a_file_that_cannot_be_read_names_none() {
    let key = nfe_key(ISSUER_CNPJ, 11);
    let (start, end) = key.split_at(20);
    let odd = [
        "<NFref/>".to_string(),
        "<NFref><refNFe/></NFref>".to_string(),
        format!("<NFref><refNFe>{start} {end}</refNFe></NFref>"),
        format!("<NFref><refNFe>{start}<!-- -->{end}</refNFe></NFref>"),
        format!("<NFref><refNFe>{}</refNFe></NFref>", "1".repeat(44)),
        format!("<NFref><refCTe>{key}</refCTe></NFref>"),
        "<NFref><refNF><nNF>11</nNF></refNF></NFref>".to_string(),
        format!(r#"<NFref xmlns="http://example.com"><refNFe>{key}</refNFe></NFref>"#),
        format!("<gCompraGov><refNFe>{key}</refNFe></gCompraGov>"),
    ]
    .concat();

    assert!(names(&odd).is_empty());
    assert_eq!(
        names(&format!("{odd}<NFref><refNFe>{key}</refNFe></NFref>")),
        [key]
    );
    assert!(named_notes(b"another file").is_empty());
}

const CORN: &str = "<det nItem=\"1\"><prod><cProd>7</cProd><xProd>MILHO EM GRAOS</xProd><NCM>10059010</NCM><CFOP>5101</CFOP><uCom>KG</uCom><qCom>30000.0000</qCom><vUnCom>1.0333</vUnCom><vProd>30999.00</vProd><uTrib>KG</uTrib><qTrib>30000.0000</qTrib></prod></det>";

fn corn() -> NoteItem {
    NoteItem {
        description: "MILHO EM GRAOS".to_string(),
        ncm: Some("10059010".to_string()),
        unit: "KG".to_string(),
        quantity: 300_000_000,
        unit_price: 10_333_000_000,
        kilograms: Some(300_000_000),
    }
}

#[test]
fn reads_every_item_as_printed() {
    let soybeans = CORN
        .replace("MILHO EM GRAOS", "SOJA EM GRAOS")
        .replace("10059010", "12019000");

    let read = with_items(&[CORN, &soybeans].concat()).items;

    assert_eq!(
        read,
        NoteItems::Read(vec![
            corn(),
            NoteItem {
                description: "SOJA EM GRAOS".to_string(),
                ncm: Some("12019000".to_string()),
                ..corn()
            }
        ])
    );
    assert_eq!(with_items("").items, NoteItems::None);
}

#[test]
fn ten_decimals_are_read_exactly() {
    for (printed, unit_price) in [
        ("0.0000000001", 1),
        ("60", 600_000_000_000),
        ("1.0333000000", 10_333_000_000),
        ("922337203.6854775807", i64::MAX),
    ] {
        let items = with_items(&CORN.replace("1.0333", printed)).items;

        assert_eq!(
            items,
            NoteItems::Read(vec![NoteItem {
                unit_price,
                ..corn()
            }]),
            "{printed}"
        );
    }
}

#[test]
fn an_odd_item_makes_the_items_unreadable_and_never_refuses_the_note() {
    let long = "M".repeat(121);
    for (printed, odd) in [
        ("<xProd>MILHO EM GRAOS</xProd>", ""),
        ("MILHO EM GRAOS", long.as_str()),
        ("MILHO EM GRAOS", "MILHO<!-- --> EM GRAOS"),
        ("<uCom>KG</uCom>", "<uCom/>"),
        ("<uCom>KG</uCom>", "<uCom>QUILOS7</uCom>"),
        ("<qCom>30000.0000", "<qCom>30000.00001"),
        ("<qCom>30000.0000", "<qCom>30.000,00"),
        ("<qCom>", "<qCom>1</qCom><qCom>"),
        ("1.0333", "1.03330000001"),
        ("1.0333", "922337203.6854775808"),
        ("1.0333", "-1.0333"),
        ("<prod>", "<prod/><prod>"),
    ] {
        let data = with_items(&[CORN, &CORN.replace(printed, odd)].concat());

        assert_eq!(data.items, NoteItems::Unreadable, "{odd}");
        assert_eq!(data.total, 2_196_050, "{odd}");
    }
}

#[test]
fn an_item_without_a_whole_ncm_is_read_without_it() {
    for ncm in [
        "",
        "<NCM>00</NCM>",
        "<NCM>1005.90.10</NCM>",
        "<NCM>10059010</NCM><NCM>10059010</NCM>",
    ] {
        let items = with_items(&CORN.replace("<NCM>10059010</NCM>", ncm)).items;

        assert_eq!(
            items,
            NoteItems::Read(vec![NoteItem {
                ncm: None,
                ..corn()
            }]),
            "{ncm}"
        );
    }
}

#[test]
fn the_weight_of_a_sack_is_read_only_from_a_note_taxed_by_the_kilogram() {
    let sacks = CORN
        .replace("<uCom>KG</uCom>", "<uCom>SC</uCom>")
        .replace("<qCom>30000.0000", "<qCom>500.0000");
    for (taxed_by, kilograms) in [
        ("KG", Some(300_000_000)),
        ("kg", Some(300_000_000)),
        ("SC", None),
    ] {
        let items =
            with_items(&sacks.replace("<uTrib>KG</uTrib>", &format!("<uTrib>{taxed_by}</uTrib>")))
                .items;

        assert_eq!(
            items,
            NoteItems::Read(vec![NoteItem {
                unit: "SC".to_string(),
                quantity: 5_000_000,
                kilograms,
                ..corn()
            }]),
            "{taxed_by}"
        );
    }
}

#[test]
fn up_to_nine_hundred_ninety_items_are_read() {
    let NoteItems::Read(read) = with_items(&CORN.repeat(990)).items else {
        panic!("990 items were not read");
    };

    assert_eq!(read.len(), 990);
    assert_eq!(with_items(&CORN.repeat(991)).items, NoteItems::Unreadable);
}

#[test]
fn an_odd_nature_is_left_out_and_never_refuses_the_note() {
    let nature = "VENDA DE PRODUCAO DO ESTABELECIMENTO";
    let long = format!("<natOp>{}</natOp>", "V".repeat(61));
    for (printed, expected) in [
        (
            "<natOp>VENDA DE PRODUCAO DO ESTABELECIMENTO</natOp>",
            Some(nature),
        ),
        ("", None),
        ("<natOp/>", None),
        ("<natOp>VENDA</natOp><natOp>REMESSA</natOp>", None),
        ("<natOp>VEN<!-- -->DA</natOp>", None),
        (long.as_str(), None),
    ] {
        let xml = processed(&the_key()).replace("<ide>", &format!("<ide>{printed}"));

        let data = read(xml.as_bytes()).unwrap();

        assert_eq!(data.nature.as_deref(), expected, "{printed}");
        assert_eq!(data.total, 2_196_050, "{printed}");
    }
}

#[test]
fn up_to_one_hundred_twenty_duplicatas_are_read() {
    let valid = processed(&the_key());
    let many = |count: usize| {
        let dups: String = (0..count)
            .map(|_| "<dup><dVenc>2026-11-01</dVenc><vDup>1.00</vDup></dup>".to_string())
            .collect();
        let start = valid.find("<dup>").unwrap();
        let end = valid.find("</cobr>").unwrap();
        format!("{}{dups}{}", &valid[..start], &valid[end..])
    };

    match read(many(120).as_bytes()).unwrap().duplicatas {
        Duplicatas::Read(read) => {
            assert_eq!(read.len(), 120);
            assert_eq!(read[119].position, 120);
            assert_eq!(read[0].number, None);
        }
        other => panic!("expected 120 duplicatas, got {other:?}"),
    }
    assert_eq!(
        read(many(121).as_bytes()).unwrap().duplicatas,
        Duplicatas::Unreadable
    );
    assert_eq!(
        read(many(0).as_bytes()).unwrap().duplicatas,
        Duplicatas::None
    );
}

#[test]
fn a_protocol_taken_from_another_note_or_with_another_digest_does_not_match() {
    let key = the_key();
    let other = nfe_key(ISSUER_CNPJ, 99);
    let cases = [
        (
            processed(&key).replace(&protocol(&key, DIGEST), &protocol(&other, DIGEST)),
            true,
            false,
        ),
        (
            processed(&key).replace(&protocol(&key, DIGEST), &protocol(&key, "b3V0cm8=")),
            false,
            true,
        ),
        (processed(&key).replace(&signature(DIGEST), ""), false, true),
    ];

    for (xml, digest_matches, key_matches) in cases {
        let protocol = read(xml.as_bytes()).unwrap().protocol.unwrap();
        assert_eq!(protocol.digest_matches, digest_matches);
        assert_eq!(protocol.key_matches, key_matches);
        assert!(!protocol.is_shown());
    }
}

#[test]
fn a_protocol_out_of_its_place_or_repeated_is_ignored() {
    let key = the_key();
    let prot = protocol(&key, DIGEST);
    for xml in [
        processed(&key).replace("</nfeProc>", &format!("{prot}</nfeProc>")),
        processed(&key)
            .replace(&prot, "")
            .replace("</NFe>", &format!("{prot}</NFe>")),
        processed(&key).replace(
            &prot,
            &prot.replace("<protNFe", "<protNFe xmlns=\"urn:other\""),
        ),
        bare(&key).replace("</NFe>", &format!("{prot}</NFe>")),
        processed(&key).replace("<cStat>100</cStat>", "<cStat>cem</cStat>"),
    ] {
        assert_eq!(read(xml.as_bytes()).unwrap().protocol, None, "{xml}");
    }
}

#[test]
fn every_field_is_read_from_the_infnfe_namespace_only() {
    let key = the_key();
    let shadowed = processed(&key).replace(
        "<vNF>21960.5</vNF>",
        "<x:vNF xmlns:x=\"urn:evil\">1.00</x:vNF><vNF>21960.5</vNF>",
    );
    let only_foreign = processed(&key).replace(
        "<vNF>21960.5</vNF>",
        "<x:vNF xmlns:x=\"urn:evil\">1.00</x:vNF>",
    );
    let repeated =
        processed(&key).replace("<vNF>21960.5</vNF>", "<vNF>21960.5</vNF><vNF>1.00</vNF>");

    assert_eq!(read(shadowed.as_bytes()).unwrap().total, 2_196_050);
    assert!(unreadable(read(only_foreign.as_bytes())));
    assert!(unreadable(read(repeated.as_bytes())));
}

#[test]
fn h2_a_second_infnfe_anywhere_refuses_the_note() {
    let key = the_key();
    let valid = processed(&key);
    let copy = info(&key);
    let in_object = signature(DIGEST).replace(
        "</Signature>",
        &format!("<Object>{copy}</Object></Signature>"),
    );
    for hostile in [
        valid.replace("<NFe>", &format!("<NFe>{copy}")),
        valid.replace("</NFe>", &format!("{copy}</NFe>")),
        valid.replace(
            "</nfeProc>",
            &format!("<x:wrap xmlns:x=\"urn:x\">{copy}</x:wrap></nfeProc>"),
        ),
        valid.replace(&signature(DIGEST), &in_object),
        valid.replace("</nfeProc>", &format!("<NFe>{copy}</NFe></nfeProc>")),
        valid.replace("<NFe>", &format!("<NFe><infNFe Id=\"NFe{key}\"/>")),
    ] {
        assert!(unreadable(read(hostile.as_bytes())), "{hostile}");
    }
}

#[test]
fn h2_the_infnfe_and_nfe_must_be_at_their_fixed_paths_in_their_namespace() {
    let key = the_key();
    let valid = processed(&key);
    for hostile in [
        valid.replace(
            "xmlns=\"http://www.portalfiscal.inf.br/nfe\"",
            "xmlns=\"urn:not-nfe\"",
        ),
        valid.replace("<infNFe ", "<infNFe xmlns=\"urn:not-nfe\" "),
        valid
            .replace("<NFe>", "<NFe><wrap>")
            .replace("</NFe>", "</wrap></NFe>"),
        valid
            .replace("<NFe>", "<other><NFe>")
            .replace("</NFe>", "</NFe></other>"),
        valid
            .replace(
                "<nfeProc ",
                "<envio xmlns=\"http://www.portalfiscal.inf.br/nfe\"><nfeProc ",
            )
            .replace("</nfeProc>", "</nfeProc></envio>"),
        valid
            .replace("<nfeProc ", "<procNFe ")
            .replace("</nfeProc>", "</procNFe>"),
        format!(
            "<infNFe xmlns=\"http://www.portalfiscal.inf.br/nfe\" {}",
            info(&key).trim_start_matches("<infNFe ")
        ),
    ] {
        assert!(unreadable(read(hostile.as_bytes())), "{hostile}");
    }
}

#[test]
fn h2_an_nfe_and_a_cte_in_one_file_are_refused() {
    let key = the_key();
    let cte_info = cte(&cte_key(1))
        .split("<CTe>")
        .nth(1)
        .unwrap()
        .split("</CTe>")
        .next()
        .unwrap()
        .to_string();
    let xml = processed(&key).replace("</nfeProc>", &format!("{cte_info}</nfeProc>"));

    assert!(unreadable(read(xml.as_bytes())));
}

fn signature_slot_of(xml: &str) -> &'static str {
    read::with_located(xml.as_bytes(), |located, _| match located.signature {
        locate::SignatureSlot::Absent => "absent",
        locate::SignatureSlot::One(node) => {
            assert_eq!(node.parent_element(), located.info.parent_element());
            "one"
        }
        locate::SignatureSlot::Malformed => "malformed",
    })
    .unwrap()
}

#[test]
fn h2_the_signature_is_one_direct_child_of_the_nfe_in_the_xmldsig_namespace() {
    let key = the_key();
    let valid = processed(&key);
    let sig = signature(DIGEST);

    assert_eq!(signature_slot_of(&valid), "one");
    assert_eq!(signature_slot_of(&bare(&key)), "one");
    assert_eq!(signature_slot_of(&valid.replace(&sig, "")), "absent");
    let prefixed = sig
        .replace("</", "\u{1}")
        .replace('<', "<ds:")
        .replace('\u{1}', "</ds:")
        .replace("xmlns=", "xmlns:ds=");
    assert_eq!(signature_slot_of(&valid.replace(&sig, &prefixed)), "one");

    for (case, hostile) in [
        (
            "two signatures",
            valid.replace(&sig, &format!("{sig}{sig}")),
        ),
        (
            "inside infNFe",
            valid
                .replace(&sig, "")
                .replace("</infNFe>", &format!("{sig}</infNFe>")),
        ),
        (
            "wrong namespace",
            valid.replace(
                &sig,
                &sig.replace("http://www.w3.org/2000/09/xmldsig#\"", "urn:fake\""),
            ),
        ),
        (
            "with an Object",
            valid.replace(&sig, &sig.replace("</Signature>", "<Object/></Signature>")),
        ),
        (
            "under nfeProc",
            valid
                .replace(&sig, "")
                .replace("</nfeProc>", &format!("{sig}</nfeProc>")),
        ),
        (
            "a second one elsewhere",
            valid.replace(
                "</nfeProc>",
                &format!("<x xmlns=\"urn:x\">{sig}</x></nfeProc>"),
            ),
        ),
    ] {
        assert_eq!(signature_slot_of(&hostile), "malformed", "{case}");
        assert_eq!(read(hostile.as_bytes()).unwrap().number, "1234", "{case}");
    }
}

#[test]
fn the_located_info_is_the_node_the_fields_come_from() {
    let key = the_key();
    let id = read::with_located(processed(&key).as_bytes(), |located, data| {
        assert_eq!(located.kind, NfeKind::Nfe);
        assert_eq!(
            located
                .info
                .parent_element()
                .map(|nfe| nfe.tag_name().name()),
            Some("NFe")
        );
        assert!(located.protocol.is_some());
        (
            located.info.attribute("Id").map(str::to_string),
            data.access_key,
        )
    })
    .unwrap();

    assert_eq!(id.0, Some(format!("NFe{key}")));
    assert_eq!(id.1.as_str(), key);
}

#[test]
fn refuses_what_is_not_a_readable_note() {
    for content in [
        "not xml",
        "<html><body/></html>",
        "<infNFe Id=\"NFe123\"><ide/></infNFe>",
    ] {
        assert!(matches!(
            read(content.as_bytes()),
            Err(DomainError::Invalid { field: "xml", .. })
                | Err(DomainError::Invalid {
                    field: "access_key",
                    ..
                })
        ));
    }
}

fn wrong_check_digit(key: &str) -> String {
    let last = key
        .chars()
        .last()
        .and_then(|digit| digit.to_digit(10))
        .unwrap();
    format!("{}{}", &key[..43], (last + 1) % 10)
}

#[test]
fn refuses_a_note_whose_fields_are_missing_or_malformed() {
    let key = the_key();
    let valid = processed(&key);
    for broken in [
        valid.replace("<nNF>1234</nNF>", ""),
        valid.replace("<vNF>21960.5</vNF>", "<vNF>abc</vNF>"),
        valid.replace("<vNF>21960.5</vNF>", "<vNF>99999999999999999999.99</vNF>"),
        valid.replace("<vNF>21960.5</vNF>", "<vNF>-1.00</vNF>"),
        valid.replace(
            "<dhEmi>2026-10-01T22:30:00-03:00</dhEmi>",
            "<dhEmi>ontem</dhEmi>",
        ),
        valid.replace("<xNome>Cerealista Boa Safra Ltda</xNome>", ""),
        valid.replace(
            &format!("<CNPJ>{ISSUER_CNPJ}</CNPJ>"),
            "<CNPJ>11222333000182</CNPJ>",
        ),
        valid.replace(&format!("Id=\"NFe{key}\""), "Id=\"CTe1\""),
        valid.replace(&key, &wrong_check_digit(&key)),
        valid.replace("<mod>55</mod>", "<mod>NF</mod>"),
        valid.replace("<mod>55</mod>", ""),
        valid.replace("<tpAmb>1</tpAmb></ide>", "<tpAmb>3</tpAmb></ide>"),
        valid.replace("<tpAmb>1</tpAmb></ide>", "</ide>"),
        valid.replace("<tpNF>1</tpNF>", "<tpNF>2</tpNF>"),
        valid.replace("<tpNF>1</tpNF>", ""),
    ] {
        assert!(read(broken.as_bytes()).is_err(), "{broken}");
    }
}

#[test]
fn converts_decimal_amounts_to_cents_exactly() {
    assert_eq!(cents("21960.00"), Some(2_196_000));
    assert_eq!(cents("0.1"), Some(10));
    assert_eq!(cents("15"), Some(1_500));
    assert_eq!(cents("1.234"), None);
    assert_eq!(cents("-1.00"), None);
    assert_eq!(cents(".50"), None);
    assert_eq!(cents("99999999999999999999.99"), None);
    assert_eq!(cents("92233720368547758.07"), Some(i64::MAX));
    assert_eq!(cents("92233720368547758.08"), None);
    assert_eq!(cents("1e3"), None);
    assert_eq!(cents("1,50"), None);
    assert_eq!(cents(""), None);
}

fn namespace_build_up(valid: &str) -> Vec<u8> {
    let depth = 50;
    let opening: String = (0..depth)
        .map(|level| {
            let declarations: String = (0..4)
                .map(|index| format!(" xmlns:n{level}x{index}=\"urn:{level}:{index}\""))
                .collect();
            format!("<w{level}{declarations}>")
        })
        .collect();
    let closing: String = (0..depth)
        .rev()
        .map(|level| format!("</w{level}>"))
        .collect();
    let leaf = "<z xmlns:q=\"urn:q\"/>";
    let budget = MAX_XML_BYTES - valid.len() - opening.len() - closing.len() - 64;
    let leaves = leaf.repeat(budget / leaf.len());
    let inner = format!("{opening}{leaves}{closing}");
    valid
        .replace(
            "<xFant>Boa Safra</xFant>",
            &format!("<xFant>Boa Safra</xFant>{inner}"),
        )
        .into_bytes()
}

fn many_namespaces_on_one_element(valid: &str) -> Vec<u8> {
    let declarations: String = (0..5)
        .map(|index| format!(" xmlns:n{index}=\"urn:{index}\""))
        .collect();
    valid
        .replace("<NFe>", &format!("<NFe{declarations}>"))
        .into_bytes()
}

fn long_namespace(valid: &str) -> Vec<u8> {
    let declaration = format!(
        "<NFe xmlns:p=\"{}\">",
        "u".repeat(depth::MAX_NAMESPACE_TAG_BYTES)
    );
    valid.replace("<NFe>", &declaration).into_bytes()
}

fn wide_element() -> Vec<u8> {
    let attributes: String = (0..60_000)
        .map(|index| format!(" a{index}=\"1\""))
        .collect();
    format!(
        "<r{}/>",
        &attributes[..attributes.len().min(MAX_XML_BYTES - 10)]
    )
    .into_bytes()
}

fn siblings() -> Vec<u8> {
    format!("<r>{}</r>", "<i/>".repeat((MAX_XML_BYTES - 10) / 4)).into_bytes()
}

fn elements_over_the_cap(valid: &str) -> Vec<u8> {
    valid
        .replace(
            "<xFant>Boa Safra</xFant>",
            &format!(
                "<xFant>Boa Safra</xFant><x>{}</x>",
                "<i/>".repeat(depth::MAX_ELEMENTS)
            ),
        )
        .into_bytes()
}

pub(super) fn hostile_set(valid: &str) -> Vec<(&'static str, Vec<u8>)> {
    let body = valid.replace("<?xml version=\"1.0\" encoding=\"UTF-8\"?>", "");
    let laughs = format!(
        "<!DOCTYPE lolz [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;\"><!ENTITY c \"&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;\">]>{}",
        body.replace("Boa Safra Ltda", "&c;")
    );
    let external = format!(
        "<!DOCTYPE foo [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]>{}",
        body.replace("Boa Safra Ltda", "&xxe;")
    );
    let doctype = format!("<!DOCTYPE nfeProc>{body}");
    let depth = 65;
    let deep = valid.replace(
        "<xFant>Boa Safra</xFant>",
        &format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth)),
    );
    let mut too_large = valid.as_bytes().to_vec();
    too_large.resize(MAX_XML_BYTES + 1, b' ');
    let utf16_le: Vec<u8> = [0xFF, 0xFE]
        .into_iter()
        .chain(valid.encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    let utf16_be: Vec<u8> = [0xFE, 0xFF]
        .into_iter()
        .chain(valid.encode_utf16().flat_map(u16::to_be_bytes))
        .collect();
    let utf16_without_bom: Vec<u8> = valid.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let declared_utf16 = valid.replace("encoding=\"UTF-8\"", "encoding=\"UTF-16\"");
    let mut not_utf8 = valid.as_bytes().to_vec();
    not_utf8[60] = 0xFF;
    vec![
        ("billion laughs", laughs.into_bytes()),
        ("external entity", external.into_bytes()),
        ("doctype", doctype.into_bytes()),
        ("depth 65", deep.into_bytes()),
        ("1 MB + 1", too_large),
        ("utf-16 le", utf16_le),
        ("utf-16 be", utf16_be),
        ("utf-16 without a bom", utf16_without_bom),
        ("declared utf-16", declared_utf16.into_bytes()),
        ("invalid utf-8", not_utf8),
        ("empty", Vec::new()),
        ("only a bom", b"\xEF\xBB\xBF".to_vec()),
        ("1 MB namespace build-up", namespace_build_up(valid)),
        (
            "namespaces on one element",
            many_namespaces_on_one_element(valid),
        ),
        ("a long namespace", long_namespace(valid)),
        ("1 MB of attributes", wide_element()),
        ("1 MB of siblings", siblings()),
        ("elements over the cap", elements_over_the_cap(valid)),
    ]
}

#[test]
fn the_hostile_xml_set_is_refused_by_read_without_panicking() {
    let valid = processed(&the_key());
    assert!(read(valid.as_bytes()).is_ok());

    for (case, hostile) in hostile_set(&valid) {
        assert!(
            matches!(
                read(&hostile),
                Err(DomainError::Invalid { field: "xml", .. })
            ),
            "{case}"
        );
    }
}

#[test]
fn the_hostile_xml_set_is_refused_by_read_verified_before_any_verdict() {
    let valid = processed(&the_key());
    for (case, hostile) in hostile_set(&valid) {
        assert!(
            matches!(
                read_verified(&hostile, &TrustAnchors::empty()),
                Err(DomainError::Invalid { field: "xml", .. })
            ),
            "{case}"
        );
    }
}

#[test]
fn a_file_one_byte_over_the_limit_is_refused_as_too_large_and_one_at_the_limit_is_read() {
    let valid = processed(&the_key());
    let mut at_limit = valid.into_bytes();
    at_limit.resize(MAX_XML_BYTES, b' ');
    let mut over = at_limit.clone();
    over.push(b' ');

    assert!(read(&at_limit).is_ok());
    match read(&over) {
        Err(DomainError::Invalid { field, message }) => {
            assert_eq!(field, "xml");
            assert_eq!(message, "O XML passa de 1 MB. Escolha um arquivo menor.");
        }
        other => panic!("expected too large, got {other:?}"),
    }
}

#[test]
fn a_note_as_deep_as_the_limit_is_read() {
    let depth = depth::MAX_DEPTH - 4;
    let xml = processed(&the_key()).replace(
        "<xFant>Boa Safra</xFant>",
        &format!(
            "<xFant>Boa Safra</xFant>{}{}",
            "<a>".repeat(depth),
            "</a>".repeat(depth)
        ),
    );

    assert!(read(xml.as_bytes()).is_ok());
}

#[test]
fn a_deeply_nested_xml_is_refused_instead_of_aborting_the_process() {
    let depth = 50_000;
    let deep = format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth));
    assert!(deep.len() < MAX_XML_BYTES);

    assert!(unreadable(read(deep.as_bytes())));
}

#[test]
fn every_hostile_input_is_refused_in_under_a_second() {
    let valid = processed(&the_key());
    for (case, hostile) in hostile_set(&valid) {
        assert!(hostile.len() <= MAX_XML_BYTES + 1, "{case}");
        let started = Instant::now();
        assert!(read(&hostile).is_err(), "{case}");
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_secs(1), "{case}: {elapsed:?}");
        let started = Instant::now();
        assert!(
            read_verified(&hostile, &TrustAnchors::empty()).is_err(),
            "{case}"
        );
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(1),
            "{case} verified: {elapsed:?}"
        );
    }
}

#[test]
fn a_real_nfe_with_its_usual_namespace_declarations_is_read() {
    let key = the_key();
    let xml = processed(&key)
        .replace(
            "<nfeProc xmlns=\"http://www.portalfiscal.inf.br/nfe\" versao=\"4.00\">",
            "<nfeProc xmlns=\"http://www.portalfiscal.inf.br/nfe\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" versao=\"4.00\">",
        )
        .replace("<NFe>", "<NFe xmlns=\"http://www.portalfiscal.inf.br/nfe\">")
        .replace(
            "<infNFe ",
            "<infNFe xmlns=\"http://www.portalfiscal.inf.br/nfe\" ",
        )
        .replace(
            "<protNFe ",
            "<protNFe xmlns=\"http://www.portalfiscal.inf.br/nfe\" ",
        );

    let data = read(xml.as_bytes()).unwrap();

    assert_eq!(data.total, 2_196_050);
    assert!(data.protocol.unwrap().is_shown());
}

#[test]
fn a_leaf_split_by_a_comment_an_instruction_or_an_element_is_refused() {
    let valid = processed(&the_key());
    for (case, hostile) in [
        (
            "comment in vNF",
            valid.replace("<vNF>21960.5</vNF>", "<vNF>1<!---->2</vNF>"),
        ),
        (
            "comment in vNF",
            valid.replace("<vNF>21960.5</vNF>", "<vNF>21960.5<!--x--></vNF>"),
        ),
        (
            "instruction in vNF",
            valid.replace("<vNF>21960.5</vNF>", "<vNF>1<?p?>2</vNF>"),
        ),
        (
            "element in vNF",
            valid.replace("<vNF>21960.5</vNF>", "<vNF>1<b/>2</vNF>"),
        ),
        (
            "element only in vNF",
            valid.replace("<vNF>21960.5</vNF>", "<vNF><b>21960.5</b></vNF>"),
        ),
        (
            "comment in dVenc",
            valid.replace(
                "<dVenc>2026-11-01</dVenc>",
                "<dVenc>2026-11<!---->-01</dVenc>",
            ),
        ),
        (
            "comment in vDup",
            valid.replace("<vDup>10980.25</vDup>", "<vDup>1<!---->0980.25</vDup>"),
        ),
        (
            "comment in CNPJ",
            valid.replace(
                &format!("<CNPJ>{ISSUER_CNPJ}</CNPJ>"),
                &format!(
                    "<CNPJ>{}<!---->{}</CNPJ>",
                    &ISSUER_CNPJ[..7],
                    &ISSUER_CNPJ[7..]
                ),
            ),
        ),
        (
            "comment in xNome",
            valid.replace(
                "<xNome>Cerealista Boa Safra Ltda</xNome>",
                "<xNome>Cerealista<!---->X</xNome>",
            ),
        ),
        (
            "comment in tpAmb",
            valid.replace("<tpAmb>1</tpAmb></ide>", "<tpAmb>1<!----></tpAmb></ide>"),
        ),
        (
            "comment in cStat",
            valid.replace("<cStat>100</cStat>", "<cStat>10<!---->0</cStat>"),
        ),
        (
            "comment in an address",
            valid.replace("<xMun>Curitiba</xMun>", "<xMun>Curi<!---->tiba</xMun>"),
        ),
    ] {
        assert!(unreadable(read(hostile.as_bytes())), "{case}");
    }
}

#[test]
fn cdata_and_comments_between_elements_keep_the_note_readable() {
    let valid = processed(&the_key());
    let cdata = valid.replace("<vNF>21960.5</vNF>", "<vNF>21960<![CDATA[.5]]></vNF>");
    let between = valid
        .replace("<ide>", "<!-- emitido --><ide>")
        .replace("</emit>", "<!-- fim --></emit>\n  ");

    assert_eq!(read(cdata.as_bytes()).unwrap().total, 2_196_050);
    assert_eq!(read(between.as_bytes()).unwrap().total, 2_196_050);
}

#[test]
fn a_repeated_dest_cobr_address_or_read_leaf_is_refused() {
    let key = the_key();
    let valid = processed(&key);
    let dest_start = valid.find("<dest>").unwrap();
    let dest_end = valid.find("</dest>").unwrap() + "</dest>".len();
    let dest = &valid[dest_start..dest_end];
    let cobr_start = valid.find("<cobr>").unwrap();
    let cobr_end = valid.find("</cobr>").unwrap() + "</cobr>".len();
    let cobr = &valid[cobr_start..cobr_end];
    for (case, hostile) in [
        ("two dest", valid.replace(dest, &format!("{dest}{dest}"))),
        ("two cobr", valid.replace(cobr, &format!("{cobr}{cobr}"))),
        (
            "two enderEmit",
            valid.replace(
                "<IE>9012345678</IE>",
                "<enderEmit><xMun>X</xMun></enderEmit><IE>9012345678</IE>",
            ),
        ),
        (
            "two enderDest",
            valid.replace(
                "<IE>ISENTO</IE>",
                "<enderDest><xMun>X</xMun></enderDest><IE>ISENTO</IE>",
            ),
        ),
        (
            "two serie",
            valid.replace("<serie>1</serie>", "<serie>1</serie><serie>2</serie>"),
        ),
        (
            "two xFant",
            valid.replace(
                "<xFant>Boa Safra</xFant>",
                "<xFant>A</xFant><xFant>B</xFant>",
            ),
        ),
        (
            "two infProt",
            valid.replace("</infProt>", "</infProt><infProt/>"),
        ),
    ] {
        assert!(unreadable(read(hostile.as_bytes())), "{case}");
    }
}

#[test]
fn the_key_in_the_id_is_taken_only_exactly_as_written() {
    let key = the_key();
    let valid = processed(&key);
    let id = format!("Id=\"NFe{key}\"");
    for written in [
        format!("Id=\"NFe {key}\""),
        format!("Id=\"NFe{}.{}\"", &key[..20], &key[20..]),
        format!("Id=\"NFe{key} \""),
        format!("Id=\"nfe{key}\""),
    ] {
        assert!(
            read(valid.replace(&id, &written).as_bytes()).is_err(),
            "{written}"
        );
    }
    let issuer = "12ABC34501DE35";
    let alphanumeric = nfe_key(issuer, 1234);
    let lower = processed(&alphanumeric)
        .replace(
            &format!("<CNPJ>{ISSUER_CNPJ}</CNPJ>"),
            &format!("<CNPJ>{issuer}</CNPJ>"),
        )
        .replace(
            &format!("Id=\"NFe{alphanumeric}\""),
            &format!("Id=\"NFe{}\"", alphanumeric.to_lowercase()),
        );
    assert!(read(lower.as_bytes()).is_err());
}

#[test]
fn a_protocol_whose_key_is_not_written_exactly_does_not_match() {
    let key = the_key();
    let spaced = format!("{} {}", &key[..22], &key[22..]);
    let xml = processed(&key).replace(
        &format!("<chNFe>{key}</chNFe>"),
        &format!("<chNFe>{spaced}</chNFe>"),
    );

    assert!(!read(xml.as_bytes()).unwrap().protocol.unwrap().key_matches);
}

#[test]
fn the_company_role_compares_against_every_company_document() {
    let data = read(processed(&the_key()).as_bytes()).unwrap();
    let branch = document(FARMER_CPF);

    assert_eq!(
        company_role(&data, &[branch.clone(), document(RECIPIENT_CNPJ)]),
        Some(CompanyRole::Recipient)
    );
    assert_eq!(
        company_role(&data, &[document(ISSUER_CNPJ)]),
        Some(CompanyRole::Issuer)
    );
    assert_eq!(company_role(&data, &[branch]), None);
    assert_eq!(company_role(&data, &[]), None);
}

#[test]
fn a_note_between_two_of_the_companys_documents_follows_its_printed_direction() {
    let both = [document(ISSUER_CNPJ), document(RECIPIENT_CNPJ)];
    let outbound = read(processed(&the_key()).as_bytes()).unwrap();
    let inbound = read(
        processed(&the_key())
            .replace("<tpNF>1</tpNF>", "<tpNF>0</tpNF>")
            .as_bytes(),
    )
    .unwrap();

    assert_eq!(company_role(&outbound, &both), Some(CompanyRole::Issuer));
    assert_eq!(company_role(&inbound, &both), Some(CompanyRole::Recipient));
}

#[test]
fn a_note_without_recipient_is_only_the_issuers() {
    let data = read(cte(&cte_key(3)).as_bytes()).unwrap();

    assert_eq!(
        company_role(&data, &[document(RECIPIENT_CNPJ)]),
        Some(CompanyRole::Issuer)
    );
    assert_eq!(company_role(&data, &[document(ISSUER_CNPJ)]), None);
}
