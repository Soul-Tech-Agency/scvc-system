mod common;

use std::sync::{Arc, Mutex};

use chrono::{DateTime, TimeZone, Utc};
use common::{FakeApi, FakeSource, brt, finished, open, scale_id, start, ticket, with_transport};
use scale_core::api::TransportError;
use scale_core::engine::{Engine, EngineConfig, SendStep};
use scale_core::open_list;
use scale_core::store::Store;

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 29, 12, 0, 0).unwrap()
}

async fn drain(e: &mut Engine, at: DateTime<Utc>) {
    while matches!(
        e.send_next(at).await.unwrap(),
        SendStep::Sent | SendStep::Answered
    ) {}
}

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn logs_never_carry_names_plates_or_bodies() {
    let capture = Capture::default();
    let writer = capture.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(
        1,
        finished(with_transport(ticket(1, brt(2026, 10, 20, 8, 0)))),
    );
    let mut e = Engine::new(
        Store::open_in_memory().unwrap(),
        Box::new(source.clone()),
        Box::new(api.clone()),
        EngineConfig::new(scale_id(), start(2026, 10, 1)),
    );
    e.read_cycle(now()).await.unwrap();
    api.status(422, Some("invalid"));
    drain(&mut e, now()).await;
    e.resend("1", now()).await.unwrap();
    api.answer(Err(TransportError::Connect("dns".into())));
    drain(&mut e, now()).await;
    e.open_list_answered(open_list::body(&[open(2)]), None, now());

    let log = String::from_utf8(capture.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("ticket answered"), "logging works: {log}");
    assert!(log.contains("open list answered"), "logging works: {log}");
    for secret in [
        "Magno",
        "José",
        "Transportadora Exemplo",
        "ABC1D23",
        "SOJA",
        "Umidade",
        "857.5",
        "mensagem invalid",
        common::SCALE_ID,
    ] {
        assert!(!log.contains(secret), "log leaks {secret}: {log}");
    }
}
