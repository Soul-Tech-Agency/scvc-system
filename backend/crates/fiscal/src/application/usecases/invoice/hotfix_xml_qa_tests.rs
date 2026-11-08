//! Independent QA tests for the production hotfix of the received-XML reader (868c803d, base
//! 93136ae5): boundaries of every cap through `read`, realistic NF-e/CT-e files that must still be
//! accepted, hostile inputs refused (or bounded) fast, and the attach use case off the runtime.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use shared_kernel::nfe::depth::{
    MAX_ATTRIBUTES, MAX_DEPTH, MAX_ELEMENTS, MAX_NAMESPACES, MAX_NAMESPACES_PER_ELEMENT,
};
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::attach::{AttachInvoiceRequest, AttachInvoiceUseCase, MAX_XML_BYTES};
use super::received_xml::read;
use crate::application::gateways::fakes::note_reader::FakeNoteReader;
use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
use crate::application::repositories::fakes::invoice_repository::FakeInvoiceRepository;
use crate::application::usecases::fixtures::{access_key, member};
use crate::enterprise::value_objects::invoice::InvoiceKind;

const NFE_NS: &str = "http://www.portalfiscal.inf.br/nfe";
const DSIG_NS: &str = "http://www.w3.org/2000/09/xmldsig#";
/// Release budget is 1 s; the unoptimized test build on a loaded CI box gets 5 s, which still
/// catches an unbounded parse (the pre-hotfix flood pinned a thread for minutes).
const FAST: Duration = if cfg!(debug_assertions) {
    Duration::from_secs(5)
} else {
    Duration::from_secs(1)
};
/// Shapes the caps still allow are bounded by roxmltree's own cost: 0.10 s at worst in release
/// (2 372 elements x 64 attributes in 1 MB, roxmltree 0.21.1, measured by QA), about 3 s in an
/// unoptimized test build. Production runs release; the debug budget only catches a blow-up.
const BOUNDED: Duration = if cfg!(debug_assertions) {
    Duration::from_secs(10)
} else {
    Duration::from_secs(1)
};

fn refused(xml: &str) -> bool {
    matches!(
        read(xml.as_bytes()),
        Err(DomainError::Invalid { field: "xml", .. })
    )
}

fn timed<T>(run: impl FnOnce() -> T) -> (T, Duration) {
    let started = Instant::now();
    let value = run();
    (value, started.elapsed())
}

fn signature(prefix: &str, reference: &str) -> String {
    let p = if prefix.is_empty() {
        String::new()
    } else {
        format!("{prefix}:")
    };
    let xmlns = if prefix.is_empty() {
        format!("xmlns=\"{DSIG_NS}\"")
    } else {
        format!("xmlns:{prefix}=\"{DSIG_NS}\"")
    };
    format!(
        "<{p}Signature {xmlns}><{p}SignedInfo>\
<{p}CanonicalizationMethod Algorithm=\"http://www.w3.org/TR/2001/REC-xml-c14n-20010315\"/>\
<{p}SignatureMethod Algorithm=\"http://www.w3.org/2000/09/xmldsig#rsa-sha1\"/>\
<{p}Reference URI=\"#{reference}\"><{p}Transforms>\
<{p}Transform Algorithm=\"http://www.w3.org/2000/09/xmldsig#enveloped-signature\"/>\
<{p}Transform Algorithm=\"http://www.w3.org/TR/2001/REC-xml-c14n-20010315\"/></{p}Transforms>\
<{p}DigestMethod Algorithm=\"http://www.w3.org/2000/09/xmldsig#sha1\"/>\
<{p}DigestValue>3q1u2Kc0uYp1Q4jYzWm6aR9b6eE=</{p}DigestValue></{p}Reference></{p}SignedInfo>\
<{p}SignatureValue>{sig}</{p}SignatureValue><{p}KeyInfo><{p}X509Data>\
<{p}X509Certificate>{cert}</{p}X509Certificate></{p}X509Data></{p}KeyInfo></{p}Signature>",
        sig = "Qk9HVVM=".repeat(43),
        cert = "TUlJSGZqQ0NCV2FnQXdJQkFnSUlTRQ==".repeat(60),
    )
}

/// One `det` as SEFAZ-authorized NF-e 4.00 files carry it: product, ICMS, IPI, PIS, COFINS.
fn det(item: usize) -> String {
    format!(
        "<det nItem=\"{item}\"><prod><cProd>{item:06}</cProd><cEAN>SEM GTIN</cEAN>\
<xProd>SOJA EM GRAOS A GRANEL SAFRA 2025/2026 LOTE {item}</xProd><NCM>12019000</NCM>\
<CEST>0000000</CEST><CFOP>5102</CFOP><uCom>KG</uCom><qCom>27000.0000</qCom>\
<vUnCom>2.3500000000</vUnCom><vProd>63450.00</vProd><cEANTrib>SEM GTIN</cEANTrib>\
<uTrib>KG</uTrib><qTrib>27000.0000</qTrib><vUnTrib>2.3500000000</vUnTrib>\
<indTot>1</indTot><xPed>PED-{item}</xPed><nItemPed>{item}</nItemPed></prod>\
<imposto><vTotTrib>0.00</vTotTrib><ICMS><ICMS00><orig>0</orig><CST>00</CST><modBC>3</modBC>\
<vBC>63450.00</vBC><pICMS>12.0000</pICMS><vICMS>7614.00</vICMS></ICMS00></ICMS>\
<IPI><cEnq>999</cEnq><IPINT><CST>53</CST></IPINT></IPI>\
<PIS><PISAliq><CST>01</CST><vBC>63450.00</vBC><pPIS>1.6500</pPIS><vPIS>1046.93</vPIS>\
</PISAliq></PIS><COFINS><COFINSAliq><CST>01</CST><vBC>63450.00</vBC><pCOFINS>7.6000</pCOFINS>\
<vCOFINS>4822.20</vCOFINS></COFINSAliq></COFINS></imposto>\
<infAdProd>Umidade 13% Impureza 1% Ardidos 2%</infAdProd></det>"
    )
}

/// A realistic authorized file: nfeProc + NFe + infNFe + Signature (xmldsig) + protNFe.
fn nfe_proc(key: &str, items: usize, ds_prefix: &str, ns_on_prot: bool) -> String {
    let dets: String = (1..=items).map(det).collect();
    let prot_ns = if ns_on_prot {
        format!(" xmlns=\"{NFE_NS}\"")
    } else {
        String::new()
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<nfeProc xmlns=\"{NFE_NS}\" versao=\"4.00\"><NFe xmlns=\"{NFE_NS}\">\
<infNFe Id=\"NFe{key}\" versao=\"4.00\"><ide><cUF>41</cUF><cNF>12345678</cNF>\
<natOp>VENDA DE PRODUCAO DO ESTABELECIMENTO</natOp><mod>55</mod><serie>1</serie>\
<nNF>78</nNF><dhEmi>2026-10-01T08:15:00-03:00</dhEmi><dhSaiEnt>2026-10-01T08:15:00-03:00</dhSaiEnt>\
<tpNF>1</tpNF><idDest>1</idDest><cMunFG>4113700</cMunFG><tpImp>1</tpImp><tpEmis>1</tpEmis>\
<cDV>5</cDV><tpAmb>1</tpAmb><finNFe>1</finNFe><indFinal>0</indFinal><indPres>9</indPres>\
<procEmi>0</procEmi><verProc>4.01</verProc></ide>\
<emit><CNPJ>11222333000181</CNPJ><xNome>COOPERATIVA AGROINDUSTRIAL &amp; CEREAIS LTDA</xNome>\
<xFant>COOPERCEREAIS</xFant><enderEmit><xLgr>ROD PR 445</xLgr><nro>KM 12</nro>\
<xBairro>ZONA RURAL</xBairro><cMun>4113700</cMun><xMun>LONDRINA</xMun><UF>PR</UF>\
<CEP>86000000</CEP><cPais>1058</cPais><xPais>BRASIL</xPais><fone>4333334444</fone></enderEmit>\
<IE>9012345678</IE><CRT>3</CRT></emit>\
<dest><CPF>52998224725</CPF><xNome>JOAO DA SILVA</xNome><enderDest><xLgr>ESTRADA VELHA</xLgr>\
<nro>SN</nro><xBairro>RURAL</xBairro><cMun>4113700</cMun><xMun>LONDRINA</xMun><UF>PR</UF>\
<cPais>1058</cPais><xPais>BRASIL</xPais></enderDest><indIEDest>1</indIEDest><IE>1234567890</IE>\
</dest>{dets}<total><ICMSTot><vBC>0.00</vBC><vICMS>0.00</vICMS><vICMSDeson>0.00</vICMSDeson>\
<vFCP>0.00</vFCP><vBCST>0.00</vBCST><vST>0.00</vST><vFCPST>0.00</vFCPST><vFCPSTRet>0.00</vFCPSTRet>\
<vProd>63450.00</vProd><vFrete>0.00</vFrete><vSeg>0.00</vSeg><vDesc>0.00</vDesc><vII>0.00</vII>\
<vIPI>0.00</vIPI><vIPIDevol>0.00</vIPIDevol><vPIS>0.00</vPIS><vCOFINS>0.00</vCOFINS>\
<vOutro>0.00</vOutro><vNF>63450.00</vNF></ICMSTot></total>\
<transp><modFrete>9</modFrete></transp><pag><detPag><tPag>90</tPag><vPag>0.00</vPag></detPag></pag>\
<infAdic><infCpl>Produto destinado a armazenagem; nota emitida conforme RICMS/PR.</infCpl></infAdic>\
<infRespTec><CNPJ>11222333000181</CNPJ><xContato>Suporte</xContato><email>nfe@example.com</email>\
<fone>4333334444</fone></infRespTec></infNFe>{signature}</NFe>\
<protNFe versao=\"4.00\"{prot_ns}><infProt Id=\"ID141260000000001\"><tpAmb>1</tpAmb>\
<verAplic>PR-v4_7_9</verAplic><chNFe>{key}</chNFe><dhRecbto>2026-10-01T08:15:31-03:00</dhRecbto>\
<nProt>141260000000001</nProt><digVal>3q1u2Kc0uYp1Q4jYzWm6aR9b6eE=</digVal><cStat>100</cStat>\
<xMotivo>Autorizado o uso da NF-e</xMotivo></infProt></protNFe></nfeProc>",
        signature = signature(ds_prefix, &format!("NFe{key}")),
    )
}

fn elements(xml: &str) -> usize {
    roxmltree::Document::parse(xml)
        .unwrap()
        .descendants()
        .filter(|node| node.is_element())
        .count()
}

// --- LOW-1 (Lupa): boundaries through the reader the attach path uses -----------------------

#[test]
fn boundary_namespace_declarations_per_element_4_pass_5_refused() {
    assert_eq!(MAX_NAMESPACES_PER_ELEMENT, 4);
    let declarations = |count: usize| -> String {
        (0..count)
            .map(|index| format!(" xmlns:p{index}=\"urn:p{index}\""))
            .collect()
    };
    let key = access_key(21);
    let with = |count: usize| {
        // The extra declarations sit on infNFe of an otherwise valid note.
        nfe_proc(key.as_str(), 1, "", false).replacen(
            "<infNFe ",
            &format!("<infNFe{} ", declarations(count)),
            1,
        )
    };

    assert!(read(with(4).as_bytes()).is_ok(), "4 on one element pass");
    assert!(refused(&with(5)), "5 on one element are refused");
    // A default namespace counts as a declaration too.
    assert!(refused(&nfe_proc(key.as_str(), 1, "", false).replacen(
        "<infNFe ",
        &format!("<infNFe xmlns=\"{NFE_NS}\"{} ", declarations(4)),
        1,
    )));
}

#[test]
fn boundary_namespace_declarations_per_document_16_pass_17_refused() {
    assert_eq!(MAX_NAMESPACES, 16);
    let key = access_key(22);
    // The realistic file already declares 3 (nfeProc, NFe, Signature); pad with one per `det`.
    let with_total = |total: usize| {
        let mut xml = nfe_proc(key.as_str(), 20, "", false);
        for index in 0..(total - 3) {
            let item = index + 1;
            xml = xml.replacen(
                &format!("<det nItem=\"{item}\">"),
                &format!("<det xmlns:x{index}=\"urn:x{index}\" nItem=\"{item}\">"),
                1,
            );
        }
        xml
    };

    assert!(
        read(with_total(16).as_bytes()).is_ok(),
        "16 in the document pass"
    );
    assert!(refused(&with_total(17)), "17 in the document are refused");
}

#[test]
fn boundary_attributes_per_element_64_pass_65_refused() {
    assert_eq!(MAX_ATTRIBUTES, 64);
    let key = access_key(23);
    // infNFe already carries Id and versao.
    let with_total = |total: usize| {
        let extra: String = (0..total - 2)
            .map(|index| format!(" a{index}=\"{index}\""))
            .collect();
        nfe_proc(key.as_str(), 1, "", false).replacen("<infNFe ", &format!("<infNFe{extra} "), 1)
    };

    assert!(
        read(with_total(64).as_bytes()).is_ok(),
        "64 on one element pass"
    );
    assert!(refused(&with_total(65)), "65 on one element are refused");
}

#[test]
fn boundary_elements_100000_pass_100001_refused() {
    assert_eq!(MAX_ELEMENTS, 100_000);
    let key = access_key(24);
    let base = nfe_proc(key.as_str(), 1, "", false);
    let base_elements = elements(&base);
    // Pad inside infAdic with empty elements (4 bytes each) to reach the exact count.
    let with_total = |total: usize| {
        base.replacen(
            "<infCpl>",
            &format!("{}<infCpl>", "<o/>".repeat(total - base_elements)),
            1,
        )
    };
    let at_cap = with_total(100_000);
    let over = with_total(100_001);
    assert!(
        over.len() <= MAX_XML_BYTES,
        "the boundary fits the size limit"
    );
    assert_eq!(elements(&at_cap), 100_000);

    let (accepted, elapsed) = timed(|| read(at_cap.as_bytes()));
    assert!(accepted.is_ok(), "100 000 elements pass");
    assert!(elapsed < FAST, "{elapsed:?}");
    let (refusal, elapsed) = timed(|| refused(&over));
    assert!(refusal, "100 001 elements are refused");
    assert!(elapsed < FAST, "{elapsed:?}");
}

#[test]
fn boundary_depth_64_pass_65_refused() {
    let nested = |depth: usize| format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth));
    assert!(shared_kernel::nfe::depth::within_limits(
        nested(MAX_DEPTH).as_bytes()
    ));
    assert!(refused(&nested(MAX_DEPTH + 1)));
}

// --- LOW-1 (Lupa): realistic valid files ----------------------------------------------------

#[test]
fn a_realistic_signed_nfe_proc_is_read() {
    let key = access_key(31);
    for (prefix, ns_on_prot) in [("", false), ("", true), ("ds", false)] {
        let xml = nfe_proc(key.as_str(), 3, prefix, ns_on_prot);
        let data = read(xml.as_bytes()).unwrap_or_else(|error| panic!("{prefix:?}: {error:?}"));
        assert_eq!(data.kind, InvoiceKind::Nfe);
        assert_eq!(data.access_key.as_ref(), Some(&key));
        assert_eq!(data.number, "78");
        assert_eq!(data.series.as_deref(), Some("1"));
        assert_eq!(
            data.issuer_name,
            "COOPERATIVA AGROINDUSTRIAL & CEREAIS LTDA"
        );
        assert_eq!(data.issuer_document.as_str(), "11222333000181");
        assert_eq!(
            data.recipient_document
                .map(|document| document.as_str().to_string()),
            Some("52998224725".to_string())
        );
        assert_eq!(data.total, 6_345_000);
    }
}

#[test]
fn a_pretty_printed_file_with_bom_comments_and_cdata_is_read() {
    let key = access_key(32);
    let xml = nfe_proc(key.as_str(), 2, "", false)
        .replace("><", ">\n  <")
        .replacen(
            "<infCpl>",
            // Comments and CDATA mentioning xmlns are not declarations.
            "<!-- xmlns:a=\"1\" xmlns:b=\"2\" xmlns:c=\"3\" xmlns:d=\"4\" xmlns:e=\"5\" -->\
<infCpl><![CDATA[<x xmlns:a='1' xmlns:b='2' xmlns:c='3' xmlns:d='4' xmlns:e='5'/>]]>",
            1,
        );
    let with_bom = format!("\u{feff}{xml}");

    assert!(read(xml.as_bytes()).is_ok());
    assert!(read(with_bom.as_bytes()).is_ok(), "a UTF-8 BOM still reads");
}

#[test]
fn the_largest_realistic_nfe_under_the_size_limit_is_read_fast() {
    let key = access_key(33);
    // Grow the item count until the next item would pass the size limit (990 is the NF-e cap).
    let mut items = 1;
    while items < 990 && nfe_proc(key.as_str(), items + 1, "", false).len() <= MAX_XML_BYTES {
        items += 1;
    }
    let xml = nfe_proc(key.as_str(), items, "", false);
    let count = elements(&xml);
    eprintln!(
        "largest realistic NF-e: {items} items, {} bytes, {count} elements",
        xml.len()
    );
    assert!(items > 100, "a big note, not a toy: {items}");
    assert!(
        count < MAX_ELEMENTS / 2,
        "far from the element cap: {count}"
    );

    let (read_back, elapsed) = timed(|| read(xml.as_bytes()));
    assert!(read_back.is_ok());
    assert!(elapsed < FAST, "{elapsed:?}");
}

#[test]
fn a_realistic_cte_proc_is_read() {
    let key = access_key(34);
    let cte = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<cteProc xmlns=\"http://www.portalfiscal.inf.br/cte\" versao=\"4.00\">\
<CTe xmlns=\"http://www.portalfiscal.inf.br/cte\"><infCte Id=\"CTe{key}\" versao=\"4.00\">\
<ide><cUF>41</cUF><CFOP>5353</CFOP><natOp>PRESTACAO DE SERVICO DE TRANSPORTE</natOp>\
<mod>57</mod><serie>1</serie><nCT>991</nCT><dhEmi>2026-10-03T10:00:00-03:00</dhEmi><tpAmb>1</tpAmb></ide>\
<emit><CNPJ>11222333000181</CNPJ><IE>9012345678</IE><xNome>TRANSPORTES RODOVIARIOS LTDA</xNome></emit>\
<dest><CPF>52998224725</CPF><xNome>JOAO DA SILVA</xNome></dest>\
<vPrest><vTPrest>4500.00</vTPrest><vRec>4500.00</vRec><Comp><xNome>FRETE PESO</xNome>\
<vComp>4500.00</vComp></Comp></vPrest></infCte>{signature}</CTe>\
<protCTe versao=\"4.00\"><infProt><tpAmb>1</tpAmb><chCTe>{key}</chCTe><nProt>141260000000002</nProt>\
<cStat>100</cStat><xMotivo>Autorizado o uso do CT-e</xMotivo></infProt></protCTe></cteProc>",
        key = key.as_str(),
        signature = signature("", &format!("CTe{}", key.as_str())),
    );

    let data = read(cte.as_bytes()).unwrap();
    assert_eq!(data.kind, InvoiceKind::Cte);
    assert_eq!(data.number, "991");
    assert_eq!(data.total, 450_000);
}

// --- Hostile inputs: refused, or bounded when inside the caps -------------------------------

fn fill(head: &str, unit: &str, tail: &str) -> String {
    let count = (MAX_XML_BYTES - head.len() - tail.len()) / unit.len();
    format!("{head}{}{tail}", unit.repeat(count))
}

#[test]
fn hostile_inputs_are_refused_fast() {
    let laughs = "<?xml version=\"1.0\"?><!DOCTYPE l [<!ENTITY l0 \"ha\">\
<!ENTITY l1 \"&l0;&l0;&l0;&l0;&l0;&l0;&l0;&l0;&l0;&l0;\">\
<!ENTITY l2 \"&l1;&l1;&l1;&l1;&l1;&l1;&l1;&l1;&l1;&l1;\">]><r>&l2;</r>"
        .to_string();
    let external = "<!DOCTYPE r [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><r>&x;</r>".to_string();
    let cases = [
        ("billion laughs DOCTYPE", laughs),
        ("external entity", external),
        ("element flood", fill("<r>", "<i/>", "</r>")),
        (
            "namespace per document",
            fill("<r>", "<c xmlns:n=\"u\"/>", "</r>"),
        ),
        ("attribute flood", fill("<r", " a=\"\"", "/>")),
        (
            "depth",
            format!("{}{}", "<a>".repeat(10_000), "</a>".repeat(10_000)),
        ),
        ("unclosed tag", fill("<r ", "a", "")),
        ("unclosed comment", fill("<r><!--", "x", "")),
    ];

    for (name, xml) in cases {
        assert!(xml.len() <= MAX_XML_BYTES, "{name} fits the size limit");
        let (refusal, elapsed) = timed(|| refused(&xml));
        assert!(refusal, "{name} must be refused");
        assert!(elapsed < FAST, "{name} took {elapsed:?}");
    }
    // Not UTF-8.
    assert!(matches!(
        read(b"<r>\xff</r>"),
        Err(DomainError::Invalid { field: "xml", .. })
    ));
}

#[test]
fn inputs_inside_every_cap_stay_bounded() {
    // The worst shapes the caps still allow, each filling the size limit.
    let attributes: String = (0..MAX_ATTRIBUTES)
        .map(|index| format!(" a{index}=\"\""))
        .collect();
    let namespaces: String = (0..MAX_NAMESPACES_PER_ELEMENT)
        .map(|index| format!(" xmlns:n{index}=\"urn:{index}\""))
        .collect();
    let deep_open = "<d>".repeat(MAX_DEPTH - 2);
    let deep_close = "</d>".repeat(MAX_DEPTH - 2);
    let cases = [
        ("elements with 64 attributes", {
            let unit = format!("<e{attributes}/>");
            let count = (MAX_XML_BYTES - 7) / unit.len();
            format!("<r>{}</r>", unit.repeat(count.min(MAX_ELEMENTS - 1)))
        }),
        ("prefixed elements under 4 declarations at full depth", {
            let head = format!("<r{namespaces}>{deep_open}");
            let tail = format!("{deep_close}</r>");
            let unit = "<n3:e n2:a=\"1\" n1:b=\"2\"/>";
            let count = ((MAX_XML_BYTES - head.len() - tail.len()) / unit.len())
                .min(MAX_ELEMENTS - MAX_DEPTH);
            format!("{head}{}{tail}", unit.repeat(count))
        }),
        ("comments", fill("<r>", "<!---->", "</r>")),
        ("processing instructions", fill("<r>", "<?p?>", "</r>")),
        ("cdata", fill("<r>", "<![CDATA[]]>", "</r>")),
        ("one large text node", fill("<r>", "&amp;", "</r>")),
    ];

    for (name, xml) in cases {
        assert!(xml.len() <= MAX_XML_BYTES, "{name} fits the size limit");
        let (result, elapsed) = timed(|| read(xml.as_bytes()));
        assert!(result.is_err(), "{name} is no NF-e");
        assert!(elapsed < BOUNDED, "{name} took {elapsed:?}");
    }
}

// --- The attach use case parses off the async runtime (spawn_blocking) ----------------------

#[tokio::test(flavor = "current_thread")]
async fn attach_parses_off_the_runtime_and_refuses_a_hostile_xml_with_the_usual_error() {
    let company_id = Uuid::now_v7();
    let usecase = AttachInvoiceUseCase::new(
        Arc::new(FakeInvoiceRepository::default()),
        Arc::new(FakeFinanceDirectory::default()),
        Arc::new(FakeNoteReader::default()),
        Arc::new(FakeCompanyDirectory::default()),
        Arc::new(shared_kernel::storage::InMemoryFileStorage::default()),
    );
    let actor = member(company_id, &["invoice:create"]);

    // The heaviest input the caps allow; on the one runtime thread, a ticker only advances
    // while attach awaits, so ticks during the call prove the parse ran elsewhere.
    let attributes: String = (0..MAX_ATTRIBUTES)
        .map(|index| format!(" a{index}=\"\""))
        .collect();
    let unit = format!("<e{attributes}/>");
    let heavy = format!(
        "<r>{}</r>",
        unit.repeat(((MAX_XML_BYTES - 7) / unit.len()).min(MAX_ELEMENTS - 1))
    );
    let (_, parse_alone) = timed(|| read(heavy.as_bytes()));

    let ticks = Arc::new(AtomicUsize::new(0));
    let ticker = {
        let ticks = ticks.clone();
        tokio::spawn(async move {
            loop {
                ticks.fetch_add(1, Ordering::Relaxed);
                tokio::task::yield_now().await;
            }
        })
    };
    tokio::task::yield_now().await;
    let before = ticks.load(Ordering::Relaxed);
    let result = usecase
        .handle(
            &actor,
            AttachInvoiceRequest {
                xml: Some(heavy.into_bytes()),
                ..AttachInvoiceRequest::default()
            },
        )
        .await;
    let during = ticks.load(Ordering::Relaxed) - before;
    ticker.abort();

    assert!(matches!(
        result,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "xml",
            ..
        }))
    ));
    eprintln!("parse alone {parse_alone:?}, ticks during attach {during}");
    assert!(
        during > 10,
        "the runtime thread kept running other tasks while the XML was parsed ({during} ticks)"
    );

    // And a hostile flood through the whole use case answers the same error, fast.
    let (result, elapsed) = {
        let started = Instant::now();
        let result = usecase
            .handle(
                &actor,
                AttachInvoiceRequest {
                    xml: Some(fill("<r>", "<c xmlns:n=\"u\"/>", "</r>").into_bytes()),
                    ..AttachInvoiceRequest::default()
                },
            )
            .await;
        (result, started.elapsed())
    };
    assert!(matches!(
        result,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "xml",
            ..
        }))
    ));
    assert!(elapsed < FAST, "{elapsed:?}");
}
