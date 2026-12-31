mod labels;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use shared_kernel::{DomainError, RepositoryError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::corrupt;
use crate::enterprise::value_objects::crop::Crop;
use crate::enterprise::value_objects::grain_debt_action_kind::GrainDebtActionKind;
use crate::enterprise::value_objects::harvest_season::HarvestSeason;
use crate::enterprise::value_objects::movement::origin::OriginKind;
use crate::enterprise::value_objects::product::category::ProductCategory;
use crate::enterprise::value_objects::product::measurement_unit::MeasurementUnit;

const PRODUCTS: &str = "estoque/produtos.csv";
const HARVESTS: &str = "estoque/safras.csv";
const MOVEMENTS: &str = "estoque/movimentos.csv";
const MOVEMENT_LINES: &str = "estoque/linhas_dos_movimentos.csv";
const BALANCES: &str = "estoque/saldos.csv";
const GRAIN_DEBT_ACTIONS: &str = "estoque/acoes_dividas_de_grao.csv";

pub async fn export_company(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let files = vec![
        products(&mut tx, company_id).await?,
        harvests(&mut tx, company_id).await?,
        movements(&mut tx, company_id).await?,
        movement_lines(&mut tx, company_id).await?,
        balances(&mut tx, company_id).await?,
        grain_debt_actions(&mut tx, company_id).await?,
    ];
    tx.commit().await?;
    Ok(files)
}

#[derive(sqlx::FromRow)]
struct ProductRow {
    id: Uuid,
    name: String,
    category: String,
    subcategory: Option<String>,
    unit: String,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    residue_product_id: Option<Uuid>,
    package_grams: Option<i64>,
}

async fn products(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<ProductRow> = sqlx::query_as(
        "SELECT id, name, category, subcategory, unit, created_at, deleted_at, residue_product_id,
                package_grams
         FROM inventory.products
         WHERE company_id = $1
         ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Categoria",
        "Tipo",
        "Unidade",
        "Criado em",
        "Removido em",
        "Id do produto do resíduo",
        "Quilos por embalagem",
    ]);
    for row in rows {
        let category =
            ProductCategory::new(&row.category, row.subcategory.as_deref()).map_err(corrupt)?;
        let unit: MeasurementUnit = row.unit.parse().map_err(corrupt)?;
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.name),
            CsvField::text(labels::category(category)),
            labels::sub_item(category)
                .map(CsvField::text)
                .unwrap_or_default(),
            CsvField::text(labels::unit(unit)),
            CsvField::date_time(row.created_at),
            row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
            row.residue_product_id
                .map(CsvField::uuid)
                .unwrap_or_default(),
            row.package_grams
                .map(|grams| CsvField::quantity(grams, 3))
                .unwrap_or_default(),
        ]);
    }
    csv.finish(PRODUCTS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct HarvestRow {
    id: Uuid,
    name: String,
    crop: String,
    season: Option<String>,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

async fn harvests(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<HarvestRow> = sqlx::query_as(
        "SELECT id, name, crop, season, starts_on, ends_on, created_at, deleted_at
         FROM inventory.harvests
         WHERE company_id = $1
         ORDER BY created_at, id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Nome",
        "Cultura",
        "Tipo",
        "Início",
        "Fim",
        "Criada em",
        "Removida em",
    ]);
    for row in rows {
        let crop: Crop = row.crop.parse().map_err(corrupt)?;
        let season = row
            .season
            .as_deref()
            .map(str::parse::<HarvestSeason>)
            .transpose()
            .map_err(corrupt)?;
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(row.name),
            CsvField::text(labels::crop(crop)),
            season
                .map(|season| CsvField::text(labels::season(season)))
                .unwrap_or_default(),
            CsvField::date(row.starts_on),
            CsvField::date(row.ends_on),
            CsvField::date_time(row.created_at),
            row.deleted_at.map(CsvField::date_time).unwrap_or_default(),
        ]);
    }
    csv.finish(HARVESTS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct MovementRow {
    id: Uuid,
    company_id: Uuid,
    kind: String,
    origin: String,
    origin_id: Option<Uuid>,
    transfer_purpose: Option<String>,
    reason: Option<String>,
    counterparty_id: Option<Uuid>,
    used_in_harvest_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
    reversed_by_id: Option<Uuid>,
}

async fn movements(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<MovementRow> = sqlx::query_as(
        "SELECT m.id, m.company_id, m.kind, m.origin, m.origin_id, m.transfer_purpose, m.reason,
                m.counterparty_id, m.used_in_harvest_id, m.occurred_at, m.created_at,
                r.id AS reversed_by_id
         FROM inventory.movements m
         LEFT JOIN inventory.movements r ON r.origin = 'reversal' AND r.origin_id = m.id
         WHERE EXISTS (
           SELECT 1 FROM inventory.movement_lines l
           WHERE l.movement_id = m.id AND l.company_id = $1)
         ORDER BY m.created_at, m.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Id da companhia",
        "Tipo",
        "Origem",
        "Id da origem",
        "Objetivo da transferência",
        "Motivo",
        "Id do comprador",
        "Id da safra de uso",
        "Aconteceu em",
        "Registrado em",
        "Id do estorno",
    ]);
    for row in rows {
        let kind: MovementKind = row.kind.parse().map_err(corrupt)?;
        let origin: OriginKind = row.origin.parse().map_err(corrupt)?;
        let purpose = row
            .transfer_purpose
            .as_deref()
            .map(str::parse::<TransferPurpose>)
            .transpose()
            .map_err(corrupt)?;
        csv.row([
            CsvField::uuid(row.id),
            CsvField::uuid(row.company_id),
            CsvField::text(labels::kind(kind)),
            CsvField::text(labels::origin(origin)),
            row.origin_id.map(CsvField::uuid).unwrap_or_default(),
            purpose
                .map(|purpose| CsvField::text(labels::purpose(purpose)))
                .unwrap_or_default(),
            row.reason.map(CsvField::text).unwrap_or_default(),
            row.counterparty_id.map(CsvField::uuid).unwrap_or_default(),
            row.used_in_harvest_id
                .map(CsvField::uuid)
                .unwrap_or_default(),
            CsvField::date_time(row.occurred_at),
            CsvField::date_time(row.created_at),
            row.reversed_by_id.map(CsvField::uuid).unwrap_or_default(),
        ]);
    }
    csv.finish(MOVEMENTS).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct LineRow {
    movement_id: Uuid,
    line: i16,
    company_id: Uuid,
    product_id: Option<Uuid>,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    cost: i64,
    category: Option<String>,
    subcategory: Option<String>,
    unit: Option<String>,
}

async fn movement_lines(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<LineRow> = sqlx::query_as(
        "SELECT l.movement_id, l.line, l.company_id,
                CASE WHEN l.company_id = $1 THEN l.product_id END AS product_id,
                CASE WHEN l.company_id = $1 THEN l.owner_id END AS owner_id,
                CASE WHEN l.company_id = $1 THEN l.harvest_id END AS harvest_id,
                l.quantity, l.cost, own.category, own.subcategory, own.unit
         FROM inventory.movements m
         JOIN inventory.movement_lines l ON l.movement_id = m.id
         LEFT JOIN LATERAL (
           SELECT p.category, p.subcategory, p.unit
           FROM inventory.movement_lines o
           JOIN inventory.products p ON p.id = o.product_id AND p.company_id = o.company_id
           WHERE o.movement_id = m.id AND o.company_id = $1
           ORDER BY o.line
           LIMIT 1) own ON true
         WHERE EXISTS (
           SELECT 1 FROM inventory.movement_lines v
           WHERE v.movement_id = m.id AND v.company_id = $1)
         ORDER BY m.created_at, m.id, l.line",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id do movimento",
        "Linha",
        "Id da companhia",
        "Id do produto",
        "Id do dono",
        "Id da safra",
        "Unidade",
        "Quantidade",
        "Custo",
    ]);
    for row in rows {
        let measure = Measure::read(
            row.category.as_deref(),
            row.subcategory.as_deref(),
            row.unit.as_deref(),
        )?;
        csv.row([
            CsvField::uuid(row.movement_id),
            CsvField::integer(i64::from(row.line)),
            CsvField::uuid(row.company_id),
            row.product_id.map(CsvField::uuid).unwrap_or_default(),
            row.owner_id.map(CsvField::uuid).unwrap_or_default(),
            row.harvest_id.map(CsvField::uuid).unwrap_or_default(),
            CsvField::text(labels::unit(measure.unit)),
            measure.quantity(row.quantity),
            measure.money(row.cost),
        ]);
    }
    csv.finish(MOVEMENT_LINES).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct BalanceRow {
    product_id: Uuid,
    owner_id: Option<Uuid>,
    harvest_id: Option<Uuid>,
    quantity: i64,
    value: i64,
    category: Option<String>,
    subcategory: Option<String>,
    unit: Option<String>,
}

async fn balances(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<BalanceRow> = sqlx::query_as(
        "SELECT b.product_id, b.owner_id, b.harvest_id, b.quantity, b.value,
                p.category, p.subcategory, p.unit
         FROM inventory.stock_balances b
         LEFT JOIN inventory.products p ON p.id = b.product_id AND p.company_id = b.company_id
         WHERE b.company_id = $1
         ORDER BY p.created_at, b.product_id, b.owner_id NULLS FIRST, b.harvest_id NULLS FIRST",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id do produto",
        "Id do dono",
        "Id da safra",
        "Unidade",
        "Quantidade",
        "Valor",
        "Custo médio",
    ]);
    for row in rows {
        let measure = Measure::read(
            row.category.as_deref(),
            row.subcategory.as_deref(),
            row.unit.as_deref(),
        )?;
        csv.row([
            CsvField::uuid(row.product_id),
            row.owner_id.map(CsvField::uuid).unwrap_or_default(),
            row.harvest_id.map(CsvField::uuid).unwrap_or_default(),
            CsvField::text(labels::unit(measure.unit)),
            measure.quantity(row.quantity),
            measure.money(row.value),
            measure
                .average_cost(row.value, row.quantity)
                .map(CsvField::money)
                .unwrap_or_default(),
        ]);
    }
    csv.finish(BALANCES).map_err(corrupt)
}

#[derive(sqlx::FromRow)]
struct GrainDebtActionRow {
    id: Uuid,
    kind: String,
    owner_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    from_harvest_id: Option<Uuid>,
    quantity: i64,
    price_per_sack: Option<i64>,
    due_on: Option<NaiveDate>,
    reference_price_per_sack: Option<i64>,
    reason: Option<String>,
    movement_id: Uuid,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    reversal_movement_id: Option<Uuid>,
    reversed_by: Option<Uuid>,
    reversed_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
    category: Option<String>,
    subcategory: Option<String>,
    unit: Option<String>,
}

async fn grain_debt_actions(
    conn: &mut PgConnection,
    company_id: Uuid,
) -> Result<ExportEntry, RepositoryError> {
    let rows: Vec<GrainDebtActionRow> = sqlx::query_as(
        "SELECT a.id, a.kind, a.owner_id, a.product_id, a.harvest_id, a.from_harvest_id,
                a.quantity, a.price_per_sack, a.due_on, a.reference_price_per_sack, a.reason,
                a.movement_id, a.created_by, a.created_at, a.reversal_movement_id,
                a.reversed_by, a.reversed_at,
                COALESCE(a.reversal_reason, r.reason) AS reversal_reason,
                p.category, p.subcategory, p.unit
         FROM inventory.grain_debt_actions a
         LEFT JOIN inventory.products p ON p.id = a.product_id AND p.company_id = a.company_id
         LEFT JOIN inventory.movements r
           ON r.id = a.reversal_movement_id AND r.company_id = a.company_id
         WHERE a.company_id = $1
         ORDER BY a.created_at, a.id",
    )
    .bind(company_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut csv = CsvWriter::new([
        "Id",
        "Ação",
        "Id do parceiro",
        "Id do produto",
        "Id da safra",
        "Id da safra de origem",
        "Unidade",
        "Quantidade",
        "Preço por saca",
        "Vencimento",
        "Preço da lousa",
        "Motivo",
        "Id de quem registrou",
        "Registrado em",
        "Id do movimento",
        "Id do estorno",
        "Id de quem estornou",
        "Estornado em",
        "Motivo do estorno",
    ]);
    for row in rows {
        let kind: GrainDebtActionKind = row.kind.parse().map_err(corrupt)?;
        let measure = Measure::read(
            row.category.as_deref(),
            row.subcategory.as_deref(),
            row.unit.as_deref(),
        )?;
        csv.row([
            CsvField::uuid(row.id),
            CsvField::text(labels::grain_debt_action(kind)),
            CsvField::uuid(row.owner_id),
            CsvField::uuid(row.product_id),
            row.harvest_id.map(CsvField::uuid).unwrap_or_default(),
            row.from_harvest_id.map(CsvField::uuid).unwrap_or_default(),
            CsvField::text(labels::unit(measure.unit)),
            measure.quantity(row.quantity),
            row.price_per_sack.map(CsvField::money).unwrap_or_default(),
            row.due_on.map(CsvField::date).unwrap_or_default(),
            row.reference_price_per_sack
                .map(CsvField::money)
                .unwrap_or_default(),
            row.reason.map(CsvField::text).unwrap_or_default(),
            CsvField::uuid(row.created_by),
            CsvField::date_time(row.created_at),
            CsvField::uuid(row.movement_id),
            row.reversal_movement_id
                .map(CsvField::uuid)
                .unwrap_or_default(),
            row.reversed_by.map(CsvField::uuid).unwrap_or_default(),
            row.reversed_at.map(CsvField::date_time).unwrap_or_default(),
            row.reversal_reason.map(CsvField::text).unwrap_or_default(),
        ]);
    }
    csv.finish(GRAIN_DEBT_ACTIONS).map_err(corrupt)
}

struct Measure {
    grain: bool,
    unit: MeasurementUnit,
}

impl Measure {
    fn read(
        category: Option<&str>,
        subcategory: Option<&str>,
        unit: Option<&str>,
    ) -> Result<Self, RepositoryError> {
        let (Some(category), Some(unit)) = (category, unit) else {
            return Err(corrupt(DomainError::Invalid {
                field: "product_id",
                message: "O produto do estoque não foi encontrado.".to_string(),
            }));
        };
        Ok(Self {
            grain: ProductCategory::new(category, subcategory)
                .map_err(corrupt)?
                .is_grain(),
            unit: unit.parse().map_err(corrupt)?,
        })
    }

    fn quantity(&self, value: i64) -> CsvField<'static> {
        let decimals = match self.unit {
            MeasurementUnit::Kilogram | MeasurementUnit::Liter => 3,
            MeasurementUnit::Unit => 0,
        };
        CsvField::quantity(value, decimals)
    }

    fn money(&self, cents: i64) -> CsvField<'static> {
        if self.grain {
            return CsvField::empty();
        }
        CsvField::money(cents)
    }

    fn average_cost(&self, value: i64, quantity: i64) -> Option<i64> {
        if self.grain || quantity == 0 {
            return None;
        }
        let numerator = i128::from(value) * i128::from(self.unit.smallest_units());
        let denominator = i128::from(quantity);
        i64::try_from((2 * numerator + denominator) / (2 * denominator)).ok()
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Duration, NaiveDate, Utc};
    use shared_kernel::export::ExportEntry;
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::export_company;
    use crate::infra::database::testing::migrate;

    const BOM: &str = "\u{feff}";

    type Line = (Uuid, Uuid, Option<Uuid>, Option<Uuid>, i64, i64);

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn csv(lines: &[String]) -> String {
        format!("{BOM}{}\r\n", lines.join("\r\n"))
    }

    fn file(entries: &[ExportEntry], path: &str) -> String {
        let entry = entries.iter().find(|entry| entry.path() == path).unwrap();
        String::from_utf8(entry.bytes().to_vec()).unwrap()
    }

    fn first_column(text: &str) -> Vec<String> {
        text.trim_start_matches(BOM)
            .split("\r\n")
            .skip(1)
            .filter(|line| !line.is_empty())
            .map(|line| line.split(';').next().unwrap().to_string())
            .collect()
    }

    #[derive(Default)]
    struct MovementSeed<'a> {
        company_id: Uuid,
        kind: &'a str,
        origin: &'a str,
        origin_id: Option<Uuid>,
        transfer_purpose: Option<&'a str>,
        reason: Option<&'a str>,
        counterparty_id: Option<Uuid>,
        used_in_harvest_id: Option<Uuid>,
        occurred_at: &'a str,
        lines: Vec<Line>,
    }

    struct Seed<'a> {
        pool: &'a PgPool,
    }

    impl Seed<'_> {
        async fn product(
            &self,
            company_id: Uuid,
            name: &str,
            kind: (&str, Option<&str>, &str),
            created_at: &str,
            deleted_at: Option<&str>,
        ) -> Uuid {
            let id = Uuid::now_v7();
            let (category, subcategory, unit) = kind;
            sqlx::query(
                "INSERT INTO inventory.products
                   (id, company_id, name, normalized_name, category, subcategory, unit, created_at,
                    deleted_at)
                 VALUES ($1, $2, $3, lower($3), $4, $5, $6, $7, $8)",
            )
            .bind(id)
            .bind(company_id)
            .bind(name)
            .bind(category)
            .bind(subcategory)
            .bind(unit)
            .bind(at(created_at))
            .bind(deleted_at.map(at))
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn harvest(
            &self,
            company_id: Uuid,
            name: &str,
            period: (&str, &str),
            created_at: &str,
            deleted_at: Option<&str>,
        ) -> Uuid {
            let id = Uuid::now_v7();
            sqlx::query(
                "INSERT INTO inventory.harvests
                   (id, company_id, name, crop, starts_on, ends_on, created_at, deleted_at)
                 VALUES ($1, $2, $3, 'soybean', $4, $5, $6, $7)",
            )
            .bind(id)
            .bind(company_id)
            .bind(name)
            .bind(day(period.0))
            .bind(day(period.1))
            .bind(at(created_at))
            .bind(deleted_at.map(at))
            .execute(self.pool)
            .await
            .unwrap();
            id
        }

        async fn movement(&self, seed: MovementSeed<'_>) -> Uuid {
            let id = Uuid::now_v7();
            let occurred_at = at(seed.occurred_at);
            sqlx::query(
                "INSERT INTO inventory.movements
                   (id, company_id, kind, origin, origin_id, transfer_purpose, reason,
                    counterparty_id, used_in_harvest_id, occurred_at, created_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            )
            .bind(id)
            .bind(seed.company_id)
            .bind(seed.kind)
            .bind(seed.origin)
            .bind(seed.origin_id)
            .bind(seed.transfer_purpose)
            .bind(seed.reason)
            .bind(seed.counterparty_id)
            .bind(seed.used_in_harvest_id)
            .bind(occurred_at)
            .bind(occurred_at + Duration::minutes(1))
            .execute(self.pool)
            .await
            .unwrap();
            for (index, (company_id, product_id, owner_id, harvest_id, quantity, cost)) in
                seed.lines.into_iter().enumerate()
            {
                sqlx::query(
                    "INSERT INTO inventory.movement_lines
                       (movement_id, line, company_id, product_id, owner_id, harvest_id, quantity,
                        cost)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                )
                .bind(id)
                .bind(i16::try_from(index + 1).unwrap())
                .bind(company_id)
                .bind(product_id)
                .bind(owner_id)
                .bind(harvest_id)
                .bind(quantity)
                .bind(cost)
                .execute(self.pool)
                .await
                .unwrap();
            }
            id
        }

        async fn balance(
            &self,
            company_id: Uuid,
            product_id: Uuid,
            owner_id: Option<Uuid>,
            harvest_id: Option<Uuid>,
            quantity: i64,
            value: i64,
        ) {
            sqlx::query(
                "INSERT INTO inventory.stock_balances
                   (company_id, product_id, owner_id, harvest_id, quantity, value)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(company_id)
            .bind(product_id)
            .bind(owner_id)
            .bind(harvest_id)
            .bind(quantity)
            .bind(value)
            .execute(self.pool)
            .await
            .unwrap();
        }
    }

    struct Scenario {
        company: Uuid,
        other: Uuid,
        producer: Uuid,
        buyer: Uuid,
        ticket: Uuid,
        sale_ticket: Uuid,
        purchase: Uuid,
        input_purchase: Uuid,
        soy: Uuid,
        diesel: Uuid,
        bolt: Uuid,
        tarp: Uuid,
        other_soy: Uuid,
        harvest: Uuid,
        old_harvest: Uuid,
        other_harvest: Uuid,
        received: Uuid,
        bought: Uuid,
        sent: Uuid,
        arrived: Uuid,
        sold: Uuid,
        fueled: Uuid,
        used: Uuid,
        bolts: Uuid,
        reversal: Uuid,
        foreign: Uuid,
    }

    async fn scenario(pool: &PgPool) -> Scenario {
        migrate(pool).await;
        let seed = Seed { pool };
        let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
        let (producer, buyer) = (Uuid::now_v7(), Uuid::now_v7());
        let (ticket, sale_ticket) = (Uuid::now_v7(), Uuid::now_v7());
        let (purchase, input_purchase) = (Uuid::now_v7(), Uuid::now_v7());

        let soy = seed
            .product(
                company,
                "Soja",
                ("grain", Some("soybean"), "kilogram"),
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;
        let diesel = seed
            .product(
                company,
                "Diesel S10",
                ("fuel", Some("diesel_s10"), "liter"),
                "2026-03-01T12:01:00Z",
                None,
            )
            .await;
        let bolt = seed
            .product(
                company,
                "Parafuso 10mm",
                ("parts", Some("fastener"), "unit"),
                "2026-03-01T12:02:00Z",
                Some("2026-03-12T15:30:00Z"),
            )
            .await;
        let tarp = seed
            .product(
                company,
                "=Lona velha",
                ("other", None, "unit"),
                "2026-03-01T12:03:00Z",
                None,
            )
            .await;
        let other_soy = seed
            .product(
                other,
                "Soja",
                ("grain", Some("soybean"), "kilogram"),
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;

        let harvest = seed
            .harvest(
                company,
                "Soja 2025/26",
                ("2025-09-01", "2026-04-30"),
                "2026-03-01T12:10:00Z",
                None,
            )
            .await;
        let old_harvest = seed
            .harvest(
                company,
                "Soja 2024/25",
                ("2024-09-01", "2025-04-30"),
                "2026-03-01T12:11:00Z",
                Some("2026-03-02T12:00:00Z"),
            )
            .await;
        let other_harvest = seed
            .harvest(
                other,
                "Soja 2025/26",
                ("2025-09-01", "2026-04-30"),
                "2026-03-01T12:10:00Z",
                None,
            )
            .await;

        let foreign = seed
            .movement(MovementSeed {
                company_id: other,
                kind: "entry",
                origin: "manual",
                occurred_at: "2026-03-02T12:00:00Z",
                lines: vec![(other, other_soy, None, None, 1_000_000, 0)],
                ..MovementSeed::default()
            })
            .await;
        let received = seed
            .movement(MovementSeed {
                company_id: company,
                kind: "entry",
                origin: "ticket",
                origin_id: Some(ticket),
                occurred_at: "2026-03-03T02:30:00Z",
                lines: vec![(company, soy, Some(producer), Some(harvest), 18_000_500, 0)],
                ..MovementSeed::default()
            })
            .await;
        let bought = seed
            .movement(MovementSeed {
                company_id: company,
                kind: "transfer",
                origin: "purchase",
                origin_id: Some(purchase),
                transfer_purpose: Some("purchase"),
                occurred_at: "2026-03-04T12:00:00Z",
                lines: vec![
                    (company, soy, Some(producer), Some(harvest), -18_000_500, 0),
                    (company, soy, None, Some(harvest), 18_000_500, 0),
                ],
                ..MovementSeed::default()
            })
            .await;
        let sent = seed
            .movement(MovementSeed {
                company_id: company,
                kind: "transfer",
                origin: "manual",
                occurred_at: "2026-03-05T12:00:00Z",
                lines: vec![
                    (company, soy, None, Some(harvest), -500_000, 0),
                    (other, other_soy, None, Some(other_harvest), 500_000, 0),
                ],
                ..MovementSeed::default()
            })
            .await;
        let arrived = seed
            .movement(MovementSeed {
                company_id: other,
                kind: "transfer",
                origin: "manual",
                occurred_at: "2026-03-06T12:00:00Z",
                lines: vec![
                    (other, other_soy, None, None, -250_000, 0),
                    (company, soy, None, Some(harvest), 250_000, 0),
                ],
                ..MovementSeed::default()
            })
            .await;
        let sold = seed
            .movement(MovementSeed {
                company_id: company,
                kind: "exit",
                origin: "ticket",
                origin_id: Some(sale_ticket),
                counterparty_id: Some(buyer),
                occurred_at: "2026-03-07T12:00:00Z",
                lines: vec![(company, soy, None, Some(harvest), -1_000_000, 0)],
                ..MovementSeed::default()
            })
            .await;
        let fueled = seed
            .movement(MovementSeed {
                company_id: company,
                kind: "entry",
                origin: "manual",
                reason: Some("Estoque inicial; tanque 1"),
                occurred_at: "2026-03-08T12:00:00Z",
                lines: vec![(company, diesel, None, None, 2_000_000, 1_200_000)],
                ..MovementSeed::default()
            })
            .await;
        let used = seed
            .movement(MovementSeed {
                company_id: company,
                kind: "exit",
                origin: "manual",
                used_in_harvest_id: Some(harvest),
                occurred_at: "2026-03-09T12:00:00Z",
                lines: vec![(company, diesel, None, None, -1_200_000, -732_000)],
                ..MovementSeed::default()
            })
            .await;
        let bolts = seed
            .movement(MovementSeed {
                company_id: company,
                kind: "entry",
                origin: "input_purchase",
                origin_id: Some(input_purchase),
                occurred_at: "2026-03-10T12:00:00Z",
                lines: vec![(company, bolt, None, None, 40, 49_600)],
                ..MovementSeed::default()
            })
            .await;
        let reversal = seed
            .movement(MovementSeed {
                company_id: company,
                kind: "reversal",
                origin: "reversal",
                origin_id: Some(bolts),
                occurred_at: "2026-03-11T12:00:00Z",
                lines: vec![(company, bolt, None, None, -40, -49_600)],
                ..MovementSeed::default()
            })
            .await;

        seed.balance(company, bolt, None, None, 0, 0).await;
        seed.balance(company, diesel, None, None, 800_000, 468_000)
            .await;
        seed.balance(company, soy, Some(producer), Some(harvest), 0, 0)
            .await;
        seed.balance(company, soy, None, Some(harvest), 16_750_500, 0)
            .await;
        seed.balance(other, other_soy, None, Some(other_harvest), 500_000, 0)
            .await;
        seed.balance(other, other_soy, None, None, 750_000, 0).await;

        Scenario {
            company,
            other,
            producer,
            buyer,
            ticket,
            sale_ticket,
            purchase,
            input_purchase,
            soy,
            diesel,
            bolt,
            tarp,
            other_soy,
            harvest,
            old_harvest,
            other_harvest,
            received,
            bought,
            sent,
            arrived,
            sold,
            fueled,
            used,
            bolts,
            reversal,
            foreign,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_products_with_the_removed_ones_and_their_words(pool: PgPool) {
        let s = scenario(&pool).await;
        sqlx::query("UPDATE inventory.products SET residue_product_id = $1 WHERE id = $2")
            .bind(s.tarp)
            .bind(s.soy)
            .execute(&pool)
            .await
            .unwrap();
        let seed = Seed { pool: &pool }
            .product(
                s.company,
                "Semente Exemplo",
                ("seed", Some("corn"), "kilogram"),
                "2026-03-01T12:04:00Z",
                None,
            )
            .await;
        sqlx::query("UPDATE inventory.products SET package_grams = 20500 WHERE id = $1")
            .bind(seed)
            .execute(&pool)
            .await
            .unwrap();

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            file(&files, "estoque/produtos.csv"),
            csv(&[
                "Id;Nome;Categoria;Tipo;Unidade;Criado em;Removido em;Id do produto do resíduo;\
                 Quilos por embalagem"
                    .to_string(),
                format!("{};Soja;Grãos;Soja;kg;01/03/2026 09:00;;{};", s.soy, s.tarp),
                format!(
                    "{};Diesel S10;Combustíveis;Diesel S10;L;01/03/2026 09:01;;;",
                    s.diesel
                ),
                format!(
                    "{};Parafuso 10mm;Peças e manutenção;Parafusos e fixadores;un;\
                     01/03/2026 09:02;12/03/2026 12:30;;",
                    s.bolt
                ),
                format!("{};'=Lona velha;Outros;;un;01/03/2026 09:03;;;", s.tarp),
                format!("{seed};Semente Exemplo;Sementes;Milho;kg;01/03/2026 09:04;;;20,5"),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_harvests_with_the_removed_ones(pool: PgPool) {
        let s = scenario(&pool).await;
        sqlx::query("UPDATE inventory.harvests SET season = 'second' WHERE id = $1")
            .bind(s.harvest)
            .execute(&pool)
            .await
            .unwrap();

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            file(&files, "estoque/safras.csv"),
            csv(&[
                "Id;Nome;Cultura;Tipo;Início;Fim;Criada em;Removida em".to_string(),
                format!(
                    "{};Soja 2025/26;Soja;2ª safra (safrinha);01/09/2025;30/04/2026;01/03/2026 09:10;",
                    s.harvest
                ),
                format!(
                    "{};Soja 2024/25;Soja;;01/09/2024;30/04/2025;01/03/2026 09:11;\
                     02/03/2026 09:00",
                    s.old_harvest
                ),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_every_movement_with_a_line_in_the_company_in_brasilia_time(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.company).await.unwrap();

        let (a, b) = (s.company, s.other);
        assert_eq!(
            file(&files, "estoque/movimentos.csv"),
            csv(&[
                "Id;Id da companhia;Tipo;Origem;Id da origem;Objetivo da transferência;Motivo;\
                 Id do comprador;Id da safra de uso;Aconteceu em;Registrado em;Id do estorno"
                    .to_string(),
                format!(
                    "{};{a};Entrada;Ticket;{};;;;;02/03/2026 23:30;02/03/2026 23:31;",
                    s.received, s.ticket
                ),
                format!(
                    "{};{a};Transferência;Compra;{};Compra;;;;04/03/2026 09:00;04/03/2026 09:01;",
                    s.bought, s.purchase
                ),
                format!(
                    "{};{a};Transferência;Manual;;;;;;05/03/2026 09:00;05/03/2026 09:01;",
                    s.sent
                ),
                format!(
                    "{};{b};Transferência;Manual;;;;;;06/03/2026 09:00;06/03/2026 09:01;",
                    s.arrived
                ),
                format!(
                    "{};{a};Saída;Ticket;{};;;{};;07/03/2026 09:00;07/03/2026 09:01;",
                    s.sold, s.sale_ticket, s.buyer
                ),
                format!(
                    "{};{a};Entrada;Manual;;;\"Estoque inicial; tanque 1\";;;08/03/2026 09:00;\
                     08/03/2026 09:01;",
                    s.fueled
                ),
                format!(
                    "{};{a};Saída;Manual;;;;;{};09/03/2026 09:00;09/03/2026 09:01;",
                    s.used, s.harvest
                ),
                format!(
                    "{};{a};Entrada;Compra de insumo;{};;;;;10/03/2026 09:00;10/03/2026 09:01;{}",
                    s.bolts, s.input_purchase, s.reversal
                ),
                format!(
                    "{};{a};Estorno;Estorno;{};;;;;11/03/2026 09:00;11/03/2026 09:01;",
                    s.reversal, s.bolts
                ),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_each_movement_line_in_its_product_unit_with_its_cost(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.company).await.unwrap();

        let (a, b) = (s.company, s.other);
        let (soy, h) = (s.soy, s.harvest);
        assert_eq!(
            file(&files, "estoque/linhas_dos_movimentos.csv"),
            csv(&[
                "Id do movimento;Linha;Id da companhia;Id do produto;Id do dono;Id da safra;\
                 Unidade;Quantidade;Custo"
                    .to_string(),
                format!("{};1;{a};{soy};{};{h};kg;18000,5;", s.received, s.producer),
                format!("{};1;{a};{soy};{};{h};kg;-18000,5;", s.bought, s.producer),
                format!("{};2;{a};{soy};;{h};kg;18000,5;", s.bought),
                format!("{};1;{a};{soy};;{h};kg;-500;", s.sent),
                format!("{};2;{b};;;;kg;500;", s.sent),
                format!("{};1;{b};;;;kg;-250;", s.arrived),
                format!("{};2;{a};{soy};;{h};kg;250;", s.arrived),
                format!("{};1;{a};{soy};;{h};kg;-1000;", s.sold),
                format!("{};1;{a};{};;;L;2000;12000,00", s.fueled, s.diesel),
                format!("{};1;{a};{};;;L;-1200;-7320,00", s.used, s.diesel),
                format!("{};1;{a};{};;;un;40;496,00", s.bolts, s.bolt),
                format!("{};1;{a};{};;;un;-40;-496,00", s.reversal, s.bolt),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_balances_with_their_value_and_average_cost(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.company).await.unwrap();

        assert_eq!(
            file(&files, "estoque/saldos.csv"),
            csv(&[
                "Id do produto;Id do dono;Id da safra;Unidade;Quantidade;Valor;Custo médio"
                    .to_string(),
                format!("{};;{};kg;16750,5;;", s.soy, s.harvest),
                format!("{};{};{};kg;0;;", s.soy, s.producer, s.harvest),
                format!("{};;;L;800;4680,00;5,85", s.diesel),
                format!("{};;;un;0;0,00;", s.bolt),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_companys_grain_below_zero_with_its_sign_and_no_value(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company = Uuid::now_v7();
        let corn = seed
            .product(
                company,
                "Milho",
                ("grain", Some("corn"), "kilogram"),
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;
        seed.balance(company, corn, None, None, -1_500, 0).await;

        let files = export_company(&pool, company).await.unwrap();

        assert_eq!(
            file(&files, "estoque/saldos.csv"),
            csv(&[
                "Id do produto;Id do dono;Id da safra;Unidade;Quantidade;Valor;Custo médio"
                    .to_string(),
                format!("{corn};;;kg;-1,5;;"),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn never_exports_another_company_data(pool: PgPool) {
        let s = scenario(&pool).await;

        let files = export_company(&pool, s.other).await.unwrap();

        assert_eq!(
            first_column(&file(&files, "estoque/produtos.csv")),
            [s.other_soy.to_string()]
        );
        assert_eq!(
            first_column(&file(&files, "estoque/safras.csv")),
            [s.other_harvest.to_string()]
        );
        assert_eq!(
            first_column(&file(&files, "estoque/movimentos.csv")),
            [s.foreign, s.sent, s.arrived].map(|id| id.to_string())
        );
        assert_eq!(
            first_column(&file(&files, "estoque/linhas_dos_movimentos.csv")),
            [s.foreign, s.sent, s.sent, s.arrived, s.arrived].map(|id| id.to_string())
        );
        assert_eq!(
            first_column(&file(&files, "estoque/saldos.csv")),
            [s.other_soy, s.other_soy].map(|id| id.to_string())
        );
        assert!(files.iter().all(|entry| {
            let text = String::from_utf8_lossy(entry.bytes());
            !text.contains(&s.soy.to_string()) && !text.contains(&s.harvest.to_string())
        }));
        let foreign = s.foreign.to_string();
        let own = export_company(&pool, s.company).await.unwrap();
        assert!(
            own.iter()
                .all(|entry| !String::from_utf8_lossy(entry.bytes()).contains(&foreign))
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_transfers_with_a_company_already_purged(pool: PgPool) {
        let s = scenario(&pool).await;
        sqlx::query(
            "WITH movements AS (DELETE FROM inventory.movements WHERE id = $2),
                  balances AS (DELETE FROM inventory.stock_balances WHERE company_id = $1),
                  harvests AS (DELETE FROM inventory.harvests WHERE company_id = $1)
             DELETE FROM inventory.products WHERE company_id = $1",
        )
        .bind(s.other)
        .bind(s.foreign)
        .execute(&pool)
        .await
        .unwrap();

        let files = export_company(&pool, s.company).await.unwrap();

        let lines = file(&files, "estoque/linhas_dos_movimentos.csv");
        let (a, b) = (s.company, s.other);
        assert!(lines.contains(&format!("{};2;{b};;;;kg;500;\r\n", s.sent)));
        assert!(lines.contains(&format!(
            "{};2;{a};{};;{};kg;250;\r\n",
            s.arrived, s.soy, s.harvest
        )));
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_zip_carries_no_product_or_harvest_id_of_the_other_company(pool: PgPool) {
        let s = scenario(&pool).await;

        for (company, hidden) in [
            (s.company, [s.other_soy, s.other_harvest]),
            (s.other, [s.soy, s.harvest]),
        ] {
            let files = export_company(&pool, company).await.unwrap();

            assert!(files.iter().all(|entry| {
                let text = String::from_utf8_lossy(entry.bytes());
                hidden.iter().all(|id| !text.contains(&id.to_string()))
            }));
        }
    }

    #[sqlx::test(migrations = false)]
    async fn exports_the_transfers_with_the_other_company_already_purged_in_either_direction(
        pool: PgPool,
    ) {
        let s = scenario(&pool).await;
        sqlx::query(
            "WITH balances AS (DELETE FROM inventory.stock_balances WHERE company_id = $1),
                  harvests AS (DELETE FROM inventory.harvests WHERE company_id = $1)
             DELETE FROM inventory.products WHERE company_id = $1",
        )
        .bind(s.company)
        .execute(&pool)
        .await
        .unwrap();

        let files = export_company(&pool, s.other).await.unwrap();

        let lines = file(&files, "estoque/linhas_dos_movimentos.csv");
        let (a, b) = (s.company, s.other);
        let (soy, h) = (s.other_soy, s.other_harvest);
        assert!(lines.contains(&format!("{};1;{a};;;;kg;-500;\r\n", s.sent)));
        assert!(lines.contains(&format!("{};2;{b};{soy};;{h};kg;500;\r\n", s.sent)));
        assert!(lines.contains(&format!("{};1;{b};{soy};;;kg;-250;\r\n", s.arrived)));
        assert!(lines.contains(&format!("{};2;{a};;;;kg;250;\r\n", s.arrived)));
        assert_eq!(
            first_column(&file(&files, "estoque/movimentos.csv")),
            [s.foreign, s.sent, s.arrived].map(|id| id.to_string())
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_without_stock_gets_every_file_with_its_header_only(pool: PgPool) {
        scenario(&pool).await;

        let files = export_company(&pool, Uuid::now_v7()).await.unwrap();

        let files: Vec<(String, String)> = files
            .into_iter()
            .map(|entry| {
                let (path, bytes) = entry.into_parts();
                (path, String::from_utf8(bytes).unwrap())
            })
            .collect();
        assert_eq!(
            files,
            [
                (
                    "estoque/produtos.csv",
                    "Id;Nome;Categoria;Tipo;Unidade;Criado em;Removido em;\
                     Id do produto do resíduo;Quilos por embalagem",
                ),
                (
                    "estoque/safras.csv",
                    "Id;Nome;Cultura;Tipo;Início;Fim;Criada em;Removida em",
                ),
                (
                    "estoque/movimentos.csv",
                    "Id;Id da companhia;Tipo;Origem;Id da origem;Objetivo da transferência;\
                     Motivo;Id do comprador;Id da safra de uso;Aconteceu em;Registrado em;\
                     Id do estorno",
                ),
                (
                    "estoque/linhas_dos_movimentos.csv",
                    "Id do movimento;Linha;Id da companhia;Id do produto;Id do dono;Id da safra;\
                     Unidade;Quantidade;Custo",
                ),
                (
                    "estoque/saldos.csv",
                    "Id do produto;Id do dono;Id da safra;Unidade;Quantidade;Valor;Custo médio",
                ),
                (
                    "estoque/acoes_dividas_de_grao.csv",
                    "Id;Ação;Id do parceiro;Id do produto;Id da safra;Id da safra de origem;\
                     Unidade;Quantidade;Preço por saca;Vencimento;Preço da lousa;Motivo;\
                     Id de quem registrou;Registrado em;Id do movimento;Id do estorno;\
                     Id de quem estornou;Estornado em;Motivo do estorno",
                ),
            ]
            .map(|(path, header)| (path.to_string(), csv(&[header.to_string()])))
        );
    }

    #[sqlx::test(migrations = false)]
    async fn reads_every_file_from_one_snapshot_even_while_the_stock_changes(pool: PgPool) {
        let s = scenario(&pool).await;
        let before = file(
            &export_company(&pool, s.company).await.unwrap(),
            "estoque/saldos.csv",
        );
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE inventory.stock_balances IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *writer)
            .await
            .unwrap();
        let export = tokio::spawn({
            let pool = pool.clone();
            let company = s.company;
            async move { export_company(&pool, company).await }
        });

        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            loop {
                let waiting: bool = sqlx::query_scalar(
                    "SELECT EXISTS (
                       SELECT 1 FROM pg_locks
                       WHERE NOT granted AND relation = 'inventory.stock_balances'::regclass)",
                )
                .fetch_one(&pool)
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
        sqlx::query(
            "UPDATE inventory.stock_balances SET quantity = 1, value = 1 WHERE company_id = $1",
        )
        .bind(s.company)
        .execute(&mut *writer)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO inventory.stock_balances (company_id, product_id, owner_id, quantity, value)
             VALUES ($1, $2, $3, 9, 9)",
        )
        .bind(s.company)
        .bind(s.tarp)
        .bind(s.producer)
        .execute(&mut *writer)
        .await
        .unwrap();
        writer.commit().await.unwrap();

        let files = export.await.unwrap().unwrap();

        assert_eq!(file(&files, "estoque/saldos.csv"), before);
        let current = file(
            &export_company(&pool, s.company).await.unwrap(),
            "estoque/saldos.csv",
        );
        assert_ne!(current, before);
    }

    #[sqlx::test(migrations = false)]
    async fn rounds_the_average_cost_half_up_in_the_products_unit(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company = Uuid::now_v7();
        let urea = seed
            .product(
                company,
                "Ureia",
                ("fertilizer", Some("urea"), "kilogram"),
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;
        let diesel = seed
            .product(
                company,
                "Diesel",
                ("fuel", Some("diesel_s10"), "liter"),
                "2026-03-01T12:01:00Z",
                None,
            )
            .await;
        let screws = seed
            .product(
                company,
                "Parafuso",
                ("parts", Some("fastener"), "unit"),
                "2026-03-01T12:02:00Z",
                None,
            )
            .await;
        let owner = |number: u128| Uuid::from_u128(number);
        let cases = [
            (urea, 1, 2_000, 1_001, "kg", "2;10,01;5,01"),
            (urea, 2, 3_000, 1_000, "kg", "3;10,00;3,33"),
            (urea, 3, 3_000, 2_000, "kg", "3;20,00;6,67"),
            (urea, 4, 1, 1, "kg", "0,001;0,01;10,00"),
            (diesel, 1, 1_500, 1, "L", "1,5;0,01;0,01"),
            (diesel, 2, 3_000, 1, "L", "3;0,01;0,00"),
            (screws, 1, 2, 1, "un", "2;0,01;0,01"),
            (screws, 2, 4, 6, "un", "4;0,06;0,02"),
            (screws, 3, 5, 0, "un", "5;0,00;0,00"),
        ];
        for (product, number, quantity, value, _, _) in cases {
            seed.balance(company, product, Some(owner(number)), None, quantity, value)
                .await;
        }

        let files = export_company(&pool, company).await.unwrap();

        let mut expected = vec![
            "Id do produto;Id do dono;Id da safra;Unidade;Quantidade;Valor;Custo médio".to_string(),
        ];
        for (product, number, _, _, unit, figures) in cases {
            expected.push(format!("{product};{};;{unit};{figures}", owner(number)));
        }
        assert_eq!(file(&files, "estoque/saldos.csv"), csv(&expected));
    }

    #[sqlx::test(migrations = false)]
    async fn writes_the_largest_quantity_and_value_without_losing_a_digit(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company = Uuid::now_v7();
        let urea = seed
            .product(
                company,
                "Ureia",
                ("fertilizer", Some("urea"), "kilogram"),
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;
        let screws = seed
            .product(
                company,
                "Parafuso",
                ("parts", Some("fastener"), "unit"),
                "2026-03-01T12:01:00Z",
                None,
            )
            .await;
        seed.balance(company, urea, None, None, i64::MAX, i64::MAX)
            .await;
        seed.balance(company, screws, None, None, i64::MAX, i64::MAX)
            .await;

        let files = export_company(&pool, company).await.unwrap();

        assert_eq!(
            file(&files, "estoque/saldos.csv"),
            csv(&[
                "Id do produto;Id do dono;Id da safra;Unidade;Quantidade;Valor;Custo médio"
                    .to_string(),
                format!("{urea};;;kg;9223372036854775,807;92233720368547758,07;10,00"),
                format!("{screws};;;un;9223372036854775807;92233720368547758,07;0,01"),
            ])
        );
    }

    #[sqlx::test(migrations = false)]
    async fn guards_names_and_reasons_against_spreadsheet_formulas(pool: PgPool) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let company = Uuid::now_v7();
        let names = [
            ("=SOMA(A1)", "'=SOMA(A1)"),
            ("+1", "'+1"),
            ("-1", "'-1"),
            ("@cmd", "'@cmd"),
            ("\tcmd", "'\tcmd"),
            ("=A1;B1", "\"'=A1;B1\""),
            ("Normal", "Normal"),
        ];
        let mut products = Vec::new();
        let mut harvests = Vec::new();
        for (index, (name, _)) in names.iter().enumerate() {
            let created_at = format!("2026-03-01T12:0{index}:00Z");
            products.push(
                seed.product(company, name, ("other", None, "unit"), &created_at, None)
                    .await,
            );
            let year = 2000 + index;
            harvests.push(
                seed.harvest(
                    company,
                    name,
                    (&format!("{year}-09-01"), &format!("{year}-12-31")),
                    &created_at,
                    None,
                )
                .await,
            );
        }
        let item = products[0];
        let reasons = [
            ("adjustment", "-ajuste", "'-ajuste", "Ajuste", 5, 100),
            ("adjustment", "=1+1", "'=1+1", "Ajuste", 5, 100),
            ("loss", "@perda", "'@perda", "Perda", -5, -100),
            (
                "loss",
                "Duas linhas\ncom \"aspas\"",
                "\"Duas linhas\ncom \"\"aspas\"\"\"",
                "Perda",
                -5,
                -100,
            ),
        ];
        let mut movements = Vec::new();
        for (index, (kind, reason, _, _, quantity, cost)) in reasons.iter().enumerate() {
            movements.push(
                seed.movement(MovementSeed {
                    company_id: company,
                    kind,
                    origin: "manual",
                    reason: Some(reason),
                    occurred_at: &format!("2026-03-02T12:0{index}:00Z"),
                    lines: vec![(company, item, None, None, *quantity, *cost)],
                    ..MovementSeed::default()
                })
                .await,
            );
        }

        let files = export_company(&pool, company).await.unwrap();

        let mut expected_products = vec![
            "Id;Nome;Categoria;Tipo;Unidade;Criado em;Removido em;Id do produto do resíduo;\
             Quilos por embalagem"
                .to_string(),
        ];
        let mut expected_harvests =
            vec!["Id;Nome;Cultura;Tipo;Início;Fim;Criada em;Removida em".to_string()];
        for (index, (_, written)) in names.iter().enumerate() {
            expected_products.push(format!(
                "{};{written};Outros;;un;01/03/2026 09:0{index};;;",
                products[index]
            ));
            let year = 2000 + index;
            expected_harvests.push(format!(
                "{};{written};Soja;;01/09/{year};31/12/{year};01/03/2026 09:0{index};",
                harvests[index]
            ));
        }
        assert_eq!(
            file(&files, "estoque/produtos.csv"),
            csv(&expected_products)
        );
        assert_eq!(file(&files, "estoque/safras.csv"), csv(&expected_harvests));
        let mut expected_movements = vec![
            "Id;Id da companhia;Tipo;Origem;Id da origem;Objetivo da transferência;Motivo;\
             Id do comprador;Id da safra de uso;Aconteceu em;Registrado em;Id do estorno"
                .to_string(),
        ];
        for (index, (_, _, written, kind, _, _)) in reasons.iter().enumerate() {
            expected_movements.push(format!(
                "{};{company};{kind};Manual;;;{written};;;02/03/2026 09:0{index};\
                 02/03/2026 09:0{};",
                movements[index],
                index + 1
            ));
        }
        assert_eq!(
            file(&files, "estoque/movimentos.csv"),
            csv(&expected_movements)
        );
        let lines = file(&files, "estoque/linhas_dos_movimentos.csv");
        assert!(lines.contains(&format!(
            "{};1;{company};{item};;;un;-5;-1,00\r\n",
            movements[2]
        )));
    }

    #[sqlx::test(migrations = false)]
    async fn exports_many_movements_in_one_pass_and_in_a_stable_order(pool: PgPool) {
        let s = scenario(&pool).await;
        let rows = 3_000;
        sqlx::query(
            "INSERT INTO inventory.movements
               (id, company_id, kind, origin, origin_id, occurred_at, created_at)
             SELECT gen_random_uuid(), $1::uuid, 'entry', 'ticket', gen_random_uuid(),
                    '2026-04-01T12:00:00Z', '2026-04-01T12:00:00Z'
             FROM generate_series(1, $2::int)",
        )
        .bind(s.company)
        .bind(rows)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO inventory.movement_lines
               (movement_id, line, company_id, product_id, owner_id, harvest_id, quantity, cost)
             SELECT id, 1, company_id, $1::uuid, $2::uuid, $3::uuid, 1500, 0
             FROM inventory.movements WHERE occurred_at = '2026-04-01T12:00:00Z'",
        )
        .bind(s.soy)
        .bind(s.producer)
        .bind(s.harvest)
        .execute(&pool)
        .await
        .unwrap();

        let files = export_company(&pool, s.company).await.unwrap();

        let ids = first_column(&file(&files, "estoque/movimentos.csv"));
        assert_eq!(ids.len(), 9 + rows as usize);
        let bulk = &ids[9..];
        assert!(bulk.windows(2).all(|pair| pair[0] < pair[1]));
        let lines = first_column(&file(&files, "estoque/linhas_dos_movimentos.csv"));
        assert_eq!(lines.len(), 12 + rows as usize);
        assert_eq!(&lines[12..], bulk);
        let again = export_company(&pool, s.company).await.unwrap();
        assert_eq!(
            file(&again, "estoque/movimentos.csv"),
            file(&files, "estoque/movimentos.csv")
        );
    }

    #[sqlx::test(migrations = false)]
    async fn gives_the_other_company_line_of_a_transfer_only_its_company_quantity_and_cost(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let (company, other, partner) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let urea = seed
            .product(
                company,
                "Ureia da matriz",
                ("fertilizer", Some("urea"), "kilogram"),
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;
        let other_urea = seed
            .product(
                other,
                "Ureia da filial",
                ("fertilizer", Some("urea"), "kilogram"),
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;
        let moved = seed
            .movement(MovementSeed {
                company_id: company,
                kind: "transfer",
                origin: "manual",
                reason: Some("Envio para a filial"),
                occurred_at: "2026-03-05T12:00:00Z",
                lines: vec![
                    (company, urea, None, None, -2_500, -1_250),
                    (other, other_urea, Some(partner), None, 2_500, 1_250),
                ],
                ..MovementSeed::default()
            })
            .await;

        let files = export_company(&pool, company).await.unwrap();

        let all: String = files
            .iter()
            .map(|entry| String::from_utf8_lossy(entry.bytes()).into_owned())
            .collect();
        assert!(!all.contains("Ureia da filial"));
        assert!(!all.contains(&other_urea.to_string()));
        assert!(!all.contains(&partner.to_string()));
        assert_eq!(
            file(&files, "estoque/linhas_dos_movimentos.csv"),
            csv(&[
                "Id do movimento;Linha;Id da companhia;Id do produto;Id do dono;Id da safra;\
                 Unidade;Quantidade;Custo"
                    .to_string(),
                format!("{moved};1;{company};{urea};;;kg;-2,5;-12,50"),
                format!("{moved};2;{other};;;;kg;2,5;12,50"),
            ])
        );
        assert_eq!(
            file(&files, "estoque/movimentos.csv"),
            csv(&[
                "Id;Id da companhia;Tipo;Origem;Id da origem;Objetivo da transferência;Motivo;\
                 Id do comprador;Id da safra de uso;Aconteceu em;Registrado em;Id do estorno"
                    .to_string(),
                format!(
                    "{moved};{company};Transferência;Manual;;;Envio para a filial;;;\
                     05/03/2026 09:00;05/03/2026 09:01;"
                ),
            ])
        );
        assert_eq!(
            first_column(&file(&files, "estoque/produtos.csv")),
            [urea.to_string()]
        );
    }

    #[sqlx::test(migrations = false)]
    async fn exports_each_grain_debt_action_with_its_reversal_and_none_of_another_company(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let seed = Seed { pool: &pool };
        let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
        let (partner, user, reverser) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let soy = seed
            .product(
                company,
                "Soja",
                ("grain", Some("soybean"), "kilogram"),
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;
        let harvest = seed
            .harvest(
                company,
                "Soja 2025/26",
                ("2025-09-01", "2026-04-30"),
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;
        let other_soy = seed
            .product(
                other,
                "Soja",
                ("grain", Some("soybean"), "kilogram"),
                "2026-03-01T12:00:00Z",
                None,
            )
            .await;
        let charge_action = Uuid::now_v7();
        let waive_action = Uuid::now_v7();
        let foreign_action = Uuid::now_v7();
        let mut movements = Vec::new();
        for (company_id, product, origin_id, purpose, at_text) in [
            (company, soy, charge_action, "sale", "2026-03-05T12:00:00Z"),
            (
                company,
                soy,
                waive_action,
                "debt_waived",
                "2026-03-06T12:00:00Z",
            ),
            (
                other,
                other_soy,
                foreign_action,
                "sale",
                "2026-03-05T12:00:00Z",
            ),
        ] {
            let harvest_id = (company_id == company).then_some(harvest);
            movements.push(
                seed.movement(MovementSeed {
                    company_id,
                    kind: "transfer",
                    origin: "grain_debt",
                    origin_id: Some(origin_id),
                    transfer_purpose: Some(purpose),
                    occurred_at: at_text,
                    lines: vec![
                        (company_id, product, None, harvest_id, -600_000, 0),
                        (company_id, product, Some(partner), harvest_id, 600_000, 0),
                    ],
                    ..MovementSeed::default()
                })
                .await,
            );
        }
        let waive_reversal = seed
            .movement(MovementSeed {
                company_id: company,
                kind: "reversal",
                origin: "reversal",
                origin_id: Some(movements[1]),
                occurred_at: "2026-03-07T12:00:00Z",
                lines: vec![
                    (company, soy, None, Some(harvest), 600_000, 0),
                    (company, soy, Some(partner), Some(harvest), -600_000, 0),
                ],
                ..MovementSeed::default()
            })
            .await;
        sqlx::query(
            "INSERT INTO inventory.grain_debt_actions
               (id, company_id, kind, owner_id, product_id, harvest_id, quantity, price_per_sack,
                due_on, reference_board_price_id, reference_price_per_sack, reason, movement_id,
                created_by, created_at, reversal_movement_id, reversed_by, reversed_at,
                reversal_reason)
             VALUES
               ($1, $4, 'charge', $5, $6, $7, 600000, 6000, '2026-04-10', $16, 6500, NULL, $8,
                $9, '2026-03-05T12:01:00Z', NULL, NULL, NULL, NULL),
               ($2, $4, 'waive', $5, $6, $7, 600000, NULL, NULL, $16, 6500,
                '=Acordo com o produtor', $10, $9, '2026-03-06T12:01:00Z', $11, $12,
                '2026-03-07T12:01:00Z', '+Lançado por engano'),
               ($3, $13, 'charge', $5, $14, NULL, 600000, 6000, NULL, NULL, NULL, NULL, $15, $9,
                '2026-03-05T12:01:00Z', NULL, NULL, NULL, NULL)",
        )
        .bind(charge_action)
        .bind(waive_action)
        .bind(foreign_action)
        .bind(company)
        .bind(partner)
        .bind(soy)
        .bind(harvest)
        .bind(movements[0])
        .bind(user)
        .bind(movements[1])
        .bind(waive_reversal)
        .bind(reverser)
        .bind(other)
        .bind(other_soy)
        .bind(movements[2])
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();

        let charge_reversal = seed
            .movement(MovementSeed {
                company_id: company,
                kind: "reversal",
                origin: "reversal",
                origin_id: Some(movements[0]),
                reason: Some("+Preço digitado errado"),
                occurred_at: "2026-03-05T12:00:00Z",
                lines: vec![
                    (company, soy, None, Some(harvest), 600_000, 0),
                    (company, soy, Some(partner), Some(harvest), -600_000, 0),
                ],
                ..MovementSeed::default()
            })
            .await;
        sqlx::query(
            "UPDATE inventory.grain_debt_actions
             SET reversal_movement_id = $2, reversed_by = $3,
                 reversed_at = '2026-03-08T12:01:00Z'
             WHERE id = $1",
        )
        .bind(charge_action)
        .bind(charge_reversal)
        .bind(reverser)
        .execute(&pool)
        .await
        .unwrap();

        let files = export_company(&pool, company).await.unwrap();
        let foreign_files = export_company(&pool, other).await.unwrap();

        assert_eq!(
            file(&files, "estoque/acoes_dividas_de_grao.csv"),
            csv(&[
                "Id;Ação;Id do parceiro;Id do produto;Id da safra;Id da safra de origem;\
                 Unidade;Quantidade;Preço por saca;Vencimento;Preço da lousa;Motivo;\
                 Id de quem registrou;Registrado em;Id do movimento;Id do estorno;\
                 Id de quem estornou;Estornado em;Motivo do estorno"
                    .to_string(),
                format!(
                    "{charge_action};Cobrada;{partner};{soy};{harvest};;kg;600;60,00;\
                     10/04/2026;65,00;;{user};05/03/2026 09:01;{};{charge_reversal};\
                     {reverser};08/03/2026 09:01;'+Preço digitado errado",
                    movements[0]
                ),
                format!(
                    "{waive_action};Não cobrada;{partner};{soy};{harvest};;kg;600;;;65,00;\
                     '=Acordo com o produtor;{user};06/03/2026 09:01;{};{waive_reversal};\
                     {reverser};07/03/2026 09:01;'+Lançado por engano",
                    movements[1]
                ),
            ])
        );
        let movimentos = file(&files, "estoque/movimentos.csv");
        assert!(movimentos.contains("Dívida de grão;"));
        assert!(movimentos.contains("Dívida de grão não cobrada;"));
        assert_eq!(
            first_column(&file(&foreign_files, "estoque/acoes_dividas_de_grao.csv")),
            [foreign_action.to_string()]
        );
        assert!(files.iter().all(|entry| {
            let text = String::from_utf8_lossy(entry.bytes());
            !text.contains(&foreign_action.to_string()) && !text.contains(&other_soy.to_string())
        }));
    }
}
