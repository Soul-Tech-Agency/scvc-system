use chrono::{DateTime, Utc};
use fiscal_core::complement::{attach_event_protocol, attach_protocol};
use fiscal_core::xml_utils::extract_xml_tag_value;
use fiscal_sefaz::response_parsers::{
    parse_autorizacao_response, parse_cancellation_response, parse_consulta_situacao_response,
};

use crate::application::gateways::nfe_gateway::{CancelReply, QueryReply, SefazReply};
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

fn transient(code: &str, message: &str) -> String {
    format!("SEFAZ is temporarily unavailable ({code}: {message})")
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
        tracing::warn!(error = %error, "the authorized XML could not be assembled");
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
    let message = answer.status_message;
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
                tracing::error!(error = %error, "the cancellation event XML could not be assembled");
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
}
