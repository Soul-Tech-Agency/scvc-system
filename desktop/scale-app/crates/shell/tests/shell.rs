use std::io::Write;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use scale_core::answer::PauseCause;
use scale_core::body::Fingerprint;
use scale_core::engine::{Overall, Status};
use scale_core::store::{Activity, Counts, Offer, Store};
use scale_core::{ReadPosition, SourceCursor, SourceError};
use scale_secrets::{MemorySecretStore, Secret, SecretKey, SecretStore};
use scale_shell::paths::AppPaths;
use scale_shell::settings::{self, Confirm, DbAuth, SaveResult, SetupForm};
use scale_shell::tray::{self, Health, TrayState};
use scale_shell::{diagnostics, icon, logging, sources};

const SCALE: &str = "7b0d3c8e-2f4a-4d1e-9a6b-1c2d3e4f5a6b";

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 10, 29).unwrap()
}

thread_local! {
    static DIR: tempfile::TempDir = tempfile::tempdir().unwrap();
}

fn cfg() -> std::path::PathBuf {
    DIR.with(|d| d.path().join("settings.json"))
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 29, 15, 0, 0).unwrap()
}

fn form() -> SetupForm {
    SetupForm {
        api_url: "https://api.exemplo.com.br/".into(),
        api_key: Some("k1.s3cretvalue".into()),
        scale_id: SCALE.into(),
        db_server: "localhost\\SQLEXPRESS".into(),
        db_name: "Pesagem".into(),
        db_auth: Some(DbAuth::Sql),
        db_user: Some("scvc_leitura".into()),
        db_password: Some("pw-very-secret".into()),
        start_date: "01/10/2026".into(),
        confirmed_start: true,
        ..SetupForm::default()
    }
}

fn saved(store: &mut Store, secrets: &MemorySecretStore) {
    assert!(matches!(
        settings::save(store, &cfg(), secrets, &form(), today()).unwrap(),
        SaveResult::Saved {
            first_run: true,
            ..
        }
    ));
}

#[test]
fn the_first_save_confirms_the_start_date_then_keeps_secrets_apart() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    let mut f = form();
    f.confirmed_start = false;
    let SaveResult::NeedsConfirmation {
        confirm,
        title,
        message,
    } = settings::save(&mut store, &cfg(), &secrets, &f, today()).unwrap()
    else {
        panic!("expected the start confirmation");
    };
    assert_eq!(confirm, Confirm::Start);
    assert_eq!(title, "Começar a enviar os tickets desde 01/10/2026?");
    assert!(message.contains("n8n"));
    assert!(settings::load(&cfg()).unwrap().is_none());
    assert!(
        !secrets.has(SecretKey::ApiKey).unwrap(),
        "nothing written before the confirmation"
    );

    saved(&mut store, &secrets);
    let raw = std::fs::read_to_string(cfg()).unwrap();
    assert_eq!(store.setting(settings::SETUP_KEY).unwrap(), None);
    assert!(!raw.contains("s3cretvalue") && !raw.contains("pw-very-secret"));
    assert_eq!(
        secrets.get(SecretKey::ApiKey).unwrap().unwrap().expose(),
        "k1.s3cretvalue"
    );
    let s = settings::load(&cfg()).unwrap().unwrap();
    assert_eq!(s.api_url, "https://api.exemplo.com.br");
    assert_eq!(s.brand, "bj");
    assert_eq!(s.window_days, 30);
    assert_eq!(s.source.host, "localhost");
    assert_eq!(s.source.instance.as_deref(), Some("SQLEXPRESS"));
    assert_eq!(
        s.start().since(),
        Utc.with_ymd_and_hms(2026, 10, 1, 3, 0, 0).unwrap()
    );
    let v = settings::view(&cfg(), &secrets, now()).unwrap();
    assert!(v.configured && v.key_saved && v.password_saved && v.start_locked);
    assert_eq!(v.db_server, "localhost\\SQLEXPRESS");
    assert_eq!(v.start_date.as_deref(), Some("01/10/2026"));
    assert!(!serde_json::to_string(&v).unwrap().contains("s3cret"));
}

#[test]
fn the_setup_lists_every_missing_field_with_the_spec_texts() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    let SaveResult::Invalid { errors } =
        settings::save(&mut store, &cfg(), &secrets, &SetupForm::default(), today()).unwrap()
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
            "db_server",
            "db_name",
            "db_user",
            "db_password",
            "start_date"
        ]
    );
    assert_eq!(errors[0].message, "Informe o endereço do sistema.");
    assert_eq!(errors[7].message, "Escolha a data inicial.");
    let mut f = form();
    f.api_url = "http://api.exemplo.com.br".into();
    f.api_key = Some(" k1.s3cret ".into());
    f.scale_id = "123".into();
    f.start_date = "30/10/2026".into();
    f.db_server = "localhost,70000".into();
    f.time_zone = Some("Marte/Base".into());
    f.window_days = Some("91".into());
    let SaveResult::Invalid { errors } =
        settings::save(&mut store, &cfg(), &secrets, &f, today()).unwrap()
    else {
        panic!("expected invalid");
    };
    let got: Vec<(&str, &str)> = errors.iter().map(|e| (e.field, e.message)).collect();
    assert_eq!(
        got,
        [
            ("api_url", "O endereço deve começar com https://."),
            ("api_key", "Cole a chave inteira, como o sistema mostrou."),
            (
                "scale_id",
                "O identificador tem o formato 00000000-0000-0000-0000-000000000000."
            ),
            (
                "db_server",
                "Digite o servidor como localhost\\SQLEXPRESS ou servidor,1433."
            ),
            ("start_date", "A data não pode ser no futuro."),
            ("time_zone", "Fuso horário inválido."),
            ("window_days", "Digite de 1 a 90 dias."),
        ]
    );
    for (date, message) in [
        ("31/02/2026", "Digite uma data válida, como 01/10/2026."),
        ("31/12/1999", "Digite uma data válida."),
    ] {
        f = form();
        f.start_date = date.into();
        let SaveResult::Invalid { errors } =
            settings::save(&mut store, &cfg(), &secrets, &f, today()).unwrap()
        else {
            panic!("expected invalid");
        };
        assert_eq!(errors[0].message, message);
    }
    assert!(settings::load(&cfg()).unwrap().is_none());
    assert!(
        !secrets.has(SecretKey::ApiKey).unwrap(),
        "nothing saved when invalid"
    );
}

#[test]
fn the_server_field_takes_an_instance_or_a_port() {
    let p = settings::parse_server;
    assert_eq!(
        p("localhost\\SQLEXPRESS"),
        Some(("localhost".into(), Some("SQLEXPRESS".into()), None))
    );
    assert_eq!(
        p(" servidor,1433 "),
        Some(("servidor".into(), None, Some(1433)))
    );
    assert_eq!(
        p("srv\\BAL,1500"),
        Some(("srv".into(), Some("BAL".into()), Some(1500)))
    );
    for bad in ["", "a b", "x,abc", "x,0", "x\\", "\\inst", "a\\b\\c"] {
        assert_eq!(p(bad), None, "{bad}");
    }
    assert_eq!(
        settings::parse_date("2026-10-01"),
        settings::parse_date("01/10/2026")
    );
}

#[test]
fn saved_secrets_need_not_be_typed_again_and_windows_auth_drops_the_password() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    saved(&mut store, &secrets);
    let mut f = form();
    f.api_key = None;
    f.db_password = None;
    assert!(matches!(
        settings::save(&mut store, &cfg(), &secrets, &f, today()).unwrap(),
        SaveResult::Saved {
            first_run: false,
            ..
        }
    ));
    assert_eq!(
        secrets.get(SecretKey::ApiKey).unwrap().unwrap().expose(),
        "k1.s3cretvalue"
    );
    f.db_auth = Some(DbAuth::Windows);
    settings::save(&mut store, &cfg(), &secrets, &f, today()).unwrap();
    assert!(!secrets.has(SecretKey::SqlPassword).unwrap());
    assert_eq!(settings::load(&cfg()).unwrap().unwrap().source.user, None);
}

#[test]
fn the_start_date_is_read_only_after_the_first_run() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    saved(&mut store, &secrets);
    let following = ReadPosition::Following {
        cursor: SourceCursor::new("9"),
    };
    store.set_read_position(&following).unwrap();
    let mut f = form();
    f.start_date = "01/09/2026".into();
    settings::save(&mut store, &cfg(), &secrets, &f, today()).unwrap();
    assert_eq!(
        settings::load(&cfg()).unwrap().unwrap().start_date,
        NaiveDate::from_ymd_opt(2026, 10, 1).unwrap()
    );
    assert_eq!(store.read_position().unwrap(), following);
}

#[test]
fn changing_the_scale_or_the_database_asks_first_and_resets_the_local_state() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    saved(&mut store, &secrets);
    store
        .set_read_position(&ReadPosition::Following {
            cursor: SourceCursor::new("9"),
        })
        .unwrap();
    let mut f = form();
    f.db_name = "Outro".into();
    assert!(matches!(
        settings::save(&mut store, &cfg(), &secrets, &f, today()).unwrap(),
        SaveResult::NeedsConfirmation {
            confirm: Confirm::SourceChange,
            ..
        }
    ));
    assert_eq!(
        settings::load(&cfg()).unwrap().unwrap().source.database,
        "Pesagem"
    );
    f.confirmed_source_change = true;
    assert_eq!(
        settings::save(&mut store, &cfg(), &secrets, &f, today()).unwrap(),
        SaveResult::Saved {
            first_run: false,
            source_changed: true,
        }
    );
    assert_eq!(store.read_position().unwrap(), ReadPosition::NotStarted);
    let mut same = f.clone();
    same.db_server = " LOCALHOST\\sqlexpress ".into();
    same.confirmed_source_change = false;
    assert!(matches!(
        settings::save(&mut store, &cfg(), &secrets, &same, today()).unwrap(),
        SaveResult::Saved {
            source_changed: false,
            ..
        }
    ));
}

#[test]
fn changing_the_database_says_first_how_many_tickets_left_the_queue_unsent() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    saved(&mut store, &secrets);
    let mut f = form();
    f.db_name = "Outro".into();
    let asked = |store: &mut Store| match settings::save(store, &cfg(), &secrets, &f, today()) {
        Ok(SaveResult::NeedsConfirmation {
            confirm: Confirm::SourceChange,
            message,
            ..
        }) => message,
        Ok(SaveResult::Refused { message }) => format!("refused: {message}"),
        other => panic!("{other:?}"),
    };
    let wait = |store: &mut Store, id: &str| {
        let offer = Offer {
            brand: "bj",
            external_id: id,
            scale_code: id,
            second_weighing_at: now(),
            content: &serde_json::json!({}),
            fingerprint: &Fingerprint::from_hex("aa"),
            manual: false,
        };
        store.offer(&offer, now()).unwrap();
    };
    let much_later = now() + chrono::Duration::days(31);
    assert_eq!(asked(&mut store), "");

    wait(&mut store, "1");
    assert_eq!(
        asked(&mut store),
        format!("refused: {}", settings::QUEUE_NOT_EMPTY)
    );
    store.housekeeping(much_later).unwrap();
    assert_eq!(
        asked(&mut store),
        "1 ticket saiu da fila sem ser enviado e ainda está em Com erro. Se você continuar, ele some dessa lista. Para enviar antes, clique em Voltar e use Reenviar."
    );
    wait(&mut store, "2");
    store.housekeeping(much_later).unwrap();
    assert_eq!(
        asked(&mut store),
        "2 tickets saíram da fila sem ser enviados e ainda estão em Com erro. Se você continuar, eles somem dessa lista. Para enviar antes, clique em Voltar e use Reenviar em cada um."
    );

    f.confirmed_source_change = true;
    assert!(matches!(
        settings::save(&mut store, &cfg(), &secrets, &f, today()).unwrap(),
        SaveResult::Saved {
            source_changed: true,
            ..
        }
    ));
    assert_eq!(store.unsent().unwrap(), 0);
}

#[test]
fn saving_lifts_a_setup_pause_but_not_the_manual_one() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    saved(&mut store, &secrets);
    store
        .set_pause(Some(PauseCause::KeyRejected), Some(now()), 0)
        .unwrap();
    store.set_manual_pause(true).unwrap();
    settings::save(&mut store, &cfg(), &secrets, &form(), today()).unwrap();
    let state = store.sender_state().unwrap();
    assert_eq!(state.pause_cause, None);
    assert!(state.manual_pause);
}

#[test]
fn a_failed_save_leaves_the_secrets_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::under(dir.path());
    drop(Store::open(&paths.database).unwrap());
    let mut reader = Store::open_reader(&paths.database).unwrap();
    let secrets = MemorySecretStore::new();
    secrets
        .set(SecretKey::SqlPassword, &Secret::new("old-pw"))
        .unwrap();
    let error = settings::save(&mut reader, &cfg(), &secrets, &form(), today()).unwrap_err();
    assert_eq!(
        settings::save_failed_text(&error),
        "Não foi possível salvar as configurações: o banco local do aplicativo não respondeu. Tente de novo."
    );
    assert!(!secrets.has(SecretKey::ApiKey).unwrap());
    assert_eq!(
        secrets
            .get(SecretKey::SqlPassword)
            .unwrap()
            .unwrap()
            .expose(),
        "old-pw"
    );
    assert!(!cfg().exists());

    std::fs::create_dir_all(cfg()).unwrap();
    let mut store = Store::open_in_memory().unwrap();
    let mut f = form();
    f.confirmed_overwrite = true;
    let error = settings::save(&mut store, &cfg(), &secrets, &f, today()).unwrap_err();
    assert_eq!(
        settings::save_failed_text(&error),
        "Não foi possível salvar as configurações: a pasta de dados do aplicativo não aceitou a gravação. Tente de novo."
    );
    assert!(!secrets.has(SecretKey::ApiKey).unwrap());
}

#[test]
fn an_old_setup_moves_to_settings_json_and_an_unreadable_file_shows_what_it_can() {
    let store = Store::open_in_memory().unwrap();
    let mut seed = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    saved(&mut seed, &secrets);
    let raw = std::fs::read_to_string(cfg()).unwrap();
    std::fs::remove_file(cfg()).unwrap();
    store.set_setting(settings::SETUP_KEY, &raw).unwrap();
    assert!(settings::migrate_from_store(&cfg(), &store).unwrap());
    assert_eq!(store.setting(settings::SETUP_KEY).unwrap(), None);
    assert!(settings::load(&cfg()).unwrap().is_some());
    assert!(!settings::migrate_from_store(&cfg(), &store).unwrap());

    let broken = raw.replace("\"window_days\": 30", "\"window_days\": \"trinta\"");
    assert_ne!(broken, raw);
    std::fs::write(cfg(), &broken).unwrap();
    assert!(settings::load(&cfg()).is_err());
    let v = settings::view(&cfg(), &secrets, now()).unwrap();
    assert!(!v.configured);
    assert_eq!(v.api_url, "https://api.exemplo.com.br");
    assert_eq!(v.db_server, "localhost\\SQLEXPRESS");
    assert_eq!(v.start_date.as_deref(), Some("01/10/2026"));
    assert!(v.key_saved, "the credentials are untouched");

    let mut seed2 = Store::open_in_memory().unwrap();
    let mut f = form();
    f.confirmed_start = false;
    assert!(matches!(
        settings::save(&mut seed2, &cfg(), &secrets, &f, today()).unwrap(),
        SaveResult::NeedsConfirmation {
            confirm: Confirm::Overwrite,
            ..
        }
    ));
    assert_eq!(
        std::fs::read_to_string(cfg()).unwrap(),
        broken,
        "not overwritten without asking"
    );
    f.confirmed_overwrite = true;
    assert!(matches!(
        settings::save(&mut seed2, &cfg(), &secrets, &f, today()).unwrap(),
        SaveResult::NeedsConfirmation {
            confirm: Confirm::Start,
            ..
        }
    ));
    f.confirmed_start = true;
    assert!(matches!(
        settings::save(&mut seed2, &cfg(), &secrets, &f, today()).unwrap(),
        SaveResult::Saved {
            first_run: true,
            ..
        }
    ));
    assert!(settings::load(&cfg()).unwrap().is_some());
}

#[test]
fn logs_are_capped_oldest_first() {
    let dir = tempfile::tempdir().unwrap();
    for day in 1..=5 {
        std::fs::write(
            dir.path().join(format!("balanca.2026-10-0{day}.log")),
            vec![b'x'; 1000],
        )
        .unwrap();
    }
    std::fs::write(dir.path().join("other.txt"), vec![b'x'; 5000]).unwrap();
    assert_eq!(logging::enforce_cap(dir.path(), 2500).unwrap(), 3);
    let mut left: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(
        left,
        [
            "balanca.2026-10-04.log",
            "balanca.2026-10-05.log",
            "other.txt"
        ]
    );
}

#[test]
fn the_brand_registry_builds_the_bj_reader() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    saved(&mut store, &secrets);
    let mut s = settings::load(&cfg()).unwrap().unwrap();
    let source = sources::source_for(&s, Some(Secret::new("pw")), now()).unwrap();
    assert_eq!(source.brand(), "bj");
    assert_eq!(
        sources::source_for(&s, None, now()).err().as_deref(),
        Some("A senha do banco não está salva.")
    );
    s.brand = "toledo".into();
    assert!(sources::source_for(&s, None, now()).is_err());
    let mut f = form();
    f.brand = "toledo".into();
    assert!(matches!(
        settings::save(&mut store, &cfg(), &secrets, &f, today()).unwrap(),
        SaveResult::Invalid { .. }
    ));
}

fn status(overall: Overall, counts: Counts) -> Status {
    Status {
        overall,
        counts,
        last_sent: None,
        last_read_at: None,
        backlog: None,
        clock_wrong: false,
        manual_pause: false,
        pause_cause: None,
        paused_until: None,
        low_disk: false,
        recreated_at: None,
        expiring: None,
        closing_overdue: 0,
        errors: vec![],
        cancelled: vec![],
    }
}

fn c(pending: u64, failed: u64) -> Counts {
    Counts {
        pending,
        failed,
        ..Counts::default()
    }
}

#[test]
fn tray_states_from_the_most_urgent() {
    let zone = chrono_tz::America::Sao_Paulo;
    let run = |s: &Status| tray::state(&Health::Running(s));
    assert_eq!(
        tray::state(&Health::NotConfigured),
        TrayState::NotConfigured
    );
    assert_eq!(tray::state(&Health::StartFailed("x")), TrayState::Stopped);
    assert_eq!(
        run(&status(Overall::AllClear, c(0, 0))),
        TrayState::AllClear
    );
    assert_eq!(run(&status(Overall::Working, c(3, 0))), TrayState::Sending);
    assert_eq!(
        run(&status(Overall::Working, c(3, 1))),
        TrayState::Attention
    );
    assert_eq!(
        run(&status(Overall::Offline, c(3, 0))),
        TrayState::Attention
    );
    let mut paused = status(Overall::Offline, c(3, 0));
    paused.manual_pause = true;
    assert_eq!(run(&paused), TrayState::Paused);
    let mut stopped = paused.clone();
    stopped.pause_cause = Some(PauseCause::KeyRejected);
    assert_eq!(run(&stopped), TrayState::Stopped);
    assert_eq!(
        tray::tooltip(&Health::Running(&stopped), zone),
        "Balança: envio parado — chave de integração recusada\nAguardando: 3 · Com erro: 0"
    );
    assert_eq!(
        tray::tooltip(&Health::Running(&status(Overall::Working, c(3, 1))), zone),
        "Balança: 1 ticket com erro\nAguardando: 3 · Com erro: 1"
    );
    let mut held = status(
        Overall::Working,
        Counts {
            pending: 3,
            held: 2,
            ..Counts::default()
        },
    );
    assert_eq!(
        run(&held),
        TrayState::Attention,
        "a held ticket beats sending"
    );
    assert_eq!(
        tray::tooltip(&Health::Running(&held), zone),
        "Balança: 2 tickets retidos\nAguardando: 3 · Com erro: 0"
    );
    held.counts.held = 1;
    assert_eq!(
        tray::tooltip(&Health::Running(&held), zone),
        "Balança: 1 ticket retido\nAguardando: 3 · Com erro: 0"
    );
    held.counts.held = 2;
    let sending = status(Overall::Working, c(1, 0));
    assert_eq!(
        tray::tooltip(&Health::Running(&sending), zone),
        "Balança: enviando 1 ticket\nAguardando: 1 · Com erro: 0"
    );
    held.counts.failed = 1;
    assert_eq!(
        tray::tooltip(&Health::Running(&held), zone),
        "Balança: 1 ticket com erro\nAguardando: 3 · Com erro: 1",
        "an error wins over held"
    );
    held.counts.failed = 0;
    held.overall = Overall::Offline;
    assert_eq!(
        tray::tooltip(&Health::Running(&held), zone),
        "Balança: sem conexão com o sistema\nAguardando: 3 · Com erro: 0"
    );
    let mut clear = status(Overall::AllClear, c(0, 0));
    clear.last_sent = Some(scale_core::store::LastSent {
        external_id: "9".into(),
        scale_code: Some("48213".into()),
        sent_at: Utc.with_ymd_and_hms(2026, 10, 29, 17, 5, 0).unwrap(),
    });
    assert_eq!(
        tray::tooltip(&Health::Running(&clear), zone),
        "Balança: tudo em dia · último ticket às 14:05\nAguardando: 0 · Com erro: 0"
    );
    assert_eq!(
        tray::stop_notice(&Health::Running(&stopped)).unwrap().1,
        "Balança: envio parado. Chave de integração recusada. Abra o aplicativo para ver o que fazer."
    );
    assert!(tray::stop_notice(&Health::Running(&clear)).is_none());
    assert_eq!(tray::header(TrayState::AllClear), "Balança — Em dia");
    assert!(tray::quit_text(0).ends_with("fechado."));
    assert!(tray::quit_text(4).contains("Há 4 tickets na fila. Eles ficam guardados e saem"));
    assert!(tray::quit_text(1).contains("Há 1 ticket na fila. Ele fica guardado e sai"));
}

#[test]
fn every_tray_state_has_its_own_icon() {
    let icons: Vec<Vec<u8>> = TrayState::ALL.iter().map(|s| icon::rgba(*s)).collect();
    for (i, a) in icons.iter().enumerate() {
        assert_eq!(a.len(), (icon::SIZE * icon::SIZE * 4) as usize);
        let corner = ((23 * icon::SIZE + 23) * 4 + 3) as usize;
        assert_eq!(a[corner], 255, "the badge is opaque");
        for b in &icons[i + 1..] {
            assert_ne!(a, b);
        }
    }
}

#[test]
fn the_diagnostic_carries_no_secret() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    saved(&mut store, &secrets);
    store
        .log_activity(&Activity {
            at: Utc::now(),
            kind: "sent".into(),
            external_id: Some("1".into()),
            scale_code: Some("C1".into()),
            message: "Ticket C1 enviado.".into(),
        })
        .unwrap();
    let text = diagnostics::report(&store, &cfg(), &secrets, "0.1.0", Utc::now()).unwrap();
    assert!(text.contains("Ticket C1 enviado."));
    assert!(text.contains("Excluídos na balança: com alerta 0"));
    assert!(text.contains("Log de alterações: -"));
    assert!(text.contains("linhas no futuro 0"));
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
    use scale_core::answer::ApiAnswer;
    use scale_core::api::{ScaleInfo, TransportError};
    use scale_shell::checks;
    let db = |r: Result<(), SourceError>| checks::database(&r, "srv\\BAL", "Pesagem");
    assert_eq!(db(Ok(())).message, "Conectou ao banco da balança.");
    let down = db(Err(SourceError::Unavailable(
        "tcp 10.0.0.5:1433 user=sa".into(),
    )));
    assert!(!down.ok && !down.message.contains("10.0.0.5") && !down.message.contains("sa"));
    assert_eq!(
        down.message,
        "Não foi possível conectar ao banco da balança: não encontramos o servidor srv\\BAL."
    );
    assert_eq!(
        db(Err(SourceError::Config(
            "o banco recusou o usuário ou a senha".into()
        )))
        .message,
        "Não foi possível conectar ao banco da balança: usuário ou senha recusados."
    );
    assert_eq!(
        db(Err(SourceError::Query(
            "Cannot open database \"Pesagem\" requested by the login. (4060)".into()
        )))
        .message,
        "Não foi possível conectar ao banco da balança: o banco Pesagem não existe nesse servidor."
    );
    let grant = db(Err(SourceError::Query(
        "The SELECT permission was denied on the object 'DescontoGraoTickets', database 'Pesagem', schema 'dbo'. (229)".into(),
    )));
    assert_eq!(
        grant.message,
        "Não foi possível conectar ao banco da balança: o usuário não consegue ler a tabela DescontoGraoTickets."
    );
    assert_eq!(
        grant.todo.as_deref(),
        Some("Peça a quem cuida do banco para liberar leitura (SELECT) a este usuário.")
    );
    assert_eq!(
        db(Err(SourceError::Query(
            "The SELECT permission was denied on the column 'Placa' of the object 'Tickets', database 'Pesagem', schema 'dbo'. (230)".into()
        )))
        .message,
        "Não foi possível conectar ao banco da balança: o usuário não consegue ler a coluna Placa."
    );
    let missing = db(Err(SourceError::Query(
        "Invalid column name 'PesoLiquido'. (207)".into(),
    )));
    assert_eq!(
        missing.message,
        "Não foi possível conectar ao banco da balança: a coluna PesoLiquido não existe nesse banco."
    );
    assert_eq!(
        missing.todo.as_deref(),
        Some("Confira se este é o banco do programa da balança.")
    );
    assert_eq!(
        db(Err(SourceError::QueryTimeout)).message,
        "Não foi possível conectar ao banco da balança: a consulta demorou demais para responder."
    );
    assert_eq!(
        db(Err(SourceError::Unavailable(
            "tempo esgotado ao conectar ao banco".into()
        )))
        .message,
        "Não foi possível conectar ao banco da balança: sem resposta em 10 segundos."
    );
    let info = |status| {
        Ok(ScaleInfo {
            answer: ApiAnswer::status(status),
            name: Some("Balança da matriz".into()),
        })
    };
    let ok = checks::system(&info(200));
    assert!(ok.ok && ok.todo.is_none());
    assert_eq!(ok.scale_name.as_deref(), Some("Balança da matriz"));
    let refused = checks::system(&info(401));
    assert_eq!(refused.message, "A chave de integração não foi aceita.");
    assert_eq!(
        refused.todo.as_deref(),
        Some("Peça uma chave nova ao dono da empresa e use Trocar.")
    );
    assert_eq!(
        checks::system(&info(403)).message,
        "A chave de integração não tem a permissão Balanças: Ver."
    );
    assert_eq!(
        checks::system(&info(403)).todo.as_deref(),
        Some(
            "Peça ao dono da empresa que marque Balanças: Ver na chave de integração e teste de novo."
        )
    );
    assert_eq!(
        checks::system(&info(404)).message,
        "Esta balança não existe na empresa da chave."
    );
    assert_eq!(
        checks::system(&Err(TransportError::Connect("x".into()))).message,
        "Não foi possível conectar ao sistema: o endereço não respondeu."
    );
    assert_eq!(
        checks::system(&Err(TransportError::Timeout)).message,
        "Não houve resposta em 10 segundos."
    );
    let mut other = ApiAnswer::status(500);
    other.message = Some("Erro interno.".into());
    let other = checks::system(&Ok(ScaleInfo {
        answer: other,
        name: None,
    }));
    assert_eq!(other.message, "Erro interno.");
    assert_eq!(other.todo.as_deref(), Some("Tente de novo em instantes."));
}

#[test]
fn status_view_card_and_texts() {
    use scale_core::engine::Backlog;
    use scale_core::store::LastSent;
    use scale_shell::view::{self, CardAction, Variant};
    let zone = chrono_tz::America::Sao_Paulo;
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
    let v = view::status(&s, true, None, None, zone, now());
    assert_eq!(v.card.title, "Funcionando");
    assert_eq!(v.card.sentence, "Enviando 1.310 tickets…");
    assert_eq!(v.card.variant, Variant::Info);
    assert_eq!(v.card.action, Some(CardAction::Pause));
    assert_eq!(
        v.backlog.as_deref(),
        Some("Enviando os tickets desde 01/10/2026: 120 de 1.430")
    );
    assert_eq!(v.last_sent, "Último ticket enviado: 48213 · 29/10 14:05");
    assert_eq!(v.last_read, "Ainda não leu o banco.");
    assert_eq!(v.tray, TrayState::Sending);

    let clear = status(Overall::AllClear, c(0, 0));
    let v = view::status(&clear, true, None, None, zone, now());
    assert_eq!(
        (v.card.variant, v.card.sentence.as_str()),
        (Variant::Success, "Tudo em dia.")
    );
    assert_eq!(v.last_sent, "Nenhum ticket enviado ainda.");

    let v = view::status(&clear, false, None, None, zone, now());
    assert_eq!(v.card.title, "Não configurado");
    assert_eq!(v.card.action, Some(CardAction::OpenSettings));

    let v = view::status(
        &clear,
        true,
        Some("A senha do banco não está salva."),
        None,
        zone,
        now(),
    );
    assert_eq!(v.card.title, "Envio parado: configuração inválida");
    assert_eq!(v.card.sentence, "A senha do banco não está salva.");
    assert!(v.card.alert);

    let mut down = status(
        Overall::SourceDown(scale_core::texts::SOURCE_UNAVAILABLE.into()),
        c(2, 0),
    );
    let v = view::status(&down, true, None, None, zone, now());
    assert_eq!(v.card.title, "Sem conexão com o banco da balança");
    assert_eq!(v.card.action, Some(CardAction::TryNow));
    assert_eq!(
        tray::tooltip(&Health::Running(&down), zone).lines().next(),
        Some("Balança: sem conexão com o banco da balança")
    );
    let log = status(
        Overall::SourceDown(scale_core::texts::CHANGE_LOG_FAILED.into()),
        c(2, 0),
    );
    let v = view::status(&log, true, None, None, zone, now());
    assert_eq!(v.card.title, "Erro ao ler o banco da balança");
    assert_eq!(v.card.sentence, scale_core::texts::CHANGE_LOG_FAILED);
    assert_eq!(
        tray::tooltip(&Health::Running(&log), zone).lines().next(),
        Some("Balança: erro ao ler o banco da balança")
    );
    for error in [
        SourceError::Query("The SELECT permission was denied on the column 'Placa' of the object 'Tickets', database 'Pesagem', schema 'dbo'. (230)".into()),
        SourceError::QueryTimeout,
    ] {
        let text = scale_core::texts::source_error(&error);
        let read = status(Overall::SourceDown(text.clone()), c(2, 0));
        let v = view::status(&read, true, None, None, zone, now());
        assert_eq!(
            (v.card.variant, v.card.title.as_str(), v.card.sentence.as_str()),
            (Variant::Warning, "Erro ao ler o banco da balança", text.as_str())
        );
        assert_eq!(v.card.action, Some(CardAction::TryNow));
        assert_eq!(
            tray::tooltip(&Health::Running(&read), zone).lines().next(),
            Some("Balança: erro ao ler o banco da balança")
        );
    }
    let mut forbidden = status(
        Overall::Paused(scale_core::texts::pause(PauseCause::KeyForbidden).into()),
        c(2, 0),
    );
    forbidden.pause_cause = Some(PauseCause::KeyForbidden);
    let v = view::status(&forbidden, true, None, None, zone, now());
    assert_eq!(
        (
            v.card.variant,
            v.card.title.as_str(),
            v.card.sentence.as_str()
        ),
        (
            Variant::Destructive,
            "Envio parado: a chave de integração não tem permissão",
            "Peça ao dono da empresa uma chave com Balanças: Ver e Tickets: Criar, troque em Configurações e o envio volta sozinho."
        )
    );
    assert_eq!(v.card.action, Some(CardAction::OpenSettings));
    assert_eq!(
        scale_core::texts::pause(PauseCause::KeyForbidden),
        "A chave de integração não tem as permissões necessárias (Balanças: Ver e Tickets: Criar). Confira em Configurações."
    );
    down.manual_pause = true;
    let v = view::status(&down, true, None, None, zone, now());
    assert_eq!(v.card.title, "Pausado por você");
    assert_eq!(v.card.action, Some(CardAction::Resume));
    assert!(v.paused);

    let mut limited = status(Overall::Working, c(2, 0));
    limited.pause_cause = Some(PauseCause::RateLimited);
    limited.paused_until = Some(now() + chrono::Duration::seconds(90));
    let v = view::status(&limited, true, None, None, zone, now());
    assert_eq!(
        v.card.sentence,
        "O sistema pediu para esperar. O envio volta sozinho em 2 minutos."
    );
    assert_eq!(v.card.variant, Variant::Warning);

    let mut gone = status(Overall::Paused("x".into()), c(2, 0));
    gone.pause_cause = Some(PauseCause::ScaleNotFound);
    let v = view::status(&gone, true, None, None, zone, now());
    assert_eq!(
        v.card.title,
        "Envio parado: a balança não existe ou foi removida no sistema"
    );
    assert!(v.notice.is_some());

    let v = view::status(
        &clear,
        true,
        None,
        Some("store_sqlite_diskfull"),
        zone,
        now(),
    );
    assert_eq!(v.tray, TrayState::Stopped);
    assert!(v.card.sentence.ends_with("Código: store_sqlite_diskfull."));

    let mut low = status(Overall::Working, c(2, 0));
    low.low_disk = true;
    low.recreated_at = Some(Utc.with_ymd_and_hms(2026, 10, 29, 12, 0, 0).unwrap());
    low.expiring = Some((1, Utc.with_ymd_and_hms(2026, 11, 20, 12, 0, 0).unwrap()));
    let v = view::status(&low, true, None, None, zone, now());
    assert_eq!(v.card.title, "Pouco espaço em disco");
    assert_eq!(v.tray, TrayState::Attention);
    assert_eq!(
        v.recreated.as_deref(),
        Some("Base local recriada em 29/10/2026 09:00.")
    );
    assert_eq!(
        v.expiring.as_deref(),
        Some(
            "1 ticket espera há mais de 20 dias. Se não for enviado até 20/11/2026, ele sai da fila e precisa de Reenviar."
        )
    );
    low.expiring = Some((2, Utc.with_ymd_and_hms(2026, 11, 20, 12, 0, 0).unwrap()));
    assert_eq!(
        view::status(&low, true, None, None, zone, now())
            .expiring
            .as_deref(),
        Some(
            "2 tickets esperam há mais de 20 dias. O mais antigo sai da fila em 20/11/2026 se não for enviado; depois disso, use Reenviar."
        )
    );
    assert_eq!(
        tray::tooltip(&Health::Running(&low), zone),
        "Balança: pouco espaço em disco\nAguardando: 2 · Com erro: 0"
    );

    let mut wrong = status(Overall::Offline, c(2, 0));
    wrong.pause_cause = Some(PauseCause::ServerError);
    let v = view::status(&wrong, true, None, None, zone, now());
    assert_eq!(v.card.action, Some(CardAction::OpenSettings));
}

#[test]
fn list_rows_carry_the_dates_the_next_try_and_the_copy_text() {
    use scale_core::engine::{ListPage, ListRow};
    let zone = chrono_tz::America::Sao_Paulo;
    let row = ListRow {
        external_id: "7".into(),
        scale_code: "1488".into(),
        second_weighing_at: Some(Utc.with_ymd_and_hms(2026, 10, 14, 17, 30, 0).unwrap()),
        sent_at: None,
        text: Some("Ticket 1488: já está lançado no estoque.".into()),
        hint: None,
        blocked: true,
        next_try_at: Some(Utc.with_ymd_and_hms(2026, 10, 29, 16, 0, 0).unwrap()),
        corrected: false,
        cancelled: false,
        can_resend: true,
    };
    let sent = ListRow {
        external_id: "8".into(),
        scale_code: "1520".into(),
        sent_at: Some(Utc.with_ymd_and_hms(2026, 10, 14, 17, 31, 0).unwrap()),
        text: None,
        blocked: false,
        next_try_at: None,
        corrected: true,
        ..row.clone()
    };
    let page = ListPage {
        rows: vec![row, sent],
        total: 3,
    };
    let v = scale_shell::view::list(&page, 0, zone);
    assert!(v.more);
    assert_eq!(v.rows[0].title, "Ticket 1488");
    assert_eq!(
        v.rows[0].detail.as_deref(),
        Some("pesado em 14/10/2026 14:30")
    );
    assert_eq!(
        v.rows[0].next_try.as_deref(),
        Some("Nova tentativa automática às 13:00.")
    );
    assert_eq!(
        v.rows[0].copy.as_deref(),
        Some("Ticket 1488: já está lançado no estoque.")
    );
    assert_eq!(v.rows[1].detail.as_deref(), Some("enviado às 14/10 14:31"));
    assert!(v.rows[1].corrected && v.rows[1].copy.is_none());
    assert!(!scale_shell::view::list(&page, 1, zone).more);

    let held = ListRow {
        hint: Some("Corrija o ticket na balança.".into()),
        blocked: false,
        can_resend: false,
        ..page.rows[0].clone()
    };
    let page = ListPage {
        rows: vec![held],
        total: 1,
    };
    let v = scale_shell::view::list(&page, 0, zone);
    assert!(!v.rows[0].can_resend);
    assert_eq!(
        v.rows[0].hint.as_deref(),
        Some("Corrija o ticket na balança.")
    );
    assert_eq!(
        v.rows[0].copy.as_deref(),
        Some("Ticket 1488: já está lançado no estoque. Corrija o ticket na balança.")
    );
}

#[test]
fn the_screens_read_through_a_read_only_connection() {
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::under(dir.path());
    let mut writer = Store::open(&paths.database).unwrap();
    let secrets = MemorySecretStore::new();
    saved(&mut writer, &secrets);
    let reader = Store::open_reader(&paths.database).unwrap();
    assert!(settings::load(&cfg()).unwrap().is_some());
    let s = scale_core::engine::status_of(&reader, Utc::now()).unwrap();
    assert_eq!(s.overall, Overall::AllClear);
    assert!(
        scale_core::engine::list_of(&reader, scale_core::store::ListKind::Errors, 0, 20).is_ok()
    );
    assert!(
        reader.set_setting("x", "y").is_err(),
        "the reader cannot write"
    );
}

#[test]
fn a_typed_secret_is_never_printed_or_serialized() {
    let f: SetupForm =
        serde_json::from_str(r#"{"api_key":"k1.s3cretvalue","db_password":"pw-very-secret"}"#)
            .unwrap();
    assert_eq!(settings::typed_key(&f), Some("k1.s3cretvalue"));
    let debug = format!("{f:?}");
    assert!(!debug.contains("s3cret") && !debug.contains("pw-very"));
}

#[test]
fn credentials_in_the_address_are_refused_and_never_copied() {
    let mut f = form();
    f.api_url = "https://user:pw@api.exemplo.com.br".into();
    let errors = settings::parse_for_test(&f, today(), true, true).unwrap_err();
    assert_eq!(
        errors[0].message,
        "O endereço não pode ter usuário ou senha."
    );
    assert_eq!(
        diagnostics::redact_url("https://user:pw@api.exemplo.com.br/x"),
        "https://***@api.exemplo.com.br/x"
    );
    assert_eq!(
        diagnostics::redact_url("https://a.b/c@d"),
        "https://a.b/c@d"
    );
}

#[test]
fn dependencies_log_at_warn_only() {
    assert!(logging::LOG_FILTER.starts_with("warn,"));
    assert!(!logging::LOG_FILTER.contains("tiberius"));
}

#[test]
fn removal_status_shows_the_clock_in_minutes_and_the_report_notices() {
    use scale_core::engine::RemovalStatus;
    use scale_core::store::PresenceCounts;
    use scale_core::texts;
    use scale_shell::view;
    let zone = chrono_tz::America::Sao_Paulo;
    let mut s = status(Overall::AllClear, c(0, 0));
    s.clock_wrong = true;
    let v = view::status(&s, true, None, None, zone, now());
    assert_eq!(v.clock_wrong.as_deref(), Some(texts::CLOCK_WRONG));
    let removal = RemovalStatus {
        counts: PresenceCounts {
            removed: 2,
            closed: 1,
            ..PresenceCounts::default()
        },
        clock_warning: texts::clock_skew(-7 * 60),
        notices: vec![texts::PRESENCE_ROUTE_MISSING],
    };
    let v = view::with_removal(v, &removal);
    assert_eq!(
        v.clock_wrong.as_deref(),
        Some(
            "O relógio deste computador está 7 minutos atrasado em relação ao sistema. Acerte a data e a hora do Windows."
        )
    );
    assert_eq!(
        v.removal_notices,
        vec![texts::PRESENCE_ROUTE_MISSING.to_string()]
    );
    let json = serde_json::to_value(&v).unwrap();
    assert!(json["removal_notices"].is_array());
    assert!(
        json["counters"].get("removed_in_system").is_none(),
        "AC-55: not on the screen"
    );
}

#[test]
fn a_tolerance_saved_by_an_older_version_is_ignored() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    saved(&mut store, &secrets);
    let before = settings::load(&cfg()).unwrap().unwrap();
    let raw = std::fs::read_to_string(cfg()).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert!(value.get("final_weight_tolerance_kg").is_none());
    value["final_weight_tolerance_kg"] = serde_json::json!("50");
    std::fs::write(cfg(), value.to_string()).unwrap();
    assert_eq!(settings::load(&cfg()).unwrap().unwrap(), before);
}

#[test]
fn the_exact_final_weight_starts_once_and_never_moves() {
    let mut store = Store::open_in_memory().unwrap();
    let secrets = MemorySecretStore::new();
    saved(&mut store, &secrets);
    let since = |store: &Store, at| {
        let saved = settings::load(&cfg()).unwrap().unwrap();
        settings::exact_weight_since(store, &cfg(), &saved, at).unwrap()
    };
    let later = now() + chrono::Duration::days(3);
    assert_eq!(since(&store, now()), now());
    assert_eq!(since(&store, later), now());

    let mut recreated = Store::open_in_memory().unwrap();
    assert_eq!(since(&recreated, later), now());
    assert_eq!(
        settings::save(&mut recreated, &cfg(), &secrets, &form(), today()).unwrap(),
        SaveResult::Saved {
            first_run: false,
            source_changed: false
        }
    );
    let kept = settings::load(&cfg()).unwrap().unwrap();
    assert_eq!(kept.exact_weight_since, Some(now()));

    let without = settings::Settings {
        exact_weight_since: None,
        ..kept
    };
    settings::write(&cfg(), &without).unwrap();
    assert_eq!(since(&recreated, later), now());
    let again = settings::load(&cfg()).unwrap().unwrap();
    assert_eq!(again.exact_weight_since, Some(now()));
}

#[test]
fn held_tickets_and_late_closings_show_on_the_status_screen() {
    use scale_shell::view;
    let zone = chrono_tz::America::Sao_Paulo;
    let mut s = status(
        Overall::Working,
        Counts {
            held: 2,
            ..Counts::default()
        },
    );
    let v = view::status(&s, true, None, None, zone, now());
    assert_eq!(v.counters.held, 2);
    assert_eq!(v.counters.with_error, 0, "held tickets are not errors");
    assert_eq!(v.tray, TrayState::Attention);
    assert_eq!(
        (v.card.variant, v.card.sentence.as_str()),
        (
            view::Variant::Warning,
            "2 tickets retidos. Veja a lista abaixo."
        )
    );
    assert_eq!(v.closing_overdue, None);
    s.closing_overdue = 1;
    let v = view::status(&s, true, None, None, zone, now());
    assert_eq!(
        v.closing_overdue.as_deref(),
        Some(
            "1 ticket de entrada espera o peso final da balança há mais de 24 horas. Confira se ele foi encerrado no programa da balança."
        )
    );
    s.closing_overdue = 1200;
    let v = view::status(&s, true, None, None, zone, now());
    assert!(
        v.closing_overdue
            .unwrap()
            .starts_with("1.200 tickets de entrada esperam")
    );
}
