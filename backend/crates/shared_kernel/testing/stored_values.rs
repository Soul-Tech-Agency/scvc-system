#[allow(unused_macros)]
macro_rules! all {
    ($ty:ident) => {
        $ty::ALL.iter().map(|value| value.as_str())
    };
}

#[allow(unused_macros)]
macro_rules! variants {
    ($ty:ident: $($variant:ident $(($($args:tt)*))? $({$($fields:tt)*})?),+ $(,)?) => {{
        #[allow(dead_code)]
        fn exhaustive(value: &$ty) {
            match value {
                $($ty::$variant { .. } => {})+
            }
        }
        [$($ty::$variant $(($($args)*))? $({$($fields)*})?),+]
    }};
}

struct StoredValues {
    pool: sqlx::PgPool,
    refused: Vec<String>,
}

#[allow(dead_code)]
impl StoredValues {
    fn new(pool: sqlx::PgPool) -> Self {
        Self {
            pool,
            refused: Vec::new(),
        }
    }

    async fn column<'a>(&mut self, target: &str, values: impl IntoIterator<Item = &'a str>) {
        self.row(target, values, &[]).await;
    }

    async fn row<'a>(
        &mut self,
        target: &str,
        values: impl IntoIterator<Item = &'a str>,
        with: &[(&str, Option<&str>)],
    ) {
        let (table, column) = target.rsplit_once('.').unwrap();
        let names: Vec<&str> = std::iter::once(column)
            .chain(with.iter().map(|(name, _)| *name))
            .collect();
        let checks: Vec<(String, String, Vec<String>)> = sqlx::query_as(
            "SELECT c.conname::text, pg_get_expr(c.conbin, c.conrelid),
                    ARRAY(SELECT a.attname::text FROM pg_attribute a
                          WHERE a.attrelid = c.conrelid AND a.attnum = ANY (c.conkey))
             FROM pg_constraint c
             WHERE c.conrelid = $1::regclass AND c.contype = 'c'
             ORDER BY c.conname",
        )
        .bind(table)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        let placeholders: Vec<String> = (1..=names.len())
            .map(|position| format!("${position}::text"))
            .collect();
        let queries: Vec<(String, String)> = checks
            .into_iter()
            .filter(|(_, _, columns)| {
                columns.iter().any(|name| name == column)
                    && columns.iter().all(|name| names.contains(&name.as_str()))
            })
            .map(|(constraint, expression, _)| {
                let query = format!(
                    "SELECT COALESCE(({expression}), true) FROM (VALUES ({})) AS v (\"{}\")",
                    placeholders.join(", "),
                    names.join("\", \""),
                );
                (constraint, query)
            })
            .collect();
        let mut guarded = false;
        for value in values.into_iter().chain(["?"]) {
            for (constraint, query) in &queries {
                let mut check =
                    sqlx::query_scalar::<_, bool>(sqlx::AssertSqlSafe(query.clone())).bind(value);
                for (_, other) in with {
                    check = check.bind(*other);
                }
                if check.fetch_one(&self.pool).await.unwrap() {
                    continue;
                }
                if value == "?" {
                    guarded = true;
                } else {
                    self.refused
                        .push(format!("{constraint}: {target} refuses '{value}'"));
                }
            }
        }
        if !guarded {
            self.refused
                .push(format!("{target}: no CHECK list found for this column"));
        }
    }

    async fn mentions<'a>(
        &mut self,
        table: &str,
        constraint: &str,
        values: impl IntoIterator<Item = &'a str>,
    ) {
        let definition: String = sqlx::query_scalar(
            "SELECT pg_get_constraintdef(oid) FROM pg_constraint
             WHERE conrelid = $1::regclass AND conname = $2",
        )
        .bind(table)
        .bind(constraint)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        for value in values {
            if !definition.contains(&format!("'{value}'")) {
                self.refused
                    .push(format!("{constraint}: {table} refuses '{value}'"));
            }
        }
    }

    fn assert(self) {
        assert!(self.refused.is_empty(), "\n{}", self.refused.join("\n"));
    }
}
