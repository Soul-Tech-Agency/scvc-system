use scale_core::SourceError;
use scale_secrets::Secret;
use scale_source_bj::{Connection, SqlAuth};

fn connection(host: &str, trust: bool) -> Connection {
    Connection {
        host: host.to_owned(),
        port: Some(1433),
        instance: None,
        database: "bj".to_owned(),
        auth: SqlAuth::Sql {
            user: "u".to_owned(),
            password: Secret::new("p"),
        },
        trust_server_certificate: trust,
    }
}

#[test]
fn trusting_the_certificate_is_refused_for_a_remote_host() {
    assert!(matches!(
        connection("10.0.0.5", true).config(),
        Err(SourceError::Config(_))
    ));
    assert!(connection("localhost", true).config().is_ok());
    assert!(connection("10.0.0.5", false).config().is_ok());
}

#[test]
fn debug_output_hides_the_password() {
    let text = format!("{:?}", connection("localhost", false));
    assert!(!text.contains("\"p\"") && text.contains("redacted"));
}
