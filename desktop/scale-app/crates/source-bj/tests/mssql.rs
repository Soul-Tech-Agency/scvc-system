use chrono::{TimeZone, Utc};
use scale_core::{
    ReadNote, ScaleSource, SkipReason, SourceCursor, SourceError, SourceRead, TicketProblem,
};
use scale_secrets::Secret;
use scale_source_bj::{BjConfig, BjSource, Connection, SqlAuth};
use tiberius::{AuthMethod, Client, Config};
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

const SCHEMA: &str = include_str!("../../../tests/fixtures/bj/schema.sql");
const SEED: &str = include_str!("../../../tests/fixtures/bj/seed.sql");
const LOGIN: &str = include_str!("../sql/create-readonly-login.sql");
const READER: &str = "scvc_leitura";
const READER_PASSWORD: &str = "Reader#Pass123";

struct Env {
    host: String,
    port: u16,
    user: String,
    password: String,
}

fn env() -> Option<Env> {
    let host = std::env::var("SCALE_TEST_MSSQL_HOST").ok()?;
    Some(Env {
        host,
        port: std::env::var("SCALE_TEST_MSSQL_PORT").ok()?.parse().ok()?,
        user: std::env::var("SCALE_TEST_MSSQL_USER").ok()?,
        password: std::env::var("SCALE_TEST_MSSQL_PASSWORD").ok()?,
    })
}

async fn admin(env: &Env) -> Client<Compat<TcpStream>> {
    let mut config = Config::new();
    config.host(&env.host);
    config.port(env.port);
    config.authentication(AuthMethod::sql_server(&env.user, &env.password));
    config.trust_cert();
    let tcp = TcpStream::connect(config.get_addr()).await.unwrap();
    tcp.set_nodelay(true).unwrap();
    Client::connect(config, tcp.compat_write()).await.unwrap()
}

async fn run_script(client: &mut Client<Compat<TcpStream>>, script: &str) {
    let mut batch = String::new();
    let flush = |batch: &mut String| {
        let sql = std::mem::take(batch);
        (!sql.trim().is_empty()).then_some(sql)
    };
    let mut batches = Vec::new();
    for line in script.lines() {
        if line.trim().eq_ignore_ascii_case("GO") {
            batches.extend(flush(&mut batch));
        } else {
            batch.push_str(line);
            batch.push('\n');
        }
    }
    batches.extend(flush(&mut batch));
    for sql in batches {
        client
            .simple_query(sql)
            .await
            .unwrap()
            .into_results()
            .await
            .unwrap();
    }
}

fn login_script() -> String {
    LOGIN
        .lines()
        .filter(|l| !l.starts_with(":on error"))
        .collect::<Vec<_>>()
        .join("\n")
        .replace("$(DB_NAME)", "bj")
        .replace("$(READER_LOGIN)", READER)
        .replace("$(READER_PASSWORD)", READER_PASSWORD)
}

fn source(env: &Env) -> BjSource {
    BjSource::new(BjConfig::new(Connection {
        host: env.host.clone(),
        port: Some(env.port),
        instance: None,
        database: "bj".to_owned(),
        auth: SqlAuth::Sql {
            user: READER.to_owned(),
            password: Secret::new(READER_PASSWORD),
        },
        trust_server_certificate: true,
    }))
}

fn ids(items: &[SourceRead]) -> Vec<&str> {
    items.iter().map(SourceRead::external_id).collect()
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
    run_script(
        &mut sa,
        "IF DB_ID(N'bj') IS NOT NULL BEGIN ALTER DATABASE bj SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE bj; END",
    )
    .await;
    run_script(&mut sa, SCHEMA).await;
    run_script(&mut sa, SEED).await;
    run_script(&mut sa, &login_script()).await;

    let bj = source(&env);
    assert_eq!(bj.brand(), "bj");
    bj.check().await.unwrap();

    let all = bj.read_window(local(1), 200, None).await.unwrap();
    assert_eq!(ids(&all.items), ["1", "2", "4", "6", "7", "8", "9", "10"]);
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
                    discount_id: "3".to_owned()
                }]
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
    assert_eq!(pages, 3);
    assert_eq!(paged, ["1", "2", "4", "6", "7", "8", "9", "10"]);

    let recent = bj.read_window(local(15), 200, None).await.unwrap();
    assert_eq!(ids(&recent.items), ["4", "6", "7", "8", "9", "10"]);

    assert_eq!(
        bj.start_cursor(local(15)).await.unwrap(),
        SourceCursor::new("2")
    );

    let from_zero = bj
        .read_since(&SourceCursor::new("0"), &[], 200)
        .await
        .unwrap();
    assert_eq!(
        ids(&from_zero.items),
        ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]
    );
    assert_eq!(from_zero.next_cursor, SourceCursor::new("10"));
    assert!(matches!(&from_zero.items[2], SourceRead::Open { .. }));
    assert!(matches!(&from_zero.items[4], SourceRead::Open { .. }));

    let limited = bj
        .read_since(&SourceCursor::new("0"), &[], 2)
        .await
        .unwrap();
    assert_eq!(ids(&limited.items), ["1", "2"]);
    assert_eq!(limited.next_cursor, SourceCursor::new("2"));

    let with_open = bj
        .read_since(
            &SourceCursor::new("5"),
            &["3".to_owned(), "x".to_owned()],
            200,
        )
        .await
        .unwrap();
    assert_eq!(ids(&with_open.items), ["3", "6", "7", "8", "9", "10"]);
    assert_eq!(with_open.next_cursor, SourceCursor::new("10"));

    let none = bj
        .read_since(&SourceCursor::new("10"), &[], 200)
        .await
        .unwrap();
    assert!(none.items.is_empty());
    assert_eq!(none.next_cursor, SourceCursor::new("10"));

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

    let wrong = BjSource::new(BjConfig::new(Connection {
        host: env.host.clone(),
        port: Some(env.port),
        instance: None,
        database: "bj".to_owned(),
        auth: SqlAuth::Sql {
            user: READER.to_owned(),
            password: Secret::new("wrong"),
        },
        trust_server_certificate: true,
    }));
    assert!(matches!(wrong.check().await, Err(SourceError::Config(_))));

    let mut reader_config = Config::new();
    reader_config.host(&env.host);
    reader_config.port(env.port);
    reader_config.database("bj");
    reader_config.authentication(AuthMethod::sql_server(READER, READER_PASSWORD));
    reader_config.trust_cert();
    let tcp = TcpStream::connect(reader_config.get_addr()).await.unwrap();
    let mut reader = Client::connect(reader_config, tcp.compat_write())
        .await
        .unwrap();
    assert!(
        reader
            .simple_query("UPDATE dbo.Tickets SET Codigo = N'x' WHERE Id = 1")
            .await
            .is_err()
    );
    assert!(
        reader
            .simple_query("DELETE FROM dbo.DescontoGraoTickets")
            .await
            .is_err()
    );

    run_script(&mut sa, "USE bj; UPDATE dbo.DescontoGraoTickets SET Porcentagem = 19 WHERE TicketId = 1 AND Porcentagem = 18").await;
    match bj.read_one("1").await.unwrap() {
        Some(SourceRead::Finished { ticket, .. }) => {
            assert_eq!(ticket.discounts[0].weight_kg.to_string(), "6080");
        }
        other => panic!("{other:?}"),
    }

    run_script(
        &mut sa,
        "USE bj; BEGIN TRAN; UPDATE dbo.Tickets SET PlacaCavalo = N'ZZZ9Z99' WHERE Id = 1",
    )
    .await;
    let started = std::time::Instant::now();
    let locked = bj.read_window(local(1), 200, None).await;
    assert_eq!(locked.unwrap_err(), SourceError::LockTimeout);
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
    run_script(&mut sa, "ROLLBACK").await;
    assert!(bj.read_window(local(1), 200, None).await.is_ok());
}
