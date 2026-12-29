use chrono::{DateTime, Utc};
use fiscal_core::complement::attach_event_protocol;
use fiscal_core::xml_utils::extract_xml_tag_value;
use fiscal_sefaz::response_parsers::{
    parse_cancellation_response, parse_consulta_situacao_response,
};
use roxmltree::{Document as Xml, Node};

use super::nfe_xml::engine_detail;
use super::sefaz_answers::{Outcome, child, classify, names_the_note, text_of, transient};
use crate::application::gateways::nfe_gateway::{
    CorrectionReply, CorrectionRequest, RegisteredCorrection, SequenceStatus,
};
use crate::application::usecases::invoice::xml_depth;
use crate::enterprise::entities::correction::DUPLICATE_EVENT;
use crate::enterprise::value_objects::invoice::IssueStatus;

const CORRECTION_EVENT: &str = "110110";
const LOT_PROCESSED: &str = "128";

fn accepted(code: &str) -> bool {
    matches!(code, "135" | "136")
}

pub fn moment(text: Option<&str>, now: DateTime<Utc>) -> DateTime<Utc> {
    text.and_then(|at| DateTime::parse_from_rfc3339(at.trim()).ok())
        .map_or(now, |at| at.with_timezone(&Utc))
}

pub fn correction(
    raw: &str,
    signed_event_xml: &str,
    now: DateTime<Utc>,
) -> Result<CorrectionReply, String> {
    let answer = parse_cancellation_response(raw).map_err(|error| error.to_string())?;
    let code = answer.status_code;
    let message = answer.status_message;
    if classify(&code) == Outcome::Transient {
        return Err(transient(&code, &message));
    }
    if code == LOT_PROCESSED {
        return Err("SEFAZ processed the lot without the event's answer".to_string());
    }
    if code == DUPLICATE_EVENT {
        return Ok(CorrectionReply::Duplicate { code, message });
    }
    if !accepted(&code) {
        return Ok(CorrectionReply::Refused { code, message });
    }
    let protocol = answer
        .protocol_number
        .filter(|protocol| !protocol.trim().is_empty())
        .ok_or_else(|| "SEFAZ registered the letter without its protocol".to_string())?;
    let event_xml = attach_event_protocol(signed_event_xml, raw)
        .map_err(|error| engine_detail(&error).to_string())?;
    let registered_at = moment(extract_xml_tag_value(raw, "dhRegEvento").as_deref(), now);
    Ok(CorrectionReply::Registered(RegisteredCorrection {
        code,
        message,
        protocol,
        registered_at,
        event_xml,
    }))
}

fn same_text(found: Option<&str>, sent: &str) -> bool {
    found.is_some_and(|found| found.split_whitespace().eq(sent.split_whitespace()))
}

fn letter_event<'a>(node: Node<'a, 'a>, request: &CorrectionRequest<'_>) -> bool {
    let (Some(event), Some(answer)) = (child(node, "evento"), child(node, "retEvento")) else {
        return false;
    };
    let access_key = Some(request.access_key.as_str());
    text_of(event, "tpEvento") == Some(CORRECTION_EVENT)
        && text_of(event, "chNFe") == access_key
        && text_of(answer, "chNFe") == access_key
        && text_of(event, "nSeqEvento").and_then(|sequence| sequence.parse().ok())
            == Some(request.sequence)
        && text_of(answer, "cStat").is_some_and(accepted)
}

pub fn correction_status(
    raw: &str,
    request: &CorrectionRequest<'_>,
    now: DateTime<Utc>,
) -> Result<SequenceStatus, String> {
    let answer = parse_consulta_situacao_response(raw).map_err(|error| error.to_string())?;
    match classify(&answer.c_stat) {
        Outcome::Transient => return Err(transient(&answer.c_stat, &answer.x_motivo)),
        Outcome::Settled(IssueStatus::Authorized | IssueStatus::Canceled) => {}
        _ => {
            return Err(format!(
                "SEFAZ's answer does not say the note's state ({})",
                answer.c_stat
            ));
        }
    }
    if !xml_depth::within_limit(raw.as_bytes()) {
        return Err("SEFAZ's answer is nested too deep".to_string());
    }
    let document = Xml::parse(raw).map_err(|error| error.to_string())?;
    names_the_note(&document, request.access_key.as_str(), request.protocol)?;
    let Some(node) = document
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "procEventoNFe")
        .find(|node| letter_event(*node, request))
    else {
        return Ok(SequenceStatus::Free);
    };
    if !same_text(text_of(node, "xCorrecao"), request.text) {
        return Ok(SequenceStatus::TakenByAnotherText);
    }
    let answer = child(node, "retEvento").unwrap_or(node);
    let protocol = text_of(answer, "nProt")
        .filter(|protocol| !protocol.is_empty())
        .ok_or_else(|| "SEFAZ shows the letter without its protocol".to_string())?;
    Ok(SequenceStatus::Registered(RegisteredCorrection {
        code: text_of(answer, "cStat").unwrap_or_default().to_string(),
        message: text_of(answer, "xMotivo").unwrap_or_default().to_string(),
        protocol: protocol.to_string(),
        registered_at: moment(text_of(answer, "dhRegEvento"), now),
        event_xml: raw[node.range()].to_string(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::access_key::AccessKey;
    use shared_kernel::value_objects::Document;

    const KEY: &str = "41261011222333000181550010000000421123456780";
    const AUTHORIZATION: &str = "141260000000001";
    const TEXT: &str = "Transportadora correta: Silva & Filhos";

    fn soap(body: &str) -> String {
        format!(
            "<soap:Envelope xmlns:soap=\"http://www.w3.org/2003/05/soap-envelope\"><soap:Body><nfeResultMsg>{body}</nfeResultMsg></soap:Body></soap:Envelope>"
        )
    }

    fn answer(code: &str, message: &str, protocol: &str) -> String {
        soap(&format!(
            "<retEnvEvento versao=\"1.00\"><idLote>7</idLote><cStat>128</cStat><xMotivo>Lote de evento processado</xMotivo><retEvento versao=\"1.00\"><infEvento><cStat>{code}</cStat><xMotivo>{message}</xMotivo><chNFe>{KEY}</chNFe><dhRegEvento>2026-12-26T10:30:00-03:00</dhRegEvento>{protocol}</infEvento></retEvento></retEnvEvento>"
        ))
    }

    fn signed() -> String {
        format!(
            "<envEvento versao=\"1.00\"><idLote>7</idLote><evento versao=\"1.00\"><infEvento><chNFe>{KEY}</chNFe></infEvento></evento></envEvento>"
        )
    }

    fn event(code: &str, sequence: &str, text: &str) -> String {
        format!(
            "<procEventoNFe versao=\"1.00\"><evento><infEvento><chNFe>{KEY}</chNFe><tpEvento>110110</tpEvento><nSeqEvento>{sequence}</nSeqEvento><detEvento><xCorrecao>{text}</xCorrecao></detEvento></infEvento></evento><retEvento><infEvento><cStat>{code}</cStat><xMotivo>Evento registrado e vinculado a NF-e</xMotivo><chNFe>{KEY}</chNFe><dhRegEvento>2026-12-26T10:30:00-03:00</dhRegEvento><nProt>141260000000088</nProt></infEvento></retEvento></procEventoNFe>"
        )
    }

    fn consulta(code: &str, events: &str) -> String {
        soap(&format!(
            "<retConsSitNFe versao=\"4.00\"><cStat>{code}</cStat><xMotivo>Situação</xMotivo><chNFe>{KEY}</chNFe><protNFe versao=\"4.00\"><infProt><chNFe>{KEY}</chNFe><nProt>{AUTHORIZATION}</nProt><cStat>100</cStat></infProt></protNFe>{events}</retConsSitNFe>"
        ))
    }

    fn status(raw: &str, protocol: &str) -> Result<SequenceStatus, String> {
        correction_status(
            raw,
            &CorrectionRequest {
                issuer_document: &Document::new("11222333000181").unwrap(),
                access_key: &AccessKey::new(KEY).unwrap(),
                protocol,
                sequence: 2,
                text: TEXT,
            },
            Utc::now(),
        )
    }

    #[test]
    fn a_registered_letter_keeps_its_protocol_date_and_event_xml() {
        for code in ["135", "136"] {
            let raw = answer(code, "Evento registrado", "<nProt>141260000000088</nProt>");

            let CorrectionReply::Registered(letter) =
                correction(&raw, &signed(), Utc::now()).unwrap()
            else {
                panic!("expected a registered letter for {code}");
            };

            assert_eq!(letter.protocol, "141260000000088");
            assert_eq!(
                letter.registered_at,
                DateTime::parse_from_rfc3339("2026-12-26T13:30:00Z").unwrap()
            );
            assert!(letter.event_xml.contains("procEventoNFe"));
            assert!(letter.event_xml.contains("141260000000088"));
        }
    }

    #[test]
    fn a_refusal_a_duplicate_and_a_busy_sefaz_are_told_apart() {
        assert!(matches!(
            correction(&answer("501", "Rejeição: Prazo superior", ""), &signed(), Utc::now()),
            Ok(CorrectionReply::Refused { code, message })
                if code == "501" && message == "Rejeição: Prazo superior"
        ));
        assert!(matches!(
            correction(&answer("573", "Rejeição: Duplicidade de Evento", ""), &signed(), Utc::now()),
            Ok(CorrectionReply::Duplicate { code, .. }) if code == "573"
        ));
        for code in ["108", "109", "656", "999"] {
            assert!(
                correction(
                    &answer(code, "Serviço paralisado", ""),
                    &signed(),
                    Utc::now()
                )
                .is_err()
            );
        }
    }

    #[test]
    fn an_answer_that_does_not_settle_the_letter_is_a_failure() {
        let lot_only = soap(
            "<retEnvEvento><cStat>128</cStat><xMotivo>Lote de evento processado</xMotivo></retEnvEvento>",
        );

        assert!(correction(&lot_only, &signed(), Utc::now()).is_err());
        assert!(
            correction(
                &answer("135", "Evento registrado", ""),
                &signed(),
                Utc::now()
            )
            .is_err()
        );
        assert!(
            correction(
                &answer("135", "Evento registrado", "<nProt>1</nProt>"),
                "<outro/>",
                Utc::now()
            )
            .is_err()
        );
    }

    #[test]
    fn the_query_finds_the_letter_by_sequence_and_text_even_on_a_canceled_note() {
        let mine = event("135", "2", "Transportadora correta: Silva &amp; Filhos");
        let events = format!(
            "{}{mine}",
            event("135", "1", "Outra carta, anterior a esta")
        );
        for code in ["100", "150", "101", "151", "155"] {
            let SequenceStatus::Registered(letter) =
                status(&consulta(code, &events), AUTHORIZATION).unwrap()
            else {
                panic!("expected the letter for {code}");
            };
            assert_eq!(letter.protocol, "141260000000088");
            assert_eq!(letter.code, "135");
            assert_eq!(letter.event_xml, mine);
        }
    }

    #[test]
    fn a_sequence_is_free_or_taken_by_another_text() {
        for events in [
            String::new(),
            event("135", "1", "Transportadora correta: Silva &amp; Filhos"),
            event("501", "2", "Transportadora correta: Silva &amp; Filhos"),
        ] {
            assert_eq!(
                status(&consulta("100", &events), AUTHORIZATION).unwrap(),
                SequenceStatus::Free
            );
        }
        assert_eq!(
            status(
                &consulta("100", &event("135", "2", "Um texto que não é o enviado")),
                AUTHORIZATION
            )
            .unwrap(),
            SequenceStatus::TakenByAnotherText
        );
    }

    #[test]
    fn an_answer_about_another_note_or_without_its_state_says_nothing() {
        let mine = event("135", "2", "Transportadora correta: Silva &amp; Filhos");

        assert!(status(&consulta("100", &mine), "141260000000777").is_err());
        assert!(
            status(
                &consulta("100", &mine)
                    .replace(KEY, "41261011222333000181550010000000431123456785"),
                AUTHORIZATION
            )
            .is_err()
        );
        for code in ["217", "656", "539"] {
            assert!(status(&consulta(code, &mine), AUTHORIZATION).is_err());
        }
    }
}
