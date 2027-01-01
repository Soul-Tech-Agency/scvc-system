use std::collections::BTreeSet;

use scale_source_bj::schema::{TICKETS, TRANSPORT_COLUMNS, read_columns};

const GRANTS: &str = include_str!("../sql/readonly-grants.sql");
const SQL_LOGIN: &str = include_str!("../sql/create-readonly-login.sql");
const WINDOWS_LOGIN: &str = include_str!("../sql/create-readonly-login-windows.sql");

fn granted() -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    for line in GRANTS
        .lines()
        .filter(|l| l.starts_with("GRANT SELECT ON OBJECT::"))
    {
        let rest = line.trim_start_matches("GRANT SELECT ON OBJECT::");
        let (table, rest) = rest.split_once(" (").unwrap();
        let (columns, _) = rest.split_once(')').unwrap();
        for column in columns.split(',') {
            out.insert((table.to_owned(), column.trim().to_owned()));
        }
    }
    out
}

#[test]
fn grants_match_exactly_the_columns_the_adapter_reads() {
    let mut expected: BTreeSet<(String, String)> = read_columns()
        .into_iter()
        .flat_map(|(table, columns)| {
            columns
                .into_iter()
                .map(move |c| (table.to_owned(), c.to_owned()))
        })
        .collect();
    expected.extend(TRANSPORT_COLUMNS.map(|c| (TICKETS.to_owned(), c.to_owned())));
    assert_eq!(granted(), expected);
}

#[test]
fn the_change_log_grant_is_exactly_its_three_columns() {
    let log: BTreeSet<String> = granted()
        .into_iter()
        .filter(|(table, _)| table == "dbo.TicketsLog")
        .map(|(_, column)| column)
        .collect();
    assert_eq!(
        log,
        ["Id", "Operacao", "DataAlteracao"]
            .map(str::to_owned)
            .into()
    );
    // no whole-table or whole-schema grant that would reach Observacoes and the other snapshot columns
    assert!(!GRANTS.contains("ON dbo.TicketsLog") && !GRANTS.contains("ON SCHEMA"));
    for forbidden in [
        "Observacoes",
        "Codigo",
        "SINCRONIZADO",
        "PesoManual",
        "Hashtag",
    ] {
        let log_line = GRANTS
            .lines()
            .find(|l| l.contains("dbo.TicketsLog"))
            .unwrap();
        assert!(!log_line.contains(forbidden), "{forbidden}");
    }
}

#[test]
fn grants_are_select_only() {
    for line in GRANTS
        .lines()
        .filter(|l| l.trim_start().starts_with("GRANT"))
    {
        assert!(line.starts_with("GRANT SELECT ON OBJECT::"), "{line}");
    }
    assert!(!GRANTS.contains("db_owner") && !GRANTS.contains("ALTER ROLE"));
}

#[test]
fn login_scripts_follow_the_password_rules() {
    assert!(SQL_LOGIN.contains("CHECK_POLICY = ON"));
    assert!(SQL_LOGIN.contains("CHECK_EXPIRATION = OFF"));
    assert!(!SQL_LOGIN.contains("-P ") && !SQL_LOGIN.contains("READER_PASSWORD=\""));
    assert!(SQL_LOGIN.contains(":r readonly-grants.sql"));
    assert!(WINDOWS_LOGIN.contains("FROM WINDOWS"));
    assert!(!WINDOWS_LOGIN.contains("PASSWORD"));
    assert!(WINDOWS_LOGIN.contains(":r readonly-grants.sql"));
}
