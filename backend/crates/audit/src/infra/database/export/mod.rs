mod labels;

use std::num::NonZeroU16;

use chrono::{DateTime, Utc};
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::{DomainError, RepositoryError};
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder, Transaction};
use uuid::Uuid;

use super::corrupt;
use crate::application::usecases::change_record::MOVEMENT_ACTIONS;
use crate::enterprise::entities::change_record::restrict_other_companies;
use crate::enterprise::value_objects::actor_kind::ActorKind;

const WITHOUT_RECORDS: &str = "auditoria/alteracoes.csv";

const PAGE_SIZE: NonZeroU16 = match NonZeroU16::new(1_000) {
    Some(size) => size,
    None => NonZeroU16::MIN,
};

const HEADER: [&str; 11] = [
    "Id",
    "Quando",
    "Id da requisição",
    "Quem fez",
    "Id de quem fez",
    "Ação",
    "Tipo do registro",
    "Id do registro",
    "Antes",
    "Depois",
    "Id da conexão do assistente",
];

pub async fn export_company(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let mut tx = snapshot(pool).await?;
    let mut files = Vec::new();
    let mut offset = 0;
    loop {
        let (entries, has_more) = month_files(&mut tx, company_id, offset, PAGE_SIZE).await?;
        files.extend(entries);
        if !has_more {
            break;
        }
        offset += 1;
    }
    tx.commit().await?;
    Ok(files)
}

pub async fn export_company_page(
    pool: &PgPool,
    company_id: Uuid,
    page: u32,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    let offset = page.checked_sub(1).ok_or_else(|| {
        corrupt(DomainError::Invalid {
            field: "page",
            message: "A página da exportação é inválida.".to_string(),
        })
    })?;
    let mut tx = snapshot(pool).await?;
    let files = month_files(&mut tx, company_id, offset, PAGE_SIZE).await?;
    tx.commit().await?;
    Ok(files)
}

/// The company's change records or, when it is more, the KB of its largest month.
pub async fn count_export_rows(pool: &PgPool, company_id: Uuid) -> Result<i64, RepositoryError> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(GREATEST(sum(records), max(kilobytes)), 0)::bigint
         FROM (
           SELECT count(*) AS records,
                  sum(COALESCE(octet_length(before::text), 0)
                      + COALESCE(octet_length(after::text), 0)) / 1024 AS kilobytes
           FROM audit.change_records
           WHERE company_id = $1
           GROUP BY date_trunc('month', occurred_at AT TIME ZONE 'America/Sao_Paulo')
         ) months",
    )
    .bind(company_id)
    .fetch_one(pool)
    .await?)
}

async fn snapshot(pool: &PgPool) -> Result<Transaction<'static, Postgres>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

#[derive(sqlx::FromRow)]
struct ExportMonth {
    label: String,
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
    has_more: bool,
}

async fn month_files(
    conn: &mut PgConnection,
    company_id: Uuid,
    offset: u32,
    page_size: NonZeroU16,
) -> Result<(Vec<ExportEntry>, bool), RepositoryError> {
    match month(conn, company_id, offset).await? {
        Some(month) => {
            let file = change_records(conn, company_id, &month, page_size).await?;
            Ok((file.into_iter().collect(), month.has_more))
        }
        None if offset == 0 => {
            let header_only = CsvWriter::new(HEADER)
                .finish(WITHOUT_RECORDS)
                .map_err(corrupt)?;
            Ok((vec![header_only], false))
        }
        None => Ok((Vec::new(), false)),
    }
}

async fn month(
    conn: &mut PgConnection,
    company_id: Uuid,
    offset: u32,
) -> Result<Option<ExportMonth>, RepositoryError> {
    let Ok(offset) = i32::try_from(offset) else {
        return Ok(None);
    };
    Ok(sqlx::query_as::<_, ExportMonth>(
        "SELECT to_char(local_month, 'YYYY-MM') AS label,
                local_month AT TIME ZONE 'America/Sao_Paulo' AS starts_at,
                (local_month + interval '1 month') AT TIME ZONE 'America/Sao_Paulo' AS ends_at,
                local_month < last_month AS has_more
         FROM (
           SELECT first_month + make_interval(months => $2) AS local_month, last_month
           FROM (
             SELECT date_trunc('month', min(occurred_at) AT TIME ZONE 'America/Sao_Paulo')
                      AS first_month,
                    date_trunc('month', max(occurred_at) AT TIME ZONE 'America/Sao_Paulo')
                      AS last_month
             FROM audit.change_records
             WHERE company_id = $1
           ) span
           WHERE $2 <= (extract(year FROM last_month) - extract(year FROM first_month)) * 12
                        + extract(month FROM last_month) - extract(month FROM first_month)
         ) target",
    )
    .bind(company_id)
    .bind(offset)
    .fetch_optional(&mut *conn)
    .await?)
}

#[derive(sqlx::FromRow)]
struct ChangeRecordRow {
    id: Uuid,
    request_id: Option<Uuid>,
    actor_kind: String,
    actor_id: Option<Uuid>,
    action: String,
    entity: String,
    entity_id: Uuid,
    before: Option<String>,
    after: Option<String>,
    assistant_connection_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
}

async fn change_records(
    conn: &mut PgConnection,
    company_id: Uuid,
    month: &ExportMonth,
    page_size: NonZeroU16,
) -> Result<Option<ExportEntry>, RepositoryError> {
    let mut csv = CsvWriter::new(HEADER);
    let mut written = false;
    let mut cursor = None;
    loop {
        let rows = page(conn, company_id, month, cursor, page_size).await?;
        let last_page = rows.len() < usize::from(page_size.get());
        written |= !rows.is_empty();
        cursor = rows.last().map(|row| (row.occurred_at, row.id));
        for row in rows {
            let actor_kind: ActorKind = row.actor_kind.parse().map_err(corrupt)?;
            let before = exported_state(&row.action, company_id, row.before)?;
            let after = exported_state(&row.action, company_id, row.after)?;
            csv.row([
                CsvField::uuid(row.id),
                CsvField::date_time_seconds(row.occurred_at),
                row.request_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::text(labels::actor_kind(actor_kind)),
                row.actor_id.map(CsvField::uuid).unwrap_or_default(),
                CsvField::text(row.action),
                CsvField::text(row.entity),
                CsvField::uuid(row.entity_id),
                before.map(CsvField::text).unwrap_or_default(),
                after.map(CsvField::text).unwrap_or_default(),
                row.assistant_connection_id
                    .map(CsvField::uuid)
                    .unwrap_or_default(),
            ]);
        }
        if last_page {
            break;
        }
    }
    if !written {
        return Ok(None);
    }
    csv.finish(format!("auditoria/alteracoes-{}.csv", month.label))
        .map(Some)
        .map_err(corrupt)
}

/// The state as stored, but for what a movement holds of another company, hidden as on the screen.
fn exported_state(
    action: &str,
    company_id: Uuid,
    stored: Option<String>,
) -> Result<Option<String>, RepositoryError> {
    let Some(text) = stored else {
        return Ok(None);
    };
    if action.starts_with(MOVEMENT_ACTIONS) {
        let mut state: serde_json::Value = serde_json::from_str(&text)
            .map_err(|error| RepositoryError::Unexpected(Box::new(error)))?;
        if restrict_other_companies(&mut state, Some(company_id)) {
            return Ok(Some(state.to_string()));
        }
    }
    Ok(Some(text))
}

async fn page(
    conn: &mut PgConnection,
    company_id: Uuid,
    month: &ExportMonth,
    after: Option<(DateTime<Utc>, Uuid)>,
    page_size: NonZeroU16,
) -> Result<Vec<ChangeRecordRow>, RepositoryError> {
    let mut query = QueryBuilder::<Postgres>::new(
        "SELECT id, request_id, actor_kind, actor_id, action, entity, entity_id,
                before::text AS before, after::text AS after, assistant_connection_id,
                occurred_at
         FROM audit.change_records
         WHERE company_id = ",
    );
    query
        .push_bind(company_id)
        .push(" AND occurred_at < ")
        .push_bind(month.ends_at);
    match after {
        Some((occurred_at, id)) => {
            query
                .push(" AND occurred_at >= ")
                .push_bind(occurred_at)
                .push(" AND (occurred_at, id) > (")
                .push_bind(occurred_at)
                .push(", ")
                .push_bind(id)
                .push(")");
        }
        None => {
            query
                .push(" AND occurred_at >= ")
                .push_bind(month.starts_at);
        }
    }
    query
        .push(" ORDER BY occurred_at, id LIMIT ")
        .push_bind(i64::from(page_size.get()));
    Ok(query
        .build_query_as::<ChangeRecordRow>()
        .fetch_all(&mut *conn)
        .await?)
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::num::NonZeroU16;

    use chrono::{DateTime, Utc};
    use serde_json::{Value, json};
    use shared_kernel::RepositoryError;
    use shared_kernel::export::ExportEntry;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::{change_records, count_export_rows, export_company, export_company_page, month};
    use crate::enterprise::entities::change_record::{ANONYMIZED, RESTRICTED};
    use crate::infra::database::partitions::{self, Partitioned};
    use crate::infra::database::testing::migrate;

    const BOM: &str = "\u{feff}";
    const HEADER_LINE: &str = "Id;Quando;Id da requisição;Quem fez;Id de quem fez;Ação;\
                               Tipo do registro;Id do registro;Antes;Depois;Id da conexão do assistente";
    const ENTITY_ID: usize = 7;
    const JANUARY: &str = "auditoria/alteracoes-2026-01.csv";
    const FEBRUARY: &str = "auditoria/alteracoes-2026-02.csv";
    const MARCH: &str = "auditoria/alteracoes-2026-03.csv";
    const WITHOUT_RECORDS: &str = "auditoria/alteracoes.csv";

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn csv(lines: &[String]) -> String {
        let mut all = vec![HEADER_LINE.to_string()];
        all.extend(lines.iter().map(|line| format!("{line};")));
        format!("{BOM}{}\r\n", all.join("\r\n"))
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_assistant_connection_of_a_change_made_through_the_assistant(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let change = Change::of(Some(company), "2026-03-01T10:00:00Z");
        insert(&pool, &change).await;
        let connection = Uuid::now_v7();
        sqlx::query("UPDATE audit.change_records SET assistant_connection_id = $1 WHERE id = $2")
            .bind(connection)
            .bind(change.id)
            .execute(&pool)
            .await
            .unwrap();

        let files = texts(&export_company(&pool, company).await.unwrap());

        assert_eq!(column(&files[0].1, 10), [connection.to_string()]);
    }

    #[sqlx::test(migrations = false)]
    async fn a_movement_leaves_without_what_it_holds_of_the_other_company(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let entry = |company_id: Uuid| {
            json!({
                "company_id": company_id,
                "product_id": Uuid::now_v7(),
                "owner_id": null,
                "harvest_id": Uuid::now_v7(),
                "quantity": -400
            })
        };
        let (own, foreign) = (entry(company), entry(Uuid::now_v7()));
        let state = json!({ "lines": [own, foreign], "negative_balances": [own, foreign] });
        insert(
            &pool,
            &Change {
                before: Some(state.clone()),
                after: Some(state),
                ..Change::of(Some(company), "2026-03-01T10:00:00Z")
            },
        )
        .await;
        let mut line = foreign;
        line["product_id"] = json!(RESTRICTED);
        line["harvest_id"] = json!(RESTRICTED);
        let mut balance = line.clone();
        balance["quantity"] = json!(RESTRICTED);

        let files = texts(&export_company(&pool, company).await.unwrap());

        for index in [8, 9] {
            let cell = column(&files[0].1, index).remove(0);
            let text = cell.trim_matches('"').replace("\"\"", "\"");
            assert_eq!(
                serde_json::from_str::<Value>(&text).unwrap(),
                json!({ "lines": [own, line], "negative_balances": [own, balance] })
            );
        }
    }

    fn texts(entries: &[ExportEntry]) -> Vec<(String, String)> {
        entries
            .iter()
            .map(|entry| {
                (
                    entry.path().to_string(),
                    String::from_utf8(entry.bytes().to_vec()).unwrap(),
                )
            })
            .collect()
    }

    fn expected(files: &[(&str, &[String])]) -> Vec<(String, String)> {
        files
            .iter()
            .map(|(path, lines)| (path.to_string(), csv(lines)))
            .collect()
    }

    fn column(text: &str, index: usize) -> Vec<String> {
        text.trim_start_matches(BOM)
            .split("\r\n")
            .skip(1)
            .filter(|line| !line.is_empty())
            .map(|line| line.split(';').nth(index).unwrap().to_string())
            .collect()
    }

    fn ordered_ids() -> (Uuid, Uuid) {
        let mut ids = [Uuid::now_v7(), Uuid::now_v7()];
        ids.sort();
        (ids[0], ids[1])
    }

    struct Change<'a> {
        id: Uuid,
        company_id: Option<Uuid>,
        request_id: Option<Uuid>,
        actor: (&'a str, Option<Uuid>),
        action: &'a str,
        entity: (&'a str, Uuid),
        before: Option<Value>,
        after: Option<Value>,
        occurred_at: &'a str,
        anonymized_at: Option<&'a str>,
    }

    impl<'a> Change<'a> {
        fn of(company_id: Option<Uuid>, occurred_at: &'a str) -> Self {
            Self {
                id: Uuid::now_v7(),
                company_id,
                request_id: None,
                actor: ("system", None),
                action: "inventory.movement.post_ticket_stock",
                entity: ("movement", Uuid::now_v7()),
                before: None,
                after: None,
                occurred_at,
                anonymized_at: None,
            }
        }
    }

    async fn insert(pool: &PgPool, change: &Change<'_>) {
        let occurred_at = at(change.occurred_at);
        let mut tx = pool.begin().await.unwrap();
        partitions::ensure_for(&mut tx, Partitioned::ChangeRecords, occurred_at)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO audit.change_records
               (id, request_id, company_id, actor_kind, actor_id, action, entity, entity_id,
                before, after, personal_fields, subject_ids, occurred_at, anonymized_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, '{}', '{}', $11, $12)",
        )
        .bind(change.id)
        .bind(change.request_id)
        .bind(change.company_id)
        .bind(change.actor.0)
        .bind(change.actor.1)
        .bind(change.action)
        .bind(change.entity.0)
        .bind(change.entity.1)
        .bind(&change.before)
        .bind(&change.after)
        .bind(occurred_at)
        .bind(change.anonymized_at.map(at))
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }

    async fn insert_request_record(pool: &PgPool, company_id: Uuid, occurred_at: &str) -> Uuid {
        let (id, occurred_at) = (Uuid::now_v7(), at(occurred_at));
        let mut tx = pool.begin().await.unwrap();
        partitions::ensure_for(&mut tx, Partitioned::RequestRecords, occurred_at)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO audit.request_records
               (id, request_id, company_id, actor_kind, actor_id, method, route, params,
                status, duration_ms, ip, user_agent, occurred_at)
             VALUES ($1, $2, $3, 'user', $4, 'GET', '/request-records-only', '{}',
                     200, 7, '203.0.113.7', 'Mozilla/5.0', $5)",
        )
        .bind(id)
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(occurred_at)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        id
    }

    async fn bulk(pool: &PgPool, company_id: Uuid, rows: i32) {
        let mut tx = pool.begin().await.unwrap();
        for month in [
            "2026-01-15T00:00:00Z",
            "2026-02-15T00:00:00Z",
            "2026-03-15T00:00:00Z",
        ] {
            partitions::ensure_for(&mut tx, Partitioned::ChangeRecords, at(month))
                .await
                .unwrap();
        }
        sqlx::query(
            "INSERT INTO audit.change_records
               (id, request_id, company_id, actor_kind, actor_id, action, entity, entity_id,
                before, after, personal_fields, subject_ids, occurred_at)
             SELECT gen_random_uuid(), gen_random_uuid(), $1::uuid, 'system', NULL,
                    'inventory.movement.post_ticket_stock', 'movement', gen_random_uuid(),
                    NULL, jsonb_build_object('n', n), '{}', '{}',
                    '2026-01-05T00:00:00Z'::timestamptz + (n / 3) * interval '1 hour'
             FROM generate_series(1, $2::int) AS n",
        )
        .bind(company_id)
        .bind(rows)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }

    async fn entity_ids_oldest_first(pool: &PgPool, company_id: Uuid) -> Vec<String> {
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT entity_id FROM audit.change_records
             WHERE company_id = $1 ORDER BY occurred_at, id",
        )
        .bind(company_id)
        .fetch_all(pool)
        .await
        .unwrap();
        ids.iter().map(Uuid::to_string).collect()
    }

    async fn change_while_blocked<T: Send + 'static>(
        pool: &PgPool,
        company_id: Uuid,
        export: impl Future<Output = T> + Send + 'static,
    ) -> T {
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE audit.change_records IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *writer)
            .await
            .unwrap();
        let export = tokio::spawn(export);
        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            loop {
                let waiting: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                       SELECT 1 FROM pg_locks
                       WHERE NOT granted AND relation = 'audit.change_records'::regclass)",
                )
                .fetch_one(pool)
                .await
                .unwrap();
                if waiting {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        for occurred_at in ["2026-01-10T00:00:00Z", "2026-03-20T00:00:00Z"] {
            sqlx::query(
                "INSERT INTO audit.change_records
                   (id, company_id, actor_kind, action, entity, entity_id,
                    personal_fields, subject_ids, occurred_at)
                 VALUES ($1, $2, 'system', 'inventory.movement.post_ticket_stock', 'movement',
                         $3, '{}', '{}', $4)",
            )
            .bind(Uuid::now_v7())
            .bind(company_id)
            .bind(Uuid::now_v7())
            .bind(at(occurred_at))
            .execute(&mut *writer)
            .await
            .unwrap();
        }
        sqlx::query(
            "UPDATE audit.change_records SET after = NULL, anonymized_at = now()
             WHERE company_id = $1",
        )
        .bind(company_id)
        .execute(&mut *writer)
        .await
        .unwrap();
        writer.commit().await.unwrap();
        export.await.unwrap()
    }

    struct Scenario {
        company: Uuid,
        other: Uuid,
        january: Vec<String>,
        february: Vec<String>,
        march: Vec<String>,
        other_lines: Vec<String>,
        foreign_entities: Vec<Uuid>,
        request_record: Uuid,
    }

    async fn scenario(pool: &PgPool) -> Scenario {
        migrate(pool).await;
        let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
        let (user, key) = (Uuid::now_v7(), Uuid::now_v7());
        let requests = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
        let (tie_first, tie_second) = ordered_ids();

        let ticket = Change {
            request_id: Some(requests[0]),
            actor: ("integration", Some(key)),
            action: "weighing.ticket.register",
            entity: ("ticket", Uuid::now_v7()),
            after: Some(json!({ "scale_code": "123", "gross_weight_kg": 30000 })),
            ..Change::of(Some(company), "2026-02-01T02:30:15Z")
        };
        let posted_first = Change {
            id: tie_first,
            after: Some(json!({ "kind": "entry" })),
            ..Change::of(Some(company), "2026-02-15T12:00:00Z")
        };
        let posted_second = Change {
            id: tie_second,
            after: Some(json!({ "kind": "exit" })),
            ..Change::of(Some(company), "2026-02-15T12:00:00Z")
        };
        let invite = Change {
            request_id: Some(requests[1]),
            actor: ("anonymous", None),
            action: "party.invite.accept",
            entity: ("invite", Uuid::now_v7()),
            before: Some(json!({ "status": "pending" })),
            after: Some(json!({ "status": "accepted" })),
            ..Change::of(Some(company), "2026-02-20T09:00:00Z")
        };
        let partner = Change {
            request_id: Some(requests[2]),
            actor: ("user", Some(user)),
            action: "party.partner.update",
            entity: ("partner", Uuid::now_v7()),
            before: Some(json!({ "name": "João", "types": ["producer"] })),
            after: Some(json!({ "name": "João Silva", "types": ["customer", "producer"] })),
            ..Change::of(Some(company), "2026-03-10T15:04:05Z")
        };
        let purge = Change {
            request_id: Some(requests[2]),
            actor: ("user", Some(user)),
            action: "inventory.product.purge",
            entity: ("product", Uuid::now_v7()),
            before: Some(json!({ "name": "Lona; preta" })),
            ..Change::of(Some(company), "2026-04-01T01:00:00Z")
        };
        let other_user = Uuid::now_v7();
        let foreign = Change {
            request_id: Some(Uuid::now_v7()),
            actor: ("user", Some(other_user)),
            action: "party.partner.register",
            entity: ("partner", Uuid::now_v7()),
            after: Some(json!({ "name": "Outra" })),
            ..Change::of(Some(other), "2026-02-15T12:00:00Z")
        };
        let sign_up = Change {
            actor: ("anonymous", None),
            action: "party.user.register",
            entity: ("user", Uuid::now_v7()),
            after: Some(json!({ "name": "Ana" })),
            ..Change::of(None, "2026-02-15T12:00:00Z")
        };
        for change in [
            &partner,
            &sign_up,
            &ticket,
            &posted_second,
            &foreign,
            &purge,
            &posted_first,
            &invite,
        ] {
            insert(pool, change).await;
        }
        let request_record = insert_request_record(pool, company, "2026-02-15T12:00:00Z").await;

        let january = vec![format!(
            "{};31/01/2026 23:30:15;{};Chave de integração;{key};weighing.ticket.register;\
             ticket;{};;\"{{\"\"scale_code\"\": \"\"123\"\", \"\"gross_weight_kg\"\": 30000}}\"",
            ticket.id, requests[0], ticket.entity.1
        )];
        let february = vec![
            format!(
                "{};15/02/2026 09:00:00;;Sistema;;inventory.movement.post_ticket_stock;movement;\
                 {};;\"{{\"\"kind\"\": \"\"entry\"\"}}\"",
                posted_first.id, posted_first.entity.1
            ),
            format!(
                "{};15/02/2026 09:00:00;;Sistema;;inventory.movement.post_ticket_stock;movement;\
                 {};;\"{{\"\"kind\"\": \"\"exit\"\"}}\"",
                posted_second.id, posted_second.entity.1
            ),
            format!(
                "{};20/02/2026 06:00:00;{};Sem login;;party.invite.accept;invite;{};\
                 \"{{\"\"status\"\": \"\"pending\"\"}}\";\"{{\"\"status\"\": \"\"accepted\"\"}}\"",
                invite.id, requests[1], invite.entity.1
            ),
        ];
        let march = vec![
            format!(
                "{};10/03/2026 12:04:05;{};Pessoa;{user};party.partner.update;partner;{};\
                 \"{{\"\"name\"\": \"\"João\"\", \"\"types\"\": [\"\"producer\"\"]}}\";\
                 \"{{\"\"name\"\": \"\"João Silva\"\", \"\"types\"\": [\"\"customer\"\", \
                 \"\"producer\"\"]}}\"",
                partner.id, requests[2], partner.entity.1
            ),
            format!(
                "{};31/03/2026 22:00:00;{};Pessoa;{user};inventory.product.purge;product;{};\
                 \"{{\"\"name\"\": \"\"Lona; preta\"\"}}\";",
                purge.id, requests[2], purge.entity.1
            ),
        ];
        let other_lines = vec![format!(
            "{};15/02/2026 09:00:00;{};Pessoa;{other_user};party.partner.register;partner;{};;\
             \"{{\"\"name\"\": \"\"Outra\"\"}}\"",
            foreign.id,
            foreign.request_id.unwrap(),
            foreign.entity.1
        )];

        Scenario {
            company,
            other,
            january,
            february,
            march,
            other_lines,
            foreign_entities: vec![foreign.id, sign_up.id],
            request_record,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn exports_one_file_per_month_in_brasilia_time_oldest_first(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            texts(&files),
            expected(&[
                (JANUARY, &s.january),
                (FEBRUARY, &s.february),
                (MARCH, &s.march),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn hands_one_month_per_page_while_later_months_exist(pool: PgPool) {
        let s = scenario(&pool).await;

        let pages = [
            export_company_page(&pool, s.company, 1).await.unwrap(),
            export_company_page(&pool, s.company, 2).await.unwrap(),
            export_company_page(&pool, s.company, 3).await.unwrap(),
            export_company_page(&pool, s.company, 4).await.unwrap(),
        ];

        let pages: Vec<(Vec<(String, String)>, bool)> = pages
            .iter()
            .map(|(entries, has_more)| (texts(entries), *has_more))
            .collect();
        assert_eq!(
            pages,
            [
                (expected(&[(JANUARY, &s.january)]), true),
                (expected(&[(FEBRUARY, &s.february)]), true),
                (expected(&[(MARCH, &s.march)]), false),
                (Vec::new(), false),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_month_without_records_is_an_empty_page_between_its_neighbours(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let january = Change::of(Some(company), "2026-01-10T12:00:00Z");
        let march = Change::of(Some(company), "2026-03-10T12:00:00Z");
        insert(&pool, &january).await;
        insert(&pool, &march).await;

        let second = export_company_page(&pool, company, 2).await.unwrap();
        let third = export_company_page(&pool, company, 3).await.unwrap();

        assert!(second.0.is_empty());
        assert!(second.1);
        assert_eq!(
            texts(&third.0)
                .into_iter()
                .map(|(path, _)| path)
                .collect::<Vec<_>>(),
            [MARCH]
        );
        assert!(!third.1);
        let all = export_company(&pool, company).await.unwrap();
        assert_eq!(
            all.iter().map(ExportEntry::path).collect::<Vec<_>>(),
            [JANUARY, MARCH]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn splits_the_months_at_midnight_in_brasilia(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let last_of_january = Change::of(Some(company), "2026-02-01T02:59:59Z");
        let first_of_february = Change::of(Some(company), "2026-02-01T03:00:00Z");
        insert(&pool, &first_of_february).await;
        insert(&pool, &last_of_january).await;

        let files = export_company(&pool, company).await.unwrap();

        let files = texts(&files);
        assert_eq!(files[0].0, JANUARY);
        assert_eq!(column(&files[0].1, 1), ["31/01/2026 23:59:59".to_string()]);
        assert_eq!(files[1].0, FEBRUARY);
        assert_eq!(column(&files[1].1, 1), ["01/02/2026 00:00:00".to_string()]);
        assert_eq!(files.len(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn counts_the_records_of_the_company_or_the_kb_of_its_largest_month(pool: PgPool) {
        migrate(&pool).await;
        let (small, large) = (Uuid::now_v7(), Uuid::now_v7());
        let text = |kilobytes: usize| Some(json!({ "notes": "a".repeat(kilobytes * 1024) }));
        for (company, before, after, occurred_at) in [
            (small, None, None, "2026-01-10T12:00:00Z"),
            (small, None, text(1), "2026-01-11T12:00:00Z"),
            (small, None, None, "2026-03-10T12:00:00Z"),
            (large, None, text(4), "2026-01-10T12:00:00Z"),
            (large, text(4), text(3), "2026-02-10T12:00:00Z"),
            (large, None, text(2), "2026-02-11T12:00:00Z"),
        ] {
            insert(
                &pool,
                &Change {
                    before,
                    after,
                    ..Change::of(Some(company), occurred_at)
                },
            )
            .await;
        }

        assert_eq!(count_export_rows(&pool, small).await.unwrap(), 3);
        assert_eq!(count_export_rows(&pool, large).await.unwrap(), 9);
        assert_eq!(count_export_rows(&pool, Uuid::now_v7()).await.unwrap(), 0);
    }

    #[sqlx::test(migrations = false)]
    async fn rejects_page_zero(pool: PgPool) {
        let s = scenario(&pool).await;

        let result = export_company_page(&pool, s.company, 0).await;

        assert!(matches!(result, Err(RepositoryError::Unexpected(_))));
    }

    #[sqlx::test(migrations = false)]
    async fn never_exports_another_company_or_records_without_a_company(pool: PgPool) {
        let s = scenario(&pool).await;

        let other = export_company(&pool, s.other).await.unwrap();

        assert_eq!(texts(&other), expected(&[(FEBRUARY, &s.other_lines)]));
        let own = export_company(&pool, s.company).await.unwrap();
        for (_, text) in texts(&own) {
            for foreign in &s.foreign_entities {
                assert!(!text.contains(&foreign.to_string()));
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn never_exports_request_records(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.company).await.unwrap();

        for (_, text) in texts(&files) {
            assert!(!text.contains(&s.request_record.to_string()));
            assert!(!text.contains("/request-records-only"));
            assert!(!text.contains("203.0.113.7"));
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_without_records_gets_one_file_with_its_header_only(pool: PgPool) {
        scenario(&pool).await;
        let company = Uuid::now_v7();

        let all = export_company(&pool, company).await.unwrap();
        let first = export_company_page(&pool, company, 1).await.unwrap();
        let second = export_company_page(&pool, company, 2).await.unwrap();

        assert_eq!(texts(&all), expected(&[(WITHOUT_RECORDS, &[])]));
        assert_eq!(texts(&first.0), expected(&[(WITHOUT_RECORDS, &[])]));
        assert!(!first.1);
        assert!(second.0.is_empty());
        assert!(!second.1);
    }

    #[sqlx::test(migrations = false)]
    async fn exports_anonymized_records_as_stored(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let (request, replacement) = (Uuid::now_v7(), Uuid::now_v7());
        let partner = Change {
            request_id: Some(request),
            actor: ("user", Some(replacement)),
            action: "party.partner.update",
            entity: ("partner", Uuid::now_v7()),
            before: Some(json!({ "name": ANONYMIZED })),
            after: Some(json!({ "name": ANONYMIZED, "phone": ANONYMIZED, "types": ["producer"] })),
            anonymized_at: Some("2026-05-01T10:00:00Z"),
            ..Change::of(Some(company), "2026-03-01T13:00:00Z")
        };
        let cleared = Change {
            request_id: Some(request),
            actor: ("user", Some(replacement)),
            action: "inventory.product.update",
            entity: ("product", Uuid::now_v7()),
            anonymized_at: Some("2026-05-01T10:00:00Z"),
            ..Change::of(Some(company), "2026-03-01T13:00:01Z")
        };
        insert(&pool, &partner).await;
        insert(&pool, &cleared).await;

        let files = export_company(&pool, company).await.unwrap();

        assert_eq!(
            texts(&files),
            expected(&[(
                MARCH,
                &[
                    format!(
                        "{};01/03/2026 10:00:00;{request};Pessoa;{replacement};\
                         party.partner.update;partner;{};\
                         \"{{\"\"name\"\": \"\"[anonymized]\"\"}}\";\
                         \"{{\"\"name\"\": \"\"[anonymized]\"\", \"\"phone\"\": \
                         \"\"[anonymized]\"\", \"\"types\"\": [\"\"producer\"\"]}}\"",
                        partner.id, partner.entity.1
                    ),
                    format!(
                        "{};01/03/2026 10:00:01;{request};Pessoa;{replacement};\
                         inventory.product.update;product;{};;",
                        cleared.id, cleared.entity.1
                    ),
                ]
            )])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn guards_stored_texts_against_spreadsheet_formulas(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let change = Change {
            action: "=SOMA(A1)",
            entity: ("@a;b", Uuid::now_v7()),
            before: Some(json!(-1)),
            after: Some(json!("=1+1")),
            ..Change::of(Some(company), "2026-03-01T13:00:00Z")
        };
        insert(&pool, &change).await;

        let files = export_company(&pool, company).await.unwrap();

        assert_eq!(
            texts(&files),
            expected(&[(
                MARCH,
                &[format!(
                    "{};01/03/2026 10:00:00;;Sistema;;'=SOMA(A1);\"'@a;b\";{};'-1;\
                     \"\"\"=1+1\"\"\"",
                    change.id, change.entity.1
                )]
            )])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn pages_through_records_of_the_same_time_without_losing_or_repeating_one(pool: PgPool) {
        let s = scenario(&pool).await;
        for index in 0..4 {
            insert(
                &pool,
                &Change {
                    after: Some(json!({ "n": index })),
                    ..Change::of(Some(s.company), "2026-02-15T12:00:00Z")
                },
            )
            .await;
        }
        let (whole, _) = export_company_page(&pool, s.company, 2).await.unwrap();
        let whole = texts(&whole).remove(0).1;
        let mut conn = pool.acquire().await.unwrap();
        let february = month(&mut conn, s.company, 1).await.unwrap().unwrap();

        for size in [1, 2, 3, 4] {
            let entry = change_records(
                &mut conn,
                s.company,
                &february,
                NonZeroU16::new(size).unwrap(),
            )
            .await
            .unwrap()
            .unwrap();

            assert_eq!(String::from_utf8(entry.bytes().to_vec()).unwrap(), whole);
        }
        assert_eq!(column(&whole, ENTITY_ID).len(), 7);
    }

    #[sqlx::test(migrations = false)]
    async fn exports_many_records_month_by_month_page_by_page_in_a_stable_order(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        bulk(&pool, company, 5_000).await;

        let files = texts(&export_company(&pool, company).await.unwrap());

        assert_eq!(
            files
                .iter()
                .map(|(path, _)| path.as_str())
                .collect::<Vec<_>>(),
            [JANUARY, FEBRUARY, MARCH]
        );
        let ids: Vec<String> = files
            .iter()
            .flat_map(|(_, text)| column(text, ENTITY_ID))
            .collect();
        assert_eq!(ids, entity_ids_oldest_first(&pool, company).await);
        let mut conn = pool.acquire().await.unwrap();
        for (offset, (_, text)) in files.iter().enumerate() {
            let export_month = month(&mut conn, company, u32::try_from(offset).unwrap())
                .await
                .unwrap()
                .unwrap();
            let one_page = change_records(&mut conn, company, &export_month, NonZeroU16::MAX)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(&String::from_utf8(one_page.bytes().to_vec()).unwrap(), text);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn reads_every_month_from_one_snapshot_even_while_records_change(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        bulk(&pool, company, 2_500).await;
        let before = texts(&export_company(&pool, company).await.unwrap());

        let during = change_while_blocked(&pool, company, {
            let pool = pool.clone();
            async move { export_company(&pool, company).await }
        })
        .await
        .unwrap();

        assert_eq!(texts(&during), before);
        let after = texts(&export_company(&pool, company).await.unwrap());
        assert_eq!(after.len(), 3);
        assert_ne!(after, before);
    }

    #[sqlx::test(migrations = false)]
    async fn reads_each_page_from_one_snapshot_even_while_records_change(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        bulk(&pool, company, 2_500).await;
        let (before, has_more) = export_company_page(&pool, company, 1).await.unwrap();
        let before = texts(&before);
        assert!(column(&before[0].1, ENTITY_ID).len() > 1_000);

        let (during, during_has_more) = change_while_blocked(&pool, company, {
            let pool = pool.clone();
            async move { export_company_page(&pool, company, 1).await }
        })
        .await
        .unwrap();

        assert_eq!(texts(&during), before);
        assert_eq!(during_has_more, has_more);
        let (after, _) = export_company_page(&pool, company, 1).await.unwrap();
        assert_ne!(texts(&after), before);
    }

    type Pages = Vec<(Vec<(String, String)>, bool)>;

    async fn walk(pool: &PgPool, company_id: Uuid) -> Pages {
        let mut pages = Vec::new();
        let mut page = 1;
        loop {
            let (entries, has_more) = export_company_page(pool, company_id, page).await.unwrap();
            pages.push((texts(&entries), has_more));
            if !has_more {
                return pages;
            }
            page += 1;
        }
    }

    fn paths(pages: &Pages) -> Vec<(Vec<&str>, bool)> {
        pages
            .iter()
            .map(|(files, has_more)| {
                (
                    files.iter().map(|(path, _)| path.as_str()).collect(),
                    *has_more,
                )
            })
            .collect()
    }

    async fn at_the_same_time(pool: &PgPool, company_id: Uuid, occurred_at: &str, rows: i32) {
        let occurred_at = at(occurred_at);
        let mut tx = pool.begin().await.unwrap();
        partitions::ensure_for(&mut tx, Partitioned::ChangeRecords, occurred_at)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO audit.change_records
               (id, company_id, actor_kind, action, entity, entity_id,
                after, personal_fields, subject_ids, occurred_at)
             SELECT gen_random_uuid(), $1, 'system', 'inventory.movement.post_ticket_stock',
                    'movement', gen_random_uuid(), jsonb_build_object('n', n), '{}', '{}', $2
             FROM generate_series(1, $3) AS n",
        )
        .bind(company_id)
        .bind(occurred_at)
        .bind(rows)
        .execute(&mut *tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn walking_the_pages_from_the_first_until_has_more_ends_gives_the_files_of_export_company(
        pool: PgPool,
    ) {
        let s = scenario(&pool).await;
        let sparse = Uuid::now_v7();
        insert(&pool, &Change::of(Some(sparse), "2024-02-29T15:00:00Z")).await;
        insert(&pool, &Change::of(Some(sparse), "2026-02-10T15:00:00Z")).await;

        for company in [s.company, s.other, sparse, Uuid::now_v7()] {
            let pages = walk(&pool, company).await;

            let walked: Vec<(String, String)> = pages
                .iter()
                .flat_map(|(files, _)| files.iter().cloned())
                .collect();
            assert_eq!(
                walked,
                texts(&export_company(&pool, company).await.unwrap())
            );
            let (last, rest) = pages.split_last().unwrap();
            assert!(!last.1);
            assert!(rest.iter().all(|(_, has_more)| *has_more));
        }
        let sparse_pages = walk(&pool, sparse).await;
        assert_eq!(sparse_pages.len(), 25);
        assert_eq!(
            sparse_pages
                .iter()
                .filter(|(files, _)| !files.is_empty())
                .count(),
            2
        );
    }

    #[sqlx::test(migrations = false)]
    async fn rolls_from_december_to_january_at_the_new_year_in_brasilia(pool: PgPool) {
        migrate(&pool).await;
        let (with_gap, with_december) = (Uuid::now_v7(), Uuid::now_v7());
        for (company, last) in [
            (with_gap, "2027-01-01T03:00:00Z"),
            (with_december, "2027-01-01T02:59:59Z"),
        ] {
            insert(&pool, &Change::of(Some(company), "2026-11-10T12:00:00Z")).await;
            insert(&pool, &Change::of(Some(company), last)).await;
        }

        let gap = walk(&pool, with_gap).await;
        let december = walk(&pool, with_december).await;

        assert_eq!(
            paths(&gap),
            [
                (vec!["auditoria/alteracoes-2026-11.csv"], true),
                (Vec::new(), true),
                (vec!["auditoria/alteracoes-2027-01.csv"], false),
            ]
        );
        assert_eq!(
            paths(&december),
            [
                (vec!["auditoria/alteracoes-2026-11.csv"], true),
                (vec!["auditoria/alteracoes-2026-12.csv"], false),
            ]
        );
        assert_eq!(
            column(&december[1].0[0].1, 1),
            ["31/12/2026 23:59:59".to_string()]
        );
        assert_eq!(
            column(&gap[2].0[0].1, 1),
            ["01/01/2027 00:00:00".to_string()]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn splits_the_months_where_brasilia_changed_its_clocks_at_midnight(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        for occurred_at in [
            "1966-11-01T02:59:59Z",
            "1966-11-01T03:00:00Z",
            "1967-03-01T02:30:00Z",
            "1967-03-01T03:00:00Z",
            "2018-11-04T02:59:59Z",
            "2018-11-04T03:00:00Z",
        ] {
            insert(&pool, &Change::of(Some(company), occurred_at)).await;
        }

        let files: Vec<(String, Vec<String>)> = export_company(&pool, company)
            .await
            .unwrap()
            .iter()
            .map(|entry| {
                (
                    entry.path().to_string(),
                    column(std::str::from_utf8(entry.bytes()).unwrap(), 1),
                )
            })
            .collect();

        let file = |label: &str, times: &[&str]| -> (String, Vec<String>) {
            (
                format!("auditoria/alteracoes-{label}.csv"),
                times.iter().map(|time| time.to_string()).collect(),
            )
        };
        assert_eq!(
            files,
            [
                file("1966-10", &["31/10/1966 23:59:59"]),
                file("1966-11", &["01/11/1966 01:00:00"]),
                file("1967-02", &["28/02/1967 23:30:00"]),
                file("1967-03", &["01/03/1967 00:00:00"]),
                file("2018-11", &["03/11/2018 23:59:59", "04/11/2018 01:00:00"]),
            ]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn orders_by_the_exact_time_before_the_id_and_never_rounds_a_second_up(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let (low_id, high_id) = ordered_ids();
        let first = Change {
            id: high_id,
            ..Change::of(Some(company), "2026-03-01T13:00:00.100000Z")
        };
        let second = Change {
            id: low_id,
            ..Change::of(Some(company), "2026-03-01T13:00:00.900000Z")
        };
        let last_of_march = Change::of(Some(company), "2026-04-01T02:59:59.999999Z");
        let first_of_april = Change::of(Some(company), "2026-04-01T03:00:00Z");
        for change in [&last_of_march, &second, &first_of_april, &first] {
            insert(&pool, change).await;
        }

        let files = texts(&export_company(&pool, company).await.unwrap());

        assert_eq!(files.len(), 2);
        assert_eq!(files[0].0, MARCH);
        assert_eq!(
            column(&files[0].1, 0),
            [first.id, second.id, last_of_march.id].map(|id| id.to_string())
        );
        assert_eq!(
            column(&files[0].1, 1),
            [
                "01/03/2026 10:00:00".to_string(),
                "01/03/2026 10:00:00".to_string(),
                "31/03/2026 23:59:59".to_string(),
            ]
        );
        assert_eq!(files[1].0, "auditoria/alteracoes-2026-04.csv");
        assert_eq!(column(&files[1].1, 1), ["01/04/2026 00:00:00".to_string()]);
    }

    #[sqlx::test(migrations = false)]
    async fn pages_far_beyond_the_last_month_are_empty_and_have_no_more(pool: PgPool) {
        let s = scenario(&pool).await;

        for page in [
            5,
            1_000,
            2_147_483_647,
            2_147_483_648,
            2_147_483_649,
            u32::MAX,
        ] {
            let (entries, has_more) = export_company_page(&pool, s.company, page).await.unwrap();

            assert!(entries.is_empty(), "page {page}");
            assert!(!has_more, "page {page}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_page_of_another_company_never_holds_the_records_of_this_one(pool: PgPool) {
        let s = scenario(&pool).await;

        let own = walk(&pool, s.company).await;
        let other = walk(&pool, s.other).await;

        assert_eq!(
            other,
            [(expected(&[(FEBRUARY, &s.other_lines)]), false)].to_vec()
        );
        for (files, _) in &own {
            for (_, text) in files {
                assert!(!text.contains(&s.other.to_string()));
                for line in &s.other_lines {
                    assert!(!text.contains(line));
                }
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_with_only_request_records_gets_the_header_only_file(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        insert_request_record(&pool, company, "2026-02-15T12:00:00Z").await;
        insert_request_record(&pool, company, "2026-03-15T12:00:00Z").await;

        let all = export_company(&pool, company).await.unwrap();
        let pages = walk(&pool, company).await;

        assert_eq!(texts(&all), expected(&[(WITHOUT_RECORDS, &[])]));
        assert_eq!(
            pages,
            [(expected(&[(WITHOUT_RECORDS, &[])]), false)].to_vec()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn pages_through_rows_that_fill_the_last_page_exactly(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        at_the_same_time(&pool, company, "2026-02-15T12:00:00Z", 6).await;
        let mut conn = pool.acquire().await.unwrap();
        let february = month(&mut conn, company, 0).await.unwrap().unwrap();
        let whole = change_records(&mut conn, company, &february, NonZeroU16::MAX)
            .await
            .unwrap()
            .unwrap();
        let whole = String::from_utf8(whole.bytes().to_vec()).unwrap();

        for size in [1, 2, 3, 5, 6, 7] {
            let entry = change_records(
                &mut conn,
                company,
                &february,
                NonZeroU16::new(size).unwrap(),
            )
            .await
            .unwrap()
            .unwrap();

            assert_eq!(String::from_utf8(entry.bytes().to_vec()).unwrap(), whole);
        }
        assert_eq!(column(&whole, 0).len(), 6);
    }

    #[sqlx::test(migrations = false)]
    async fn pages_through_more_records_of_the_same_time_than_one_page_holds(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        at_the_same_time(&pool, company, "2026-03-10T15:00:00Z", 2_001).await;
        let stored: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM audit.change_records WHERE company_id = $1 ORDER BY occurred_at, id",
        )
        .bind(company)
        .fetch_all(&pool)
        .await
        .unwrap();

        let (files, has_more) = export_company_page(&pool, company, 1).await.unwrap();

        assert!(!has_more);
        let files = texts(&files);
        assert_eq!(files.len(), 1);
        assert_eq!(
            column(&files[0].1, 0),
            stored.iter().map(Uuid::to_string).collect::<Vec<_>>()
        );
    }

    #[sqlx::test(migrations = false)]
    async fn leaves_a_late_record_and_an_anonymization_for_the_next_export_as_documented(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let january = Change {
            after: Some(json!({ "name": "João" })),
            ..Change::of(Some(company), "2026-01-10T12:00:00Z")
        };
        let february = Change {
            after: Some(json!({ "name": "Ana" })),
            ..Change::of(Some(company), "2026-02-10T12:00:00Z")
        };
        let late = Change::of(Some(company), "2026-01-20T12:00:00Z");
        insert(&pool, &january).await;
        insert(&pool, &february).await;

        let (first, first_has_more) = export_company_page(&pool, company, 1).await.unwrap();
        insert(&pool, &late).await;
        sqlx::query(
            "UPDATE audit.change_records
             SET after = jsonb_build_object('name', $2::text), anonymized_at = now()
             WHERE company_id = $1 AND after IS NOT NULL",
        )
        .bind(company)
        .bind(ANONYMIZED)
        .execute(&pool)
        .await
        .unwrap();
        let (second, second_has_more) = export_company_page(&pool, company, 2).await.unwrap();

        let (first, second) = (texts(&first), texts(&second));
        assert!(first_has_more);
        assert!(!second_has_more);
        assert_eq!(first.len(), 1);
        assert!(first[0].1.contains("João"));
        assert!(!first[0].1.contains(&late.id.to_string()));
        assert_eq!(second.len(), 1);
        assert!(second[0].1.contains(ANONYMIZED));
        assert!(!second[0].1.contains("Ana"));
        let (next, _) = export_company_page(&pool, company, 1).await.unwrap();
        let next = texts(&next);
        assert!(next[0].1.contains(&late.id.to_string()));
        assert!(!next[0].1.contains("João"));
    }

    #[sqlx::test(migrations = false)]
    async fn does_not_depend_on_the_time_zone_of_the_session(pool: PgPool) {
        let s = scenario(&pool).await;
        let usual = texts(&export_company(&pool, s.company).await.unwrap());
        let usual_pages = walk(&pool, s.company).await;

        for zone in ["Asia/Tokyo", "America/Sao_Paulo", "Pacific/Kiritimati"] {
            let zoned = sqlx::postgres::PgPoolOptions::new()
                .max_connections(1)
                .after_connect(move |connection, _| {
                    Box::pin(async move {
                        sqlx::query("SELECT set_config('TimeZone', $1, false)")
                            .bind(zone)
                            .execute(connection)
                            .await?;
                        Ok(())
                    })
                })
                .connect_with(pool.connect_options().as_ref().clone())
                .await
                .unwrap();
            let shown: String = sqlx::query_scalar("SHOW TimeZone")
                .fetch_one(&zoned)
                .await
                .unwrap();

            let files = texts(&export_company(&zoned, s.company).await.unwrap());
            let pages = walk(&zoned, s.company).await;

            assert_eq!(shown, zone);
            assert_eq!(files, usual, "{zone}");
            assert_eq!(pages, usual_pages, "{zone}");
            zoned.close().await;
        }
    }

    #[sqlx::test(migrations = false)]
    async fn guards_every_stored_text_that_starts_like_a_formula(pool: PgPool) {
        migrate(&pool).await;
        let company = Uuid::now_v7();
        let change = Change {
            action: "+cmd|' /C calc'!A0",
            entity: ("\r=1", Uuid::now_v7()),
            ..Change::of(Some(company), "2026-03-01T13:00:00Z")
        };
        insert(&pool, &change).await;

        let files = texts(&export_company(&pool, company).await.unwrap());

        assert_eq!(
            files[0].1,
            csv(&[format!(
                "{};01/03/2026 10:00:00;;Sistema;;'+cmd|' /C calc'!A0;\"'\r=1\";{};;",
                change.id, change.entity.1
            )])
        );
    }
}
