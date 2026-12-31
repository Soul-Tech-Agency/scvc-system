mod common;

use std::time::Duration as StdDuration;

use chrono::{DateTime, Duration, TimeZone, Utc};
use common::{FakeApi, FakeSource, brt, finished, scale_id, start, ticket};
use scale_core::answer::{ApiAnswer, PauseCause};
use scale_core::api::TransportError;
use scale_core::engine::{
    Engine, EngineConfig, Overall, SendStep, change_log_diagnostics, list_of, removal_status_of,
};
use scale_core::store::{ListKind, Store};
use scale_core::{ChangeKind, ChangeMark, ReadPosition, SourceError, SourceRead, texts};
use serde_json::json;

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 29, 12, 0, 0).unwrap()
}

fn engine(source: &FakeSource, api: &FakeApi) -> Engine {
    let mut config = EngineConfig::new(scale_id(), start(2026, 10, 1));
    config.page_size = 2;
    Engine::new(
        Store::open_in_memory().unwrap(),
        Box::new(source.clone()),
        Box::new(api.clone()),
        config,
    )
}

async fn drain(e: &mut Engine, at: DateTime<Utc>) -> Vec<SendStep> {
    let mut steps = vec![];
    loop {
        let step = e.send_next(at).await.unwrap();
        steps.push(step);
        if !matches!(step, SendStep::Sent | SendStep::Answered) {
            return steps;
        }
    }
}

async fn read_all(e: &mut Engine, at: DateTime<Utc>) {
    for _ in 0..20 {
        e.read_cycle(at).await.unwrap();
        if matches!(
            e.store().read_position().unwrap(),
            ReadPosition::Following { .. }
        ) {
            break;
        }
    }
    e.read_cycle(at).await.unwrap();
}

fn mark(id: u32, kind: ChangeKind, h: u32, m: u32) -> ChangeMark {
    ChangeMark {
        external_id: id.to_string(),
        kind,
        at: brt(2026, 10, 29, h, m),
    }
}

fn log(source: &FakeSource, marks: Vec<ChangeMark>) {
    source.state().changes = Some(marks);
}

/// Ticket 1 sent at `now()` (09:00 in Brasília), with a change log that is empty.
async fn sent_ticket(source: &FakeSource, api: &FakeApi) -> Engine {
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    log(source, vec![]);
    let mut e = engine(source, api);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 1);
    e
}

/// `sent_ticket`, and ticket 2, weighed the day before `now()`, sent too.
async fn sent_tickets(source: &FakeSource, api: &FakeApi) -> Engine {
    let mut e = sent_ticket(source, api).await;
    source.put(2, finished(ticket(2, brt(2026, 10, 28, 8, 0))));
    e.read_cycle(now()).await.unwrap();
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 2);
    e
}

fn delete_at_scale(source: &FakeSource, id: u32) {
    source.state().tickets.remove(&id);
}

fn push_mark(source: &FakeSource, m: ChangeMark) {
    source.state().changes.get_or_insert_with(Vec::new).push(m);
}

fn later(minutes: i64) -> DateTime<Utc> {
    now() + Duration::minutes(minutes)
}

#[tokio::test]
async fn a_delete_row_with_the_ticket_absent_is_reported_in_one_cycle() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;

    delete_at_scale(&source, 1);
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 30));
    e.read_cycle(later(60)).await.unwrap();
    drain(&mut e, later(60)).await;

    assert_eq!(
        api.presence(),
        vec![(
            "1".to_string(),
            json!({"present": false, "observed_at": "2026-10-29T10:00:00.000-03:00",
                   "removed_at_scale_at": "2026-10-29T09:30:00.000-03:00"})
        )]
    );
    assert_eq!(api.received().len(), 1, "the import is not called");
    let removal = removal_status_of(e.store()).unwrap();
    assert_eq!(removal.counts.removed, 1);
    assert_eq!(removal.counts.pending, 0);
    let status = e.status(later(60)).unwrap();
    assert_eq!(status.overall, Overall::AllClear);
    assert!(
        status.errors.is_empty(),
        "information, not an error (AC-56)"
    );
    assert_eq!(status.cancelled.len(), 1);
    assert_eq!(status.cancelled[0].text, texts::REMOVED_AT_SCALE);
    let ignored = list_of(e.store(), ListKind::Ignored, 0, 20).unwrap();
    assert_eq!(
        ignored.rows[0].text.as_deref(),
        Some(texts::REMOVED_AT_SCALE)
    );

    e.read_cycle(later(61)).await.unwrap();
    drain(&mut e, later(61)).await;
    assert_eq!(api.presence().len(), 1, "reported once");
}

#[tokio::test]
async fn a_delete_row_with_the_ticket_present_is_suspect_until_it_is_absent() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;

    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 58));
    e.read_cycle(later(60)).await.unwrap();
    drain(&mut e, later(60)).await;
    assert!(api.presence().is_empty(), "presence wins");

    delete_at_scale(&source, 1);
    e.read_cycle(later(61)).await.unwrap();
    drain(&mut e, later(61)).await;
    let reports = api.presence();
    assert_eq!(reports.len(), 1, "confirmed by the next cycle");
    assert_eq!(reports[0].1["present"], json!(false));
    assert_eq!(
        reports[0].1["removed_at_scale_at"],
        json!("2026-10-29T09:58:00.000-03:00")
    );
}

#[tokio::test]
async fn a_suspect_ticket_that_stays_present_is_cleared() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;

    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 30));
    e.read_cycle(later(60)).await.unwrap();
    e.read_cycle(later(75)).await.unwrap();
    delete_at_scale(&source, 1);
    e.read_cycle(later(76)).await.unwrap();
    drain(&mut e, later(76)).await;
    assert!(
        api.presence().is_empty(),
        "no longer suspect; the absence alone needs two rescans"
    );
}

#[tokio::test]
async fn a_mark_read_again_in_the_overlap_is_handled_once() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;

    delete_at_scale(&source, 1);
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 30));
    e.read_cycle(later(60)).await.unwrap();
    drain(&mut e, later(60)).await;

    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    e.edit_scan(later(70)).await.unwrap();
    drain(&mut e, later(70)).await;
    let reports = api.presence();
    assert_eq!(reports.len(), 2);
    assert_eq!(
        reports[1].1,
        json!({"present": true, "observed_at": "2026-10-29T10:10:00.000-03:00"})
    );
    assert_eq!(api.received().len(), 1, "same content: nothing to resend");

    // The adapter's 10-minute overlap hands the same row again.
    source.state().changes = Some(vec![mark(1, ChangeKind::Deleted, 9, 30)]);
    e.store().delete_setting("change_cursor").unwrap();
    e.read_cycle(later(71)).await.unwrap();
    drain(&mut e, later(71)).await;
    assert_eq!(api.presence().len(), 2);
    assert_eq!(removal_status_of(e.store()).unwrap().counts.removed, 0);
    assert!(e.status(later(71)).unwrap().cancelled.is_empty());
}

#[tokio::test]
async fn a_ticket_back_with_new_content_reports_presence_before_the_new_version() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;

    delete_at_scale(&source, 1);
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 30));
    e.read_cycle(later(60)).await.unwrap();
    drain(&mut e, later(60)).await;

    let mut changed = ticket(1, brt(2026, 10, 20, 8, 0));
    changed.gross_weight_kg += 100;
    source.put(1, finished(changed));
    push_mark(&source, mark(1, ChangeKind::Updated, 10, 5));
    e.read_cycle(later(66)).await.unwrap();
    let first = e.send_next(later(66)).await.unwrap();
    assert_eq!(first, SendStep::Sent);
    assert_eq!(api.presence().len(), 2, "presence goes first");
    assert_eq!(api.received().len(), 1);
    drain(&mut e, later(66)).await;
    assert_eq!(api.received().len(), 2, "then the new version");
}

#[tokio::test]
async fn a_ticket_deleted_before_its_first_send_leaves_the_queue_without_an_alert() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    log(&source, vec![]);
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    assert_eq!(e.store().counts().unwrap().pending, 1);

    delete_at_scale(&source, 1);
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 30));
    push_mark(&source, mark(77, ChangeKind::Deleted, 9, 31));
    e.read_cycle(later(1)).await.unwrap();
    drain(&mut e, later(1)).await;
    assert!(api.received().is_empty(), "taken out of the queue (AC-57)");
    assert!(api.presence().is_empty(), "never sent: no alert");
    assert_eq!(e.store().counts().unwrap().pending, 0);
}

#[tokio::test]
async fn without_a_change_log_two_rescans_confirm_an_absence() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;
    source.state().changes = None;

    delete_at_scale(&source, 1);
    e.read_cycle(later(1)).await.unwrap();
    e.edit_scan(later(5)).await.unwrap();
    drain(&mut e, later(5)).await;
    assert!(api.presence().is_empty(), "one absence is not enough");
    e.edit_scan(later(10)).await.unwrap();
    drain(&mut e, later(10)).await;
    let reports = api.presence();
    assert_eq!(reports.len(), 1);
    assert_eq!(
        reports[0].1,
        json!({"present": false, "observed_at": "2026-10-29T09:10:00.000-03:00"}),
        "no removal time without a log row"
    );
    assert_eq!(
        change_log_diagnostics(e.store()).unwrap().available,
        Some(false)
    );
}

#[tokio::test]
async fn an_absence_then_a_presence_starts_over() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;
    source.state().changes = None;

    let saved = source.state().tickets.remove(&1).unwrap();
    e.edit_scan(later(5)).await.unwrap();
    source.put(1, saved.clone());
    e.edit_scan(later(10)).await.unwrap();
    source.state().tickets.remove(&1);
    e.edit_scan(later(15)).await.unwrap();
    drain(&mut e, later(15)).await;
    assert!(api.presence().is_empty(), "not two consecutive absences");
}

#[tokio::test]
async fn the_read_of_the_last_days_never_takes_a_missing_ticket_as_deleted() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_tickets(&source, &api).await;
    delete_at_scale(&source, 1);
    delete_at_scale(&source, 2);

    for minute in 1..=4 {
        e.recent_scan(later(minute)).await.unwrap();
    }
    e.edit_scan(later(5)).await.unwrap();
    for minute in 6..=9 {
        e.recent_scan(later(minute)).await.unwrap();
    }
    drain(&mut e, later(9)).await;
    assert!(
        api.presence().is_empty(),
        "only the rescans of the whole window count an absence"
    );

    e.edit_scan(later(10)).await.unwrap();
    drain(&mut e, later(10)).await;
    assert_eq!(api.presence().len(), 2);
}

#[tokio::test]
async fn the_read_of_the_last_days_keeps_a_ticket_suspect() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_tickets(&source, &api).await;
    push_mark(&source, mark(2, ChangeKind::Deleted, 9, 58));
    e.read_cycle(later(60)).await.unwrap();
    e.recent_scan(later(60)).await.unwrap();

    delete_at_scale(&source, 2);
    e.recent_scan(later(61)).await.unwrap();
    drain(&mut e, later(61)).await;
    assert!(api.presence().is_empty());
    e.read_cycle(later(61)).await.unwrap();
    drain(&mut e, later(61)).await;
    assert_eq!(api.presence().len(), 1, "the delete row still counts");
}

#[tokio::test]
async fn a_ticket_back_at_the_scale_is_seen_by_the_read_of_the_last_days() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_tickets(&source, &api).await;
    delete_at_scale(&source, 2);
    push_mark(&source, mark(2, ChangeKind::Deleted, 9, 30));
    e.read_cycle(later(60)).await.unwrap();
    drain(&mut e, later(60)).await;
    assert_eq!(api.presence().len(), 1);

    let mut changed = ticket(2, brt(2026, 10, 28, 8, 0));
    changed.gross_weight_kg += 100;
    source.put(2, finished(changed));
    e.recent_scan(later(61)).await.unwrap();
    assert_eq!(e.send_next(later(61)).await.unwrap(), SendStep::Sent);
    assert_eq!(api.presence().len(), 2, "presence goes first");
    assert_eq!(api.received().len(), 2);
    drain(&mut e, later(61)).await;
    assert_eq!(api.received().len(), 3, "then the new version");
}

#[tokio::test]
async fn a_failed_change_log_read_never_confirms_a_delete() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;

    delete_at_scale(&source, 1);
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 30));
    source.state().fail_changes = Some(SourceError::LockTimeout);
    assert!(e.read_cycle(later(1)).await.is_err());
    drain(&mut e, later(1)).await;
    assert!(api.presence().is_empty());
    assert_eq!(
        e.status(later(1)).unwrap().overall,
        Overall::SourceDown(texts::source_error(&SourceError::LockTimeout))
    );

    source.state().fail_changes = Some(SourceError::Query("série longa demais".into()));
    assert!(e.read_cycle(later(1)).await.is_err());
    assert_eq!(
        e.status(later(1)).unwrap().overall,
        Overall::SourceDown(texts::CHANGE_LOG_FAILED.into()),
        "a change log that cannot be read is a read error, not a lost connection"
    );

    source.state().fail_changes = None;
    e.read_cycle(later(2)).await.unwrap();
    drain(&mut e, later(2)).await;
    assert_eq!(api.presence().len(), 1, "the page is read again");
}

#[tokio::test]
async fn an_unknown_change_kind_is_counted_and_never_alerts() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;

    let mut changed = ticket(1, brt(2026, 10, 20, 8, 0));
    changed.tare_weight_kg += 10;
    source.put(1, finished(changed));
    push_mark(
        &source,
        mark(1, ChangeKind::Other("RESTAURAÇÃO".into()), 9, 30),
    );
    e.read_cycle(later(1)).await.unwrap();
    drain(&mut e, later(1)).await;
    assert_eq!(api.received().len(), 2, "handled as an update");
    assert!(api.presence().is_empty());
    let d = change_log_diagnostics(e.store()).unwrap();
    assert_eq!(d.other_kinds, 1);
    assert_eq!(d.last_other_kind.as_deref(), Some("RESTAURAÇÃO"));
    assert_eq!(d.available, Some(true));
}

#[tokio::test]
async fn an_edit_found_only_by_the_rescan_is_counted() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;

    let mut changed = ticket(1, brt(2026, 10, 20, 8, 0));
    changed.tare_weight_kg += 10;
    source.put(1, finished(changed.clone()));
    e.read_cycle(later(1)).await.unwrap();
    e.edit_scan(later(5)).await.unwrap();
    assert_eq!(
        change_log_diagnostics(e.store()).unwrap().edits_without_log,
        1
    );

    changed.tare_weight_kg += 10;
    source.put(1, finished(changed));
    push_mark(&source, mark(1, ChangeKind::Updated, 9, 6));
    e.store().set_setting("change_cursor", "c0").unwrap();
    e.read_cycle(later(6)).await.unwrap();
    e.edit_scan(later(10)).await.unwrap();
    assert_eq!(
        change_log_diagnostics(e.store()).unwrap().edits_without_log,
        1,
        "announced by the log"
    );
}

async fn removed_and_reported(
    source: &FakeSource,
    api: &FakeApi,
    answer: Option<Result<ApiAnswer, TransportError>>,
) -> Engine {
    let mut e = sent_ticket(source, api).await;
    delete_at_scale(source, 1);
    push_mark(source, mark(1, ChangeKind::Deleted, 9, 30));
    if let Some(a) = answer {
        api.presence_answer(a);
    }
    e.read_cycle(later(60)).await.unwrap();
    e.send_next(later(60)).await.unwrap();
    e
}

fn answer(status: u16, code: Option<&str>, field: Option<&str>) -> ApiAnswer {
    ApiAnswer {
        code: code.map(String::from),
        field: field.map(String::from),
        message: code.map(|c| format!("mensagem {c}")),
        ..ApiAnswer::status(status)
    }
}

#[tokio::test]
async fn ticket_gone_from_the_system_closes_the_record() {
    for (status, code) in [(404, "scale_ticket_not_found"), (409, "ticket_conflict")] {
        let source = FakeSource::default();
        let api = FakeApi::default();
        let mut e =
            removed_and_reported(&source, &api, Some(Ok(answer(status, Some(code), None)))).await;
        let removal = removal_status_of(e.store()).unwrap();
        assert_eq!((removal.counts.closed, removal.counts.removed), (1, 0));
        let status = e.status(later(60)).unwrap();
        assert!(status.errors.is_empty(), "{code}: not an error");
        assert_eq!(status.overall, Overall::AllClear);

        source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
        e.edit_scan(later(70)).await.unwrap();
        delete_at_scale(&source, 1);
        push_mark(&source, mark(1, ChangeKind::Deleted, 10, 15));
        e.read_cycle(later(80)).await.unwrap();
        drain(&mut e, later(80)).await;
        assert_eq!(api.presence().len(), 1, "{code}: no longer watched");
    }
}

#[tokio::test]
async fn an_invalid_report_fails_is_shown_and_is_not_retried() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = removed_and_reported(
        &source,
        &api,
        Some(Ok(answer(422, Some("invalid"), Some("observed_at")))),
    )
    .await;
    let status = e.status(later(60)).unwrap();
    assert_eq!(status.errors.len(), 1);
    assert!(status.errors[0].text.contains("relógio"));
    assert_eq!(status.overall, Overall::Working);
    let removal = removal_status_of(e.store()).unwrap();
    assert!(removal.counts.floor_refused);
    assert!(removal.notices.contains(&texts::CLOCK_SLOW));
    let errors = list_of(e.store(), ListKind::Errors, 0, 20).unwrap();
    assert_eq!(errors.total, 1);

    e.read_cycle(later(200)).await.unwrap();
    drain(&mut e, later(200)).await;
    assert_eq!(api.presence().len(), 1);
}

#[tokio::test]
async fn clock_skew_keeps_the_report_and_retries_in_an_hour_with_a_new_time() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = removed_and_reported(
        &source,
        &api,
        Some(Ok(answer(422, Some("clock_skew"), Some("observed_at")))),
    )
    .await;
    let removal = removal_status_of(e.store()).unwrap();
    assert!(removal.counts.clock_refused);
    assert_eq!(removal.counts.pending, 1);
    assert!(e.status(later(60)).unwrap().errors.is_empty());

    assert_eq!(e.send_next(later(119)).await.unwrap(), SendStep::Idle);
    assert_eq!(e.send_next(later(120)).await.unwrap(), SendStep::Sent);
    let reports = api.presence();
    assert_eq!(reports.len(), 2);
    assert_eq!(
        reports[1].1["observed_at"],
        json!("2026-10-29T11:00:00.000-03:00")
    );
    assert_eq!(
        reports[1].1["removed_at_scale_at"],
        json!("2026-10-29T09:30:00.000-03:00")
    );
}

#[tokio::test]
async fn limits_keep_the_report_with_the_same_body() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut limited = answer(429, Some("too_many_requests"), None);
    limited.retry_after = Some(StdDuration::from_secs(30));
    let mut e = removed_and_reported(&source, &api, Some(Ok(limited))).await;
    api.presence_status(429, Some("scale_removal_limit"), None);
    assert_eq!(e.send_next(later(60)).await.unwrap(), SendStep::Idle);
    assert_eq!(
        e.send_next(later(60) + Duration::seconds(30))
            .await
            .unwrap(),
        SendStep::Answered
    );
    let at = later(60) + Duration::seconds(30);
    assert_eq!(
        e.send_next(at + Duration::minutes(59)).await.unwrap(),
        SendStep::Idle
    );
    assert_eq!(
        e.send_next(at + Duration::minutes(60)).await.unwrap(),
        SendStep::Sent
    );
    let reports = api.presence();
    assert_eq!(reports.len(), 3);
    assert!(reports.iter().all(|(_, b)| *b == reports[0].1));
}

#[tokio::test]
async fn a_server_without_the_route_is_retried_every_hour() {
    for (status, code) in [
        (404, None),
        (404, Some("not_found")),
        (404, Some("route_not_found")),
        (405, None),
        (405, Some("method_not_allowed")),
    ] {
        let source = FakeSource::default();
        let api = FakeApi::default();
        let mut e = removed_and_reported(&source, &api, Some(Ok(answer(status, code, None)))).await;
        let removal = removal_status_of(e.store()).unwrap();
        assert!(removal.counts.waiting_route, "{status} {code:?}");
        assert!(removal.notices.contains(&texts::PRESENCE_ROUTE_MISSING));
        assert_eq!(e.store().sender_state().unwrap().pause_cause, None);
        assert_eq!(e.send_next(later(119)).await.unwrap(), SendStep::Idle);
        assert_eq!(e.send_next(later(120)).await.unwrap(), SendStep::Sent);
        assert!(!removal_status_of(e.store()).unwrap().counts.waiting_route);
    }
}

#[tokio::test]
async fn notices_held_with_the_clock_ahead_go_when_it_is_corrected_within_the_limits() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_tickets(&source, &api).await;
    for id in [1, 2] {
        delete_at_scale(&source, id);
        push_mark(&source, mark(id, ChangeKind::Deleted, 9, 30));
    }
    let ahead = later(6 * 60);
    api.presence_status(404, Some("route_not_found"), None);
    e.read_cycle(ahead).await.unwrap();
    assert_eq!(
        drain(&mut e, ahead).await,
        [SendStep::Answered, SendStep::Idle]
    );

    let at = later(60);
    assert_eq!(e.store().next_presence_at(at).unwrap(), Some(at));
    let mut limited = answer(429, Some("too_many_requests"), None);
    limited.retry_after = Some(StdDuration::from_secs(30));
    api.presence_answer(Ok(limited));
    assert_eq!(
        drain(&mut e, at).await,
        [SendStep::Answered, SendStep::Idle],
        "the limit holds both"
    );
    assert_eq!(api.presence().len(), 2);
    assert_eq!(
        drain(&mut e, at + Duration::seconds(30)).await,
        [SendStep::Sent, SendStep::Sent, SendStep::Idle]
    );
}

#[tokio::test]
async fn setup_errors_pause_the_whole_queue() {
    for (status, code, cause) in [
        (401, None, PauseCause::KeyRejected),
        (403, None, PauseCause::KeyForbidden),
    ] {
        let source = FakeSource::default();
        let api = FakeApi::default();
        let e = removed_and_reported(&source, &api, Some(Ok(answer(status, code, None)))).await;
        let state = e.store().sender_state().unwrap();
        assert_eq!(state.pause_cause, Some(cause));
        assert_eq!(removal_status_of(e.store()).unwrap().counts.pending, 1);
    }
}

#[tokio::test]
async fn a_presence_not_found_holds_the_reports_but_the_import_pauses_on_it() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = removed_and_reported(
        &source,
        &api,
        Some(Ok(answer(404, Some("not_found"), None))),
    )
    .await;
    assert_eq!(e.store().sender_state().unwrap().pause_cause, None);
    assert_eq!(removal_status_of(e.store()).unwrap().counts.pending, 1);

    // The import keeps running while the reports wait for the route.
    source.put(2, finished(ticket(2, brt(2026, 10, 29, 9, 50))));
    e.read_cycle(later(61)).await.unwrap();
    assert_eq!(e.send_next(later(61)).await.unwrap(), SendStep::Sent);
    assert_eq!(api.received().len(), 2);
    assert_eq!(api.presence().len(), 1, "the report is held");
    assert_eq!(e.store().sender_state().unwrap().pause_cause, None);

    // A missing scale is still caught by the import, whose route always exists.
    source.put(3, finished(ticket(3, brt(2026, 10, 29, 9, 55))));
    api.status(404, Some("not_found"));
    e.read_cycle(later(62)).await.unwrap();
    assert_eq!(e.send_next(later(62)).await.unwrap(), SendStep::Paused);
    assert_eq!(
        e.store().sender_state().unwrap().pause_cause,
        Some(PauseCause::ScaleNotFound)
    );
}

#[tokio::test]
async fn an_unknown_route_report_lifts_a_server_error_pause_and_sends_each_waiting_ticket_once() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;
    delete_at_scale(&source, 1);
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 30));
    for id in 2..=4 {
        source.put(id, finished(ticket(id, brt(2026, 10, 29, 9, 40 + id))));
    }
    e.read_cycle(later(60)).await.unwrap();
    e.read_cycle(later(60)).await.unwrap();
    e.store()
        .set_pause(Some(PauseCause::ServerError), Some(later(65)), 6)
        .unwrap();
    assert_eq!(e.send_next(later(61)).await.unwrap(), SendStep::Paused);

    api.presence_status(404, Some("route_not_found"), None);
    drain(&mut e, later(66)).await;

    assert_eq!(e.store().sender_state().unwrap().pause_cause, None);
    assert_eq!(api.presence().len(), 1, "the report is held for an hour");
    let sent = api.event_ids();
    assert_eq!(sent.len(), 4);
    let mut unique = sent.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 4, "each ticket once");
    assert_eq!(removal_status_of(e.store()).unwrap().counts.pending, 1);

    assert_eq!(drain(&mut e, later(90)).await, vec![SendStep::Idle]);
    assert_eq!(api.event_ids().len(), 4, "nothing is sent again");
}

#[tokio::test]
async fn a_dead_link_retries_the_same_body_with_the_queue_backoff() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = removed_and_reported(&source, &api, Some(Err(TransportError::Timeout))).await;
    let state = e.store().sender_state().unwrap();
    assert_eq!(state.pause_cause, Some(PauseCause::Offline));
    api.presence_status(503, None, None);
    let until = state.paused_until.unwrap();
    assert_eq!(e.send_next(until).await.unwrap(), SendStep::Offline);
    let until = e.store().sender_state().unwrap().paused_until.unwrap();
    assert_eq!(e.send_next(until).await.unwrap(), SendStep::Sent);
    let reports = api.presence();
    assert_eq!(reports.len(), 3);
    assert!(reports.iter().all(|(_, b)| *b == reports[0].1));
    assert_eq!(e.store().sender_state().unwrap().pause_cause, None);
}

#[tokio::test]
async fn a_removal_time_out_of_bounds_is_left_out() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;
    delete_at_scale(&source, 1);
    // Before the first accepted send (09:00).
    push_mark(&source, mark(1, ChangeKind::Deleted, 8, 0));
    e.read_cycle(later(60)).await.unwrap();
    drain(&mut e, later(60)).await;
    let reports = api.presence();
    assert_eq!(reports.len(), 1);
    assert!(reports[0].1.get("removed_at_scale_at").is_none());
}

#[tokio::test]
async fn a_removed_ticket_of_any_age_that_comes_back_is_seen() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;
    delete_at_scale(&source, 1);
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 30));
    e.read_cycle(later(60)).await.unwrap();
    drain(&mut e, later(60)).await;

    // Sixty days later the ticket is out of the window and its return writes no row.
    let at = now() + Duration::days(60);
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    e.edit_scan(at).await.unwrap();
    drain(&mut e, at).await;
    let reports = api.presence();
    assert_eq!(reports.len(), 2);
    assert_eq!(reports[1].1["present"], json!(true));
}

#[tokio::test]
async fn the_clock_warning_says_how_far_and_which_way() {
    assert_eq!(texts::clock_skew(299), None);
    assert_eq!(
        texts::clock_skew(7 * 60).as_deref(),
        Some(
            "O relógio deste computador está 7 minutos adiantado em relação ao sistema. Acerte a data e a hora do Windows."
        )
    );
    assert!(
        texts::clock_skew(-10 * 60)
            .unwrap()
            .contains("10 minutos atrasado")
    );

    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut slow = ApiAnswer::status(204);
    slow.server_date = Some(later(60) + Duration::minutes(8));
    let e = removed_and_reported(&source, &api, Some(Ok(slow))).await;
    assert!(
        removal_status_of(e.store())
            .unwrap()
            .clock_warning
            .unwrap()
            .contains("8 minutos atrasado")
    );
}

#[tokio::test]
async fn a_brand_without_a_change_log_keeps_working() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    source.put(
        2,
        SourceRead::Open {
            external_id: "2".into(),
            closing_since: None,
            details: None,
        },
    );
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 1);
    assert!(api.presence().is_empty());
}

async fn sent_then_open_again(source: &FakeSource, api: &FakeApi) -> Engine {
    let mut e = sent_ticket(source, api).await;
    source.put(
        1,
        SourceRead::Open {
            external_id: "1".into(),
            closing_since: None,
            details: None,
        },
    );
    push_mark(source, mark(1, ChangeKind::Updated, 9, 20));
    e.read_cycle(later(30)).await.unwrap();
    assert_eq!(e.store().counts().unwrap().open, 1);
    e
}

#[tokio::test]
async fn an_accepted_ticket_open_again_and_then_gone_raises_the_alert() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_then_open_again(&source, &api).await;

    delete_at_scale(&source, 1);
    e.read_cycle(later(40)).await.unwrap();
    drain(&mut e, later(40)).await;
    assert!(api.presence().is_empty(), "one absence is not enough");
    assert_eq!(e.store().counts().unwrap().open, 1, "still watched");

    e.read_cycle(later(41)).await.unwrap();
    drain(&mut e, later(41)).await;
    let reports = api.presence();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].1["present"], json!(false));
    assert_eq!(e.store().counts().unwrap().open, 0);
    assert_eq!(removal_status_of(e.store()).unwrap().counts.removed, 1);
}

#[tokio::test]
async fn an_accepted_open_ticket_with_a_delete_row_is_confirmed_in_one_cycle() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_then_open_again(&source, &api).await;

    delete_at_scale(&source, 1);
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 45));
    e.read_cycle(later(50)).await.unwrap();
    drain(&mut e, later(50)).await;
    let reports = api.presence();
    assert_eq!(reports.len(), 1);
    assert_eq!(
        reports[0].1["removed_at_scale_at"],
        json!("2026-10-29T09:45:00.000-03:00")
    );
    assert_eq!(e.store().counts().unwrap().open, 0);
}

#[tokio::test]
async fn an_open_ticket_never_accepted_that_is_gone_is_only_cancelled() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    log(&source, vec![]);
    source.put(
        1,
        SourceRead::Open {
            external_id: "1".into(),
            closing_since: None,
            details: None,
        },
    );
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    assert_eq!(e.store().counts().unwrap().open, 1);
    delete_at_scale(&source, 1);
    e.read_cycle(later(1)).await.unwrap();
    drain(&mut e, later(1)).await;
    assert!(api.presence().is_empty());
    assert_eq!(e.store().counts().unwrap().open, 0);
}

#[test]
fn texts_of_the_designer_review() {
    assert_eq!(
        texts::presence_reported(false, Some("C1"), "1"),
        "Ticket C1: o sistema foi avisado de que o ticket foi excluído na balança."
    );
    assert_eq!(
        texts::presence_closed(Some("C1"), "1"),
        "Ticket C1: foi removido do sistema; o aplicativo deixou de acompanhá-lo."
    );
    assert_eq!(
        texts::removed_at_scale(Some("C1"), "1"),
        "Ticket C1: excluído na balança. O sistema mostra um alerta e o ticket continua nele."
    );
    assert_eq!(
        texts::presence_failed(None, None, Some("C1"), "1"),
        "Ticket C1: o sistema recusou o aviso de exclusão na balança (sem detalhe)."
    );
    assert_eq!(
        texts::presence_failed(None, Some("Tente de novo."), Some("C1"), "1"),
        "Ticket C1: o sistema recusou o aviso de exclusão na balança (Tente de novo)."
    );
    assert!(
        texts::clock_skew(120 * 60)
            .unwrap()
            .contains("120 minutos adiantado")
    );
    assert!(
        texts::clock_skew(3 * 3600)
            .unwrap()
            .contains("3 horas adiantado")
    );
    assert!(
        texts::clock_skew(-2 * 86400 - 3600)
            .unwrap()
            .contains("2 dias atrasado")
    );
    assert!(
        texts::clock_skew(365 * 3 * 86400)
            .unwrap()
            .contains("1.095 dias adiantado")
    );
}

#[tokio::test]
async fn excluded_lists_only_sent_tickets_with_the_alert_open() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;
    // Ticket 2 finished but never sent; ticket 3 sent and later removed in the system.
    source.put(2, finished(ticket(2, brt(2026, 10, 21, 8, 0))));
    source.put(3, finished(ticket(3, brt(2026, 10, 22, 8, 0))));
    e.read_cycle(now()).await.unwrap();
    api.status(503, None);
    e.send_next(now()).await.unwrap();
    let until = e.store().sender_state().unwrap().paused_until.unwrap();
    e.send_next(until).await.unwrap();
    assert_eq!(api.received().len(), 3, "2 failed once, 3 went");

    for id in [1, 2, 3] {
        delete_at_scale(&source, id);
        push_mark(&source, mark(id, ChangeKind::Deleted, 9, 30));
    }
    api.presence_status(204, None, None);
    api.presence_status(409, Some("ticket_conflict"), None);
    e.read_cycle(later(60)).await.unwrap();
    drain(&mut e, later(60)).await;
    assert_eq!(api.presence().len(), 2, "ticket 2 was never accepted");

    let status = e.status(later(60)).unwrap();
    let ids: Vec<&str> = status
        .cancelled
        .iter()
        .map(|c| c.external_id.as_str())
        .collect();
    assert_eq!(ids, vec!["1"]);
    let removal = removal_status_of(e.store()).unwrap();
    assert_eq!((removal.counts.removed, removal.counts.closed), (1, 1));
    let ignored = list_of(e.store(), ListKind::Ignored, 0, 20).unwrap();
    assert_eq!(ignored.total, 1);
    assert_eq!(ignored.rows[0].external_id, "1");
}

#[tokio::test]
async fn suspect_time_counts_from_the_delete_row() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;

    // The row is from 09:59; the app reads it at 10:00 with the ticket present.
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 59));
    e.read_cycle(later(60)).await.unwrap();
    e.read_cycle(later(68)).await.unwrap();
    delete_at_scale(&source, 1);
    e.read_cycle(later(69)).await.unwrap();
    drain(&mut e, later(69)).await;
    assert_eq!(
        api.presence().len(),
        1,
        "still suspect 10 minutes after 09:59"
    );

    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;
    // A row from 09:30 read at 10:00: by the next cycle its 10 minutes are over.
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 30));
    e.read_cycle(later(60)).await.unwrap();
    e.read_cycle(later(61)).await.unwrap();
    delete_at_scale(&source, 1);
    e.read_cycle(later(62)).await.unwrap();
    drain(&mut e, later(62)).await;
    assert!(api.presence().is_empty(), "no longer suspect");
}

#[tokio::test]
async fn a_refused_report_is_never_resent_even_after_its_row_is_purged() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = removed_and_reported(
        &source,
        &api,
        Some(Ok(answer(
            422,
            Some("invalid"),
            Some("removed_at_scale_at"),
        ))),
    )
    .await;
    let at = later(60) + Duration::days(31);
    e.housekeeping(at).unwrap();
    assert!(
        e.status(at).unwrap().errors.is_empty(),
        "purged after 30 days"
    );
    e.read_cycle(at).await.unwrap();
    e.edit_scan(at).await.unwrap();
    drain(&mut e, at).await;
    assert_eq!(api.presence().len(), 1, "not resent by itself");

    // The ticket comes back and is deleted again: a new fact, reported again.
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    e.edit_scan(at + Duration::minutes(5)).await.unwrap();
    drain(&mut e, at + Duration::minutes(5)).await;
    delete_at_scale(&source, 1);
    push_mark(
        &source,
        ChangeMark {
            external_id: "1".into(),
            kind: ChangeKind::Deleted,
            at: (at + Duration::minutes(6)).fixed_offset(),
        },
    );
    e.read_cycle(at + Duration::minutes(10)).await.unwrap();
    drain(&mut e, at + Duration::minutes(10)).await;
    let reports = api.presence();
    assert_eq!(
        reports.len(),
        2,
        "no present: true, the system never accepted the first report"
    );
    assert_eq!(reports[1].1["present"], json!(false));
}

#[tokio::test]
async fn a_mark_not_handled_keeps_the_opaque_cursor_before_it() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;
    let before = e.store().change_cursor().unwrap();
    assert_eq!(before.as_ref().map(|c| c.as_str()), Some("c0"));

    delete_at_scale(&source, 1);
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 30));
    // A clock that reads a sentinel year: the delete can't be stamped.
    let broken = Utc.with_ymd_and_hms(9999, 12, 31, 12, 0, 0).unwrap();
    e.read_cycle(broken).await.unwrap();
    assert_eq!(e.store().change_cursor().unwrap(), before, "cursor kept");
    drain(&mut e, broken).await;
    assert!(api.presence().is_empty());

    e.read_cycle(later(60)).await.unwrap();
    assert_eq!(
        e.store()
            .change_cursor()
            .unwrap()
            .map(|c| c.as_str().to_string()),
        Some("c1".to_string())
    );
    drain(&mut e, later(60)).await;
    assert_eq!(api.presence().len(), 1, "the mark was not lost");
    let calls = source.state().change_calls.clone();
    assert!(
        calls.iter().flatten().all(|c| c.starts_with('c')),
        "handed back as given"
    );
}

#[tokio::test]
async fn future_rows_show_the_last_cycle_only() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;
    // The same page with one future row in two cycles: still one.
    source.state().future_rows = 1;
    e.read_cycle(later(1)).await.unwrap();
    e.read_cycle(later(2)).await.unwrap();
    assert_eq!(
        change_log_diagnostics(e.store()).unwrap().future_rows,
        1,
        "a gauge"
    );
    source.state().future_rows = 0;
    e.read_cycle(later(3)).await.unwrap();
    assert_eq!(change_log_diagnostics(e.store()).unwrap().future_rows, 0);
    source.state().fail_changes = Some(SourceError::LockTimeout);
    source.state().future_rows = 9;
    assert!(e.read_cycle(later(4)).await.is_err());
    assert_eq!(
        change_log_diagnostics(e.store()).unwrap().future_rows,
        0,
        "a failed read keeps the last value"
    );
}

#[tokio::test]
async fn an_unknown_change_kind_is_cleaned_before_the_diagnostics() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;
    push_mark(
        &source,
        mark(
            1,
            ChangeKind::Other("A\nB\0C\u{1b}D\u{202E}E\u{2066}É\u{200F}ÇÃO".into()),
            9,
            30,
        ),
    );
    push_mark(&source, mark(1, ChangeKind::Other("x".repeat(60)), 9, 31));
    e.read_cycle(later(1)).await.unwrap();
    assert_eq!(
        change_log_diagnostics(e.store())
            .unwrap()
            .last_other_kind
            .unwrap(),
        "x".repeat(40),
        "cut at 40 after cleaning"
    );
    e.store()
        .set_setting(
            "change_other_last",
            "A\nB\0C\u{1b}D\u{202E}E\u{2066}É\u{200F}ÇÃO",
        )
        .unwrap();
    assert_eq!(
        change_log_diagnostics(e.store())
            .unwrap()
            .last_other_kind
            .as_deref(),
        Some("A\u{FFFD}B\u{FFFD}C\u{FFFD}D\u{FFFD}E\u{FFFD}É\u{FFFD}ÇÃO"),
        "also when read back"
    );
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;
    push_mark(
        &source,
        mark(
            1,
            ChangeKind::Other("A\nB\0C\u{1b}D\u{202E}É".into()),
            9,
            30,
        ),
    );
    e.read_cycle(later(1)).await.unwrap();
    assert_eq!(
        change_log_diagnostics(e.store())
            .unwrap()
            .last_other_kind
            .as_deref(),
        Some("A\u{FFFD}B\u{FFFD}C\u{FFFD}D\u{FFFD}É")
    );
}

#[tokio::test]
async fn long_api_messages_are_cut_at_a_character() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut long = answer(422, Some("invalid"), Some("removed_at_scale_at"));
    long.message = Some("é".repeat(600));
    let e = removed_and_reported(&source, &api, Some(Ok(long))).await;
    let stored: String = e
        .store()
        .connection()
        .query_row("SELECT last_message FROM presence_reports", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(stored.chars().count(), 500);
    let shown = &e.status(later(60)).unwrap().errors[0].text;
    assert_eq!(shown.matches('é').count(), 500);

    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut refused = answer(422, Some("invalid"), Some("plate"));
    refused.message = Some("ã".repeat(700));
    api.answer(Ok(refused));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    let stored: String = e
        .store()
        .connection()
        .query_row("SELECT last_message FROM outbox", [], |r| r.get(0))
        .unwrap();
    assert_eq!(stored.chars().count(), 500);
}

#[tokio::test]
async fn an_id_the_server_would_refuse_fails_locally_before_it_is_sent() {
    for bad in ["", "a\u{1}b", "x\u{7f}", &"9".repeat(201)] {
        let source = FakeSource::default();
        let api = FakeApi::default();
        let mut e = engine(&source, &api);
        e.store()
            .connection()
            .execute(
                "INSERT INTO tickets (external_id, scale_code, second_weighing_at, state, last_sent_fp, first_sent_at, sent_at,
                   removal_state, presence_changed_at, updated_at)
                 VALUES (?1, 'C9', '2026-10-20T11:00:00.000Z', 'cancelled', 'f', '2026-10-20T12:00:00.000Z', '2026-10-20T12:00:00.000Z',
                   'removed', '2026-10-29T09:00:00.000-03:00', '2026-10-29T12:00:00.000Z')",
                [bad],
            )
            .unwrap();
        e.read_cycle(now()).await.unwrap();
        drain(&mut e, now()).await;
        assert!(api.presence().is_empty(), "{bad:?}: never sent");
        let status = e.status(now()).unwrap();
        assert_eq!(status.errors.len(), 1, "{bad:?}: a local failure");
        assert!(status.errors[0].text.contains("não pode ser enviado"));
        e.read_cycle(later(5)).await.unwrap();
        assert_eq!(
            removal_status_of(e.store()).unwrap().counts.pending,
            0,
            "not queued again"
        );
    }
    let ok = "ç/%. x".to_string() + &"9".repeat(194);
    assert!(scale_core::presence::external_id_ok(&ok));
}

fn queue_waiting_tickets(source: &FakeSource, ids: std::ops::RangeInclusive<u32>) {
    for id in ids {
        source.put(id, finished(ticket(id, brt(2026, 10, 29, 9, 40 + id))));
    }
}

fn file_engine(db: &std::path::Path, source: &FakeSource, api: &FakeApi) -> Engine {
    let mut config = EngineConfig::new(scale_id(), start(2026, 10, 1));
    config.page_size = 2;
    Engine::new(
        Store::open(db).unwrap(),
        Box::new(source.clone()),
        Box::new(api.clone()),
        config,
    )
}

fn event_ids_by_ticket(
    api: &FakeApi,
) -> std::collections::BTreeMap<String, std::collections::BTreeSet<String>> {
    let mut by_ticket: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> =
        Default::default();
    for body in api.received() {
        by_ticket
            .entry(body["external_id"].as_str().unwrap().to_string())
            .or_default()
            .insert(body["event_id"].as_str().unwrap().to_string());
    }
    by_ticket
}

#[tokio::test]
async fn waiting_tickets_are_sent_while_the_notice_answers_a_route_not_found() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;
    delete_at_scale(&source, 1);
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 30));
    queue_waiting_tickets(&source, 2..=4);
    e.read_cycle(later(60)).await.unwrap();
    e.read_cycle(later(60)).await.unwrap();
    for _ in 0..20 {
        api.presence_status(404, Some("route_not_found"), None);
    }
    for minute in 61..=61 + 6 * 60 {
        drain(&mut e, later(minute)).await;
    }

    assert_eq!(api.received().len(), 4);
    assert_eq!(e.store().sender_state().unwrap().pause_cause, None);
    assert_eq!(api.presence().len(), 7);
}

#[tokio::test]
async fn tickets_held_by_a_saved_server_error_pause_are_sent_once_after_the_upgrade() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("scale.db");
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = file_engine(&db, &source, &api);
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    log(&source, vec![]);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    delete_at_scale(&source, 1);
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 30));
    queue_waiting_tickets(&source, 2..=4);
    e.read_cycle(later(60)).await.unwrap();
    e.read_cycle(later(60)).await.unwrap();
    for _ in 0..400 {
        api.presence_status(404, Some("scale_gone"), None);
    }
    for minute in 61..=61 + 6 * 60 {
        if minute == 120 {
            queue_waiting_tickets(&source, 5..=7);
            e.read_cycle(later(minute)).await.unwrap();
            e.read_cycle(later(minute)).await.unwrap();
        }
        e.send_next(later(minute)).await.unwrap();
    }
    assert_eq!(
        e.store().sender_state().unwrap().pause_cause,
        Some(PauseCause::ServerError)
    );
    assert_eq!(api.received().len(), 1);
    drop(e);

    api.0.lock().unwrap().presence_script.clear();
    api.presence_status(404, Some("route_not_found"), None);
    let mut e = file_engine(&db, &source, &api);
    let resume = later(61 + 6 * 60 + 11);
    drain(&mut e, resume).await;

    assert_eq!(e.store().sender_state().unwrap().pause_cause, None);
    let by_ticket = event_ids_by_ticket(&api);
    assert_eq!(api.received().len(), 7);
    assert_eq!(by_ticket.len(), 7);
    assert!(by_ticket.values().all(|ids| ids.len() == 1));
    assert_eq!(
        drain(&mut e, resume + Duration::minutes(30)).await,
        vec![SendStep::Idle]
    );
    assert_eq!(api.received().len(), 7);
}

#[tokio::test]
async fn a_ticket_already_in_stock_is_blocked_while_the_notice_waits_for_the_route() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = sent_ticket(&source, &api).await;
    delete_at_scale(&source, 1);
    push_mark(&source, mark(1, ChangeKind::Deleted, 9, 30));
    queue_waiting_tickets(&source, 2..=3);
    e.read_cycle(later(60)).await.unwrap();
    e.read_cycle(later(60)).await.unwrap();
    api.presence_status(404, Some("route_not_found"), None);
    api.status(409, Some("ticket_in_stock"));
    drain(&mut e, later(61)).await;

    assert_eq!(e.store().sender_state().unwrap().pause_cause, None);
    assert_eq!(api.received().len(), 3, "the other ticket still goes");
    assert_eq!(api.presence().len(), 1);
}
