use std::collections::HashMap;

use chrono::{DateTime, Utc};
use shared_kernel::export::{CsvField, CsvWriter, ExportEntry};
use shared_kernel::{RepositoryError, UseCaseError};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use super::removal;
use crate::application::ports::owner_directory::OwnerDirectory;
use crate::application::repositories::traits::shareholder_repository::ShareholderRepository;
use crate::infra::database::corrupt;
use crate::infra::database::shareholder_repository::PgShareholderRepository;

const SHARING_LINKS: &str = "financeiro/vinculos_de_contas.csv";
const ACCOUNT_OFFERS: &str = "financeiro/contas_oferecidas.csv";
const SHAREHOLDER_FARMS: &str = "financeiro/socios_fazendas.csv";

#[derive(FromRow)]
struct LinkRow {
    id: Uuid,
    other_company_id: Uuid,
    created_at: DateTime<Utc>,
    removed_at: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct OfferRow {
    link_id: Uuid,
    account_id: Uuid,
    account_name: String,
    ours: bool,
    created_at: DateTime<Utc>,
    withdrawn_at: Option<DateTime<Utc>>,
}

struct OtherCompany {
    name: String,
    shares_an_owner: bool,
}

/// The company's links and offers (ADR 0025 Decision 5), the other company only by its name. As in
/// the lists, a link with a removed company is left out, and of the other company's accounts only
/// the names it offers now, while the two share an owner; never their ids. Then the sócio chosen for
/// each farm not removed (SOC-P7), the farm only by its name.
pub async fn export_sharing(
    pool: &PgPool,
    owners: &dyn OwnerDirectory,
    company_id: Uuid,
) -> Result<Vec<ExportEntry>, UseCaseError> {
    let links: Vec<LinkRow> = sqlx::query_as(
        "SELECT id, CASE WHEN low_company_id = $1 THEN high_company_id
                         ELSE low_company_id END AS other_company_id,
                created_at, removed_at
         FROM finance.sharing_links
         WHERE low_company_id = $1 OR high_company_id = $1
         ORDER BY id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await
    .map_err(RepositoryError::from)?;
    let offers: Vec<OfferRow> = sqlx::query_as(
        "SELECT o.link_id, o.account_id, a.name AS account_name,
                o.account_company_id = $1 AS ours, o.created_at, o.withdrawn_at
         FROM finance.account_offers o
         JOIN finance.accounts a ON a.id = o.account_id AND a.company_id = o.account_company_id
         WHERE o.account_company_id = $1
            OR (o.offered_to_company_id = $1 AND o.withdrawn_at IS NULL AND a.deleted_at IS NULL)
         ORDER BY o.id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await
    .map_err(RepositoryError::from)?;

    let ids: Vec<Uuid> = links.iter().map(|link| link.other_company_id).collect();
    let mut others: HashMap<Uuid, OtherCompany> = HashMap::new();
    for (id, name) in owners.company_names(&ids).await? {
        let shares_an_owner = owners.share_an_owner(company_id, id).await?;
        others.insert(
            id,
            OtherCompany {
                name,
                shares_an_owner,
            },
        );
    }

    let mut links_csv = CsvWriter::new(["Id", "Outra companhia", "Criado em", "Removido em"]);
    let mut of_link: HashMap<Uuid, &OtherCompany> = HashMap::new();
    for link in &links {
        let Some(other) = others.get(&link.other_company_id) else {
            continue;
        };
        of_link.insert(link.id, other);
        links_csv.row([
            CsvField::uuid(link.id),
            CsvField::text(other.name.as_str()),
            CsvField::date_time(link.created_at),
            removal(link.removed_at),
        ]);
    }

    let mut offers_csv = CsvWriter::new([
        "Id do vínculo",
        "Outra companhia",
        "Oferecida por",
        "Id da conta",
        "Nome da conta",
        "Oferecida em",
        "Retirada em",
    ]);
    for offer in offers {
        let Some(other) = of_link
            .get(&offer.link_id)
            .filter(|other| offer.ours || other.shares_an_owner)
        else {
            continue;
        };
        offers_csv.row([
            CsvField::uuid(offer.link_id),
            CsvField::text(other.name.as_str()),
            CsvField::text(if offer.ours {
                "Esta companhia"
            } else {
                "Outra companhia"
            }),
            if offer.ours {
                CsvField::uuid(offer.account_id)
            } else {
                CsvField::empty()
            },
            CsvField::text(offer.account_name),
            CsvField::date_time(offer.created_at),
            removal(offer.withdrawn_at),
        ]);
    }
    let choices = PgShareholderRepository::new(pool.clone())
        .farm_choices(company_id)
        .await?;
    let farm_ids: Vec<Uuid> = choices
        .iter()
        .map(|choice| choice.farm_company_id)
        .collect();
    let farms = owners.company_names(&farm_ids).await?;
    let mut farms_csv = CsvWriter::new(["Id do sócio", "Fazenda", "Escolhido por", "Escolhido em"]);
    for choice in &choices {
        let Some(name) = farms.get(&choice.farm_company_id) else {
            continue;
        };
        farms_csv.row([
            CsvField::uuid(choice.partner_id),
            CsvField::text(name.as_str()),
            CsvField::uuid(choice.linked_by),
            CsvField::date_time(choice.linked_at),
        ]);
    }
    Ok(vec![
        links_csv.finish(SHARING_LINKS).map_err(corrupt)?,
        offers_csv.finish(ACCOUNT_OFFERS).map_err(corrupt)?,
        farms_csv.finish(SHAREHOLDER_FARMS).map_err(corrupt)?,
    ])
}
