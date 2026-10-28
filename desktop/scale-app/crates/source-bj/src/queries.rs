use crate::schema::*;

pub const SESSION_SETUP: &str =
    "SET LOCK_TIMEOUT 2000; SET TRANSACTION ISOLATION LEVEL READ COMMITTED;";

fn ticket_columns() -> String {
    [
        TICKET_ID,
        TICKET_CODE,
        TICKET_TYPE,
        TICKET_GROSS,
        TICKET_TARE,
        TICKET_NET,
        TICKET_PLATE,
        TICKET_PRODUCER,
        TICKET_CUSTOMER,
        TICKET_GROSS_AT,
        TICKET_TARE_AT,
    ]
    .join(", ")
}

fn finished_predicate() -> String {
    format!(
        "{TICKET_GROSS} > 0 AND {TICKET_TARE} > 0 AND {TICKET_NET} > 0 AND LTRIM(RTRIM(ISNULL({TICKET_CODE}, ''))) <> ''"
    )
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

pub fn tickets_after(limit_param: usize, cursor_param: usize) -> String {
    format!(
        "SELECT TOP (@P{limit_param}) {} FROM {TICKETS} WHERE {TICKET_ID} > @P{cursor_param} ORDER BY {TICKET_ID}",
        ticket_columns()
    )
}

pub fn tickets_by_ids(count: usize) -> String {
    format!(
        "SELECT {} FROM {TICKETS} WHERE {TICKET_ID} IN ({}) ORDER BY {TICKET_ID}",
        ticket_columns(),
        placeholders(1, count)
    )
}

pub fn window_first_page() -> String {
    format!(
        "SELECT TOP (@P1) {} FROM {TICKETS} WHERE {} AND {sec} >= CAST(@P2 AS datetime) ORDER BY {sec}, {TICKET_ID}",
        ticket_columns(),
        finished_predicate(),
        sec = second_weighing_at()
    )
}

pub fn window_next_page() -> String {
    format!(
        "SELECT TOP (@P1) {} FROM {TICKETS} WHERE {} AND {sec} >= CAST(@P2 AS datetime) AND ({sec} > CAST(@P3 AS datetime) OR ({sec} = CAST(@P3 AS datetime) AND {TICKET_ID} > @P4)) ORDER BY {sec}, {TICKET_ID}",
        ticket_columns(),
        finished_predicate(),
        sec = second_weighing_at()
    )
}

pub fn start_lowest_id() -> String {
    format!(
        "SELECT MIN({TICKET_ID}) AS Lowest FROM {TICKETS} WHERE NOT ({}) OR {} >= CAST(@P1 AS datetime)",
        finished_predicate(),
        second_weighing_at()
    )
}

pub fn highest_id() -> String {
    format!("SELECT MAX({TICKET_ID}) AS Highest FROM {TICKETS}")
}

pub fn products(count: usize) -> String {
    let in_list = placeholders(1, count);
    match PRODUCT_NAMES {
        Some(names) => format!(
            "SELECT l.{PRODUCT_LINK_TICKET} AS TicketId, l.{PRODUCT_LINK_PRODUCT} AS ProductId, n.{} AS ProductName FROM {PRODUCT_LINK} l LEFT JOIN {} n ON n.{} = l.{PRODUCT_LINK_PRODUCT} WHERE l.{PRODUCT_LINK_TICKET} IN ({in_list}) ORDER BY l.{PRODUCT_LINK_ID}",
            names.name, names.table, names.id
        ),
        None => format!(
            "SELECT l.{PRODUCT_LINK_TICKET} AS TicketId, l.{PRODUCT_LINK_PRODUCT} AS ProductId, CAST(NULL AS nvarchar(100)) AS ProductName FROM {PRODUCT_LINK} l WHERE l.{PRODUCT_LINK_TICKET} IN ({in_list}) ORDER BY l.{PRODUCT_LINK_ID}"
        ),
    }
}

pub fn people(count: usize) -> String {
    format!(
        "SELECT {PERSON_ID} AS PersonId, {PERSON_NAME} AS PersonName FROM {PEOPLE} WHERE {PERSON_ID} IN ({})",
        placeholders(1, count)
    )
}

pub fn discounts(count: usize) -> String {
    format!(
        "SELECT {DISCOUNT_TICKET} AS TicketId, {DISCOUNT_KIND} AS Kind, {DISCOUNT_PERCENTAGE} AS Percentage FROM {DISCOUNTS} WHERE {DISCOUNT_TICKET} IN ({})",
        placeholders(1, count)
    )
}

pub fn probe() -> String {
    format!("SELECT TOP (1) {TICKET_ID} FROM {TICKETS}")
}
