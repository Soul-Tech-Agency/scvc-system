use chrono::{DateTime, Utc};
use fiscal_core::complement::attach_inutilizacao;
use fiscal_sefaz::response_parsers::parse_inutilizacao_response;
use roxmltree::{Document as Xml, Node};

use super::nfe_xml::engine_detail;
use super::sefaz_answers::{Outcome, classify, text_of, transient};
use super::sefaz_corrections::moment;
use crate::application::gateways::nfe_gateway::{RegisteredVoiding, VoidingReply};
use crate::application::usecases::invoice::xml_depth;

const VOIDED: &str = "102";
const SAME_RANGE: &str = "563";
const SAME_FIELDS: [&str; 7] = ["tpAmb", "cUF", "ano", "mod", "serie", "nNFIni", "nNFFin"];

fn element<'a>(document: &'a Xml<'a>, name: &str) -> Result<Node<'a, 'a>, String> {
    document
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == name)
        .ok_or_else(|| format!("the voiding has no <{name}>"))
}

/// SEFAZ answers 563 with the protocol of the request it already registered for the
/// same numbers, so that answer closes the request as the first one would.
fn already_registered(raw: &str, signed_xml: &str) -> Result<String, String> {
    if !xml_depth::within_limit(raw.as_bytes()) {
        return Err("SEFAZ's answer is nested too deep".to_string());
    }
    let answers = Xml::parse(raw).map_err(|error| error.to_string())?;
    let requests = Xml::parse(signed_xml).map_err(|error| error.to_string())?;
    let answer = element(&answers, "retInutNFe")?;
    let request = element(&requests, "inutNFe")?;
    if let Some(field) = SAME_FIELDS.iter().find(|field| {
        text_of(answer, field).is_some_and(|answered| Some(answered) != text_of(request, field))
    }) {
        return Err(format!("SEFAZ answered another {field}"));
    }
    Ok(format!(
        "<ProcInutNFe versao=\"4.00\" xmlns=\"http://www.portalfiscal.inf.br/nfe\">{}{}</ProcInutNFe>",
        &signed_xml[request.range()],
        &raw[answer.range()]
    ))
}

pub fn voiding(raw: &str, signed_xml: &str, now: DateTime<Utc>) -> Result<VoidingReply, String> {
    let answer = parse_inutilizacao_response(raw).map_err(|error| error.to_string())?;
    let (code, message) = (answer.c_stat, answer.x_motivo);
    if classify(&code) == Outcome::Transient {
        return Err(transient(&code, &message));
    }
    let protocol = answer.n_prot.filter(|protocol| !protocol.trim().is_empty());
    let (protocol, xml) = match (code.as_str(), protocol) {
        (VOIDED, Some(protocol)) => (
            protocol,
            attach_inutilizacao(signed_xml, raw)
                .map_err(|error| engine_detail(&error).to_string())?,
        ),
        (VOIDED, None) => {
            return Err("SEFAZ voided the numbers without the protocol".to_string());
        }
        (SAME_RANGE, Some(protocol)) => (protocol, already_registered(raw, signed_xml)?),
        (SAME_RANGE, None) => return Ok(VoidingReply::Duplicate { code, message }),
        _ => return Ok(VoidingReply::Refused { code, message }),
    };
    Ok(VoidingReply::Registered(RegisteredVoiding {
        code,
        message,
        protocol,
        registered_at: moment(answer.dh_recbto.as_deref(), now),
        xml,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMESPACE: &str = "xmlns=\"http://www.portalfiscal.inf.br/nfe\"";

    fn signed() -> String {
        format!(
            "<inutNFe {NAMESPACE} versao=\"4.00\"><infInut Id=\"ID41\"><tpAmb>2</tpAmb><xServ>INUTILIZAR</xServ><cUF>41</cUF><ano>26</ano><CNPJ>11222333000181</CNPJ><mod>55</mod><serie>1</serie><nNFIni>3</nNFIni><nNFFin>7</nNFFin><xJust>Número pulado na troca</xJust></infInut><Signature/></inutNFe>"
        )
    }

    fn answer(code: &str, last: &str, protocol: &str) -> String {
        format!(
            "<soap:Envelope xmlns:soap=\"http://www.w3.org/2003/05/soap-envelope\"><soap:Body><nfeResultMsg><retInutNFe {NAMESPACE} versao=\"4.00\"><infInut><tpAmb>2</tpAmb><verAplic>PR</verAplic><cStat>{code}</cStat><xMotivo>Resposta</xMotivo><cUF>41</cUF><ano>26</ano><CNPJ>11222333000181</CNPJ><mod>55</mod><serie>1</serie><nNFIni>3</nNFIni><nNFFin>{last}</nNFFin><dhRecbto>2026-12-26T10:30:00-03:00</dhRecbto>{protocol}</infInut></retInutNFe></nfeResultMsg></soap:Body></soap:Envelope>"
        )
    }

    const PROTOCOL: &str = "<nProt>141260000000102</nProt>";

    #[test]
    fn a_voiding_is_registered_only_with_sefaz_s_protocol() {
        for code in ["102", "563"] {
            let VoidingReply::Registered(voided) =
                voiding(&answer(code, "7", PROTOCOL), &signed(), Utc::now()).unwrap()
            else {
                panic!("expected a registered voiding for {code}");
            };

            assert_eq!(voided.protocol, "141260000000102");
            assert_eq!(
                voided.registered_at,
                DateTime::parse_from_rfc3339("2026-12-26T13:30:00Z").unwrap()
            );
            let kept = Xml::parse(&voided.xml).unwrap();
            assert_eq!(kept.root_element().tag_name().name(), "ProcInutNFe");
            assert!(voided.xml.contains("<xJust>Número pulado na troca</xJust>"));
            assert!(voided.xml.contains(PROTOCOL));
        }
        assert!(voiding(&answer("102", "7", ""), &signed(), Utc::now()).is_err());
        assert!(matches!(
            voiding(&answer("563", "7", ""), &signed(), Utc::now()),
            Ok(VoidingReply::Duplicate { code, .. }) if code == "563"
        ));
    }

    #[test]
    fn an_answer_about_other_numbers_is_a_failure() {
        for code in ["102", "563"] {
            assert!(voiding(&answer(code, "8", PROTOCOL), &signed(), Utc::now()).is_err());
        }
    }

    #[test]
    fn a_refusal_and_a_busy_sefaz_are_told_apart() {
        for code in ["241", "256", "201"] {
            assert!(matches!(
                voiding(&answer(code, "7", ""), &signed(), Utc::now()),
                Ok(VoidingReply::Refused { code: refused, .. }) if refused == code
            ));
        }
        for code in ["108", "109", "656", "999"] {
            assert!(voiding(&answer(code, "7", ""), &signed(), Utc::now()).is_err());
        }
    }
}
