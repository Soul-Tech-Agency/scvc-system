use chrono::{DateTime, Utc};
use fiscal_core::complement::{attach_event_protocol, attach_protocol};
use fiscal_core::xml_utils::extract_xml_tag_value;
use fiscal_sefaz::response_parsers::{
    parse_autorizacao_response, parse_cancellation_response, parse_consulta_situacao_response,
};

use roxmltree::{Document as Xml, Node};

use super::fiscal_crate_gateway::key_in;
use super::nfe_xml::engine_detail;
use crate::application::gateways::nfe_gateway::{
    CancelReply, CancellationStatus, QueryReply, RegisteredCancellation, SefazReply,
};
use crate::application::usecases::invoice::xml_depth;
use crate::enterprise::value_objects::invoice::IssueStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Settled(IssueStatus),
    Unknown,
    Transient,
}

pub fn classify(code: &str) -> Outcome {
    match code {
        "100" | "150" => Outcome::Settled(IssueStatus::Authorized),
        "110" | "205" | "301" | "302" | "303" => Outcome::Settled(IssueStatus::Denied),
        "103" | "104" | "105" => Outcome::Settled(IssueStatus::Processing),
        "101" | "151" | "155" => Outcome::Settled(IssueStatus::Canceled),
        "217" => Outcome::Unknown,
        "108" | "109" | "656" | "999" => Outcome::Transient,
        _ => Outcome::Settled(IssueStatus::Rejected),
    }
}

pub fn transient(code: &str, message: &str) -> String {
    format!("SEFAZ is temporarily unavailable ({code}: {message})")
}

const SUPPLIER_PROBLEM: &str =
    "O problema é do sistema ou do fornecedor dele, não desta nota. Fale com o suporte.";

const SUPPLIER_REGISTRATION: &str = "Confira o cadastro do responsável técnico desta empresa na Receita do estado. Se precisar, fale com o suporte.";
const SIGNED_BEFORE_THE_CODE: &str = "Esta nota foi assinada antes de o código do responsável técnico ser configurado. Envie a nota de novo.";
const PARANA_KEY: &str = "41";

/// Every note of Paraná is signed with the supplier's code since the group exists.
fn signed_before_the_code(signed_xml: &str) -> bool {
    key_in(signed_xml).is_some_and(|key| key.starts_with(PARANA_KEY))
        && !signed_xml.contains("<hashCSRT>")
}

/// NT 2018.005 v1.52: the refusals of the supplier's group, 972 to 978.
fn explained(code: &str, message: String, signed_xml: &str) -> String {
    let advice = match code {
        "972" | "975" if signed_before_the_code(signed_xml) => SIGNED_BEFORE_THE_CODE,
        "972" | "973" | "975" | "976" | "977" | "978" => SUPPLIER_PROBLEM,
        "974" => SUPPLIER_REGISTRATION,
        _ => return message,
    };
    format!("{}. {advice}", message.trim_end_matches('.'))
}

fn reply(
    result: IssueStatus,
    code: String,
    message: String,
    reference: Option<String>,
    now: DateTime<Utc>,
    authorized_xml: Option<String>,
) -> SefazReply {
    SefazReply {
        result,
        code,
        message,
        reference,
        answered_at: now,
        authorized_xml,
    }
}

const INCOMPLETE: &str =
    "SEFAZ's authorization came without its protocol or its authorized XML; it is asked again";

fn authorized(
    code: String,
    message: String,
    protocol: Option<String>,
    signed_xml: &str,
    raw: &str,
    now: DateTime<Utc>,
) -> Result<SefazReply, String> {
    let Some(protocol) = protocol.filter(|protocol| !protocol.trim().is_empty()) else {
        tracing::warn!(code = %code, "an authorization came without its protocol");
        return Err(INCOMPLETE.to_string());
    };
    let xml = attach_protocol(signed_xml, raw).map_err(|error| {
        tracing::warn!(
            error = engine_detail(&error),
            "the authorized XML could not be assembled"
        );
        INCOMPLETE.to_string()
    })?;
    Ok(reply(
        IssueStatus::Authorized,
        code,
        message,
        Some(protocol),
        now,
        Some(xml),
    ))
}

pub fn authorization(
    raw: &str,
    signed_xml: &str,
    now: DateTime<Utc>,
) -> Result<SefazReply, String> {
    let answer = parse_autorizacao_response(raw).map_err(|error| error.to_string())?;
    let code = answer.status_code;
    let message = explained(&code, answer.status_message, signed_xml);
    match classify(&code) {
        Outcome::Transient => Err(transient(&code, &message)),
        Outcome::Settled(IssueStatus::Authorized) => {
            authorized(code, message, answer.protocol_number, signed_xml, raw, now)
        }
        Outcome::Settled(IssueStatus::Processing) => Ok(reply(
            IssueStatus::Processing,
            code,
            message,
            answer.receipt_number,
            now,
            None,
        )),
        Outcome::Settled(IssueStatus::Denied) => Ok(reply(
            IssueStatus::Denied,
            code,
            message,
            answer.protocol_number,
            now,
            None,
        )),
        Outcome::Settled(_) | Outcome::Unknown => {
            Ok(reply(IssueStatus::Rejected, code, message, None, now, None))
        }
    }
}

pub fn query(raw: &str, signed_xml: &str, now: DateTime<Utc>) -> Result<QueryReply, String> {
    let answer = parse_consulta_situacao_response(raw).map_err(|error| error.to_string())?;
    let code = answer.c_stat;
    let message = answer.x_motivo;
    let protocol = answer
        .protocol_xml
        .as_deref()
        .and_then(|xml| extract_xml_tag_value(xml, "nProt"));
    let message = explained(&code, message, signed_xml);
    match classify(&code) {
        Outcome::Transient => Err(transient(&code, &message)),
        Outcome::Unknown => Ok(QueryReply::Unknown { code, message }),
        Outcome::Settled(IssueStatus::Authorized) => {
            authorized(code, message, protocol, signed_xml, raw, now).map(QueryReply::Answered)
        }
        Outcome::Settled(status) => Ok(QueryReply::Answered(reply(
            status, code, message, protocol, now, None,
        ))),
    }
}

pub fn cancellation(
    raw: &str,
    signed_event_xml: &str,
    now: DateTime<Utc>,
) -> Result<CancelReply, String> {
    let answer = parse_cancellation_response(raw).map_err(|error| error.to_string())?;
    let code = answer.status_code;
    if classify(&code) == Outcome::Transient {
        return Err(transient(&code, &answer.status_message));
    }
    let accepted = matches!(code.as_str(), "135" | "155");
    let event_xml = if accepted {
        match attach_event_protocol(signed_event_xml, raw) {
            Ok(xml) => Some(xml),
            Err(error) => {
                tracing::error!(
                    error = engine_detail(&error),
                    "the cancellation event XML could not be assembled"
                );
                None
            }
        }
    } else {
        None
    };
    Ok(CancelReply {
        accepted,
        code,
        message: answer.status_message,
        protocol: answer.protocol_number,
        answered_at: now,
        event_xml,
    })
}

const CANCELLATION_EVENT: &str = "110111";

pub fn text_of<'a>(node: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    node.descendants()
        .find(|child| child.is_element() && child.tag_name().name() == name)
        .and_then(|child| child.text())
        .map(str::trim)
}

pub fn child<'a>(node: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == name)
}

fn registered_cancellation(
    raw: &str,
    document: &Xml<'_>,
    access_key: &str,
    authorization: &str,
    code: &str,
    message: &str,
    now: DateTime<Utc>,
) -> Option<RegisteredCancellation> {
    document
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "procEventoNFe")
        .find_map(|node| {
            let event = child(node, "evento")?;
            let answer = child(node, "retEvento")?;
            let accepted = matches!(text_of(answer, "cStat"), Some("135" | "155"));
            let same_note = text_of(answer, "chNFe") == Some(access_key)
                && text_of(event, "chNFe") == Some(access_key)
                && text_of(event, "nProt") == Some(authorization);
            let protocol = text_of(answer, "nProt").filter(|protocol| !protocol.is_empty())?;
            (text_of(event, "tpEvento") == Some(CANCELLATION_EVENT) && accepted && same_note).then(
                || RegisteredCancellation {
                    code: code.to_string(),
                    message: message.to_string(),
                    protocol: protocol.to_string(),
                    registered_at: text_of(answer, "dhRegEvento")
                        .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
                        .map_or(now, |at| at.with_timezone(&Utc)),
                    event_xml: raw[node.range()].to_string(),
                },
            )
        })
}

pub fn names_the_note(document: &Xml<'_>, access_key: &str, protocol: &str) -> Result<(), String> {
    let consulta = document
        .descendants()
        .find(|node| node.is_element() && node.tag_name().name() == "retConsSitNFe")
        .ok_or_else(|| "SEFAZ's answer is not a consulta".to_string())?;
    let named = child(consulta, "chNFe")
        .and_then(|node| node.text())
        .map(str::trim);
    if named != Some(access_key) {
        return Err("SEFAZ's answer does not name this note".to_string());
    }
    let authorization = child(consulta, "protNFe").and_then(|node| text_of(node, "nProt"));
    if authorization != Some(protocol) {
        return Err("SEFAZ's answer does not carry this note's authorization protocol".to_string());
    }
    Ok(())
}

pub fn cancellation_status(
    raw: &str,
    access_key: &str,
    protocol: &str,
    now: DateTime<Utc>,
) -> Result<CancellationStatus, String> {
    let answer = parse_consulta_situacao_response(raw).map_err(|error| error.to_string())?;
    let code = answer.c_stat;
    let message = answer.x_motivo;
    if classify(&code) == Outcome::Transient {
        return Err(transient(&code, &message));
    }
    if !xml_depth::within_limit(raw.as_bytes()) {
        return Err("SEFAZ's answer is nested too deep".to_string());
    }
    let document = Xml::parse(raw).map_err(|error| error.to_string())?;
    names_the_note(&document, access_key, protocol)?;
    let registered =
        registered_cancellation(raw, &document, access_key, protocol, &code, &message, now);
    match (classify(&code), registered) {
        (Outcome::Settled(IssueStatus::Canceled), Some(registered)) => {
            Ok(CancellationStatus::Registered(registered))
        }
        (Outcome::Settled(IssueStatus::Authorized), None) => Ok(CancellationStatus::NotCanceled),
        (Outcome::Settled(IssueStatus::Authorized), Some(_)) => {
            tracing::warn!(code = %code, "SEFAZ shows the note authorized with a cancellation event");
            Err("SEFAZ shows the note authorized with a cancellation event".to_string())
        }
        (Outcome::Settled(IssueStatus::Canceled), None) => {
            tracing::warn!(code = %code, "SEFAZ shows the note canceled without its event");
            Err("SEFAZ shows the note canceled without the cancellation event".to_string())
        }
        _ => Err(format!(
            "SEFAZ's answer does not say the note's state ({code})"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn soap(body: &str) -> String {
        format!(
            "<soap:Envelope xmlns:soap=\"http://www.w3.org/2003/05/soap-envelope\"><soap:Body><nfeResultMsg>{body}</nfeResultMsg></soap:Body></soap:Envelope>"
        )
    }

    #[test]
    fn classifies_the_codes_sefaz_answers() {
        assert_eq!(classify("100"), Outcome::Settled(IssueStatus::Authorized));
        assert_eq!(classify("150"), Outcome::Settled(IssueStatus::Authorized));
        assert_eq!(classify("302"), Outcome::Settled(IssueStatus::Denied));
        assert_eq!(classify("105"), Outcome::Settled(IssueStatus::Processing));
        assert_eq!(classify("101"), Outcome::Settled(IssueStatus::Canceled));
        assert_eq!(classify("539"), Outcome::Settled(IssueStatus::Rejected));
        assert_eq!(classify("217"), Outcome::Unknown);
        assert_eq!(classify("656"), Outcome::Transient);
    }

    #[test]
    fn a_rejection_keeps_the_code_and_the_message() {
        let raw = soap(
            "<retEnviNFe><cStat>104</cStat><xMotivo>Lote processado</xMotivo><protNFe versao=\"4.00\"><infProt><cStat>539</cStat><xMotivo>Rejeição: Duplicidade de NF-e</xMotivo></infProt></protNFe></retEnviNFe>",
        );

        let reply = authorization(&raw, "<NFe/>", Utc::now()).unwrap();

        assert_eq!(reply.result, IssueStatus::Rejected);
        assert_eq!(reply.code, "539");
        assert_eq!(reply.message, "Rejeição: Duplicidade de NF-e");
        assert!(reply.authorized_xml.is_none());
    }

    const SYSTEM: &str =
        "O problema é do sistema ou do fornecedor dele, não desta nota. Fale com o suporte.";
    const RESEND: &str = "Esta nota foi assinada antes de o código do responsável técnico ser configurado. Envie a nota de novo.";

    fn signed_note(state_code: &str, group: &str) -> String {
        format!(
            "<NFe><infNFe Id=\"NFe{state_code}261011222333000181550010000000421123456784\" versao=\"4.00\">{group}</infNFe></NFe>"
        )
    }

    fn refused(code: &str, signed_xml: &str) -> SefazReply {
        let body = format!("<cStat>{code}</cStat><xMotivo>Rejeição: motivo</xMotivo>");
        let sent = authorization(
            &soap(&format!(
                "<retEnviNFe><cStat>104</cStat><xMotivo>Lote processado</xMotivo><protNFe versao=\"4.00\"><infProt>{body}</infProt></protNFe></retEnviNFe>"
            )),
            signed_xml,
            Utc::now(),
        )
        .unwrap();
        let queried = query(
            &soap(&format!(
                "<retConsSitNFe versao=\"4.00\">{body}</retConsSitNFe>"
            )),
            signed_xml,
            Utc::now(),
        )
        .unwrap();

        match queried {
            QueryReply::Answered(queried) => assert_eq!(queried.message, sent.message),
            other => panic!("expected an answer, got {other:?}"),
        }
        assert_eq!(sent.result, IssueStatus::Rejected);
        assert_eq!(sent.code, code);
        sent
    }

    #[test]
    fn a_refusal_of_the_suppliers_group_keeps_sefazs_text_and_says_what_to_do() {
        let note = signed_note("41", "<infRespTec><hashCSRT>x</hashCSRT></infRespTec>");

        for code in ["972", "973", "975", "976", "977", "978"] {
            assert_eq!(
                refused(code, &note).message,
                format!("Rejeição: motivo. {SYSTEM}"),
                "{code}"
            );
        }
        assert_eq!(
            refused("974", &note).message,
            "Rejeição: motivo. Confira o cadastro do responsável técnico desta empresa na Receita do estado. Se precisar, fale com o suporte."
        );
        assert_eq!(refused("539", &note).message, "Rejeição: motivo");
    }

    #[test]
    fn a_note_of_parana_signed_before_the_code_is_told_to_be_sent_again() {
        let before = signed_note("41", "");
        let other_state = signed_note("50", "");

        for code in ["972", "975"] {
            assert_eq!(
                refused(code, &before).message,
                format!("Rejeição: motivo. {RESEND}")
            );
            assert_eq!(
                refused(code, &other_state).message,
                format!("Rejeição: motivo. {SYSTEM}")
            );
        }
        assert_eq!(
            refused("978", &before).message,
            format!("Rejeição: motivo. {SYSTEM}")
        );
    }

    #[test]
    fn a_lot_received_for_later_is_processing_with_its_receipt() {
        let raw = soap(
            "<retEnviNFe><cStat>103</cStat><xMotivo>Lote recebido com sucesso</xMotivo><infRec><nRec>411000012345678</nRec></infRec></retEnviNFe>",
        );

        let reply = authorization(&raw, "<NFe/>", Utc::now()).unwrap();

        assert_eq!(reply.result, IssueStatus::Processing);
        assert_eq!(reply.reference.as_deref(), Some("411000012345678"));
    }

    #[test]
    fn an_overloaded_sefaz_is_a_failure_to_try_again() {
        let raw =
            soap("<retEnviNFe><cStat>656</cStat><xMotivo>Consumo Indevido</xMotivo></retEnviNFe>");

        assert!(authorization(&raw, "<NFe/>", Utc::now()).is_err());
    }

    #[test]
    fn a_note_sefaz_does_not_have_is_unknown_to_the_query() {
        let raw = soap(
            "<retConsSitNFe><tpAmb>2</tpAmb><cStat>217</cStat><xMotivo>Rejeição: NF-e não consta na base de dados da SEFAZ</xMotivo></retConsSitNFe>",
        );

        assert!(matches!(
            query(&raw, "<NFe/>", Utc::now()).unwrap(),
            QueryReply::Unknown { code, .. } if code == "217"
        ));
    }

    #[test]
    fn a_denied_note_found_by_the_query_keeps_its_protocol() {
        let raw = soap(
            "<retConsSitNFe><cStat>110</cStat><xMotivo>Uso Denegado</xMotivo><protNFe><infProt><cStat>110</cStat><nProt>141260000000003</nProt></infProt></protNFe></retConsSitNFe>",
        );

        match query(&raw, "<NFe/>", Utc::now()).unwrap() {
            QueryReply::Answered(reply) => {
                assert_eq!(reply.result, IssueStatus::Denied);
                assert_eq!(reply.reference.as_deref(), Some("141260000000003"));
            }
            other => panic!("expected an answer, got {other:?}"),
        }
    }

    #[test]
    fn what_is_not_a_sefaz_answer_is_an_error_and_never_a_panic() {
        let nested = format!("{}{}", "<a>".repeat(100_000), "</a>".repeat(100_000));
        let long = format!("<cStat>{}</cStat>", "9".repeat(1_000_000));
        for raw in ["", "garbage", "<cStat>", "</cStat><cStat>", nested.as_str()] {
            assert!(
                authorization(raw, "<NFe/>", Utc::now()).is_err(),
                "{raw:.20}"
            );
            assert!(query(raw, "<NFe/>", Utc::now()).is_err(), "{raw:.20}");
            assert!(cancellation(raw, "<x/>", Utc::now()).is_err(), "{raw:.20}");
        }
        let reply = authorization(
            &soap(&format!("<retEnviNFe>{long}</retEnviNFe>")),
            "<NFe/>",
            Utc::now(),
        );
        if let Ok(reply) = reply {
            assert_eq!(reply.result, IssueStatus::Rejected);
        }
    }

    #[test]
    fn text_that_only_looks_like_a_status_does_not_authorize_a_rejected_note() {
        let raw = soap(
            "<retEnviNFe><cStat>104</cStat><xMotivo>Lote processado</xMotivo><protNFe versao=\"4.00\"><infProt><cStat>539</cStat><xMotivo>Rejeição: &lt;cStat&gt;100&lt;/cStat&gt; &lt;nProt&gt;141260000000001&lt;/nProt&gt;</xMotivo></infProt></protNFe></retEnviNFe>",
        );

        let reply = authorization(&raw, "<NFe/>", Utc::now()).unwrap();

        assert_eq!(reply.result, IssueStatus::Rejected);
        assert_eq!(reply.code, "539");
        assert!(reply.reference.is_none());
        assert!(reply.authorized_xml.is_none());
    }

    #[test]
    fn an_authorization_without_its_protocol_is_not_taken_as_an_authorization() {
        let raw = soap(
            "<retEnviNFe><cStat>104</cStat><xMotivo>Lote processado</xMotivo><protNFe versao=\"4.00\"><infProt><cStat>100</cStat><xMotivo>Autorizado o uso da NF-e</xMotivo></infProt></protNFe></retEnviNFe>",
        );

        let result = authorization(&raw, "<NFe/>", Utc::now());

        assert!(
            result.is_err()
                || result
                    .as_ref()
                    .is_ok_and(|reply| reply.result != IssueStatus::Authorized),
            "{result:?}"
        );
    }

    #[test]
    fn an_authorization_whose_xml_cannot_be_assembled_is_not_taken_as_an_authorization() {
        let raw = soap(
            "<retEnviNFe><cStat>104</cStat><xMotivo>Lote processado</xMotivo><protNFe versao=\"4.00\"><infProt><cStat>100</cStat><xMotivo>Autorizado o uso da NF-e</xMotivo><nProt>141260000000001</nProt></infProt></protNFe></retEnviNFe>",
        );

        let result = authorization(&raw, "<not-a-signed-nfe/>", Utc::now());

        assert!(
            result.is_err()
                || result.as_ref().is_ok_and(|reply| {
                    reply.result != IssueStatus::Authorized || reply.authorized_xml.is_some()
                }),
            "{result:?}"
        );
    }

    #[test]
    fn a_complete_authorization_keeps_its_protocol_and_the_authorized_xml() {
        let key = "41261011222333000181550010000000421123456784";
        let signed = format!(
            "<NFe xmlns=\"http://www.portalfiscal.inf.br/nfe\"><infNFe Id=\"NFe{key}\" versao=\"4.00\"></infNFe><Signature><SignedInfo><Reference><DigestValue>abc=</DigestValue></Reference></SignedInfo></Signature></NFe>"
        );
        let raw = soap(&format!(
            "<retEnviNFe><cStat>104</cStat><xMotivo>Lote processado</xMotivo><protNFe versao=\"4.00\"><infProt><chNFe>{key}</chNFe><cStat>100</cStat><xMotivo>Autorizado o uso da NF-e</xMotivo><nProt>141260000000001</nProt><digVal>abc=</digVal></infProt></protNFe></retEnviNFe>"
        ));

        let reply = authorization(&raw, &signed, Utc::now()).unwrap();

        assert_eq!(reply.result, IssueStatus::Authorized);
        assert_eq!(reply.reference.as_deref(), Some("141260000000001"));
        let xml = reply.authorized_xml.unwrap();
        assert!(xml.contains("nfeProc"));
        assert!(xml.contains("141260000000001"));
    }

    #[test]
    fn an_authorization_found_by_the_query_keeps_its_protocol_and_the_authorized_xml() {
        let key = "41261011222333000181550010000000421123456784";
        let signed = format!(
            "<NFe xmlns=\"http://www.portalfiscal.inf.br/nfe\"><infNFe Id=\"NFe{key}\" versao=\"4.00\"></infNFe><Signature><SignedInfo><Reference><DigestValue>abc=</DigestValue></Reference></SignedInfo></Signature></NFe>"
        );
        for code in ["100", "150"] {
            let raw = soap(&format!(
                "<retConsSitNFe versao=\"4.00\"><tpAmb>2</tpAmb><verAplic>PR-v4</verAplic><cStat>{code}</cStat><xMotivo>Autorizado o uso da NF-e</xMotivo><protNFe versao=\"4.00\"><infProt><tpAmb>2</tpAmb><chNFe>{key}</chNFe><dhRecbto>2026-10-15T10:30:00-03:00</dhRecbto><nProt>141260000000001</nProt><digVal>abc=</digVal><cStat>{code}</cStat><xMotivo>Autorizado o uso da NF-e</xMotivo></infProt></protNFe></retConsSitNFe>"
            ));

            match query(&raw, &signed, Utc::now()).unwrap() {
                QueryReply::Answered(reply) => {
                    assert_eq!(reply.result, IssueStatus::Authorized, "{code}");
                    assert_eq!(reply.reference.as_deref(), Some("141260000000001"));
                    assert!(reply.authorized_xml.unwrap().contains("nfeProc"));
                }
                other => panic!("expected an answer, got {other:?}"),
            }
        }
    }

    #[test]
    fn an_authorization_of_another_note_is_never_attached_to_this_one() {
        let key = "41261011222333000181550010000000421123456784";
        let other = "41261011222333000181550010000000431123456785";
        let signed = format!(
            "<NFe xmlns=\"http://www.portalfiscal.inf.br/nfe\"><infNFe Id=\"NFe{key}\" versao=\"4.00\"></infNFe><Signature><SignedInfo><Reference><DigestValue>abc=</DigestValue></Reference></SignedInfo></Signature></NFe>"
        );
        let raw = soap(&format!(
            "<retEnviNFe><cStat>104</cStat><xMotivo>Lote processado</xMotivo><protNFe versao=\"4.00\"><infProt><chNFe>{other}</chNFe><cStat>100</cStat><xMotivo>Autorizado o uso da NF-e</xMotivo><nProt>141260000000002</nProt><digVal>zzz=</digVal></infProt></protNFe></retEnviNFe>"
        ));

        let result = authorization(&raw, &signed, Utc::now());

        assert!(
            result.is_err()
                || result
                    .as_ref()
                    .is_ok_and(|reply| reply.result != IssueStatus::Authorized),
            "{result:?}"
        );
    }

    #[test]
    fn an_authorization_found_by_the_query_without_its_protocol_is_asked_again() {
        let raw = soap(
            "<retConsSitNFe><cStat>100</cStat><xMotivo>Autorizado o uso da NF-e</xMotivo></retConsSitNFe>",
        );

        assert!(query(&raw, "<NFe/>", Utc::now()).is_err());
    }

    #[test]
    fn a_refused_cancellation_is_not_accepted() {
        let raw = soap(
            "<retEnvEvento><retEvento><infEvento><cStat>501</cStat><xMotivo>Rejeição: Prazo de Cancelamento Superior ao Previsto na Legislação</xMotivo></infEvento></retEvento></retEnvEvento>",
        );

        let reply = cancellation(&raw, "<envEvento/>", Utc::now()).unwrap();

        assert!(!reply.accepted);
        assert_eq!(reply.code, "501");
        assert!(reply.event_xml.is_none());
    }

    const KEY: &str = "41261011222333000181550010000000421123456784";
    const AUTHORIZATION: &str = "141260000000001";

    fn consulta(code: &str, motivo: &str, events: &str) -> String {
        soap(&format!(
            "<retConsSitNFe versao=\"4.00\"><tpAmb>2</tpAmb><cStat>{code}</cStat><xMotivo>{motivo}</xMotivo><cUF>41</cUF><chNFe>{KEY}</chNFe><protNFe versao=\"4.00\"><infProt><chNFe>{KEY}</chNFe><nProt>{AUTHORIZATION}</nProt><cStat>100</cStat></infProt></protNFe>{events}</retConsSitNFe>"
        ))
    }

    fn cancellation_event(event_code: &str, answer_code: &str) -> String {
        format!(
            "<procEventoNFe versao=\"1.00\" xmlns=\"http://www.portalfiscal.inf.br/nfe\"><evento versao=\"1.00\"><infEvento Id=\"ID{event_code}{KEY}01\"><chNFe>{KEY}</chNFe><tpEvento>{event_code}</tpEvento><detEvento><nProt>{AUTHORIZATION}</nProt><xJust>Venda desfeita a pedido do comprador</xJust></detEvento></infEvento></evento><retEvento versao=\"1.00\"><infEvento><cStat>{answer_code}</cStat><xMotivo>Evento registrado e vinculado a NF-e</xMotivo><chNFe>{KEY}</chNFe><tpEvento>{event_code}</tpEvento><dhRegEvento>2026-11-27T10:30:00-03:00</dhRegEvento><nProt>141260000000099</nProt></infEvento></retEvento></procEventoNFe>"
        )
    }

    #[test]
    fn a_registered_cancellation_found_by_the_query_keeps_its_protocol_and_event_xml() {
        let event = cancellation_event("110111", "135");
        let raw = consulta("101", "Cancelamento de NF-e homologado", &event);

        let status = cancellation_status(&raw, KEY, AUTHORIZATION, Utc::now()).unwrap();

        let CancellationStatus::Registered(registered) = status else {
            panic!("expected a registered cancellation, got {status:?}");
        };
        assert_eq!(registered.code, "101");
        assert_eq!(registered.protocol, "141260000000099");
        assert_eq!(
            registered.registered_at,
            DateTime::parse_from_rfc3339("2026-11-27T13:30:00Z").unwrap()
        );
        assert_eq!(registered.event_xml, event);
    }

    #[test]
    fn an_authorized_note_without_a_cancellation_is_not_canceled() {
        let raw = consulta(
            "100",
            "Autorizado o uso da NF-e",
            &cancellation_event("110110", "135"),
        );

        assert_eq!(
            cancellation_status(&raw, KEY, AUTHORIZATION, Utc::now()).unwrap(),
            CancellationStatus::NotCanceled
        );
    }

    #[test]
    fn a_cancellation_status_that_cannot_be_trusted_is_a_failure() {
        let without_event = consulta("101", "Cancelamento de NF-e homologado", "");
        let refused_event = consulta(
            "101",
            "Cancelamento de NF-e homologado",
            &cancellation_event("110111", "573"),
        );
        let unavailable = soap(
            "<retConsSitNFe><cStat>656</cStat><xMotivo>Consumo Indevido</xMotivo></retConsSitNFe>",
        );
        let unknown = soap(
            "<retConsSitNFe><cStat>217</cStat><xMotivo>NF-e não consta na base de dados da SEFAZ</xMotivo></retConsSitNFe>",
        );
        let other_protocol = consulta("100", "Autorizado o uso da NF-e", "");

        for raw in [without_event, refused_event, unavailable, unknown] {
            assert!(cancellation_status(&raw, KEY, AUTHORIZATION, Utc::now()).is_err());
        }
        assert!(cancellation_status(&other_protocol, KEY, "141260000000002", Utc::now()).is_err());
        assert!(
            cancellation_status(
                &other_protocol,
                "41261011222333000181550010000000431123456785",
                AUTHORIZATION,
                Utc::now()
            )
            .is_err()
        );
    }

    fn registered(raw: &str) -> RegisteredCancellation {
        match cancellation_status(raw, KEY, AUTHORIZATION, Utc::now()).unwrap() {
            CancellationStatus::Registered(registered) => registered,
            other => panic!("expected a registered cancellation, got {other:?}"),
        }
    }

    #[test]
    fn a_late_cancellation_answered_155_is_registered() {
        let raw = consulta(
            "101",
            "Cancelamento homologado",
            &cancellation_event("110111", "155"),
        );

        assert_eq!(registered(&raw).protocol, "141260000000099");
    }

    #[test]
    fn the_cancellation_event_is_found_among_other_events() {
        let events = format!(
            "{}{}",
            cancellation_event("110110", "135"),
            cancellation_event("110111", "135")
        );
        let raw = consulta("101", "Cancelamento homologado", &events);

        let found = registered(&raw);

        assert!(found.event_xml.contains("<tpEvento>110111</tpEvento>"));
        assert!(!found.event_xml.contains("<tpEvento>110110</tpEvento>"));
    }

    #[test]
    fn a_cancellation_event_of_another_note_is_not_a_registration() {
        let other = "41261011222333000181550010000000431123456785";
        let event = cancellation_event("110111", "135").replace(
            &format!("<chNFe>{KEY}</chNFe><tpEvento>110111</tpEvento><dhRegEvento>"),
            &format!("<chNFe>{other}</chNFe><tpEvento>110111</tpEvento><dhRegEvento>"),
        );
        let raw = consulta("101", "Cancelamento homologado", &event);

        assert!(cancellation_status(&raw, KEY, AUTHORIZATION, Utc::now()).is_err());
    }

    #[test]
    fn a_cancellation_answer_without_its_protocol_is_not_a_registration() {
        let event = cancellation_event("110111", "135")
            .replace("<nProt>141260000000099</nProt>", "<nProt></nProt>");
        let raw = consulta("101", "Cancelamento homologado", &event);

        assert!(cancellation_status(&raw, KEY, AUTHORIZATION, Utc::now()).is_err());
    }

    #[test]
    fn a_cancellation_answer_without_its_date_is_registered_at_the_time_of_the_query() {
        let event = cancellation_event("110111", "135")
            .replace("<dhRegEvento>2026-11-27T10:30:00-03:00</dhRegEvento>", "");
        let raw = consulta("101", "Cancelamento homologado", &event);
        let now = DateTime::parse_from_rfc3339("2026-12-01T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);

        let CancellationStatus::Registered(found) =
            cancellation_status(&raw, KEY, AUTHORIZATION, now).unwrap()
        else {
            panic!("expected a registered cancellation");
        };

        assert_eq!(found.registered_at, now);
    }

    #[test]
    fn an_answer_that_is_not_xml_or_not_a_consulta_is_a_failure() {
        for raw in [
            "".to_string(),
            "not xml at all".to_string(),
            "<soap:Envelope".to_string(),
            soap("<retConsSitNFe><xMotivo>sem codigo</xMotivo></retConsSitNFe>"),
        ] {
            assert!(
                cancellation_status(&raw, KEY, AUTHORIZATION, Utc::now()).is_err(),
                "{raw}"
            );
        }
    }

    #[test]
    fn an_answer_nested_too_deep_is_a_failure() {
        let depth = 5_000;
        let raw = format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth));

        assert!(cancellation_status(&raw, KEY, AUTHORIZATION, Utc::now()).is_err());
    }

    #[test]
    fn the_service_being_down_is_a_failure_even_with_a_cancellation_event() {
        let raw = consulta(
            "108",
            "Serviço Paralisado Momentaneamente",
            &cancellation_event("110111", "135"),
        );

        assert!(cancellation_status(&raw, KEY, AUTHORIZATION, Utc::now()).is_err());
    }

    #[test]
    fn a_note_answered_about_with_another_key_is_a_failure() {
        let raw = consulta("100", "Autorizado o uso da NF-e", "").replacen(
            &format!("<cStat>100</cStat><xMotivo>Autorizado o uso da NF-e</xMotivo><cUF>41</cUF><chNFe>{KEY}</chNFe>"),
            "<cStat>100</cStat><xMotivo>Autorizado o uso da NF-e</xMotivo><cUF>41</cUF><chNFe>41261011222333000181550010000000431123456785</chNFe>",
            1,
        );

        assert!(cancellation_status(&raw, KEY, AUTHORIZATION, Utc::now()).is_err());
    }

    #[test]
    fn an_authorized_answer_carrying_a_cancellation_event_is_a_failure() {
        let raw = consulta(
            "100",
            "Autorizado o uso da NF-e",
            &cancellation_event("110111", "135"),
        );

        assert!(cancellation_status(&raw, KEY, AUTHORIZATION, Utc::now()).is_err());
    }

    #[test]
    fn an_answer_without_the_key_or_the_authorization_protocol_is_a_failure() {
        let full = consulta(
            "101",
            "Cancelamento homologado",
            &cancellation_event("110111", "135"),
        );
        let without_key = full.replacen(
            &format!("<cUF>41</cUF><chNFe>{KEY}</chNFe>"),
            "<cUF>41</cUF>",
            1,
        );
        let without_authorization = full.replacen(
            &format!("<protNFe versao=\"4.00\"><infProt><chNFe>{KEY}</chNFe><nProt>{AUTHORIZATION}</nProt><cStat>100</cStat></infProt></protNFe>"),
            "",
            1,
        );

        for raw in [without_key, without_authorization] {
            assert!(cancellation_status(&raw, KEY, AUTHORIZATION, Utc::now()).is_err());
        }
    }

    #[test]
    fn a_cancellation_event_of_another_key_or_authorization_is_not_a_registration() {
        let other_key = "41261011222333000181550010000000431123456785";
        let event = cancellation_event("110111", "135");
        let other_event_key = event.replacen(
            &format!("<chNFe>{KEY}</chNFe><tpEvento>110111</tpEvento><detEvento>"),
            &format!("<chNFe>{other_key}</chNFe><tpEvento>110111</tpEvento><detEvento>"),
            1,
        );
        let other_authorization = event.replacen(
            &format!("<detEvento><nProt>{AUTHORIZATION}</nProt>"),
            "<detEvento><nProt>141260000000002</nProt>",
            1,
        );

        for event in [other_event_key, other_authorization] {
            let raw = consulta("101", "Cancelamento homologado", &event);
            assert!(cancellation_status(&raw, KEY, AUTHORIZATION, Utc::now()).is_err());
        }
    }
}
