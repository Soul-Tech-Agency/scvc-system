use shared_kernel::RepositoryError;
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use sqlx::PgPool;
use uuid::Uuid;

const COST_ITEMS: &str = "secagem/custo_da_secagem.csv";

fn corrupt(error: shared_kernel::DomainError) -> RepositoryError {
    RepositoryError::Unexpected(Box::new(error))
}

pub async fn export_company(
    pool: &PgPool,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, RepositoryError> {
    let rows: Vec<(i16, Uuid, i16)> = sqlx::query_as(
        "SELECT position, category_id, share FROM drying.cost_items
         WHERE company_id = $1
         ORDER BY position",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let mut csv = CsvWriter::new(["Posição", "Id da categoria", "Percentual"]);
    for (position, category_id, share) in rows {
        csv.row([
            CsvField::integer(i64::from(position) + 1),
            CsvField::uuid(category_id),
            CsvField::integer(i64::from(share)),
        ]);
    }
    Ok(vec![csv.finish(COST_ITEMS).map_err(corrupt)?])
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;
    use shared_kernel::events::ActionPerformed;

    use super::*;
    use crate::application::repositories::traits::DryingCostItemRepository;
    use crate::enterprise::entities::drying_cost_items::DryingCostItems;
    use crate::infra::database::cost_item_repository::PgDryingCostItemRepository;
    use crate::infra::database::testing::migrate;

    #[sqlx::test(migrations = false)]
    async fn exports_the_cost_items_in_order_and_nothing_for_a_company_without_them(pool: PgPool) {
        migrate(&pool).await;
        let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
        let (lenha, energia) = (Uuid::now_v7(), Uuid::now_v7());
        PgDryingCostItemRepository::new(pool.clone())
            .replace(
                &DryingCostItems::new(company, &[(lenha, 100), (energia, 80)]).unwrap(),
                &ActionPerformed::new(&Caller::system(None), "drying.test", "test", company),
            )
            .await
            .unwrap();

        let files = export_company(&pool, company).await.unwrap();

        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path(), "secagem/custo_da_secagem.csv");
        assert_eq!(
            String::from_utf8(files[0].bytes().to_vec()).unwrap(),
            format!(
                "\u{feff}Posição;Id da categoria;Percentual\r\n1;{lenha};100\r\n2;{energia};80\r\n"
            )
        );
        assert!(export_company(&pool, other).await.unwrap().is_empty());
    }
}
