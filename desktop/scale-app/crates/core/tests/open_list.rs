mod common;

use chrono::{DateTime, Duration, TimeZone, Utc};
use common::{FakeApi, FakeSource, brt, finished, open, scale_id, start, ticket};
use scale_core::answer::PauseCause;
use scale_core::api::TicketApi;
use scale_core::engine::{Command, Engine, EngineConfig, Overall, SendStep};
use scale_core::open_list::{self, MAX_OPEN_LISTED};
use scale_core::store::Store;
use scale_core::{ReadPosition, SourceError, SourceRead};
use serde_json::{Value, json};

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 29, 12, 0, 0).unwrap()
}

fn engine(source: &FakeSource, api: &FakeApi) -> Engine {
    Engine::new(
        Store::open_in_memory().unwrap(),
        Box::new(source.clone()),
        Box::new(api.clone()),
        EngineConfig::new(scale_id(), start(2026, 10, 1)),
    )
}

async fn following(source: &FakeSource, api: &FakeApi) -> Engine {
    let mut e = engine(source, api);
    while !matches!(
        e.store().read_position().unwrap(),
        ReadPosition::Following { .. }
    ) {
        e.read_cycle(now()).await.unwrap();
        assert_eq!(e.open_list_due(now()), None, "nothing during the backlog");
    }
    e.read_cycle(now()).await.unwrap();
    e
}

async fn report(e: &mut Engine, api: &FakeApi, at: DateTime<Utc>) -> bool {
    let Some(list) = e.open_list_due(at) else {
        return false;
    };
    let result = api.put_open_tickets(scale_id(), &list).await;
    e.open_list_answered(list, Some(result), at);
    true
}

fn ids(list: &Value) -> Vec<&str> {
    list["tickets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["external_id"].as_str().unwrap())
        .collect()
}

#[test]
fn a_text_the_server_refuses_is_left_out_and_the_ticket_stays() {
    let odd = SourceRead::Open {
        external_id: "5".into(),
        closing_since: None,
        details: Some(scale_core::OpenDetails {
            product_name: Some("Milho\u{7}".into()),
            producer_name: Some("a".repeat(201)),
            customer_name: Some("b".repeat(200)),
            ..Default::default()
        }),
    };
    assert_eq!(
        open_list::body(&[odd]),
        json!({ "tickets": [{
            "external_id": "5",
            "situation": "weighing",
            "customer_name": "b".repeat(200),
        }] })
    );
}

#[test]
fn the_body_says_only_what_the_scale_knows() {
    let waiting = SourceRead::Open {
        external_id: "2".into(),
        closing_since: Some(brt(2026, 10, 29, 8, 30)),
        details: Some(scale_core::OpenDetails::default()),
    };
    let hidden = SourceRead::Open {
        external_id: "3".into(),
        closing_since: None,
        details: None,
    };
    let done = finished(ticket(4, brt(2026, 10, 29, 8, 0)));
    assert_eq!(
        open_list::body(&[open(1), waiting, hidden, done]),
        json!({ "tickets": [
            {
                "external_id": "1",
                "situation": "weighing",
                "scale_code": "C1",
                "direction": "inbound",
                "product_name": "SOJA",
                "producer_name": "Magno Antunes",
                "tractor_plate": "ABC1D23",
                "gross_weight_kg": 49_300,
                "first_weighing_at": "2026-10-29T08:00:00.000-03:00",
            },
            { "external_id": "2", "situation": "awaiting_final_weight" },
        ] })
    );
}

#[test]
fn a_list_longer_than_the_server_takes_keeps_the_newest() {
    let items: Vec<SourceRead> = (1..=205).map(open).collect();
    let list = open_list::body(&items);
    assert_eq!(ids(&list).len(), MAX_OPEN_LISTED);
    assert_eq!(ids(&list)[0], "6");
}

#[tokio::test]
async fn sends_on_start_even_when_empty_then_only_on_a_change() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = following(&source, &api).await;
    assert!(report(&mut e, &api, now()).await);
    assert_eq!(api.open_lists(), [json!({ "tickets": [] })]);

    e.read_cycle(now()).await.unwrap();
    assert!(!report(&mut e, &api, now()).await);

    source.put(2, open(2));
    e.read_cycle(now()).await.unwrap();
    assert!(report(&mut e, &api, now()).await);
    assert_eq!(ids(&api.open_lists()[1]), ["2"]);

    source.put(2, finished(ticket(2, brt(2026, 10, 29, 8, 0))));
    e.read_cycle(now()).await.unwrap();
    assert!(report(&mut e, &api, now()).await);
    assert!(ids(&api.open_lists()[2]).is_empty());
}

#[tokio::test]
async fn an_unchanged_list_goes_again_after_five_minutes_with_no_extra_read() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, open(1));
    let mut e = following(&source, &api).await;
    assert!(report(&mut e, &api, now()).await);
    let reads = source.state().since_calls.len();

    let almost = now() + Duration::seconds(299);
    assert!(!report(&mut e, &api, almost).await);
    assert!(report(&mut e, &api, now() + Duration::seconds(300)).await);
    assert_eq!(source.state().since_calls.len(), reads);
}

#[tokio::test]
async fn a_list_is_never_sent_as_current_when_the_scale_cannot_be_read() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, open(1));
    let mut e = following(&source, &api).await;
    source.state().fail = Some(SourceError::LockTimeout);
    assert!(e.read_cycle(now()).await.is_err());
    assert!(!report(&mut e, &api, now()).await);

    source.state().fail = None;
    e.read_cycle(now()).await.unwrap();
    assert!(report(&mut e, &api, now()).await);
}

#[tokio::test]
async fn a_server_without_the_route_or_refusing_it_is_ignored_quietly() {
    for status in [404, 405, 401, 403] {
        let source = FakeSource::default();
        let api = FakeApi::default();
        api.0.lock().unwrap().open_list_status = Some(status);
        source.put(1, open(1));
        let mut e = following(&source, &api).await;
        assert!(report(&mut e, &api, now()).await);

        let seen = e.status(now()).unwrap();
        assert_eq!(seen.overall, Overall::AllClear, "{status}");
        assert_eq!((seen.pause_cause, seen.errors.len()), (None, 0), "{status}");

        source.put(2, open(2));
        source.put(3, finished(ticket(3, brt(2026, 10, 29, 8, 0))));
        e.read_cycle(now()).await.unwrap();
        assert!(!report(&mut e, &api, now()).await, "{status}: asked again");
        assert_eq!(e.send_next(now()).await.unwrap(), SendStep::Sent);

        api.0.lock().unwrap().open_list_status = None;
        let next_hour = now() + Duration::hours(1);
        e.read_cycle(next_hour).await.unwrap();
        assert!(report(&mut e, &api, next_hour).await);
        assert_eq!(api.open_lists().len(), 2, "{status}: never a queue");
        assert_eq!(ids(&api.open_lists()[1]), ["1", "2"], "{status}");
    }
}

#[tokio::test]
async fn a_failure_that_may_pass_is_tried_again_after_a_minute() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    api.0.lock().unwrap().open_list_status = Some(503);
    let mut e = following(&source, &api).await;
    assert!(report(&mut e, &api, now()).await);
    assert!(!report(&mut e, &api, now() + Duration::seconds(59)).await);

    let minute = now() + Duration::seconds(60);
    let list = e.open_list_due(minute).unwrap();
    e.open_list_answered(list, None, minute);
    assert!(!report(&mut e, &api, minute).await, "no answer waits too");
    assert_eq!(e.status(minute).unwrap().overall, Overall::AllClear);
}

#[tokio::test]
async fn nothing_goes_while_the_person_paused_the_sending() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = following(&source, &api).await;
    e.store().set_manual_pause(true).unwrap();
    assert!(!report(&mut e, &api, now()).await);
    e.store().set_manual_pause(false).unwrap();
    assert!(report(&mut e, &api, now()).await);
}

#[tokio::test]
async fn a_pause_written_with_the_clock_ahead_does_not_hold_the_list() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = following(&source, &api).await;
    for (hours, goes) in [(1, false), (5, true)] {
        let until = now() + Duration::hours(hours);
        e.store()
            .set_pause(Some(PauseCause::Offline), Some(until), 1)
            .unwrap();
        assert_eq!(report(&mut e, &api, now()).await, goes, "{hours}");
    }
}

#[tokio::test]
async fn the_list_goes_on_when_a_clock_that_was_ahead_is_corrected() {
    let ahead = now() + Duration::hours(5);
    for status in [503, 204] {
        let source = FakeSource::default();
        let api = FakeApi::default();
        api.0.lock().unwrap().open_list_status = Some(status);
        let mut e = following(&source, &api).await;
        assert!(report(&mut e, &api, ahead).await);
        assert!(!report(&mut e, &api, ahead).await, "{status}: it waits");
        assert!(report(&mut e, &api, now()).await, "{status}: corrected");
    }
}

async fn read_until(
    commands: &tokio::sync::mpsc::Sender<Command>,
    what: &str,
    done: impl Fn() -> bool,
) {
    for _ in 0..100 {
        if done() {
            return;
        }
        commands.send(Command::TryNow).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("never happened: {what}");
}

#[tokio::test]
async fn a_list_without_an_answer_never_holds_a_finished_ticket() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    api.0.lock().unwrap().open_list_hangs = true;
    source.put(1, open(1));
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let task = tokio::spawn(engine(&source, &api).run(rx));
    read_until(&tx, "the open list", || !api.open_lists().is_empty()).await;

    source.put(1, finished(ticket(1, brt(2026, 10, 29, 8, 0))));
    read_until(&tx, "the finished ticket", || api.received().len() == 1).await;

    tx.send(Command::Shutdown).await.unwrap();
    task.await.unwrap();
}
