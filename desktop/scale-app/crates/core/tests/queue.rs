mod common;

use chrono::{DateTime, Duration, TimeZone, Utc};
use common::{FakeApi, FakeSource, brt, finished, scale_id, start, ticket};
use scale_core::answer::{self, ApiAnswer, PauseCause, PresenceOutcome};
use scale_core::api::TransportError;
use scale_core::engine::{
    Command, Engine, EngineConfig, Overall, SendStep, change_log_diagnostics, list_of, status_of,
};
use scale_core::store::{ItemState, ListKind, Store};
use scale_core::{
    ReadNote, ReadPosition, SkipReason, SourceRead, StartPoint, TicketProblem, texts,
};

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 29, 12, 0, 0).unwrap()
}

fn engine_with(store: Store, source: &FakeSource, api: &FakeApi, start: StartPoint) -> Engine {
    let mut config = EngineConfig::new(scale_id(), start);
    config.page_size = 2;
    Engine::new(
        store,
        Box::new(source.clone()),
        Box::new(api.clone()),
        config,
    )
}

fn engine(source: &FakeSource, api: &FakeApi) -> Engine {
    engine_with(
        Store::open_in_memory().unwrap(),
        source,
        api,
        start(2026, 10, 1),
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

#[tokio::test]
async fn first_run_sends_every_ticket_since_the_start_date_oldest_first() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 9, 30, 23, 59))));
    source.put(2, finished(ticket(2, brt(2026, 10, 5, 10, 0))));
    source.put(3, finished(ticket(3, brt(2026, 10, 2, 10, 0))));
    source.put(
        4,
        SourceRead::Open {
            external_id: "4".into(),
            closing_since: None,
            details: None,
        },
    );
    source.put(5, finished(ticket(5, brt(2026, 10, 1, 0, 0))));
    source.put(6, finished(ticket(6, brt(2026, 10, 3, 8, 0))));
    let mut e = engine(&source, &api);

    e.read_cycle(now()).await.unwrap();
    drain(&mut e, now()).await;
    let backlog = e.status(now()).unwrap().backlog.unwrap();
    assert_eq!((backlog.total, backlog.sent), (Some(4), 2));
    read_all(&mut e, now()).await;
    e.read_cycle(now()).await.unwrap();
    e.read_cycle(now()).await.unwrap();
    drain(&mut e, now()).await;
    assert!(e.status(now()).unwrap().backlog.is_none());

    let sent: Vec<String> = api
        .received()
        .iter()
        .map(|b| b["external_id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(sent, ["5", "3", "6", "2"]);
    let since = start(2026, 10, 1).since();
    assert_eq!(since, Utc.with_ymd_and_hms(2026, 10, 1, 3, 0, 0).unwrap());
    let s = source.state();
    assert_eq!(s.start_cursor_calls, vec![since]);
    assert!(s.window_calls.iter().all(|(t, _)| *t == since));
    assert!(s.window_calls.len() >= 2, "the backlog is paged");
    assert_eq!(
        s.since_calls.last().unwrap().1,
        vec!["4".to_string()],
        "open tickets are read again"
    );
}

#[tokio::test]
async fn following_picks_new_and_open_tickets_once_finished() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(10, finished(ticket(10, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    source.put(
        11,
        SourceRead::Open {
            external_id: "11".into(),
            closing_since: None,
            details: None,
        },
    );
    e.read_cycle(now()).await.unwrap();
    assert_eq!(e.store().open_ids().unwrap(), vec!["11".to_string()]);
    source.put(11, finished(ticket(11, brt(2026, 10, 29, 8, 0))));
    e.read_cycle(now()).await.unwrap();
    assert!(e.store().open_ids().unwrap().is_empty());
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 2);
}

#[tokio::test]
async fn a_retry_reuses_the_event_id_and_pauses_the_queue_while_offline() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    source.put(2, finished(ticket(2, brt(2026, 10, 21, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;

    api.answer(Err(TransportError::Timeout));
    assert_eq!(e.send_next(now()).await.unwrap(), SendStep::Offline);
    assert_eq!(
        e.send_next(now()).await.unwrap(),
        SendStep::Paused,
        "head of line waits"
    );
    let state = e.store().sender_state().unwrap();
    assert_eq!(state.pause_cause, Some(PauseCause::Offline));
    let until = state.paused_until.unwrap();
    assert!(until >= now() + Duration::seconds(5) && until <= now() + Duration::seconds(10));
    assert_eq!(e.status(now()).unwrap().overall, Overall::Offline);

    api.status(503, Some("timeout"));
    assert_eq!(e.send_next(until).await.unwrap(), SendStep::Offline);
    let until2 = e.store().sender_state().unwrap().paused_until.unwrap();
    assert!(until2 - until >= Duration::seconds(5));

    drain(&mut e, until2).await;
    let ids = api.event_ids();
    assert_eq!(ids.len(), 4);
    assert_eq!(ids[0], ids[1]);
    assert_eq!(ids[1], ids[2]);
    assert!(ids[0].starts_with("fake:1:1:"));
    assert!(ids[3].starts_with("fake:2:1:"));
    assert_eq!(e.store().sender_state().unwrap().pause_cause, None);
}

#[tokio::test]
async fn the_queue_survives_a_killed_process_mid_send() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("SCVC/Balanca/balanca.db");
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    {
        let mut e = engine_with(
            Store::open(&path).unwrap(),
            &source,
            &api,
            start(2026, 10, 1),
        );
        read_all(&mut e, now()).await;
        let item = e.store().next_due(now()).unwrap().unwrap();
        e.store().mark_sending(item.id).unwrap();
    }
    let store = Store::open(&path).unwrap();
    assert_eq!(store.schema_version().unwrap(), 5);
    let pending = store.items(&[ItemState::Pending]).unwrap();
    assert_eq!(pending.len(), 1, "a send cut off is pending again");
    let event = pending[0].event_id.clone();
    let mut e = engine_with(store, &source, &api, start(2026, 10, 1));
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    assert_eq!(api.event_ids(), vec![event]);
    assert_eq!(
        e.store().bodies_held().unwrap(),
        0,
        "sent bodies are deleted"
    );
}

#[tokio::test]
async fn an_edit_is_a_new_version_and_a_revert_is_applied_again() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let original = ticket(1, brt(2026, 10, 20, 8, 0));
    source.put(1, finished(original.clone()));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;

    e.edit_scan(now()).await.unwrap();
    drain(&mut e, now()).await;
    assert_eq!(
        api.received().len(),
        1,
        "an unchanged ticket is never resent"
    );

    let mut edited = original.clone();
    edited.gross_weight_kg = 49_320;
    source.put(1, finished(edited));
    e.edit_scan(now()).await.unwrap();
    drain(&mut e, now()).await;

    source.put(1, finished(original));
    e.edit_scan(now()).await.unwrap();
    drain(&mut e, now()).await;

    let ids = api.event_ids();
    assert_eq!(ids.len(), 3);
    assert!(ids[0].starts_with("fake:1:1:"));
    assert!(ids[1].starts_with("fake:1:2:"));
    assert!(ids[2].starts_with("fake:1:3:"));
    assert_eq!(ids[0][9..], ids[2][9..], "same content, same fingerprint");
    assert_ne!(ids[0], ids[2]);
}

#[tokio::test]
async fn one_pending_item_per_ticket_with_the_newest_content() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let t = ticket(1, brt(2026, 10, 20, 8, 0));
    source.put(1, finished(t.clone()));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    let mut edited = t.clone();
    edited.tractor_plate = Some("XYZ9A87".into());
    source.put(1, finished(edited));
    e.edit_scan(now()).await.unwrap();
    assert_eq!(e.store().items(&[ItemState::Pending]).unwrap().len(), 1);
    assert_eq!(e.store().items(&[ItemState::Superseded]).unwrap().len(), 1);
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 1);
    assert_eq!(api.received()[0]["tractor_plate"], "XYZ9A87");
}

#[tokio::test]
async fn an_unsent_edit_reverted_to_the_sent_content_is_withdrawn() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let t = ticket(1, brt(2026, 10, 20, 8, 0));
    source.put(1, finished(t.clone()));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    let mut edited = t.clone();
    edited.gross_weight_kg += 20;
    source.put(1, finished(edited));
    e.edit_scan(now()).await.unwrap();
    source.put(1, finished(t));
    e.edit_scan(now()).await.unwrap();
    assert!(e.store().items(&[ItemState::Pending]).unwrap().is_empty());
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 1);
}

#[tokio::test]
async fn setup_errors_pause_everything_until_the_setup_is_saved() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    api.status(401, Some("unauthenticated"));
    assert_eq!(e.send_next(now()).await.unwrap(), SendStep::Paused);
    assert_eq!(
        e.send_next(now() + Duration::minutes(14)).await.unwrap(),
        SendStep::Paused
    );
    match e.status(now()).unwrap().overall {
        Overall::Paused(text) => assert!(text.contains("chave de integração não foi aceita")),
        other => panic!("{other:?}"),
    }
    e.setup_saved().unwrap();
    assert_eq!(e.send_next(now()).await.unwrap(), SendStep::Sent);
    let ids = api.event_ids();
    assert_eq!(ids[0], ids[1]);
}

#[tokio::test]
async fn rate_limit_waits_as_long_as_the_system_asks() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    let mut a = ApiAnswer::status(429);
    a.retry_after = Some(std::time::Duration::from_secs(120));
    api.answer(Ok(a));
    assert_eq!(e.send_next(now()).await.unwrap(), SendStep::Paused);
    assert_eq!(
        e.store().sender_state().unwrap().paused_until,
        Some(now() + Duration::seconds(120))
    );
    assert_eq!(
        e.send_next(now() + Duration::seconds(119)).await.unwrap(),
        SendStep::Paused
    );
    assert_eq!(
        e.send_next(now() + Duration::seconds(120)).await.unwrap(),
        SendStep::Sent
    );
}

#[tokio::test]
async fn a_refused_ticket_does_not_block_the_others_and_is_not_retried_unchanged() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    source.put(2, finished(ticket(2, brt(2026, 10, 21, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    api.status(422, Some("invalid"));
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 2);
    e.edit_scan(now()).await.unwrap();
    drain(&mut e, now() + Duration::hours(2)).await;
    assert_eq!(api.received().len(), 2, "the same content is not retried");
    let status = e.status(now()).unwrap();
    assert_eq!(status.counts.failed, 1);
    assert_eq!(
        status.errors[0].text,
        "Ticket C1: o sistema recusou (mensagem invalid)."
    );

    let text = e.resend("1", now()).await.unwrap();
    assert_eq!(text, "Ticket C1: na fila para envio.");
    drain(&mut e, now()).await;
    let ids = api.event_ids();
    assert!(
        ids[2].starts_with("fake:1:2:"),
        "Reenviar makes a new version"
    );
    assert_eq!(e.status(now()).unwrap().counts.failed, 0);
}

#[tokio::test]
async fn ticket_in_stock_is_blocked_and_retried_hourly_with_the_same_event_id() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    api.status(409, Some("ticket_in_stock"));
    drain(&mut e, now()).await;
    assert_eq!(e.store().items(&[ItemState::Blocked]).unwrap().len(), 1);
    assert!(e.status(now()).unwrap().errors[0].blocked);
    assert_eq!(
        e.send_next(now() + Duration::minutes(59)).await.unwrap(),
        SendStep::Idle
    );
    assert_eq!(
        e.send_next(now() + Duration::minutes(60)).await.unwrap(),
        SendStep::Sent
    );
    let ids = api.event_ids();
    assert_eq!(ids[0], ids[1]);
}

#[tokio::test]
async fn a_change_waiting_for_a_person_does_not_hold_the_tickets_behind_it() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    source.put(2, finished(ticket(2, brt(2026, 10, 21, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    api.status(409, Some("ticket_in_stock"));

    drain(&mut e, now()).await;

    assert_eq!(api.received().len(), 2);
    assert_eq!(e.store().items(&[ItemState::Blocked]).unwrap().len(), 1);
    assert_eq!(e.store().items(&[ItemState::Done]).unwrap().len(), 1);
}

#[tokio::test]
async fn ticket_conflict_fails_for_good() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    api.status(409, Some("ticket_conflict"));
    drain(&mut e, now()).await;
    drain(&mut e, now() + Duration::days(1)).await;
    assert_eq!(api.received().len(), 1);
    assert!(
        e.status(now()).unwrap().errors[0]
            .text
            .contains("foi removido do sistema")
    );
}

#[tokio::test]
async fn skipped_and_invalid_tickets_are_never_queued() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(
        1,
        SourceRead::Skipped {
            external_id: "1".into(),
            scale_code: Some("C1".into()),
            reason: SkipReason::ExcludedProduct {
                product_id: "2".into(),
            },
        },
    );
    source.put(
        2,
        SourceRead::Invalid {
            external_id: "2".into(),
            scale_code: Some("C2".into()),
            problem: TicketProblem::NetMismatch {
                net_kg: 1,
                gross_kg: 3,
                tare_kg: 1,
            },
        },
    );
    let mut bad = ticket(3, brt(2026, 10, 20, 8, 0));
    bad.discounts[0].weight_kg = rust_decimal::Decimal::new(40_000, 0);
    source.put(3, finished(bad));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    e.read_cycle(now()).await.unwrap();
    drain(&mut e, now()).await;
    assert!(api.received().is_empty());
    let status = e.status(now()).unwrap();
    assert_eq!(status.counts.skipped, 1);
    assert_eq!(status.counts.invalid, 2);
    let activity = e.store().recent_activity(10).unwrap();
    let texts: Vec<&str> = activity.iter().map(|a| a.message.as_str()).collect();
    assert!(texts.contains(&"Ticket C2: o peso líquido não bate com bruto menos tara."));
    assert!(texts.contains(&"Ticket C3: os descontos passam do peso líquido."));
    assert_eq!(texts.len(), 3, "a problem is logged once, not every cycle");
}

#[tokio::test]
async fn a_sent_ticket_later_moved_to_a_skipped_product_is_left_alone() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    source.put(
        1,
        SourceRead::Skipped {
            external_id: "1".into(),
            scale_code: Some("C1".into()),
            reason: SkipReason::ExcludedProduct {
                product_id: "2".into(),
            },
        },
    );
    e.resend("1", now()).await.unwrap_err();
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 1);
    assert_eq!(e.status(now()).unwrap().counts.skipped, 0);
}

#[tokio::test]
async fn source_down_is_shown_and_nothing_is_lost() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    source.state().fail = Some(scale_core::SourceError::LockTimeout);
    assert!(e.read_cycle(now()).await.is_err());
    assert!(matches!(
        e.status(now()).unwrap().overall,
        Overall::SourceDown(_)
    ));
    source.state().fail = None;
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 1);
    assert_eq!(e.status(now()).unwrap().overall, Overall::AllClear);
}

#[test]
fn a_query_error_never_prints_the_sql_message() {
    use scale_core::SourceError;
    let error = SourceError::Query(
        "Conversion failed when converting the varchar value 'ABC1D23' to data type int. (245)"
            .into(),
    );
    for printed in [error.to_string(), format!("{error:?}")] {
        assert!(!printed.contains("ABC1D23"), "{printed}");
        assert!(!printed.contains("Conversion"), "{printed}");
    }
    let SourceError::Query(message) = &error else {
        unreachable!()
    };
    assert!(message.raw().ends_with("(245)"));
}

#[test]
fn a_change_log_timeout_tries_again_instead_of_calling_support() {
    use scale_core::{SourceError, texts};
    assert_eq!(
        texts::change_log_error(&SourceError::QueryTimeout),
        texts::source_error(&SourceError::QueryTimeout)
    );
    assert_eq!(
        texts::change_log_error(&SourceError::Query("x".into())),
        texts::CHANGE_LOG_FAILED
    );
}

#[tokio::test]
async fn a_sql_read_error_is_a_read_error_not_a_lost_connection() {
    use scale_core::SourceError;
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    let cases = [
        (
            SourceError::Query("The SELECT permission was denied on the column 'Placa' of the object 'Tickets', database 'Pesagem', schema 'dbo'. (230)".into()),
            "O usuário do banco não tem permissão para ler a coluna Placa. Peça a quem cuida do banco para liberar leitura (SELECT).",
        ),
        (
            SourceError::Query("Invalid column name 'PesoLiquido'. (207)".into()),
            "A coluna PesoLiquido não existe no banco da balança. Confira se este é o banco do programa da balança e chame o suporte.",
        ),
        (
            SourceError::Query("Invalid object name 'dbo.Tickets'. (208)".into()),
            "A tabela Tickets não existe no banco da balança. Confira se este é o banco do programa da balança e chame o suporte.",
        ),
        (
            SourceError::Query("Conversion failed when converting the varchar value 'ABC1D23' to data type int. (245)".into()),
            "Não foi possível ler o banco da balança (erro 245 do SQL Server). Use Copiar diagnóstico e chame o suporte.",
        ),
        (
            SourceError::QueryTimeout,
            "O banco da balança demorou demais para responder à leitura. A leitura tenta de novo em instantes.",
        ),
    ];
    for (error, text) in cases {
        source.state().fail = Some(error);
        assert!(e.read_cycle(now()).await.is_err());
        assert_eq!(
            e.status(now()).unwrap().overall,
            Overall::SourceDown(text.into())
        );
    }
    source.state().fail = None;
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 1);
}

#[tokio::test]
async fn clock_skew_is_detected_from_the_date_header() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    let mut a = ApiAnswer::status(201);
    a.server_date = Some(now() - Duration::minutes(7));
    api.answer(Ok(a));
    drain(&mut e, now()).await;
    assert!(e.status(now()).unwrap().clock_wrong);
}

#[tokio::test]
async fn the_run_loop_sends_answers_commands_and_stops() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let e = engine(&source, &api);
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let handle = tokio::spawn(e.run(rx));
    for _ in 0..100 {
        if api.received().len() == 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(api.received().len(), 1);
    let (reply, answer) = tokio::sync::oneshot::channel();
    tx.send(scale_core::engine::Command::Resend {
        external_id: "1".into(),
        reply,
    })
    .await
    .unwrap();
    assert_eq!(
        answer.await.unwrap(),
        Ok("Ticket C1: na fila para envio.".to_string())
    );
    let (reply, answer) = tokio::sync::oneshot::channel();
    tx.send(scale_core::engine::Command::ResendCode {
        scale_code: "nao-existe".into(),
        reply,
    })
    .await
    .unwrap();
    assert_eq!(
        answer.await.unwrap(),
        Err("Não encontramos o ticket nao-existe na balança.".to_string())
    );
    tx.send(scale_core::engine::Command::Shutdown)
        .await
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), handle)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(api.received().len(), 2);
}

#[tokio::test]
async fn an_edit_of_the_last_two_days_does_not_wait_for_the_whole_window() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.state().changes = Some(vec![]);
    let (old, recent) = (brt(2026, 10, 20, 8, 0), brt(2026, 10, 28, 8, 0));
    source.put(1, finished(ticket(1, old)));
    source.put(2, finished(ticket(2, recent)));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;

    for (id, second) in [(1, old), (2, recent)] {
        let mut edited = ticket(id, second);
        edited.discounts[0].weight_kg = rust_decimal::Decimal::from(900);
        source.put(id, finished(edited));
    }
    e.read_cycle(now()).await.unwrap();
    assert_eq!(
        e.status(now()).unwrap().counts.pending,
        0,
        "the scale's log says nothing"
    );

    e.recent_scan(now()).await.unwrap();
    drain(&mut e, now()).await;
    let sent = api.received();
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[2]["external_id"], "2");

    e.edit_scan(now()).await.unwrap();
    drain(&mut e, now()).await;
    let sent = api.received();
    assert_eq!(sent.len(), 4);
    assert_eq!(sent[3]["external_id"], "1");
    let diagnostics = change_log_diagnostics(e.store()).unwrap();
    assert_eq!(diagnostics.edits_without_log, 2);
}

#[tokio::test]
async fn the_read_of_the_last_days_keeps_to_the_pages_the_window_and_the_start_date() {
    let source = FakeSource::default();
    for id in 1..=5 {
        source.put(id, finished(ticket(id, brt(2026, 10, 28, 8, id))));
    }
    let october = start(2026, 10, 1);
    let late = start(2026, 10, 28);
    for (first_day, window_days, since, pages) in [
        (october, 30, now() - Duration::days(2), 3),
        (october, 1, now() - Duration::days(1), 1),
        (late, 30, late.since(), 3),
    ] {
        let mut config = EngineConfig::new(scale_id(), first_day);
        config.page_size = 2;
        config.window_days = window_days;
        let mut e = Engine::new(
            Store::open_in_memory().unwrap(),
            Box::new(source.clone()),
            Box::new(FakeApi::default()),
            config,
        );
        read_all(&mut e, now()).await;
        source.state().window_calls.clear();
        e.recent_scan(now()).await.unwrap();
        let calls = source.state().window_calls.clone();
        assert_eq!(calls.len(), pages, "{calls:?}");
        assert!(calls.iter().all(|(from, _)| *from == since), "{calls:?}");
    }
}

#[tokio::test]
async fn the_read_of_the_last_days_waits_for_the_first_backlog() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    for id in 1..=3 {
        source.put(id, finished(ticket(id, brt(2026, 10, 28, 8, id))));
    }
    let mut e = engine(&source, &api);
    e.read_cycle(now()).await.unwrap();
    assert!(e.status(now()).unwrap().backlog.is_some());
    e.recent_scan(now()).await.unwrap();
    assert_eq!(
        source.state().window_calls.len(),
        1,
        "only the backlog's page"
    );
}

#[tokio::test]
async fn a_failed_read_of_the_last_days_is_not_shown_and_one_of_the_window_is() {
    use scale_core::{SourceError, texts};
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 28, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    source.state().fail = Some(SourceError::LockTimeout);
    assert!(e.recent_scan(now()).await.is_err());
    assert_eq!(e.status(now()).unwrap().overall, Overall::AllClear);
    assert!(e.edit_scan(now()).await.is_err());
    assert_eq!(
        e.status(now()).unwrap().overall,
        Overall::SourceDown(texts::source_error(&SourceError::LockTimeout))
    );
}

#[tokio::test]
async fn reading_an_unchanged_ticket_again_writes_nothing_on_the_computer() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 28, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    let written = |e: &Engine| -> i64 {
        e.store()
            .connection()
            .query_row("SELECT total_changes()", [], |r| r.get(0))
            .unwrap()
    };
    let before = written(&e);
    e.recent_scan(now()).await.unwrap();
    e.edit_scan(now()).await.unwrap();
    assert_eq!(written(&e), before);
}

/// The loop for `seconds` on a paused clock, with every read of the window taking `takes`: when
/// each one began, in seconds from the start, and whether it was only of the last days. The
/// computer's date and time stand still meanwhile, so the pace can't come from them.
async fn window_reads(takes: std::time::Duration, seconds: u64) -> Vec<(u64, bool)> {
    let source = FakeSource::default();
    let store = Store::open_in_memory().unwrap();
    let e = engine_with(store, &source, &FakeApi::default(), start(2026, 1, 1));
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let began = tokio::time::Instant::now();
    let task = tokio::spawn(e.run(rx));
    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    source.state().window_takes = takes;
    tokio::time::sleep(std::time::Duration::from_secs(seconds - 5)).await;
    tx.send(Command::Shutdown).await.unwrap();
    task.await.unwrap();
    let recent = Utc::now() - Duration::days(3);
    let state = source.state();
    std::iter::zip(&state.window_times, &state.window_calls)
        .map(|(at, (since, _))| ((*at - began).as_secs_f64().round() as u64, *since > recent))
        .collect()
}

#[tokio::test(start_paused = true)]
async fn the_last_days_are_read_every_30_seconds_and_the_window_every_5_minutes() {
    let reads = window_reads(std::time::Duration::ZERO, 620).await;
    let expected: Vec<(u64, bool)> = (0..=20)
        .map(|n| (n * 30, ![0, 10, 20].contains(&n)))
        .collect();
    assert_eq!(reads, expected, "the first one is the backlog");
}

#[tokio::test(start_paused = true)]
async fn a_read_of_the_last_days_over_two_seconds_skips_the_next_one() {
    let last_days = |reads: Vec<(u64, bool)>| -> Vec<u64> {
        reads
            .into_iter()
            .filter(|(_, last_days)| *last_days)
            .map(|(at, _)| at)
            .collect()
    };
    let quick = window_reads(std::time::Duration::from_millis(1_900), 290).await;
    let every_30: Vec<u64> = (1..=9).map(|n| n * 30).collect();
    assert_eq!(last_days(quick), every_30);
    let slow = window_reads(std::time::Duration::from_secs(3), 290).await;
    assert_eq!(last_days(slow), [30, 100, 170, 240]);
    let longer_than_the_pace = window_reads(std::time::Duration::from_secs(45), 290).await;
    assert_eq!(
        last_days(longer_than_the_pace),
        [30, 135, 240],
        "never two at once"
    );
}

#[tokio::test(start_paused = true)]
async fn the_last_days_are_not_read_while_the_scale_cannot_be_read() {
    let source = FakeSource::default();
    let store = Store::open_in_memory().unwrap();
    let e = engine_with(store, &source, &FakeApi::default(), start(2026, 1, 1));
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let task = tokio::spawn(e.run(rx));
    let pass = |seconds| tokio::time::sleep(std::time::Duration::from_secs(seconds));
    pass(15).await;
    source.state().fail = Some(scale_core::SourceError::LockTimeout);
    pass(200).await;
    assert_eq!(source.state().window_times.len(), 1, "only the backlog");
    source.state().fail = None;
    pass(10).await;
    assert_eq!(source.state().window_times.len(), 2);
    tx.send(Command::Shutdown).await.unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn an_invalid_ticket_never_blocks_the_others() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut bad = ticket(1, brt(2026, 10, 20, 8, 0));
    bad.first_weighing_at = bad.second_weighing_at + Duration::hours(1);
    source.put(1, finished(bad));
    let mut pct = ticket(2, brt(2026, 10, 20, 9, 0));
    pct.discounts[0].discount_percentage = Some(rust_decimal::Decimal::new(101, 0));
    source.put(2, finished(pct));
    source.put(3, finished(ticket(3, brt(2026, 10, 20, 10, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    let sent: Vec<String> = api
        .received()
        .iter()
        .map(|b| b["external_id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(sent, ["3"]);
    let texts: Vec<String> = e
        .store()
        .recent_activity(10)
        .unwrap()
        .into_iter()
        .map(|a| a.message)
        .collect();
    assert!(texts.contains(&"Ticket C1: a segunda pesagem é anterior à primeira.".to_string()));
    assert!(texts.contains(
        &"Ticket C2: o desconto 1 tem peso ou percentual fora do permitido.".to_string()
    ));
    assert_eq!(e.status(now()).unwrap().counts.invalid, 2);
}

#[tokio::test]
async fn an_open_ticket_never_sent_deleted_at_the_scale_leaves_the_open_set_unlisted() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    source.put(
        2,
        SourceRead::Open {
            external_id: "2".into(),
            closing_since: None,
            details: None,
        },
    );
    e.read_cycle(now()).await.unwrap();
    assert_eq!(e.store().open_ids().unwrap(), vec!["2".to_string()]);
    source.state().tickets.remove(&2);
    e.read_cycle(now()).await.unwrap();
    assert!(e.store().open_ids().unwrap().is_empty());
    let status = e.status(now()).unwrap();
    assert_eq!(status.counts.cancelled, 1);
    assert!(
        status.cancelled.is_empty(),
        "never sent: not in \"Excluídos na balança\" (AC-36b, AC-57)"
    );
    assert_eq!(
        status.counts.failed + status.counts.invalid,
        0,
        "not an error"
    );
    e.read_cycle(now()).await.unwrap();
    assert_eq!(
        e.store()
            .recent_activity(50)
            .unwrap()
            .iter()
            .filter(|a| a.kind == "skipped")
            .count(),
        1
    );
}

#[tokio::test]
async fn a_sent_ticket_the_adapter_reports_cancelled_stays_in_the_system() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    source.put(
        1,
        SourceRead::Skipped {
            external_id: "1".into(),
            scale_code: Some("C1".into()),
            reason: SkipReason::Cancelled,
        },
    );
    assert!(e.resend("1", now()).await.is_err());
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 1, "nothing is sent to remove it");
    let status = e.status(now()).unwrap();
    assert!(
        status.cancelled.is_empty(),
        "only a ticket with the alert in the system is listed (AC-56)"
    );
}

#[tokio::test]
async fn an_ignored_product_row_is_sent_and_noted_once() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(
        1,
        SourceRead::Finished {
            ticket: ticket(1, brt(2026, 10, 20, 8, 0)),
            notes: vec![scale_core::ReadNote::ProductIgnored {
                product_id: "2".into(),
            }],
        },
    );
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    e.edit_scan(now()).await.unwrap();
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 1);
    assert_eq!(api.received()[0]["product"]["external_id"], "3");
    let notes: Vec<_> = e
        .store()
        .recent_activity(50)
        .unwrap()
        .into_iter()
        .filter(|a| a.kind == "ignored")
        .collect();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].message, "Ticket C1: linha do produto 2 ignorada.");
}

#[tokio::test]
async fn the_lists_show_errors_sent_and_ignored_newest_first_in_pages() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(
        1,
        SourceRead::Skipped {
            external_id: "1".into(),
            scale_code: Some("C1".into()),
            reason: SkipReason::ExcludedProduct {
                product_id: "2".into(),
            },
        },
    );
    source.put(
        2,
        SourceRead::Invalid {
            external_id: "2".into(),
            scale_code: Some("C2".into()),
            problem: TicketProblem::DiscountsExceedNet,
        },
    );
    for id in 3..=5 {
        source.put(id, finished(ticket(id, brt(2026, 10, 20, 8, id))));
    }
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    api.status(422, Some("invalid"));
    assert_eq!(e.send_next(now()).await.unwrap(), SendStep::Answered);
    api.status(201, None);
    drain(&mut e, now() + Duration::minutes(1)).await;

    let errors = list_of(e.store(), ListKind::Errors, 0, 20).unwrap();
    assert_eq!(errors.total, 2);
    let texts: Vec<&str> = errors
        .rows
        .iter()
        .filter_map(|r| r.text.as_deref())
        .collect();
    assert!(texts.contains(&"Ticket C2: os descontos passam do peso líquido."));
    assert!(texts.contains(&"Ticket C3: o sistema recusou (mensagem invalid)."));
    assert!(errors.rows.iter().all(|r| r.can_resend && !r.blocked));
    assert_eq!(e.status(now()).unwrap().counts.failed, 1);

    let sent = list_of(e.store(), ListKind::Sent, 0, 1).unwrap();
    assert_eq!(sent.total, 2);
    assert_eq!(sent.rows.len(), 1);
    let rest = list_of(e.store(), ListKind::Sent, 1, 1).unwrap();
    assert_ne!(sent.rows[0].external_id, rest.rows[0].external_id);
    assert!(!sent.rows[0].corrected);

    e.resend("4", now() + Duration::minutes(2)).await.unwrap();
    drain(&mut e, now() + Duration::minutes(2)).await;
    let sent = list_of(e.store(), ListKind::Sent, 0, 20).unwrap();
    assert_eq!(sent.rows[0].external_id, "4", "newest sent first");
    assert!(sent.rows[0].corrected);

    let ignored = list_of(e.store(), ListKind::Ignored, 0, 20).unwrap();
    assert_eq!(ignored.total, 1);
    assert_eq!(ignored.rows[0].scale_code, "C1");
    assert!(!ignored.rows[0].can_resend);
}

#[tokio::test]
async fn a_failed_ticket_that_becomes_invalid_is_listed_once() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    api.status(422, Some("invalid"));
    drain(&mut e, now()).await;
    source.put(
        1,
        SourceRead::Invalid {
            external_id: "1".into(),
            scale_code: Some("C1".into()),
            problem: TicketProblem::SecondBeforeFirst,
        },
    );
    e.edit_scan(now()).await.unwrap();
    let errors = list_of(e.store(), ListKind::Errors, 0, 20).unwrap();
    assert_eq!(errors.total, 1);
    let counts = e.status(now()).unwrap().counts;
    assert_eq!(counts.failed + counts.invalid, 1);
}

#[tokio::test]
async fn try_now_lifts_the_offline_wait_and_keeps_the_manual_pause() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    api.answer(Err(TransportError::Timeout));
    assert_eq!(e.send_next(now()).await.unwrap(), SendStep::Offline);
    assert_eq!(e.send_next(now()).await.unwrap(), SendStep::Paused);
    e.try_now().unwrap();
    api.status(201, None);
    assert_eq!(e.send_next(now()).await.unwrap(), SendStep::Sent);

    e.store().set_manual_pause(true).unwrap();
    e.try_now().unwrap();
    let status = e.status(now()).unwrap();
    assert!(status.manual_pause);
    assert!(
        e.store().manual_pause().unwrap(),
        "the pause is kept in the store"
    );
}

#[tokio::test]
async fn a_404_without_not_found_is_a_server_error_retried_with_backoff() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    api.status(404, None);
    assert_eq!(e.send_next(now()).await.unwrap(), SendStep::Offline);
    let state = e.store().sender_state().unwrap();
    assert_eq!(state.pause_cause, Some(PauseCause::ServerError));
    let until = state.paused_until.unwrap();
    assert!(until >= now() + Duration::seconds(2) && until <= now() + Duration::seconds(10));
    let status = e.status(now()).unwrap();
    assert_eq!(status.overall, Overall::Offline);
    assert_eq!(status.counts.pending, 1, "nothing is discarded");
    let activity = e.store().recent_activity(5).unwrap();
    assert!(
        activity[0]
            .message
            .contains("respondeu de um jeito inesperado")
    );

    api.status(404, Some("not_found"));
    assert_eq!(e.send_next(until).await.unwrap(), SendStep::Paused);
    assert_eq!(
        e.store().sender_state().unwrap().pause_cause,
        Some(PauseCause::ScaleNotFound)
    );
}

#[tokio::test]
async fn resend_texts_for_a_queued_a_skipped_an_open_and_an_unknown_ticket() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    source.put(
        2,
        SourceRead::Skipped {
            external_id: "2".into(),
            scale_code: Some("C2".into()),
            reason: SkipReason::ExcludedProduct {
                product_id: "2".into(),
            },
        },
    );
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    let text = |r: Result<String, scale_core::engine::EngineError>| match r {
        Err(scale_core::engine::EngineError::Refused(t)) => t,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        text(e.resend("1", now()).await),
        "Este ticket já está na fila."
    );
    assert_eq!(
        text(e.resend_code("C2", now()).await),
        "O ticket C2 é do produto 2 e não é enviado."
    );
    assert_eq!(
        text(e.resend_code("C9", now()).await),
        "Não encontramos o ticket C9 na balança."
    );
    drain(&mut e, now()).await;
    source.put(
        1,
        SourceRead::Open {
            external_id: "1".into(),
            closing_since: None,
            details: None,
        },
    );
    assert_eq!(
        text(e.resend_code("C1", now()).await),
        "O ticket C1 ainda não foi finalizado na balança."
    );
}

#[tokio::test]
async fn items_waiting_over_30_days_fail_and_stay_listed_until_they_are_sent_again() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    source.put(2, finished(ticket(2, brt(2026, 10, 21, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    api.status(422, Some("invalid"));
    assert_eq!(e.send_next(now()).await.unwrap(), SendStep::Answered);

    e.housekeeping(now() + Duration::days(30)).unwrap();
    assert_eq!(e.status(now()).unwrap().counts.pending, 1);

    let later = now() + Duration::days(31);
    e.housekeeping(later).unwrap();
    assert_eq!(
        e.store().bodies_held().unwrap(),
        0,
        "no plaintext body kept"
    );
    let errors = list_of(e.store(), ListKind::Errors, 0, 20).unwrap();
    assert_eq!(
        errors.total, 1,
        "the 422 from day 0 is older than 30 days and purged"
    );
    assert_eq!(
        errors.rows[0].text.as_deref(),
        Some("Ticket C2: ficou mais de 30 dias sem ser enviado e saiu da fila. Use Reenviar.")
    );
    let activity = e.store().recent_activity(5).unwrap();
    assert_eq!(activity[0].kind, "expired");

    let much_later = later + Duration::days(60);
    e.housekeeping(much_later).unwrap();
    let errors = list_of(e.store(), ListKind::Errors, 0, 20).unwrap();
    assert_eq!(errors.total, 1, "an unsent ticket never leaves the list");
    assert!(errors.rows[0].can_resend);
    e.edit_scan(now()).await.unwrap();
    assert_eq!(
        e.status(now()).unwrap().counts.pending,
        0,
        "a purged failure still keeps the same content out of the queue"
    );

    for id in ["1", "2"] {
        assert!(
            e.resend(id, much_later).await.is_ok(),
            "Reenviar still works"
        );
    }
    drain(&mut e, much_later).await;
    assert_eq!(
        list_of(e.store(), ListKind::Errors, 0, 20).unwrap().total,
        0
    );
    e.housekeeping(much_later).unwrap();
    assert!(e.store().items(&[ItemState::Failed]).unwrap().is_empty());
}

#[tokio::test]
async fn reenviar_sends_an_expired_ticket_as_it_is_at_the_scale_now() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut weighed = ticket(1, brt(2026, 10, 20, 8, 0));
    source.put(1, finished(weighed.clone()));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    let later = now() + Duration::days(31);
    e.housekeeping(later).unwrap();

    weighed.gross_weight_kg = 48_000;
    source.put(1, finished(weighed));
    e.read_cycle(later).await.unwrap();
    e.recent_scan(later).await.unwrap();
    e.edit_scan(later).await.unwrap();
    assert_eq!(
        drain(&mut e, later).await,
        [SendStep::Idle],
        "weighed before the window and with no row in the scale's log"
    );

    e.resend("1", later).await.unwrap();
    drain(&mut e, later).await;
    let received = api.received();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0]["gross_weight_kg"], 48_000);
    assert_eq!(
        list_of(e.store(), ListKind::Errors, 0, 20).unwrap().total,
        0
    );
}

#[tokio::test]
async fn an_expired_ticket_counts_as_not_sent_while_it_is_listed() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    for id in 1..=4 {
        source.put(id, finished(ticket(id, brt(2026, 10, 19 + id, 8, 0))));
    }
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    api.status(422, Some("invalid"));
    assert_eq!(e.send_next(now()).await.unwrap(), SendStep::Answered);
    let counted = |e: &Engine| {
        let store = e.store();
        (store.open_work().unwrap(), store.unsent().unwrap())
    };
    assert_eq!(counted(&e), (3, 3), "a refused one is not counted");

    let later = now() + Duration::days(31);
    e.housekeeping(later).unwrap();
    assert_eq!(counted(&e), (0, 3));

    source.put(
        3,
        SourceRead::Skipped {
            external_id: "3".into(),
            scale_code: Some("C3".into()),
            reason: SkipReason::ExcludedProduct {
                product_id: "2".into(),
            },
        },
    );
    assert!(e.resend("3", later).await.is_err());
    assert_eq!(counted(&e), (0, 2), "no longer listed");

    e.resend("4", later).await.unwrap();
    assert_eq!(counted(&e), (1, 2), "waiting again, counted once");
    drain(&mut e, later).await;
    assert_eq!(counted(&e), (0, 1));
}

/// A queue file left by an earlier version, with one ticket that has waited 45 days. It does
/// not wait for the disk: the tests below go through an hour of reads.
async fn old_queue(db: &std::path::Path, source: &FakeSource, api: &FakeApi) -> Engine {
    let then = Utc::now() - Duration::days(45);
    source.put(1, finished(ticket(1, then.fixed_offset())));
    let mut e = engine_with(Store::open(db).unwrap(), source, api, start(2026, 1, 1));
    read_all(&mut e, then).await;
    assert_eq!(e.store().counts().unwrap().pending, 1);
    drop(e);
    let store = Store::open(db).unwrap();
    store
        .connection()
        .execute_batch("PRAGMA synchronous = OFF")
        .unwrap();
    engine_with(store, source, api, start(2026, 1, 1))
}

#[tokio::test(start_paused = true)]
async fn an_item_past_the_limit_when_the_app_starts_is_sent_first() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("balanca.db");
    let source = FakeSource::default();
    let api = FakeApi::default();
    let e = old_queue(&db, &source, &api).await;
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let task = tokio::spawn(e.run(rx));
    tokio::time::sleep(std::time::Duration::from_secs(61 * 60)).await;
    tx.send(Command::Shutdown).await.unwrap();
    task.await.unwrap();
    assert_eq!(api.received().len(), 1);
    let store = Store::open(&db).unwrap();
    assert_eq!(list_of(&store, ListKind::Errors, 0, 20).unwrap().total, 0);
}

#[tokio::test(start_paused = true)]
async fn an_item_past_the_limit_that_cannot_go_is_listed_an_hour_after_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("balanca.db");
    let source = FakeSource::default();
    let api = FakeApi::default();
    let e = old_queue(&db, &source, &api).await;
    e.store().set_manual_pause(true).unwrap();
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let task = tokio::spawn(e.run(rx));
    let seen = || status_of(&Store::open_reader(&db).unwrap(), Utc::now()).unwrap();

    tokio::time::sleep(std::time::Duration::from_secs(59 * 60)).await;
    let status = seen();
    assert_eq!((status.counts.pending, status.counts.failed), (1, 0));
    assert!(status.expiring.is_some());

    tokio::time::sleep(std::time::Duration::from_secs(2 * 60)).await;
    let status = seen();
    assert_eq!((status.counts.pending, status.counts.failed), (0, 1));
    assert_eq!(
        status.errors[0].text,
        "Ticket C1: ficou mais de 30 dias sem ser enviado e saiu da fila. Use Reenviar."
    );
    assert!(api.received().is_empty());
    tx.send(Command::Shutdown).await.unwrap();
    task.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_old_queue_without_internet_is_listed_and_only_reenviar_sends_it() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("balanca.db");
    let source = FakeSource::default();
    let api = FakeApi::default();
    let e = old_queue(&db, &source, &api).await;
    for _ in 0..1_000 {
        api.answer(Err(TransportError::Timeout));
    }
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let task = tokio::spawn(e.run(rx));
    let minutes = |n: u64| tokio::time::sleep(std::time::Duration::from_secs(n * 60));
    let waiting_and_listed = || {
        let store = Store::open_reader(&db).unwrap();
        let counts = status_of(&store, Utc::now()).unwrap().counts;
        (counts.pending, counts.failed)
    };

    minutes(59).await;
    assert_eq!(waiting_and_listed(), (1, 0));
    assert!(!api.received().is_empty(), "tried before it is listed");
    minutes(2).await;
    assert_eq!(waiting_and_listed(), (0, 1));

    api.0.lock().unwrap().script.clear();
    let tried = api.received().len();
    tx.send(Command::TryNow).await.unwrap();
    minutes(5).await;
    assert_eq!(api.received().len(), tried, "it does not go by itself");

    let (reply, answer) = tokio::sync::oneshot::channel();
    let external_id = "1".to_string();
    tx.send(Command::Resend { external_id, reply })
        .await
        .unwrap();
    assert!(answer.await.unwrap().is_ok());
    minutes(1).await;
    assert_eq!(api.received().len(), tried + 1);
    assert_eq!(waiting_and_listed(), (0, 0));
    tx.send(Command::Shutdown).await.unwrap();
    task.await.unwrap();
}

#[tokio::test]
async fn reenviar_after_a_lost_answer_is_a_correction_not_a_second_ticket() {
    // The system keeps external_id unique per scale; a new event_id with the same
    // external_id updates that ticket (backend scales-and-import.md), so n+1 never
    // duplicates stock. Here: the body keeps the same external_id and only n changes.
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    api.answer(Err(TransportError::Timeout));
    e.send_next(now()).await.unwrap();
    api.status(201, None);
    drain(&mut e, now() + Duration::minutes(5)).await;
    e.resend("1", now() + Duration::minutes(6)).await.unwrap();
    drain(&mut e, now() + Duration::minutes(6)).await;
    let bodies = api.received();
    let ids = api.event_ids();
    assert!(ids[1].starts_with("fake:1:1:") && ids[2].starts_with("fake:1:2:"));
    assert_eq!(bodies[1]["external_id"], bodies[2]["external_id"]);
}

#[tokio::test]
async fn any_http_answer_clears_the_offline_state_and_an_expired_pause_is_not_shown() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    api.answer(Err(TransportError::Timeout));
    assert_eq!(e.send_next(now()).await.unwrap(), SendStep::Offline);
    let until = e.store().sender_state().unwrap().paused_until.unwrap();
    assert_eq!(e.status(now()).unwrap().overall, Overall::Offline);
    let after = until + Duration::seconds(1);
    let status = e.status(after).unwrap();
    assert_ne!(
        status.overall,
        Overall::Offline,
        "an expired pause is ignored"
    );
    assert_eq!(status.pause_cause, None);

    api.status(409, Some("ticket_in_stock"));
    assert_eq!(e.send_next(after).await.unwrap(), SendStep::Answered);
    assert_eq!(e.store().sender_state().unwrap().pause_cause, None);
    assert_eq!(e.status(after).unwrap().counts.blocked, 1);
}

#[tokio::test]
async fn a_queue_stopped_with_the_clock_ahead_goes_when_the_clock_is_corrected() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    source.put(2, finished(ticket(2, brt(2026, 10, 21, 8, 0))));
    let mut e = engine(&source, &api);
    let ahead = now() + Duration::hours(5);
    read_all(&mut e, ahead).await;
    api.status(409, Some("ticket_in_stock"));
    api.answer(Err(TransportError::Timeout));
    assert_eq!(e.send_next(ahead).await.unwrap(), SendStep::Answered);
    assert_eq!(e.send_next(ahead).await.unwrap(), SendStep::Offline);
    assert_eq!(e.status(ahead).unwrap().overall, Overall::Offline);

    assert_eq!(e.status(now()).unwrap().overall, Overall::Working);
    assert_eq!(e.store().next_attempt_at(now()).unwrap(), Some(now()));
    assert_eq!(
        drain(&mut e, now()).await,
        [SendStep::Sent, SendStep::Sent, SendStep::Idle]
    );
    assert_eq!(e.status(now()).unwrap().overall, Overall::AllClear);
}

#[tokio::test]
async fn a_wait_up_to_two_hours_ahead_still_holds() {
    for (minutes, held) in [(120, true), (121, false)] {
        let source = FakeSource::default();
        let api = FakeApi::default();
        source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
        let mut e = engine(&source, &api);
        let until = now() + Duration::minutes(minutes);
        let blocked_at = until - Duration::hours(1);
        read_all(&mut e, blocked_at).await;
        api.status(409, Some("ticket_in_stock"));
        assert_eq!(e.send_next(blocked_at).await.unwrap(), SendStep::Answered);
        let step = e.send_next(now()).await.unwrap();
        assert_eq!(step == SendStep::Idle, held, "the ticket, {minutes}");

        e.store()
            .set_pause(Some(PauseCause::Offline), Some(until), 1)
            .unwrap();
        let step = e.send_next(now()).await.unwrap();
        assert_eq!(step == SendStep::Paused, held, "the queue, {minutes}");
    }
}

#[test]
fn no_wait_the_app_sets_is_longer_than_an_hour() {
    let day = Some(std::time::Duration::from_secs(24 * 60 * 60));
    let mut limited = ApiAnswer::status(429);
    limited.retry_after = day;
    let PresenceOutcome::RouteLimited(notices) = answer::classify_presence(&limited) else {
        panic!("a 429 without a code holds the notices");
    };
    for wait in [
        notices,
        answer::PRESENCE_RETRY,
        answer::BLOCKED_RETRY,
        answer::backoff(u32::MAX, 1.0),
        answer::pause_duration(PauseCause::RateLimited, day),
        answer::pause_duration(PauseCause::KeyRejected, day),
    ] {
        assert!(wait <= std::time::Duration::from_secs(60 * 60), "{wait:?}");
    }
}

#[test]
fn a_failing_send_step_backs_off_and_raises_a_fault() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let mut e = engine(&source, &api);
    let fault = e.fault();
    let err = || {
        Err(scale_core::engine::EngineError::Store(
            scale_core::store::StoreError::Corrupt("x".into()),
        ))
    };
    e.record_send_result(now(), err());
    assert_eq!(e.send_hold_until(), Some(now() + Duration::seconds(5)));
    assert_eq!(fault.lock().unwrap().as_deref(), Some("store_corrupt"));
    e.record_send_result(now(), err());
    assert_eq!(e.send_hold_until(), Some(now() + Duration::seconds(10)));
    for _ in 0..20 {
        e.record_send_result(now(), err());
    }
    assert_eq!(e.send_hold_until(), Some(now() + Duration::minutes(5)));
    e.record_send_result(now(), Ok(()));
    assert_eq!(e.send_hold_until(), None);
    assert_eq!(*fault.lock().unwrap(), None);
}

#[tokio::test]
async fn items_waiting_over_20_days_show_when_they_leave_the_queue() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    assert_eq!(e.status(now() + Duration::days(20)).unwrap().expiring, None);
    let later = now() + Duration::days(21);
    assert_eq!(
        e.status(later).unwrap().expiring,
        Some((1, now() + Duration::days(30)))
    );
    let overdue = now() + Duration::days(45);
    assert_eq!(
        e.status(overdue).unwrap().expiring,
        Some((1, overdue)),
        "never a date in the past"
    );
}

const HELD_C1: &str =
    "Ticket C1: o peso final não bate com o da balança (sistema 100 kg, balança 90 kg).";

fn held(id: u32, second: DateTime<chrono::FixedOffset>, notes: Vec<ReadNote>) -> SourceRead {
    SourceRead::Held {
        ticket: ticket(id, second),
        notes,
        problem: TicketProblem::FinalWeightMismatch {
            system_kg: rust_decimal::Decimal::from(100),
            scale_kg: rust_decimal::Decimal::from(90),
        },
    }
}

fn refused(result: Result<String, scale_core::engine::EngineError>) -> String {
    match result {
        Err(scale_core::engine::EngineError::Refused(text)) => text,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_held_ticket_is_counted_apart_and_enters_only_when_it_is_fixed_at_the_scale() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, held(1, brt(2026, 10, 20, 8, 0), vec![]));
    source.put(2, finished(ticket(2, brt(2026, 10, 21, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    assert_eq!(
        api.received().len(),
        1,
        "a held ticket is not sent by the reads"
    );
    let status = e.status(now()).unwrap();
    assert_eq!((status.counts.held, status.counts.invalid), (1, 0));
    assert_ne!(status.overall, Overall::AllClear);
    let errors = list_of(e.store(), ListKind::Errors, 0, 20).unwrap();
    assert_eq!(errors.total, 0, "a held ticket is not an error");
    let page = list_of(e.store(), ListKind::Held, 0, 20).unwrap();
    assert_eq!(page.total, 1);
    assert!(!page.rows[0].can_resend);
    assert!(page.rows[0].second_weighing_at.is_some());
    assert_eq!(page.rows[0].text.as_deref(), Some(HELD_C1));
    assert_eq!(
        page.rows[0].hint.as_deref(),
        Some(
            "Não entra no sistema enquanto o peso não for igual ao da balança. Corrija o ticket na balança: o aplicativo confere de novo sozinho. Se ele não sair desta lista, use Reenviar o ticket nº."
        )
    );

    assert_eq!(refused(e.resend_code("C1", now()).await), HELD_C1);
    assert_eq!(refused(e.resend("1", now()).await), HELD_C1);
    let counts = e.status(now()).unwrap().counts;
    assert_eq!(
        (counts.pending, counts.held),
        (0, 1),
        "nothing goes to the queue"
    );

    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    e.edit_scan(now()).await.unwrap();
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 2, "fixed, it enters by itself");
    assert_eq!(e.status(now()).unwrap().counts.held, 0);
}

#[tokio::test]
async fn content_the_system_already_has_is_not_held_and_reenviar_sends_it_again() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    source.put(1, held(1, brt(2026, 10, 20, 8, 0), vec![]));
    e.edit_scan(now()).await.unwrap();
    assert_eq!(e.status(now()).unwrap().counts.held, 0);
    let sent = list_of(e.store(), ListKind::Sent, 0, 20).unwrap();
    assert!(sent.rows[0].can_resend);

    let text = e.resend("1", now()).await.unwrap();
    assert_eq!(text, "Ticket C1: na fila para envio.");
    api.status(422, Some("invalid"));
    drain(&mut e, now()).await;
    assert_eq!(api.received().len(), 2);
    e.edit_scan(now()).await.unwrap();
    let counts = e.status(now()).unwrap().counts;
    assert_eq!(
        (counts.failed, counts.held),
        (1, 0),
        "a refusal of it stays in the errors"
    );

    source.put(1, held(1, brt(2026, 10, 20, 9, 0), vec![]));
    e.edit_scan(now()).await.unwrap();
    assert_eq!(refused(e.resend("1", now()).await), HELD_C1);
    let counts = e.status(now()).unwrap().counts;
    assert_eq!(
        (counts.pending, counts.held),
        (0, 1),
        "a new content is held"
    );
    assert_eq!(api.received().len(), 2);
    let page = list_of(e.store(), ListKind::Held, 0, 20).unwrap();
    assert_eq!(page.rows[0].hint.as_deref(), Some(texts::HELD_CHANGE));
}

#[tokio::test]
async fn what_an_older_version_queued_anyway_is_held_before_anything_is_sent() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("balanca.db");
    let source = FakeSource::default();
    let api = FakeApi::default();
    let start_app = || {
        let store = Store::open(&db).unwrap();
        engine_with(store, &source, &api, start(2026, 10, 1))
    };
    let mut e = start_app();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    read_all(&mut e, now()).await;
    drain(&mut e, now()).await;
    source.put(2, finished(ticket(2, brt(2026, 10, 21, 8, 0))));
    e.read_cycle(now()).await.unwrap();
    e.resend("1", now()).await.unwrap();
    assert_eq!(e.status(now()).unwrap().counts.pending, 2);
    e.store()
        .connection()
        .execute_batch("UPDATE tickets SET held_override_fp = last_read_fp")
        .unwrap();
    drop(e);
    source.put(1, held(1, brt(2026, 10, 20, 8, 0), vec![]));
    source.put(2, held(2, brt(2026, 10, 21, 8, 0), vec![]));

    let mut e = start_app();
    drain(&mut e, now()).await;
    let sent = || -> Vec<String> {
        api.received()
            .iter()
            .map(|b| b["external_id"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(sent(), ["1", "1"], "only what the system already has goes");
    let problem = |e: &Engine| {
        let page = list_of(e.store(), ListKind::Held, 0, 20).unwrap();
        assert_eq!(page.total, 1);
        page.rows[0].text.clone().unwrap()
    };
    assert_eq!(
        problem(&e),
        "Ticket C2: o peso final não bate com o da balança."
    );
    e.edit_scan(now()).await.unwrap();
    assert_eq!(
        problem(&e),
        "Ticket C2: o peso final não bate com o da balança (sistema 100 kg, balança 90 kg)."
    );

    source.put(2, finished(ticket(2, brt(2026, 10, 21, 8, 0))));
    e.edit_scan(now()).await.unwrap();
    drop(e);
    let mut e = start_app();
    drain(&mut e, now()).await;
    assert_eq!(sent(), ["1", "1", "2"], "fixed, a restart holds it no more");
    assert_eq!(e.status(now()).unwrap().counts.held, 0);
}

#[tokio::test]
async fn a_refused_ticket_that_was_held_or_invalid_goes_again_once_it_is_fixed() {
    let at = brt(2026, 10, 20, 8, 0);
    let invalid = SourceRead::Invalid {
        external_id: "1".into(),
        scale_code: Some("C1".into()),
        problem: TicketProblem::SecondBeforeFirst,
    };
    for wrong in [held(1, at, vec![]), invalid] {
        let source = FakeSource::default();
        let api = FakeApi::default();
        source.put(1, finished(ticket(1, at)));
        let mut e = engine(&source, &api);
        read_all(&mut e, now()).await;
        api.status(422, Some("invalid"));
        drain(&mut e, now()).await;
        source.put(1, wrong);
        e.resend("1", now()).await.unwrap_err();

        source.put(1, finished(ticket(1, at)));
        e.edit_scan(now()).await.unwrap();
        let counts = e.status(now()).unwrap().counts;
        assert_eq!((counts.pending, counts.held, counts.invalid), (1, 0, 0));

        api.status(422, Some("invalid"));
        drain(&mut e, now()).await;
        e.edit_scan(now()).await.unwrap();
        let counts = e.status(now()).unwrap().counts;
        assert_eq!(
            (counts.pending, counts.failed),
            (0, 1),
            "refused again, it is not tried again"
        );
        assert_eq!(api.received().len(), 2);
    }
}

#[tokio::test]
async fn a_ticket_held_by_a_discount_the_app_does_not_know_asks_for_the_support() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let sixth = |percentage: i64| {
        vec![ReadNote::DiscountNotSent {
            discount_id: "6".into(),
            percentage: rust_decimal::Decimal::from(percentage),
        }]
    };
    source.put(1, held(1, brt(2026, 10, 20, 8, 0), sixth(1)));
    source.put(2, held(2, brt(2026, 10, 21, 8, 0), sixth(0)));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    let page = list_of(e.store(), ListKind::Held, 0, 20).unwrap();
    let row = |id: &str| page.rows.iter().find(|r| r.external_id == id).unwrap();
    assert_eq!(row("1").text.as_deref(), Some(HELD_C1));
    let hint = "A balança usa um desconto que o aplicativo ainda não conhece (código 6). Antes de mudar o ticket, fale com o suporte.";
    assert_eq!(row("1").hint.as_deref(), Some(hint));
    assert_eq!(
        row("2").hint.as_deref(),
        Some(texts::HELD),
        "at 0% it takes nothing from the weight"
    );
    let answer = refused(e.resend_code("C1", now()).await);
    assert_eq!(answer, format!("{HELD_C1} {hint}"));
    assert!(
        e.store()
            .recent_activity(10)
            .unwrap()
            .iter()
            .any(|a| a.message == answer),
        "the diagnostics carry the code"
    );
}

#[tokio::test]
async fn tickets_waiting_for_the_scale_to_close_them_are_warned_after_a_day() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    let open = |id: u32, since: Option<DateTime<chrono::FixedOffset>>| SourceRead::Open {
        external_id: id.to_string(),
        closing_since: since,
        details: None,
    };
    let at = |hours: i64| Some((now() - Duration::hours(hours)).fixed_offset());
    source.put(1, open(1, at(30)));
    source.put(2, open(2, at(2)));
    source.put(3, open(3, None));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    e.read_cycle(now()).await.unwrap();
    let status = e.status(now()).unwrap();
    assert_eq!(status.counts.open, 3);
    assert_eq!(status.closing_overdue, 1);
    assert_eq!(
        e.status(now() + Duration::hours(23))
            .unwrap()
            .closing_overdue,
        2
    );
    source.put(1, finished(ticket(1, brt(2026, 10, 28, 8, 0))));
    e.read_cycle(now()).await.unwrap();
    assert_eq!(e.status(now()).unwrap().closing_overdue, 0);
}

#[tokio::test]
async fn a_pending_ticket_whose_final_weight_turns_wrong_is_held_not_sent() {
    let source = FakeSource::default();
    let api = FakeApi::default();
    source.put(1, finished(ticket(1, brt(2026, 10, 20, 8, 0))));
    let mut e = engine(&source, &api);
    read_all(&mut e, now()).await;
    assert_eq!(e.status(now()).unwrap().counts.pending, 1);
    source.put(1, held(1, brt(2026, 10, 20, 8, 0), vec![]));
    e.edit_scan(now()).await.unwrap();
    let status = e.status(now()).unwrap();
    assert_eq!((status.counts.pending, status.counts.held), (0, 1));
    drain(&mut e, now()).await;
    assert!(
        api.received().is_empty(),
        "the same content pending before is not sent"
    );
}
