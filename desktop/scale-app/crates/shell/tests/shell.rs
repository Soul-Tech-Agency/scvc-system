use std::io::Write;

use chrono::{NaiveDate, TimeZone, Utc};
use scale_core::engine::{Overall, Status};
use scale_core::store::{Activity, Counts, Store};
use scale_core::{ReadPosition, SourceCursor};
use scale_secrets::{MemorySecretStore, Secret, SecretKey, SecretStore};
use scale_shell::paths::AppPaths;
use scale_shell::settings::{self, DbAuth, SaveResult, SetupForm};
use scale_shell::tray::{self, TrayState};
use scale_shell::{diagnostics, logging};

const SCALE: &str = "7b0d3c8e-2f4a-4d1e-9a6b-1c2d3e4f5a6b";

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 10, 29).unwrap()
}

fn form() -> SetupForm {
    SetupForm {
        api_url: "https://api.exemplo.com.br".into(),
        api_key: Some("k1.s3cretvalue".into()),
        scale_id: SCALE.into(),
        db_host: "localhost".into(),
        db_instance: Some("SQLEXPRESS".into()),
        db_name: "Pesagem".into(),
        db_auth: Some(DbAuth::Sql),
        db_user: Some("scvc_leitura".into()),
        db_password: Some("pw-very-secret".into()),
        start_date: "2026-10-01".into(),
        ..SetupForm::default()
    }
}

#[test]
fn a_valid_setup_is_saved_with_secrets_apart() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    let r = settings::save(&mut store, &secrets, &form(), today()).unwrap();
    assert_eq!(
        r,
        SaveResult::Saved {
            source_changed: false,
            backlog_restarted: false
        }
    );
    let raw = store.setting(settings::SETUP_KEY).unwrap().unwrap();
    assert!(!raw.contains("s3cretvalue") && !raw.contains("pw-very-secret"));
    assert_eq!(
        secrets.get(SecretKey::ApiKey).unwrap().unwrap().expose(),
        "k1.s3cretvalue"
    );
    let s = settings::load(&store).unwrap().unwrap();
    assert_eq!(s.brand, "bj");
    assert_eq!(s.window_days, 30);
    assert_eq!(s.time_zone, chrono_tz::America::Sao_Paulo);
    assert_eq!(
        s.start().since(),
        Utc.with_ymd_and_hms(2026, 10, 1, 3, 0, 0).unwrap()
    );
    let v = settings::view(&store, &secrets).unwrap();
    assert!(v.configured && v.key_saved && v.password_saved);
    assert!(!serde_json::to_string(&v).unwrap().contains("s3cret"));
}

#[test]
fn the_setup_lists_every_missing_field() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    let empty = SetupForm {
        db_auth: Some(DbAuth::Sql),
        ..SetupForm::default()
    };
    let SaveResult::Invalid { errors } =
        settings::save(&mut store, &secrets, &empty, today()).unwrap()
    else {
        panic!("expected invalid");
    };
    let fields: Vec<&str> = errors.iter().map(|e| e.field).collect();
    assert_eq!(
        fields,
        [
            "api_url",
            "api_key",
            "scale_id",
            "db_host",
            "db_name",
            "db_user",
            "db_password",
            "start_date"
        ]
    );
    let mut f = form();
    f.api_url = "http://api.exemplo.com.br".into();
    f.start_date = "2026-10-30".into();
    f.db_port = Some("70000".into());
    f.time_zone = Some("Marte/Base".into());
    f.window_days = Some(0);
    let SaveResult::Invalid { errors } = settings::save(&mut store, &secrets, &f, today()).unwrap()
    else {
        panic!("expected invalid");
    };
    let fields: Vec<&str> = errors.iter().map(|e| e.field).collect();
    assert_eq!(
        fields,
        [
            "api_url",
            "db_port",
            "start_date",
            "time_zone",
            "window_days"
        ]
    );
    assert!(settings::load(&store).unwrap().is_none());
    assert!(
        !secrets.has(SecretKey::ApiKey).unwrap(),
        "nothing saved when invalid"
    );
}

#[test]
fn saved_secrets_need_not_be_typed_again_and_windows_auth_drops_the_password() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    settings::save(&mut store, &secrets, &form(), today()).unwrap();
    let mut f = form();
    f.api_key = None;
    f.db_password = None;
    assert!(matches!(
        settings::save(&mut store, &secrets, &f, today()).unwrap(),
        SaveResult::Saved { .. }
    ));
    assert_eq!(
        secrets.get(SecretKey::ApiKey).unwrap().unwrap().expose(),
        "k1.s3cretvalue"
    );
    f.db_auth = Some(DbAuth::Windows);
    settings::save(&mut store, &secrets, &f, today()).unwrap();
    assert!(!secrets.has(SecretKey::SqlPassword).unwrap());
    assert_eq!(settings::load(&store).unwrap().unwrap().source.user, None);
}

#[test]
fn changing_the_scale_or_the_database_asks_first_and_resets_the_local_state() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    settings::save(&mut store, &secrets, &form(), today()).unwrap();
    store
        .set_read_position(&ReadPosition::Following {
            cursor: SourceCursor::new("9"),
        })
        .unwrap();
    let mut f = form();
    f.db_name = "Outro".into();
    assert_eq!(
        settings::save(&mut store, &secrets, &f, today()).unwrap(),
        SaveResult::NeedsConfirmation {
            message: settings::CONFIRM_SOURCE_CHANGE
        }
    );
    assert_eq!(
        settings::load(&store).unwrap().unwrap().source.database,
        "Pesagem"
    );
    f.confirmed = true;
    assert_eq!(
        settings::save(&mut store, &secrets, &f, today()).unwrap(),
        SaveResult::Saved {
            source_changed: true,
            backlog_restarted: true
        }
    );
    assert_eq!(store.read_position().unwrap(), ReadPosition::NotStarted);
    let mut same = f.clone();
    same.db_host = " LOCALHOST ".into();
    same.confirmed = false;
    assert!(matches!(
        settings::save(&mut store, &secrets, &same, today()).unwrap(),
        SaveResult::Saved {
            source_changed: false,
            ..
        }
    ));
}

#[test]
fn an_earlier_start_date_reads_the_backlog_again_a_later_one_does_not() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    settings::save(&mut store, &secrets, &form(), today()).unwrap();
    let following = ReadPosition::Following {
        cursor: SourceCursor::new("9"),
    };
    store.set_read_position(&following).unwrap();
    let mut f = form();
    f.start_date = "2026-10-10".into();
    assert_eq!(
        settings::save(&mut store, &secrets, &f, today()).unwrap(),
        SaveResult::Saved {
            source_changed: false,
            backlog_restarted: false
        }
    );
    assert_eq!(store.read_position().unwrap(), following);
    f.start_date = "2026-09-01".into();
    assert_eq!(
        settings::save(&mut store, &secrets, &f, today()).unwrap(),
        SaveResult::Saved {
            source_changed: false,
            backlog_restarted: true
        }
    );
    assert_eq!(store.read_position().unwrap(), ReadPosition::NotStarted);
}

fn status(overall: Overall, counts: Counts) -> Status {
    Status {
        overall,
        counts,
        last_sent: None,
        last_read_at: None,
        backlog: None,
        clock_wrong: false,
        errors: vec![],
        cancelled: vec![],
    }
}

#[test]
fn tray_state_and_tooltip() {
    let c = |pending, failed| Counts {
        pending,
        failed,
        ..Counts::default()
    };
    assert_eq!(
        tray::state(&status(Overall::AllClear, c(0, 0))),
        TrayState::Ok
    );
    assert_eq!(
        tray::state(&status(Overall::Working, c(3, 0))),
        TrayState::Sending
    );
    assert_eq!(
        tray::state(&status(Overall::Working, c(3, 1))),
        TrayState::Error
    );
    assert_eq!(
        tray::state(&status(Overall::Offline, c(3, 0))),
        TrayState::Error
    );
    assert_eq!(
        tray::state(&status(Overall::Paused("x".into()), c(3, 0))),
        TrayState::Paused
    );
    assert_eq!(
        tray::tooltip(&status(Overall::Working, c(3, 1))),
        "Balança: funcionando · Aguardando envio: 3 · Com erro: 1"
    );
}

#[test]
fn the_diagnostic_carries_no_secret() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    settings::save(&mut store, &secrets, &form(), today()).unwrap();
    store
        .log_activity(&Activity {
            at: Utc::now(),
            kind: "sent".into(),
            external_id: Some("1".into()),
            scale_code: Some("C1".into()),
            message: "Ticket C1 enviado.".into(),
        })
        .unwrap();
    let text = diagnostics::report(&store, &secrets, "0.1.0", Utc::now()).unwrap();
    assert!(text.contains("Ticket C1 enviado."));
    assert!(text.contains("Chave salva: sim"));
    assert!(text.contains(SCALE));
    for secret in ["s3cretvalue", "pw-very-secret", "k1."] {
        assert!(!text.contains(secret), "{secret} leaked");
    }
    secrets
        .set(SecretKey::ApiKey, &Secret::new("k9.other"))
        .unwrap();
}

#[test]
fn paths_and_daily_log_files() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::under(dir.path());
    assert!(paths.database.ends_with("SCVC/Balanca/balanca.db"));
    assert!(paths.logs.ends_with("SCVC/Balanca/logs"));
    let mut appender = logging::appender(&paths.logs).unwrap();
    appender.write_all(b"cycle ok\n").unwrap();
    appender.flush().unwrap();
    let files: Vec<String> = std::fs::read_dir(&paths.logs)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(files.len(), 1);
    assert!(
        files[0].starts_with("balanca.") && files[0].ends_with(".log"),
        "{files:?}"
    );
}

#[test]
fn connection_checks_name_the_cause() {
    use scale_core::SourceError;
    use scale_core::answer::ApiAnswer;
    use scale_core::api::{ScaleInfo, TransportError};
    use scale_shell::checks;
    assert_eq!(
        checks::database(&Ok(())).message,
        "Conectou ao banco da balança."
    );
    let db = checks::database(&Err(SourceError::Unavailable(
        "tcp 10.0.0.5:1433 user=sa".into(),
    )));
    assert!(!db.ok && !db.message.contains("10.0.0.5") && !db.message.contains("sa"));
    let info = |status| {
        Ok(ScaleInfo {
            answer: ApiAnswer::status(status),
            name: Some("Balança da matriz".into()),
        })
    };
    let ok = checks::system(&info(200));
    assert!(ok.ok);
    assert_eq!(ok.scale_name.as_deref(), Some("Balança da matriz"));
    assert_eq!(
        checks::system(&info(401)).message,
        "A chave de integração não foi aceita."
    );
    assert_eq!(
        checks::system(&info(404)).message,
        "Esta balança não existe na empresa da chave."
    );
    assert!(!checks::system(&Err(TransportError::Connect("x".into()))).ok);
}

#[test]
fn status_view_texts() {
    use scale_core::engine::Backlog;
    use scale_core::store::LastSent;
    let mut s = status(
        Overall::Working,
        Counts {
            pending: 1310,
            sent: 120,
            ..Counts::default()
        },
    );
    s.backlog = Some(Backlog {
        since: Utc.with_ymd_and_hms(2026, 10, 1, 3, 0, 0).unwrap(),
        total: Some(1430),
        sent: 120,
    });
    s.last_sent = Some(LastSent {
        external_id: "9".into(),
        scale_code: Some("48213".into()),
        sent_at: Utc.with_ymd_and_hms(2026, 10, 29, 17, 5, 0).unwrap(),
    });
    let v = scale_shell::view::status(&s, chrono_tz::America::Sao_Paulo);
    assert_eq!(v.state, "Funcionando");
    assert_eq!(
        v.backlog.as_deref(),
        Some("Enviando tickets desde 01/10/2026: 120 de 1.430")
    );
    assert_eq!(
        v.last_sent.as_deref(),
        Some("Último ticket enviado: 48213 · 29/10/2026 14:05")
    );
    assert_eq!(v.tray, TrayState::Sending);
}

#[test]
fn the_screens_read_through_a_read_only_connection() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::under(dir.path());
    let mut writer = Store::open(&paths.database).unwrap();
    let secrets = MemorySecretStore::new();
    settings::save(&mut writer, &secrets, &form(), today()).unwrap();
    let reader = Store::open_reader(&paths.database).unwrap();
    assert!(settings::load(&reader).unwrap().is_some());
    let s = scale_core::engine::status_of(&reader, Utc::now()).unwrap();
    assert_eq!(s.overall, Overall::AllClear);
    assert!(
        reader.set_setting("x", "y").is_err(),
        "the reader cannot write"
    );
}
