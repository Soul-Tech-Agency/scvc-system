mod common;

use std::path::Path;

use chrono::{DateTime, Duration, FixedOffset, TimeZone, Utc};
use common::{FakeApi, FakeSource, brt, finished, scale_id, start, ticket, with_transport};
use scale_core::engine::{Engine, EngineConfig, SendStep, list_of, removal_status_of};
use scale_core::store::{ListKind, Store};
use scale_core::{SourceRead, TicketProblem, texts};
use serde_json::json;

/// The old version, or the new one before the visit to the scale's computer.
fn before() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 29, 12, 0, 0).unwrap()
}

/// The first start that can read both.
fn after() -> DateTime<Utc> {
    before() + Duration::days(1)
}

fn day(day: u32) -> DateTime<FixedOffset> {
    brt(2026, 10, day, 8, 0)
}

fn start_app(db: &Path, source: &FakeSource, api: &FakeApi) -> Engine {
    let mut config = EngineConfig::new(scale_id(), start(2026, 10, 1));
    config.page_size = 2;
    Engine::new(
        Store::open(db).unwrap(),
        Box::new(source.clone()),
        Box::new(api.clone()),
        config,
    )
}

async fn send_all(e: &mut Engine, at: DateTime<Utc>) {
    while matches!(
        e.send_next(at).await.unwrap(),
        SendStep::Sent | SendStep::Answered
    ) {}
}

async fn read_and_send(e: &mut Engine, at: DateTime<Utc>) {
    for _ in 0..6 {
        e.read_cycle(at).await.unwrap();
        send_all(e, at).await;
    }
}

fn sent(api: &FakeApi) -> Vec<String> {
    api.received()
        .iter()
        .map(|b| b["external_id"].as_str().unwrap().to_string())
        .collect()
}

fn progress(e: &Engine) -> Option<(Option<u64>, u64)> {
    let backlog = e.status(after()).unwrap().backlog;
    backlog.map(|b| (b.total, b.sent))
}

fn held(ticket: scale_core::ScaleTicket) -> SourceRead {
    SourceRead::Held {
        ticket,
        notes: vec![],
        problem: TicketProblem::FinalWeightNegative {
            scale_kg: rust_decimal::Decimal::from(-90),
        },
    }
}

#[tokio::test]
async fn the_first_start_that_reads_both_sends_the_old_tickets_again_once() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("balanca.db");
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.state().transport = Some(false);
    for id in 1..=3 {
        source.put(id, finished(ticket(id, day(id + 1))));
    }
    let mut e = start_app(&db, &source, &api);
    read_and_send(&mut e, before()).await;
    assert_eq!(sent(&api), ["1", "2", "3"], "sent as before the update");
    let notices = |e: &Engine| removal_status_of(e.store()).unwrap().notices;
    assert_eq!(notices(&e), [texts::TRANSPORT_NOT_ALLOWED]);
    drop(e);

    source.state().transport = Some(true);
    for id in [1, 3] {
        source.put(id, finished(with_transport(ticket(id, day(id + 1)))));
    }
    let mut e = start_app(&db, &source, &api);
    e.read_cycle(after()).await.unwrap();
    assert!(notices(&e).is_empty());
    assert_eq!(progress(&e), Some((None, 0)), "not every ticket goes again");
    send_all(&mut e, after()).await;
    assert_eq!(progress(&e), Some((None, 1)));
    drop(e);

    let mut e = start_app(&db, &source, &api);
    read_and_send(&mut e, after()).await;
    assert_eq!(
        sent(&api),
        ["1", "2", "3", "1", "3"],
        "it goes on after a restart, and the ticket without them stays"
    );
    assert_eq!(progress(&e), None);
    assert_eq!(
        source.state().start_cursor_calls.len(),
        2,
        "the start date is read again only once"
    );
    let again = &api.received()[3];
    assert_eq!(
        again["participants"].as_array().unwrap()[1..],
        [
            json!({ "partner_type": "driver", "external_id": "13", "name": "José" }),
            json!({ "partner_type": "carrier", "external_id": "14", "name": "Transportadora Exemplo" }),
        ]
    );
    assert!(api.event_ids()[3].starts_with("fake:1:2:"));

    let corrected = |e: &Engine| -> Vec<String> {
        let page = list_of(e.store(), ListKind::Sent, 0, 20).unwrap();
        let rows = page.rows.into_iter().filter(|r| r.corrected);
        rows.map(|r| r.external_id).collect()
    };
    assert!(corrected(&e).is_empty(), "filling in is not a correction");
    let mut changed = with_transport(ticket(3, day(4)));
    changed.tractor_plate = Some("XYZ9A87".into());
    source.put(3, finished(changed));
    e.edit_scan(after()).await.unwrap();
    send_all(&mut e, after()).await;
    assert_eq!(corrected(&e), ["3"]);

    source.state().transport = Some(false);
    e.read_cycle(after()).await.unwrap();
    assert_eq!(notices(&e), [texts::TRANSPORT_NOT_ALLOWED]);
    source.state().transport = Some(true);
    e.read_cycle(after()).await.unwrap();
    assert_eq!(
        source.state().start_cursor_calls.len(),
        3,
        "a permission that comes back fills in again"
    );
}

#[tokio::test]
async fn a_ticket_never_sent_goes_before_the_old_ones() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("balanca.db");
    let source = FakeSource::default();
    let api = FakeApi::default();
    for id in 1..=2 {
        source.put(id, finished(ticket(id, day(id + 1))));
    }
    let mut e = start_app(&db, &source, &api);
    read_and_send(&mut e, before()).await;

    source.state().transport = Some(true);
    for id in 1..=2 {
        source.put(id, finished(with_transport(ticket(id, day(id + 1)))));
    }
    source.put(3, finished(with_transport(ticket(3, day(29)))));
    for _ in 0..3 {
        e.read_cycle(after()).await.unwrap();
    }
    send_all(&mut e, after()).await;
    assert_eq!(sent(&api), ["1", "2", "3", "1", "2"]);
}

#[tokio::test]
async fn a_ticket_removed_in_the_system_is_closed_without_an_error_and_not_followed() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("balanca.db");
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, day(20))));
    let mut e = start_app(&db, &source, &api);
    read_and_send(&mut e, before()).await;

    source.state().transport = Some(true);
    source.put(1, finished(with_transport(ticket(1, day(20)))));
    api.status(409, Some("ticket_conflict"));
    read_and_send(&mut e, after()).await;
    e.edit_scan(after()).await.unwrap();
    send_all(&mut e, after()).await;
    assert_eq!(sent(&api), ["1", "1"], "asked once, not again");
    let status = e.status(after()).unwrap();
    assert!(status.errors.is_empty(), "{:?}", status.errors);
    assert_eq!((status.counts.pending, status.counts.failed), (0, 0));
    assert_eq!(e.store().presence_counts().unwrap().closed, 1);
    assert_eq!(
        e.store().recent_activity(1).unwrap()[0].message,
        "Ticket C1: foi removido do sistema; o aplicativo deixou de acompanhá-lo."
    );

    source.put(1, held(with_transport(ticket(1, day(21)))));
    e.edit_scan(after()).await.unwrap();
    source.put(1, finished(with_transport(ticket(1, day(21)))));
    e.edit_scan(after()).await.unwrap();
    let counts = e.status(after()).unwrap().counts;
    assert_eq!((counts.held, counts.pending), (0, 0), "not stuck as held");

    e.resend("1", after()).await.unwrap();
    api.status(409, Some("ticket_conflict"));
    send_all(&mut e, after()).await;
    assert_eq!(
        e.status(after()).unwrap().errors[0].text,
        "Ticket C1: foi removido do sistema e não pode ser recebido de novo.",
        "who asks for it gets the answer"
    );
}

#[tokio::test]
async fn a_ticket_an_older_version_sent_anyway_gets_both_and_is_not_held() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("balanca.db");
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, day(20))));
    let mut e = start_app(&db, &source, &api);
    read_and_send(&mut e, before()).await;

    source.state().transport = Some(true);
    source.put(1, held(with_transport(ticket(1, day(20)))));
    read_and_send(&mut e, after()).await;
    e.edit_scan(after()).await.unwrap();
    send_all(&mut e, after()).await;
    assert_eq!(sent(&api), ["1", "1"]);
    let participants = api.received()[1]["participants"].clone();
    assert_eq!(participants.as_array().unwrap().len(), 3);
    assert_eq!(e.status(after()).unwrap().counts.held, 0);

    source.put(1, held(with_transport(ticket(1, day(21)))));
    e.edit_scan(after()).await.unwrap();
    assert_eq!(e.status(after()).unwrap().counts.held, 1);
}
