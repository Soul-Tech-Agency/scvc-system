use crate::schema::*;

pub const SESSION_SETUP: &str = "SET LOCK_TIMEOUT 2000; SET DEADLOCK_PRIORITY LOW; SET TRANSACTION ISOLATION LEVEL READ COMMITTED;";

const OPTIONS: &str = "OPTION (MAXDOP 1)";

fn ticket_columns(transport: bool) -> String {
    read_columns()
        .into_iter()
        .find(|(table, _)| *table == TICKETS)
        .map(|(_, mut columns)| {
            if transport {
                columns.extend(TRANSPORT_COLUMNS);
            }
            columns.join(", ")
        })
        .unwrap_or_default()
}

fn finished_predicate() -> String {
    format!(
        "(ISNULL({TICKET_TYPE}, -1) IN ({skipped}) OR (ISNULL({TICKET_GROSS}, 0) > 0 AND ISNULL({TICKET_TARE}, 0) > 0 AND ISNULL({TICKET_NET}, 0) > 0 AND {TICKET_CODE} IS NOT NULL AND (ISNULL({TICKET_TYPE}, -1) <> {TYPE_INBOUND} OR {TICKET_FINAL_TOTAL} IS NOT NULL)))",
        skipped = SKIPPED_TYPES.map(|t| t.to_string()).join(", ")
    )
}

const MISSING_TIME: &str = "CAST('17530101' AS datetime2)";

const SORT_KEY: &str = "k.SortKey";

fn sort_key_apply() -> String {
    format!(
        "CROSS APPLY (SELECT {sec} AS RawKey, ISNULL({sec}, {MISSING_TIME}) AS SortKey) k",
        sec = second_weighing_at()
    )
}

fn in_window(param: &str) -> String {
    format!("({SORT_KEY} >= CAST({param} AS datetime2) OR k.RawKey IS NULL)")
}

fn second_weighing_at() -> String {
    format!(
        "CASE {TICKET_TYPE} WHEN {TYPE_INBOUND} THEN {TICKET_TARE_AT} ELSE {TICKET_GROSS_AT} END"
    )
}

pub fn placeholders(first: usize, count: usize) -> String {
    (first..first + count)
        .map(|n| format!("@P{n}"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn tickets_after(transport: bool) -> String {
    format!(
        "SELECT TOP (@P1) {} FROM {TICKETS} WHERE {TICKET_ID} > @P2 ORDER BY {TICKET_ID} {OPTIONS}",
        ticket_columns(transport)
    )
}

pub fn tickets_by_ids(count: usize, transport: bool) -> String {
    format!(
        "SELECT {} FROM {TICKETS} WHERE {TICKET_ID} IN ({}) ORDER BY {TICKET_ID} {OPTIONS}",
        ticket_columns(transport),
        placeholders(1, count)
    )
}

pub fn lowest_id_since() -> String {
    format!(
        "SELECT MIN({TICKET_ID}) AS Lowest FROM {TICKETS} WHERE COALESCE({TICKET_GROSS_AT}, {TICKET_TARE_AT}) >= DATEADD(day, -{OPEN_LOOKBACK_DAYS}, CAST(@P1 AS datetime2)) OR {sec} >= CAST(@P1 AS datetime2) {OPTIONS}",
        sec = second_weighing_at()
    )
}

pub fn window_first_page(transport: bool) -> String {
    format!(
        "SELECT TOP (@P1) {}, {key} AS SecondAt FROM {TICKETS} {apply} WHERE {TICKET_ID} >= @P2 AND {} AND {} ORDER BY {key}, {TICKET_ID} {OPTIONS}",
        ticket_columns(transport),
        finished_predicate(),
        in_window("@P3"),
        key = SORT_KEY,
        apply = sort_key_apply()
    )
}

pub fn window_next_page(transport: bool) -> String {
    format!(
        "SELECT TOP (@P1) {}, {key} AS SecondAt FROM {TICKETS} {apply} WHERE {TICKET_ID} >= @P2 AND {} AND {} AND ({key} > CAST(@P4 AS datetime2) OR ({key} = CAST(@P4 AS datetime2) AND {TICKET_ID} > @P5)) ORDER BY {key}, {TICKET_ID} {OPTIONS}",
        ticket_columns(transport),
        finished_predicate(),
        in_window("@P3"),
        key = SORT_KEY,
        apply = sort_key_apply()
    )
}

pub fn count_window() -> String {
    format!(
        "SELECT COUNT_BIG(*) AS Total FROM {TICKETS} {apply} WHERE {TICKET_ID} >= @P1 AND {} AND {} {OPTIONS}",
        finished_predicate(),
        in_window("@P2"),
        apply = sort_key_apply()
    )
}

pub fn highest_id() -> String {
    format!("SELECT MAX({TICKET_ID}) AS Highest FROM {TICKETS} {OPTIONS}")
}

pub fn products(count: usize) -> String {
    let in_list = placeholders(1, count);
    match PRODUCT_NAMES {
        Some(names) => format!(
            "SELECT l.{PRODUCT_LINK_TICKET} AS TicketId, l.{PRODUCT_LINK_PRODUCT} AS ProductId, n.{} AS ProductName FROM {PRODUCT_LINK} l LEFT JOIN {} n ON n.{} = l.{PRODUCT_LINK_PRODUCT} WHERE l.{PRODUCT_LINK_TICKET} IN ({in_list}) ORDER BY l.{PRODUCT_LINK_TICKET}, l.{PRODUCT_LINK_PRODUCT} {OPTIONS}",
            names.name, names.table, names.id
        ),
        None => format!(
            "SELECT l.{PRODUCT_LINK_TICKET} AS TicketId, l.{PRODUCT_LINK_PRODUCT} AS ProductId, CAST(NULL AS nvarchar(100)) AS ProductName FROM {PRODUCT_LINK} l WHERE l.{PRODUCT_LINK_TICKET} IN ({in_list}) ORDER BY l.{PRODUCT_LINK_TICKET}, l.{PRODUCT_LINK_PRODUCT} {OPTIONS}"
        ),
    }
}

pub fn people(count: usize) -> String {
    format!(
        "SELECT {PERSON_ID} AS PersonId, {PERSON_NAME} AS PersonName FROM {PEOPLE} WHERE {PERSON_ID} IN ({}) {OPTIONS}",
        placeholders(1, count)
    )
}

pub fn discounts(count: usize) -> String {
    format!(
        "SELECT {DISCOUNT_TICKET} AS TicketId, {DISCOUNT_KIND} AS Kind, {DISCOUNT_PERCENTAGE} AS Percentage FROM {DISCOUNTS} WHERE {DISCOUNT_TICKET} IN ({}) {OPTIONS}",
        placeholders(1, count)
    )
}

/// The change feed: named columns only (never `*`), keyset on `(DataAlteracao, Id)`.
/// `@P1` rows to fetch (the limit plus one), `@P2` the time, `@P3` the id.
pub fn log_page() -> String {
    format!(
        "SELECT TOP (@P1) {LOG_ID} AS LogId, {LOG_OPERATION} AS Operation, {LOG_AT} AS ChangedAt FROM {LOG} WHERE {LOG_AT} > CAST(@P2 AS datetime) OR ({LOG_AT} = CAST(@P2 AS datetime) AND {LOG_ID} > @P3) ORDER BY {LOG_AT}, {LOG_ID} {OPTIONS}"
    )
}

/// Every row of one `(DataAlteracao, Id)` key, for a series as long as a whole page. `@P1` the cap plus one (the extra row proves the series was cut), `@P2`, `@P3` the key.
pub fn log_series() -> String {
    format!(
        "SELECT TOP (@P1) {LOG_ID} AS LogId, {LOG_OPERATION} AS Operation, {LOG_AT} AS ChangedAt FROM {LOG} WHERE {LOG_AT} = CAST(@P2 AS datetime) AND {LOG_ID} = @P3 ORDER BY {LOG_OPERATION} {OPTIONS}"
    )
}

pub fn probe() -> String {
    format!("SELECT TOP (1) {TICKET_ID} FROM {TICKETS} {OPTIONS}")
}

pub fn transport_probe() -> String {
    format!(
        "SELECT TOP (1) {} FROM {TICKETS} {OPTIONS}",
        TRANSPORT_COLUMNS.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_queries_keep_finished_tickets_without_a_second_weighing_time() {
        for sql in [
            window_first_page(false),
            window_next_page(false),
            count_window(),
        ] {
            assert!(sql.contains("IS NULL)"), "{sql}");
        }
        for sql in [window_first_page(false), window_next_page(false)] {
            assert!(sql.contains("ISNULL("), "{sql}");
            assert!(sql.contains("CAST('17530101' AS datetime2)"), "{sql}");
        }
    }

    #[test]
    fn the_sort_key_is_computed_once_in_a_cross_apply() {
        for sql in [
            window_first_page(false),
            window_next_page(false),
            count_window(),
        ] {
            assert!(sql.contains("CROSS APPLY"), "{sql}");
            assert_eq!(sql.matches("CASE").count(), 2, "{sql}");
        }
    }

    #[test]
    fn every_query_is_single_threaded_and_read_only() {
        for sql in [
            tickets_after(true),
            tickets_by_ids(2, true),
            lowest_id_since(),
            window_first_page(true),
            window_next_page(true),
            count_window(),
            highest_id(),
            products(2),
            people(2),
            discounts(2),
            probe(),
            transport_probe(),
            log_page(),
            log_series(),
        ] {
            assert!(sql.starts_with("SELECT"), "{sql}");
            assert!(sql.ends_with("OPTION (MAXDOP 1)"), "{sql}");
            assert!(!sql.contains("NOLOCK"), "{sql}");
        }
    }

    #[test]
    fn window_queries_have_an_id_lower_bound_and_the_finished_predicate_handles_nulls() {
        for sql in [window_first_page(false), window_next_page(false)] {
            assert!(sql.contains("Id >= @P2"), "{sql}");
            assert!(sql.contains("ISNULL(PesoBruto, 0) > 0"), "{sql}");
            assert!(sql.contains("ISNULL(PesoTara, 0) > 0"), "{sql}");
            assert!(sql.contains("ISNULL(PesoLiquido, 0) > 0"), "{sql}");
            assert!(sql.contains("Codigo IS NOT NULL"), "{sql}");
            assert!(
                sql.contains("(ISNULL(TicketType, -1) <> 0 OR PesoFinalTotal IS NOT NULL)"),
                "{sql}"
            );
            assert!(
                sql.contains("(ISNULL(TicketType, -1) IN (3, 4) OR ("),
                "{sql}"
            );
        }
    }

    #[test]
    fn the_log_query_names_three_columns_and_never_selects_star() {
        let sql = log_page();
        assert!(sql.contains("SELECT TOP (@P1) Id AS LogId, Operacao AS Operation, DataAlteracao AS ChangedAt FROM dbo.TicketsLog"), "{sql}");
        assert!(!sql.contains('*'), "{sql}");
        assert!(!sql.contains("Operacao ="), "{sql}");
        for sql in [
            tickets_after(true),
            tickets_by_ids(2, true),
            lowest_id_since(),
            window_first_page(true),
            window_next_page(true),
            count_window(),
            highest_id(),
            products(2),
            people(2),
            discounts(2),
            probe(),
            transport_probe(),
            log_page(),
            log_series(),
        ] {
            assert!(!sql.contains("SELECT *") && !sql.contains(", *"), "{sql}");
        }
    }

    #[test]
    fn the_driver_and_the_carrier_are_named_only_when_they_can_be_read() {
        for (with, without) in [
            (tickets_after(true), tickets_after(false)),
            (tickets_by_ids(2, true), tickets_by_ids(2, false)),
            (window_first_page(true), window_first_page(false)),
            (window_next_page(true), window_next_page(false)),
            (transport_probe(), probe()),
        ] {
            assert!(with.contains("MotoristaId, TransportadoraId"), "{with}");
            assert!(!without.contains("MotoristaId"), "{without}");
            assert!(!without.contains("TransportadoraId"), "{without}");
        }
    }

    #[test]
    fn session_lowers_deadlock_priority_and_sets_a_lock_timeout() {
        assert!(SESSION_SETUP.contains("LOCK_TIMEOUT 2000"));
        assert!(SESSION_SETUP.contains("DEADLOCK_PRIORITY LOW"));
    }
}
