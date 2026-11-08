use shared_kernel::DomainError;
use shared_kernel::nfe::{self, NfeKind};

use crate::enterprise::entities::invoice::ReceivedData;
use crate::enterprise::value_objects::invoice::InvoiceKind;

pub fn read(bytes: &[u8]) -> Result<ReceivedData, DomainError> {
    let data = nfe::read(bytes)?;
    Ok(ReceivedData {
        kind: match data.kind {
            NfeKind::Nfe => InvoiceKind::Nfe,
            NfeKind::Cte => InvoiceKind::Cte,
        },
        access_key: Some(data.access_key),
        number: data.number,
        series: data.series,
        issuer_document: data.issuer.document,
        issuer_name: data.issuer.name,
        recipient_document: data.recipient.map(|recipient| recipient.document),
        issued_on: data.issued_on,
        total: data.total,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use chrono::NaiveDate;

    use super::*;
    use crate::application::usecases::fixtures::access_key;

    pub fn nfe_xml(key: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00">
  <NFe>
    <infNFe Id="NFe{key}" versao="4.00">
      <ide><cUF>41</cUF><mod>55</mod><serie>2</serie><nNF>1234</nNF><dhEmi>2026-10-01T22:30:00-03:00</dhEmi><tpNF>0</tpNF><tpAmb>1</tpAmb></ide>
      <emit><CPF>52998224725</CPF><xNome>João da Silva</xNome></emit>
      <dest><CNPJ>11222333000181</CNPJ><xNome>Cerealista</xNome></dest>
      <total><ICMSTot><vProd>21960.00</vProd><vNF>21960.5</vNF></ICMSTot></total>
    </infNFe>
  </NFe>
</nfeProc>"#
        )
    }

    #[test]
    fn reads_the_fields_of_an_nfe() {
        let key = access_key(7);

        let data = read(nfe_xml(key.as_str()).as_bytes()).unwrap();

        assert_eq!(data.kind, InvoiceKind::Nfe);
        assert_eq!(data.access_key, Some(key));
        assert_eq!(data.number, "1234");
        assert_eq!(data.series.as_deref(), Some("2"));
        assert_eq!(data.issuer_document.as_str(), "52998224725");
        assert_eq!(data.issuer_name, "João da Silva");
        assert_eq!(
            data.recipient_document
                .map(|document| document.as_str().to_string()),
            Some("11222333000181".to_string())
        );
        assert_eq!(data.issued_on, "2026-10-01".parse::<NaiveDate>().unwrap());
        assert_eq!(data.total, 2_196_050);
    }

    #[test]
    fn reads_the_fields_of_a_cte() {
        let key = access_key(8);
        let xml = format!(
            r#"<cteProc xmlns="http://www.portalfiscal.inf.br/cte"><CTe><infCte Id="CTe{}">
<ide><mod>57</mod><serie>1</serie><nCT>77</nCT><dhEmi>2026-09-30T08:00:00-03:00</dhEmi><tpAmb>1</tpAmb></ide>
<emit><CNPJ>45723174000110</CNPJ><xNome>Transportes Rápidos</xNome></emit>
<vPrest><vTPrest>1500.00</vTPrest></vPrest></infCte></CTe></cteProc>"#,
            key.as_str()
        );

        let data = read(xml.as_bytes()).unwrap();

        assert_eq!(data.kind, InvoiceKind::Cte);
        assert_eq!(data.number, "77");
        assert_eq!(data.total, 150_000);
        assert!(data.recipient_document.is_none());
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

    #[test]
    fn refuses_a_document_type_declaration() {
        let key = access_key(9);
        let xml = format!(
            "<!DOCTYPE foo [<!ENTITY x \"y\">]>{}",
            nfe_xml(key.as_str()).replace("<?xml version=\"1.0\" encoding=\"UTF-8\"?>", "")
        );

        assert!(matches!(
            read(xml.as_bytes()),
            Err(DomainError::Invalid { field: "xml", .. })
        ));
    }

    #[test]
    fn refuses_entity_expansion_external_entities_and_hostile_shapes_without_panicking() {
        let key = access_key(10);
        let valid = nfe_xml(key.as_str());
        let body = valid.replace("<?xml version=\"1.0\" encoding=\"UTF-8\"?>", "");
        let laughs = format!(
            "<!DOCTYPE lolz [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;\"><!ENTITY c \"&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;\">]>{body}"
        );
        let external = format!(
            "<!DOCTYPE foo [<!ENTITY xxe SYSTEM \"file:///etc/passwd\">]>{}",
            body.replace("João da Silva", "&xxe;")
        );
        let wide = format!("<r>{}</r>", "<i/>".repeat(200_000));
        let mut not_utf8 = valid.clone().into_bytes();
        not_utf8[60] = 0xFF;

        for hostile in [
            laughs.into_bytes(),
            external.into_bytes(),
            wide.into_bytes(),
            not_utf8,
            Vec::new(),
            b"\xEF\xBB\xBF".to_vec(),
        ] {
            assert!(
                matches!(
                    read(&hostile),
                    Err(DomainError::Invalid { field: "xml", .. })
                ),
                "{:?}",
                &hostile[..hostile.len().min(40)]
            );
        }
    }

    #[test]
    fn a_deeply_nested_xml_is_refused_instead_of_aborting_the_process() {
        let depth = 50_000;
        let deep = format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth));
        assert!(deep.len() < crate::application::usecases::invoice::attach::MAX_XML_BYTES);

        assert!(matches!(
            read(deep.as_bytes()),
            Err(DomainError::Invalid { field: "xml", .. })
        ));
    }

    #[test]
    fn namespace_attribute_and_element_floods_are_refused_fast() {
        use crate::application::usecases::invoice::attach::MAX_XML_BYTES;

        let per_element = format!(
            "<r{}/>",
            (0..5)
                .map(|index| format!(" xmlns:n{index}=\"urn:{index}\""))
                .collect::<String>()
        );
        let mut per_document = String::from("<r>");
        let mut index = 0usize;
        while per_document.len() < MAX_XML_BYTES - 64 {
            per_document.push_str(&format!("<c xmlns:n=\"urn:{index}\"/>"));
            index += 1;
        }
        per_document.push_str("</r>");
        let elements = format!("<r>{}</r>", "<i/>".repeat((MAX_XML_BYTES - 16) / 4));
        let deep = format!("{}{}", "<a>".repeat(65), "</a>".repeat(65));
        let mut attributes = String::from("<r");
        let mut index = 0usize;
        while attributes.len() < MAX_XML_BYTES - 32 {
            attributes.push_str(&format!(" a{index}=\"\""));
            index += 1;
        }
        attributes.push_str("/>");
        assert!(index > 100_000);

        for hostile in [per_element, per_document, elements, deep, attributes] {
            assert!(hostile.len() <= MAX_XML_BYTES);
            let started = std::time::Instant::now();
            assert!(matches!(
                read(hostile.as_bytes()),
                Err(DomainError::Invalid { field: "xml", .. })
            ));
            assert!(started.elapsed() < std::time::Duration::from_secs(1));
        }
    }

    #[test]
    fn a_valid_nfe_with_its_usual_namespaces_still_reads() {
        let key = access_key(11);
        let xml = nfe_xml(key.as_str())
            .replace("<NFe>", "<NFe xmlns=\"http://www.portalfiscal.inf.br/nfe\">")
            .replace(
                "</infNFe>",
                "</infNFe><Signature xmlns=\"http://www.w3.org/2000/09/xmldsig#\"><SignedInfo/></Signature>",
            );

        assert!(read(xml.as_bytes()).is_ok());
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
        let key = access_key(11);
        let valid = nfe_xml(key.as_str());
        for broken in [
            valid.replace("<nNF>1234</nNF>", ""),
            valid.replace("<vNF>21960.5</vNF>", "<vNF>abc</vNF>"),
            valid.replace("<vNF>21960.5</vNF>", "<vNF>99999999999999999999.99</vNF>"),
            valid.replace("<vNF>21960.5</vNF>", "<vNF>-1.00</vNF>"),
            valid.replace(
                "<dhEmi>2026-10-01T22:30:00-03:00</dhEmi>",
                "<dhEmi>ontem</dhEmi>",
            ),
            valid.replace("<xNome>João da Silva</xNome>", ""),
            valid.replace("<CPF>52998224725</CPF>", "<CPF>11111111111</CPF>"),
            valid.replace(&format!("Id=\"NFe{}\"", key.as_str()), "Id=\"CTe1\""),
            valid.replace(key.as_str(), &wrong_check_digit(key.as_str())),
        ] {
            assert!(read(broken.as_bytes()).is_err(), "{broken}");
        }
    }

    #[test]
    fn an_nfe_without_a_recipient_or_a_series_still_reads() {
        let key = access_key(12);
        let xml = nfe_xml(key.as_str())
            .replace("<serie>2</serie>", "")
            .replace(
                "<dest><CNPJ>11222333000181</CNPJ><xNome>Cerealista</xNome></dest>",
                "",
            );

        let data = read(xml.as_bytes()).unwrap();

        assert_eq!(data.series, None);
        assert!(data.recipient_document.is_none());
    }
}
