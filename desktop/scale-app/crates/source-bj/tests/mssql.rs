use chrono::{TimeZone, Utc};
use scale_core::{
    ChangeKind, PartnerType, ReadNote, ScaleSource, SkipReason, SourceCursor, SourceError,
    SourceRead, TicketProblem,
};
use scale_secrets::Secret;
use scale_source_bj::{BjConfig, BjSource, Connection, SqlAuth, is_loopback};
use tiberius::{AuthMethod, Client, Config};
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

const SCHEMA: &str = include_str!("../../../tests/fixtures/bj/schema.sql");
const SEED: &str = include_str!("../../../tests/fixtures/bj/seed.sql");
const LOGIN: &str = include_str!("../sql/create-readonly-login.sql");
const GRANTS: &str = include_str!("../sql/readonly-grants.sql");
const DB: &str = "scale_test_bj";
const MARKER: &str = "scale_test_marker";
const READER: &str = "scale_test_bj_reader";
const READER_PASSWORD: &str = "Reader#Pass123";

type Admin = Client<Compat<TcpStream>>;

struct Env {
    host: String,
    port: u16,
    user: String,
    password: String,
}

fn env() -> Option<Env> {
    let host = std::env::var("SCALE_TEST_MSSQL_HOST").ok()?;
    let env = Env {
        host,
        port: std::env::var("SCALE_TEST_MSSQL_PORT").ok()?.parse().ok()?,
        user: std::env::var("SCALE_TEST_MSSQL_USER").ok()?,
        password: std::env::var("SCALE_TEST_MSSQL_PASSWORD").ok()?,
    };
    let remote_ok = std::env::var("SCALE_TEST_MSSQL_ALLOW_REMOTE").is_ok_and(|v| v == "1");
    assert!(
        is_loopback(&env.host) || remote_ok,
        "refusing to run against a non-loopback host; set SCALE_TEST_MSSQL_ALLOW_REMOTE=1 to allow it"
    );
    Some(env)
}

async fn admin(env: &Env) -> Admin {
    let mut config = Config::new();
    config.host(&env.host);
    config.port(env.port);
    config.authentication(AuthMethod::sql_server(&env.user, &env.password));
    config.trust_cert();
    let tcp = TcpStream::connect(config.get_addr()).await.unwrap();
    tcp.set_nodelay(true).unwrap();
    Client::connect(config, tcp.compat_write()).await.unwrap()
}

async fn run_script(client: &mut Admin, script: &str) {
    let mut batches = Vec::new();
    let mut batch = String::new();
    for line in script.lines() {
        if line.trim().eq_ignore_ascii_case("GO") {
            batches.push(std::mem::take(&mut batch));
        } else {
            batch.push_str(line);
            batch.push('\n');
        }
    }
    batches.push(batch);
    for sql in batches.into_iter().filter(|b| !b.trim().is_empty()) {
        client
            .simple_query(sql)
            .await
            .unwrap()
            .into_results()
            .await
            .unwrap();
    }
}

async fn scalar(client: &mut Admin, sql: &str) -> Option<i32> {
    client
        .simple_query(sql)
        .await
        .unwrap()
        .into_first_result()
        .await
        .unwrap()
        .first()
        .and_then(|r| {
            r.try_get::<i32, _>(0)
                .ok()
                .flatten()
                .or_else(|| r.try_get::<i16, _>(0).ok().flatten().map(i32::from))
        })
}

fn fixture(script: &str) -> String {
    script.replace("$(DB_NAME)", DB)
}

fn login_script() -> String {
    LOGIN
        .lines()
        .filter(|l| !l.starts_with(":on error"))
        .map(|l| {
            if l.starts_with(":r ") {
                GRANTS.to_owned()
            } else {
                l.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .replace("$(DB_NAME)", DB)
        .replace("$(READER_LOGIN)", READER)
        .replace("$(READER_PASSWORD)", READER_PASSWORD)
}

async fn create_fresh(sa: &mut Admin) {
    if scalar(sa, &format!("SELECT DB_ID(N'{DB}')"))
        .await
        .is_some()
    {
        let marked = scalar(
            sa,
            &format!(
                "SELECT COUNT(*) FROM [{DB}].sys.extended_properties WHERE class = 0 AND name = N'{MARKER}'"
            ),
        )
        .await;
        assert_eq!(
            marked,
            Some(1),
            "database {DB} exists and was not created by this test: refusing to drop it"
        );
        drop_test_objects(sa).await;
    }
    run_script(sa, &fixture(SCHEMA)).await;
    run_script(
        sa,
        &format!("USE [{DB}]; EXEC sys.sp_addextendedproperty @name = N'{MARKER}', @value = N'1';"),
    )
    .await;
    run_script(sa, &fixture(SEED)).await;
    run_script(sa, &login_script()).await;
}

async fn drop_test_objects(sa: &mut Admin) {
    run_script(
        sa,
        &format!(
            "USE master; IF DB_ID(N'{DB}') IS NOT NULL BEGIN ALTER DATABASE [{DB}] SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE [{DB}]; END;
IF EXISTS (SELECT 1 FROM sys.server_principals WHERE name = N'{READER}') DROP LOGIN [{READER}];"
        ),
    )
    .await;
}

fn connection(env: &Env, password: &str) -> Connection {
    Connection {
        host: env.host.clone(),
        port: Some(env.port),
        instance: None,
        database: DB.to_owned(),
        auth: SqlAuth::Sql {
            user: READER.to_owned(),
            password: Secret::new(password),
        },
        trust_server_certificate: true,
    }
}

fn server_code(error: &tiberius::error::Error) -> Option<u32> {
    match error {
        tiberius::error::Error::Server(token) => Some(token.code()),
        _ => None,
    }
}

fn marks(page: &scale_core::ChangePage) -> Vec<(String, ChangeKind)> {
    page.marks
        .iter()
        .map(|m| (m.external_id.clone(), m.kind.clone()))
        .collect()
}

fn updated(id: &str) -> (String, ChangeKind) {
    (id.to_owned(), ChangeKind::Updated)
}

fn deleted(id: &str) -> (String, ChangeKind) {
    (id.to_owned(), ChangeKind::Deleted)
}

fn other(id: &str, value: &str) -> (String, ChangeKind) {
    (id.to_owned(), ChangeKind::Other(value.to_owned()))
}

fn ids(items: &[SourceRead]) -> Vec<&str> {
    items.iter().map(SourceRead::external_id).collect()
}

/// The driver and the carrier of a finished ticket: role, code and name.
fn transport(read: &SourceRead) -> Vec<(PartnerType, &str, Option<&str>)> {
    let SourceRead::Finished { ticket, .. } = read else {
        panic!("{read:?}");
    };
    ticket
        .participants
        .iter()
        .filter(|p| matches!(p.partner_type, PartnerType::Driver | PartnerType::Carrier))
        .map(|p| (p.partner_type, p.external_id.as_str(), p.name.as_deref()))
        .collect()
}

fn local(day: u32) -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, day, 3, 0, 0).unwrap()
}

#[tokio::test]
async fn bj_adapter_against_sql_server() {
    let Some(env) = env() else {
        eprintln!("SCALE_TEST_MSSQL_* not set: skipping the SQL Server test");
        return;
    };
    let mut sa = admin(&env).await;
    create_fresh(&mut sa).await;

    let bj = BjSource::new(BjConfig::new(connection(&env, READER_PASSWORD)));
    assert_eq!(bj.brand(), "bj");
    bj.check().await.unwrap();
    assert_eq!(bj.transport_allowed().await.unwrap(), Some(true));

    let all = bj.read_window(local(1), 200, None).await.unwrap();
    let driver = (PartnerType::Driver, "13", Some("José"));
    let carrier = (PartnerType::Carrier, "14", Some("Transportadora Exemplo"));
    assert_eq!(transport(&all.items[0]), [driver, carrier]);
    assert_eq!(transport(&all.items[1]), [driver]);
    assert_eq!(
        ids(&all.items),
        [
            "1", "2", "4", "6", "7", "8", "9", "10", "11", "12", "14", "15", "16", "17", "18",
            "19", "20", "21"
        ]
    );
    assert_eq!(all.next_after, None);
    match &all.items[0] {
        SourceRead::Finished { ticket, notes } => {
            assert!(notes.is_empty());
            assert_eq!(
                ticket.second_weighing_at.to_rfc3339(),
                "2026-10-13T14:35:00-03:00"
            );
            assert_eq!(
                ticket.participants[0].name.as_deref(),
                Some("Produtor Teste A")
            );
            assert_eq!(ticket.trailer_plates, ["CAR1A11", "CAR2B22"]);
            assert_eq!(
                ticket.product.as_ref().unwrap().name.as_deref(),
                Some("Soja")
            );
            assert_eq!(ticket.discounts.len(), 2);
            assert_eq!(ticket.discounts[0].weight_kg.to_string(), "5760");
            assert_eq!(ticket.discounts[1].weight_kg.to_string(), "320");
        }
        other => panic!("{other:?}"),
    }
    match &all.items[1] {
        SourceRead::Finished { ticket, .. } => {
            assert_eq!(
                ticket.first_weighing_at.to_rfc3339(),
                "2026-10-14T08:10:00-03:00"
            );
            assert!(ticket.discounts.is_empty());
            assert!(ticket.trailer_plates.is_empty());
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        &all.items[2],
        SourceRead::Skipped { reason: SkipReason::ExcludedProduct { product_id }, .. } if product_id == "2"
    ));
    match &all.items[3] {
        SourceRead::Finished { ticket, .. } => {
            assert!(ticket.product.is_none() && ticket.participants.is_empty());
            assert!(ticket.tractor_plate.is_none());
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        &all.items[4],
        SourceRead::Invalid {
            problem: TicketProblem::NetMismatch { .. },
            ..
        }
    ));
    assert!(matches!(
        &all.items[5],
        SourceRead::Invalid {
            problem: TicketProblem::UnknownDirection { .. },
            ..
        }
    ));
    match &all.items[6] {
        SourceRead::Finished { ticket, .. } => {
            assert_eq!(ticket.participants[1].external_id, "99");
            assert_eq!(ticket.participants[1].name, None);
            assert_eq!(ticket.discounts[0].weight_kg.to_string(), "4133.23");
            assert_eq!(ticket.discounts[1].weight_kg.to_string(), "240.87");
        }
        other => panic!("{other:?}"),
    }
    match &all.items[7] {
        SourceRead::Finished { ticket, notes } => {
            assert_eq!(ticket.discounts.len(), 1);
            assert_eq!(
                notes,
                &[ReadNote::DiscountNotSent {
                    discount_id: "9".to_owned(),
                    percentage: rust_decimal::Decimal::from(2),
                }]
            );
        }
        other => panic!("{other:?}"),
    }
    match &all.items[8] {
        SourceRead::Finished { ticket, notes } => {
            assert_eq!(ticket.product.as_ref().unwrap().external_id, "3");
            assert_eq!(
                notes,
                &[ReadNote::ProductIgnored {
                    product_id: "2".to_owned()
                }]
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        &all.items[9],
        SourceRead::Invalid { problem: TicketProblem::Other { message }, .. } if message == "tem mais de um produto"
    ));
    for index in [10, 11] {
        assert!(matches!(
            &all.items[index],
            SourceRead::Skipped {
                reason: SkipReason::UnsupportedTicketType { .. },
                ..
            }
        ));
    }
    assert!(matches!(
        &all.items[12],
        SourceRead::Held {
            problem: TicketProblem::FinalWeightMismatch { system_kg, scale_kg },
            ..
        } if system_kg.to_string() == "20000" && scale_kg.to_string() == "19990"
    ));
    assert!(matches!(
        &all.items[13],
        SourceRead::Held {
            problem: TicketProblem::FinalWeightNegative { scale_kg },
            ..
        } if scale_kg.to_string() == "-20000"
    ));
    // outbound: the final total is not compared
    assert!(matches!(&all.items[14], SourceRead::Finished { .. }));
    assert!(matches!(
        &all.items[16],
        SourceRead::Skipped { reason: SkipReason::UnsupportedTicketType { ticket_type }, .. } if ticket_type == "3"
    ));
    // type 4 without Codigo nor net: finished for the window (ISNULL predicate), skipped
    assert!(matches!(
        &all.items[17],
        SourceRead::Skipped { scale_code: None, reason: SkipReason::UnsupportedTicketType { ticket_type }, .. } if ticket_type == "4"
    ));
    match &all.items[15] {
        SourceRead::Finished { ticket, .. } => {
            let kg: Vec<String> = ticket
                .discounts
                .iter()
                .map(|d| d.weight_kg.to_string())
                .collect();
            assert_eq!(kg, ["4000", "800", "400", "200", "100"]);
            let names: Vec<_> = ticket
                .discounts
                .iter()
                .filter_map(|d| d.name.as_deref())
                .collect();
            assert_eq!(
                names,
                ["Umidade", "Impureza", "Ardido", "Quebrado", "Avariado"]
            );
        }
        other => panic!("{other:?}"),
    }

    let mut paged = Vec::new();
    let mut after: Option<String> = None;
    let mut pages = 0;
    loop {
        let page = bj.read_window(local(1), 3, after.as_deref()).await.unwrap();
        pages += 1;
        paged.extend(ids(&page.items).into_iter().map(str::to_owned));
        after = page.next_after;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(pages, 6);
    assert_eq!(
        paged,
        [
            "1", "2", "4", "6", "7", "8", "9", "10", "11", "12", "14", "15", "16", "17", "18",
            "19", "20", "21"
        ]
    );

    let recent = bj.read_window(local(15), 200, None).await.unwrap();
    assert_eq!(
        ids(&recent.items),
        [
            "4", "6", "7", "8", "9", "10", "11", "12", "14", "15", "16", "17", "18", "19", "20",
            "21"
        ]
    );
    let future = bj.read_window(local(30), 200, None).await.unwrap();
    assert!(future.items.is_empty() && future.next_after.is_none());

    assert_eq!(bj.count_window(local(1)).await.unwrap(), Some(18));
    assert_eq!(bj.count_window(local(15)).await.unwrap(), Some(16));
    assert_eq!(bj.count_window(local(30)).await.unwrap(), Some(0));

    assert_eq!(
        bj.start_cursor(local(15)).await.unwrap(),
        SourceCursor::new("0")
    );
    assert_eq!(
        bj.start_cursor(local(18)).await.unwrap(),
        SourceCursor::new("8")
    );
    assert_eq!(
        bj.start_cursor(local(30)).await.unwrap(),
        SourceCursor::new("21")
    );

    let from_zero = bj
        .read_since(&SourceCursor::new("0"), &[], 200)
        .await
        .unwrap();
    assert_eq!(from_zero.items.len(), 21);
    assert!(matches!(
        &from_zero.items[20],
        SourceRead::Skipped {
            scale_code: None,
            reason: SkipReason::UnsupportedTicketType { .. },
            ..
        }
    ));
    assert_eq!(from_zero.next_cursor, SourceCursor::new("21"));
    for index in [2, 4, 12] {
        assert!(matches!(&from_zero.items[index], SourceRead::Open { .. }));
    }

    let limited = bj
        .read_since(&SourceCursor::new("0"), &[], 2)
        .await
        .unwrap();
    assert_eq!(ids(&limited.items), ["1", "2"]);
    assert_eq!(limited.next_cursor, SourceCursor::new("2"));

    let beyond = bj
        .read_since(&SourceCursor::new("0"), &["12".to_owned()], 2)
        .await
        .unwrap();
    assert_eq!(ids(&beyond.items), ["1", "2", "12"]);
    assert_eq!(beyond.next_cursor, SourceCursor::new("2"));

    let with_open = bj
        .read_since(
            &SourceCursor::new("5"),
            &["3".to_owned(), "x".to_owned(), "999".to_owned()],
            200,
        )
        .await
        .unwrap();
    assert_eq!(
        ids(&with_open.items),
        [
            "3", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19",
            "20", "21"
        ]
    );
    assert_eq!(with_open.next_cursor, SourceCursor::new("21"));

    let none = bj
        .read_since(&SourceCursor::new("21"), &[], 200)
        .await
        .unwrap();
    assert!(none.items.is_empty());
    assert_eq!(none.next_cursor, SourceCursor::new("21"));

    assert!(matches!(
        bj.read_one("1").await.unwrap(),
        Some(SourceRead::Finished { .. })
    ));
    assert!(matches!(
        bj.read_one("3").await.unwrap(),
        Some(SourceRead::Open { .. })
    ));
    assert!(bj.read_one("999").await.unwrap().is_none());
    assert!(bj.read_one("abc").await.unwrap().is_none());

    // the change feed
    let page = bj.read_changes(None, local(1), 200).await.unwrap().unwrap();
    assert!(!page.more);
    let got = marks(&page);
    assert_eq!(got.len(), 11);
    // order by time then id; the two operations of id 12 share a key and may come in either order
    assert_eq!(
        got[..5],
        [
            updated("1"),
            deleted("77"),
            deleted("2"),
            other("9", "ALTERA\u{C7}\u{C3}O"),
            other("10", "ATUALIZA\u{C7}\u{C3}O "),
        ]
    );
    assert_eq!(got[5], updated("11"));
    assert!(got[6..9].contains(&updated("12")) && got[6..9].contains(&deleted("12")));
    assert_eq!(got[9..], [updated("13"), other("14", "")]);
    assert_eq!(
        page.marks[0].at.to_rfc3339(),
        "2026-10-14T08:35:00.003-03:00"
    );
    assert_eq!(
        page.marks[5].at.to_rfc3339(),
        "2026-10-17T12:00:00.007-03:00"
    );

    // a delete whose ticket is gone, and a delete row whose ticket is still there (the core decides)
    assert!(bj.read_one("77").await.unwrap().is_none());
    assert!(bj.read_one("2").await.unwrap().is_some());

    // paging, with page boundaries inside the time shared by ids 11, 12 and 13, and inside the pair of id 12
    for limit in [2u32, 3, 4, 5, 6, 7, 9] {
        let mut cursor = None;
        let mut seen = Vec::new();
        let mut oversize = 0;
        for _ in 0..20 {
            let p = bj
                .read_changes(cursor.as_ref(), local(1), limit)
                .await
                .unwrap()
                .unwrap();
            // a page is at most `limit` marks, except a series of rows with one key (the three rows
            // of id 12), which is emitted whole by design and then holds only that key
            if p.marks.len() > limit as usize {
                oversize += 1;
                assert!(
                    p.marks
                        .iter()
                        .all(|m| m.external_id == p.marks[0].external_id && m.at == p.marks[0].at),
                    "limit {limit}: {:?}",
                    marks(&p)
                );
            }
            seen.extend(marks(&p));
            cursor = Some(p.next.clone());
            if !p.more {
                break;
            }
        }
        assert_eq!(seen.len(), 11, "limit {limit}: {seen:?}");
        // the three rows of id 12 arrive once each, two updates and a delete
        assert_eq!(
            seen.iter().filter(|m| **m == updated("12")).count(),
            2,
            "limit {limit}"
        );
        assert_eq!(
            seen.iter().filter(|m| **m == deleted("12")).count(),
            1,
            "limit {limit}"
        );
        // a page of 2 cannot hold the series of 3: that page is the oversize one
        assert_eq!(oversize, usize::from(limit == 2), "limit {limit}");
        for expected in [updated("11"), updated("12"), deleted("12"), updated("13")] {
            assert!(seen.contains(&expected), "limit {limit}: {expected:?}");
        }
    }

    // the cursor rests at the last position; the next call re-reads 10 minutes before it and no more
    let again = bj
        .read_changes(Some(&page.next), local(1), 200)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(marks(&again), [other("14", "")]);
    assert_eq!(again.next, page.next);
    assert!(!again.more);
    // a page of one row cannot tell "more rows" from "the rest of the key": refused
    assert!(matches!(
        bj.read_changes(None, local(1), 1).await,
        Err(SourceError::Config(_))
    ));
    // a start date later than the first rows
    let later = bj
        .read_changes(None, local(16), 200)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(later.marks.len(), 8);
    let none = bj
        .read_changes(None, local(30), 200)
        .await
        .unwrap()
        .unwrap();
    assert!(none.marks.is_empty() && !none.more);

    let wrong = BjSource::new(BjConfig::new(connection(&env, "wrong")));
    assert!(matches!(wrong.check().await, Err(SourceError::Config(_))));

    let mut reader_config = Config::new();
    reader_config.host(&env.host);
    reader_config.port(env.port);
    reader_config.database(DB);
    reader_config.authentication(AuthMethod::sql_server(READER, READER_PASSWORD));
    reader_config.trust_cert();
    let tcp = TcpStream::connect(reader_config.get_addr()).await.unwrap();
    let mut reader = Client::connect(reader_config, tcp.compat_write())
        .await
        .unwrap();
    for refused in [
        "UPDATE dbo.Tickets SET Codigo = 1 WHERE Id = 1",
        "DELETE FROM dbo.DescontoGraoTickets",
        "SELECT Observacoes FROM dbo.Tickets",
        "SELECT Indice FROM dbo.DescontoGraoTickets",
        "SELECT * FROM dbo.Tickets",
    ] {
        let attempt = reader.simple_query(refused).await;
        let denied = match attempt {
            Err(_) => true,
            Ok(stream) => stream.into_results().await.is_err(),
        };
        assert!(denied, "{refused}");
    }
    // the change log: only Id, Operacao and DataAlteracao are readable; anything else is permission error 230
    for refused in [
        "SELECT Observacoes FROM dbo.TicketsLog",
        "SELECT Codigo FROM dbo.TicketsLog",
        "SELECT SINCRONIZADO FROM dbo.TicketsLog",
        "SELECT * FROM dbo.TicketsLog",
        "SELECT Id, Observacoes FROM dbo.TicketsLog",
    ] {
        let code = match reader.simple_query(refused).await {
            Err(error) => server_code(&error),
            Ok(stream) => stream
                .into_results()
                .await
                .err()
                .and_then(|e| server_code(&e)),
        };
        assert_eq!(code, Some(230), "{refused}");
    }
    // writes: SQL Server answers 229 (no INSERT/DELETE permission on the object) or 230 (on the column)
    for refused in [
        "INSERT dbo.TicketsLog (Id, DataAlteracao) VALUES (1, GETDATE())",
        "DELETE FROM dbo.TicketsLog",
    ] {
        let code = match reader.simple_query(refused).await {
            Err(error) => server_code(&error),
            Ok(stream) => stream
                .into_results()
                .await
                .err()
                .and_then(|e| server_code(&e)),
        };
        assert!(matches!(code, Some(229 | 230)), "{refused}: {code:?}");
    }
    let granted = reader
        .simple_query("SELECT Id, Operacao, DataAlteracao FROM dbo.TicketsLog")
        .await
        .unwrap()
        .into_results()
        .await
        .unwrap();
    assert_eq!(granted[0].len(), 11);

    let baseline = bj
        .read_changes(None, local(1), 200)
        .await
        .unwrap()
        .unwrap()
        .marks
        .len();
    let exclusion = "0x4500580043004C0055005300C3004F00";
    let update = "0x41005400550041004C0049005A004100C700C3004F00";
    run_script(
        &mut sa,
        &format!(
            "USE [{DB}]; INSERT dbo.TicketsLog (Id, Operacao, DataAlteracao) VALUES \
             (NULL, CONVERT(nvarchar(50), {exclusion}), '2026-10-17 12:55:00'), \
             (15, CONVERT(nvarchar(50), {update}), '2099-01-01 00:00:00')"
        ),
    )
    .await;
    let beyond_now = chrono::Utc::now().naive_utc() + chrono::Duration::days(1);
    let rested = |cursor: &SourceCursor| {
        let time = cursor.as_str().split('|').nth(1).unwrap();
        chrono::NaiveDateTime::parse_from_str(time, "%Y-%m-%dT%H:%M:%S%.f").unwrap()
    };
    // a NULL Id makes no mark and no error; a row dated in the future is delivered, counted, and never parks the cursor
    let with_gaps = bj.read_changes(None, local(1), 200).await.unwrap().unwrap();
    assert!(!with_gaps.more);
    assert_eq!(with_gaps.marks.len(), baseline + 1);
    assert!(with_gaps.marks.iter().all(|m| m.external_id != "0"));
    assert!(marks(&with_gaps).contains(&updated("15")));
    assert_eq!(with_gaps.future_rows, 1);
    assert!(with_gaps.next.as_str().starts_with("r|"));
    assert!(rested(&with_gaps.next) < beyond_now);
    // a cursor that is already in the future (an old clock fault) is brought back to the clock
    let parked = SourceCursor::new("r|2099-01-01T00:00:00.000000000|15");
    let from_future = bj
        .read_changes(Some(&parked), local(1), 200)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(marks(&from_future), [updated("15")]);
    assert_eq!(from_future.future_rows, 1);
    assert!(rested(&from_future.next) < beyond_now);

    // a whole page of NULL-Id rows (3 rows, limit 2) is passed over: the feed ends, nothing fails
    run_script(
        &mut sa,
        &format!(
            "USE [{DB}]; INSERT dbo.TicketsLog (Id, Operacao, DataAlteracao) VALUES \
             (NULL, CONVERT(nvarchar(50), {exclusion}), '2026-10-20 06:00:00'), \
             (NULL, CONVERT(nvarchar(50), {update}), '2026-10-20 06:00:00'), \
             (NULL, CONVERT(nvarchar(50), {exclusion}), '2026-10-20 06:00:00')"
        ),
    )
    .await;
    let lowest = i64::MIN;
    let mut cursor = SourceCursor::new(format!(
        "c|2026-10-20T00:00:00.000000000|{lowest}|2026-10-20T00:00:00.000000000|{lowest}"
    ));
    let mut calls = 0;
    loop {
        calls += 1;
        assert!(calls <= 5, "the NULL-Id page must not stall the feed");
        let page = bj
            .read_changes(Some(&cursor), local(1), 2)
            .await
            .unwrap()
            .unwrap();
        assert!(page.marks.iter().all(|m| m.external_id != "0"));
        cursor = page.next;
        if !page.more {
            break;
        }
    }

    // a series above LOG_SERIES_CAP fails the call (a cut series would drop its deletes)
    run_script(
        &mut sa,
        &format!(
            "USE [{DB}]; INSERT dbo.TicketsLog (Id, Operacao, DataAlteracao) \
             SELECT TOP (1001) 16, CONVERT(nvarchar(50), {update}), '2026-10-21 06:00:00' \
             FROM sys.objects a CROSS JOIN sys.objects b"
        ),
    )
    .await;
    let series_cursor = SourceCursor::new(format!(
        "c|2026-10-21T00:00:00.000000000|{lowest}|2026-10-21T00:00:00.000000000|{lowest}"
    ));
    assert!(matches!(
        bj.read_changes(Some(&series_cursor), local(1), 2).await,
        Err(SourceError::Query(_))
    ));
    run_script(
        &mut sa,
        &format!(
            "USE [{DB}]; DELETE dbo.TicketsLog WHERE DataAlteracao >= '2026-10-20' AND DataAlteracao < '2026-10-22'"
        ),
    )
    .await;

    run_script(
        &mut sa,
        &format!("USE [{DB}]; UPDATE dbo.DescontoGraoTickets SET Porcentagem = 19 WHERE TicketId = 1 AND Porcentagem = 18; UPDATE dbo.Tickets SET PesoFinalTotal = 25600 WHERE Id = 1"),
    )
    .await;
    match bj.read_one("1").await.unwrap() {
        Some(SourceRead::Finished { ticket, .. }) => {
            assert_eq!(ticket.discounts[0].weight_kg.to_string(), "6080");
        }
        other => panic!("{other:?}"),
    }

    run_script(
        &mut sa,
        &format!(
            "USE [{DB}]; BEGIN TRAN; UPDATE dbo.Tickets SET PlacaCavalo = N'ZZZ9Z99' WHERE Id = 1"
        ),
    )
    .await;
    let started = std::time::Instant::now();
    let locked = bj.read_window(local(1), 200, None).await;
    assert_eq!(locked.unwrap_err(), SourceError::LockTimeout);
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
    run_script(&mut sa, "ROLLBACK").await;
    assert!(bj.read_window(local(1), 200, None).await.is_ok());

    run_script(
        &mut sa,
        &format!(
            "USE [{DB}]; REVOKE SELECT ON OBJECT::dbo.Tickets (MotoristaId, TransportadoraId) FROM [{READER}]"
        ),
    )
    .await;
    let old_login = BjSource::new(BjConfig::new(connection(&env, READER_PASSWORD)));
    let page = old_login.read_window(local(1), 200, None).await.unwrap();
    assert_eq!(
        page.items.len(),
        18,
        "a login without the two columns reads every ticket"
    );
    assert!(transport(&page.items[0]).is_empty());
    assert!(transport(&old_login.read_one("1").await.unwrap().unwrap()).is_empty());
    let from_zero = old_login
        .read_since(&SourceCursor::new("0"), &[], 200)
        .await
        .unwrap();
    assert_eq!(from_zero.items.len(), 21);
    assert_eq!(old_login.transport_allowed().await.unwrap(), Some(false));

    let refused = bj.read_window(local(1), 200, None).await.unwrap_err();
    assert!(matches!(refused, SourceError::Query(_)), "{refused:?}");
    let page = bj.read_window(local(1), 200, None).await.unwrap();
    assert_eq!(
        page.items.len(),
        18,
        "a permission taken away while the app runs stops one read, not all"
    );
    assert!(transport(&page.items[0]).is_empty());
    assert_eq!(bj.transport_allowed().await.unwrap(), Some(false));

    drop(reader);
    drop_test_objects(&mut sa).await;
}
