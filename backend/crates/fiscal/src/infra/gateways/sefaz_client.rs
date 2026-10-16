use std::time::Duration;

use fiscal_sefaz::services::ServiceMeta;
use reqwest::redirect::Policy;
use reqwest::{Certificate, Client, Identity, tls};
use zeroize::Zeroizing;

use super::pfx;
use crate::enterprise::value_objects::sealed_secret::CertificateSecret;

const SOAP_NAMESPACE: &str = "http://www.w3.org/2003/05/soap-envelope";
const NFE_PORTAL: &str = "http://www.portalfiscal.inf.br/nfe";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);
const MAX_ANSWER_BYTES: usize = 10 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum SefazError {
    Identity,
    Client(String),
    Transport(String),
    Status(u16),
    TooLarge,
    NotText,
}

impl std::fmt::Display for SefazError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SefazError::Identity => {
                formatter.write_str("the A1 certificate could not be used as the TLS identity")
            }
            SefazError::Client(error) => {
                write!(formatter, "the SEFAZ client could not be built: {error}")
            }
            SefazError::Transport(error) => {
                write!(formatter, "SEFAZ could not be reached: {error}")
            }
            SefazError::Status(status) => write!(formatter, "SEFAZ answered HTTP {status}"),
            SefazError::TooLarge => write!(
                formatter,
                "SEFAZ's answer is larger than {MAX_ANSWER_BYTES} bytes"
            ),
            SefazError::NotText => formatter.write_str("SEFAZ's answer is not UTF-8 text"),
        }
    }
}

impl std::error::Error for SefazError {}

pub fn envelope(request_xml: &str, meta: &ServiceMeta) -> String {
    let body = request_xml
        .trim()
        .strip_prefix("<?xml")
        .and_then(|rest| rest.split_once("?>").map(|(_, xml)| xml.trim()))
        .unwrap_or(request_xml.trim());
    format!(
        "<soap:Envelope xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns:soap=\"{SOAP_NAMESPACE}\"><soap:Body><nfeDadosMsg xmlns=\"{NFE_PORTAL}/wsdl/{operation}\">{body}</nfeDadosMsg></soap:Body></soap:Envelope>",
        operation = meta.operation
    )
}

pub fn content_type(meta: &ServiceMeta) -> String {
    format!(
        "application/soap+xml;charset=utf-8;action=\"{NFE_PORTAL}/wsdl/{}/{}\"",
        meta.operation, meta.method
    )
}

#[derive(Clone)]
pub struct SefazClient {
    roots: Vec<Certificate>,
}

impl SefazClient {
    pub fn new(roots: Vec<Certificate>) -> Result<Self, SefazError> {
        if roots.is_empty() {
            return Err(SefazError::Client(
                "no ICP-Brasil root certificate to verify SEFAZ with".to_string(),
            ));
        }
        Ok(Self { roots })
    }

    pub fn http(&self, certificate: &CertificateSecret) -> Result<Client, SefazError> {
        let opened = pfx::open(certificate.pfx(), certificate.password())
            .map_err(|_| SefazError::Identity)?;
        let mut bundle = Zeroizing::new(String::with_capacity(
            opened.private_key.len() + 1 + opened.certificate.len(),
        ));
        bundle.push_str(&opened.private_key);
        bundle.push('\n');
        bundle.push_str(&opened.certificate);
        let identity = Identity::from_pem(bundle.as_bytes()).map_err(|_| SefazError::Identity)?;
        self.roots
            .iter()
            .cloned()
            .fold(
                Client::builder()
                    .use_rustls_tls()
                    .tls_built_in_root_certs(false),
                |builder, root| builder.add_root_certificate(root),
            )
            .identity(identity)
            .https_only(true)
            .min_tls_version(tls::Version::TLS_1_2)
            .redirect(Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|error| SefazError::Client(error.to_string()))
    }

    pub async fn post(
        &self,
        http: &Client,
        url: &str,
        meta: &ServiceMeta,
        request_xml: &str,
    ) -> Result<String, SefazError> {
        let response = http
            .post(url)
            .header("Content-Type", content_type(meta))
            .body(envelope(request_xml, meta))
            .send()
            .await
            .map_err(|error| SefazError::Transport(error.without_url().to_string()))?;
        let status = response.status();
        if !status.is_success() {
            return Err(SefazError::Status(status.as_u16()));
        }
        read_answer(response, MAX_ANSWER_BYTES).await
    }
}

async fn read_answer(mut response: reqwest::Response, limit: usize) -> Result<String, SefazError> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(SefazError::TooLarge);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| SefazError::Transport(error.without_url().to_string()))?
    {
        if bytes.len() + chunk.len() > limit {
            return Err(SefazError::TooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|_| SefazError::NotText)
}

#[cfg(test)]
mod tests {
    use fiscal_sefaz::services::SefazService;

    use super::*;

    #[test]
    fn wraps_the_request_in_a_soap_twelve_envelope_without_its_declaration() {
        let meta = SefazService::Autorizacao.meta();

        let envelope = envelope("<?xml version=\"1.0\"?><enviNFe/>", &meta);

        assert!(envelope.starts_with("<soap:Envelope"));
        assert!(envelope.contains(SOAP_NAMESPACE));
        assert!(envelope.contains(&format!(
            "<nfeDadosMsg xmlns=\"{NFE_PORTAL}/wsdl/{}\"><enviNFe/></nfeDadosMsg>",
            meta.operation
        )));
        assert!(!envelope.contains("<?xml"));
    }

    #[test]
    fn the_content_type_carries_the_soap_action() {
        let meta = SefazService::ConsultaProtocolo.meta();

        assert_eq!(
            content_type(&meta),
            format!(
                "application/soap+xml;charset=utf-8;action=\"{NFE_PORTAL}/wsdl/{}/{}\"",
                meta.operation, meta.method
            )
        );
    }

    fn answer(body: Vec<u8>) -> reqwest::Response {
        reqwest::Response::from(axum::http::Response::new(body))
    }

    #[tokio::test]
    async fn reads_an_answer_up_to_the_limit() {
        let text = read_answer(answer(b"<retEnviNFe/>".to_vec()), 13)
            .await
            .unwrap();

        assert_eq!(text, "<retEnviNFe/>");
    }

    #[tokio::test]
    async fn refuses_an_answer_over_the_limit_or_not_in_utf8() {
        assert_eq!(
            read_answer(answer(vec![b'a'; 14]), 13).await.err(),
            Some(SefazError::TooLarge)
        );
        assert_eq!(
            read_answer(answer(vec![0xFF, 0xFE]), 13).await.err(),
            Some(SefazError::NotText)
        );
        assert_eq!(MAX_ANSWER_BYTES, 10 * 1024 * 1024);
    }

    #[test]
    fn refuses_to_exist_without_root_certificates() {
        assert!(matches!(
            SefazClient::new(Vec::new()),
            Err(SefazError::Client(_))
        ));
    }

    #[test]
    fn a_certificate_that_does_not_open_is_no_identity() {
        let client = SefazClient { roots: Vec::new() };

        assert_eq!(
            client
                .http(&CertificateSecret::new(
                    b"not a pfx".to_vec(),
                    "x".to_string()
                ))
                .err(),
            Some(SefazError::Identity)
        );
    }

    #[test]
    fn a_certificate_that_asks_for_too_many_iterations_is_no_identity() {
        let client = SefazClient { roots: Vec::new() };
        let started = std::time::Instant::now();

        let identity = client.http(&CertificateSecret::new(
            crate::infra::gateways::pfx::tests::costly_certificate(),
            crate::infra::gateways::pfx::tests::PASSWORD.to_string(),
        ));

        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(identity.err(), Some(SefazError::Identity));
    }
}
