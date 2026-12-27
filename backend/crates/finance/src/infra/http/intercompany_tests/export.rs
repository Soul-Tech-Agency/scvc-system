//! ADR 0025 S3 (AC-20): what each company's data export says of the payment, the links and the
//! offers, and what it never carries of the other company.
use std::collections::HashMap;

use shared_kernel::export::ExportEntry;

use super::*;
use crate::infra::database::export::{export_company, export_sharing};

type Row = HashMap<String, String>;

const BOM: &str = "\u{feff}";
const TRANSACTIONS: &str = "financeiro/lancamentos.csv";
const TITLES: &str = "financeiro/titulos.csv";
const SETTLEMENTS: &str = "financeiro/baixas.csv";
const PAID_FOR: &str = "Pagamento para outra companhia";
const OTHER_ACCOUNT: &str = "Conta de outra companhia";

fn text_of(files: &[ExportEntry], path: &str) -> String {
    let entry = files.iter().find(|entry| entry.path() == path).unwrap();
    String::from_utf8(entry.bytes().to_vec()).unwrap()
}

fn rows_of(files: &[ExportEntry], path: &str) -> Vec<Row> {
    let text = text_of(files, path);
    let mut lines = text.trim_start_matches(BOM).lines();
    let header: Vec<&str> = lines.next().unwrap().split(';').collect();
    lines
        .map(|line| {
            header
                .iter()
                .map(|name| name.to_string())
                .zip(line.split(';').map(str::to_string))
                .collect()
        })
        .collect()
}

pub(super) async fn rows(pool: &PgPool, company_id: Uuid, path: &str) -> Vec<Row> {
    rows_of(&export_company(pool, company_id).await.unwrap(), path)
}

pub(super) fn row(rows: &[Row], id: Uuid) -> &Row {
    rows.iter().find(|row| row["Id"] == id.to_string()).unwrap()
}

pub(super) async fn whole(pool: &PgPool, company_id: Uuid) -> String {
    export_company(pool, company_id)
        .await
        .unwrap()
        .iter()
        .map(|entry| text_of(std::slice::from_ref(entry), entry.path()))
        .collect()
}

#[sqlx::test(migrations = false)]
async fn ac20_each_company_exports_its_own_side_and_the_other_by_the_name_it_had(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (title, payment) = api.pay(1_000).await;
    let settlement = id(&payment["expense"]["settlement_id"]);
    let payable = id(&payment["expense"]["payable_title_id"]);
    let (receivable, view) = api.receivable_of(payment["id"].as_str().unwrap()).await;
    let transaction = id(&view["data"]["account"]["transaction_id"]);
    api.owners.company(api.farm, "Outro nome da fazenda");
    api.owners.company(api.grain, "Outro nome da cerealista");

    let settlements = rows(&pool, api.grain, SETTLEMENTS).await;
    let own = row(&settlements, settlement);
    assert_eq!(own[OTHER_ACCOUNT], "Cartão SCVC (Fazenda São Carlos)");
    assert_eq!(own["Id da conta"], "");
    let titles = rows(&pool, api.grain, TITLES).await;
    assert_eq!(row(&titles, payable)["Companhia"], "Fazenda São Carlos");
    assert_eq!(row(&titles, title)["Companhia"], "");
    assert!(rows(&pool, api.grain, TRANSACTIONS).await.is_empty());

    let transactions = rows(&pool, api.farm, TRANSACTIONS).await;
    assert_eq!(
        row(&transactions, transaction)[PAID_FOR],
        "Pagamento da Cerealista Pioneiro: Peças do secador"
    );
    let titles = rows(&pool, api.farm, TITLES).await;
    assert_eq!(row(&titles, receivable)["Companhia"], "Cerealista Pioneiro");
    assert!(rows(&pool, api.farm, SETTLEMENTS).await.is_empty());

    for (company_id, theirs) in [
        (
            api.grain,
            vec![api.farm, api.card, transaction, receivable, api.link],
        ),
        (
            api.farm,
            vec![api.grain, title, settlement, payable, api.link],
        ),
    ] {
        let text = whole(&pool, company_id).await;
        for id in theirs {
            assert!(!text.contains(&id.to_string()), "{id} in {text}");
        }
    }
    let third = whole(&pool, api.third).await;
    assert!(!third.contains("Cerealista Pioneiro") && !third.contains("Fazenda São Carlos"));
}

#[sqlx::test(migrations = false)]
async fn an_ordinary_settlement_and_its_transaction_name_no_other_company(pool: PgPool) {
    let api = Api::new(&pool).await;
    let title = api.payable(1_000).await;
    let account = api.account(api.grain, "Banco", "2026-01-01").await;
    let (status, body) = api
        .finance(
            api.grain,
            Method::POST,
            "/settlements",
            Some(json!({
                "title_id": title, "installment_number": 1, "account_id": account,
                "amount": 1_000, "settled_on": "2026-11-11"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let settlements = rows(&pool, api.grain, SETTLEMENTS).await;
    assert_eq!(settlements.len(), 1);
    assert_eq!(settlements[0][OTHER_ACCOUNT], "");
    let transactions = rows(&pool, api.grain, TRANSACTIONS).await;
    assert_eq!(transactions.len(), 1);
    assert_eq!(transactions[0][PAID_FOR], "");
}

async fn shared(api: &Api, company_id: Uuid) -> (Vec<Row>, Vec<Row>) {
    let files = export_sharing(&api.pool, &*api.owners, company_id)
        .await
        .unwrap();
    (
        rows_of(&files, "financeiro/vinculos_de_contas.csv"),
        rows_of(&files, "financeiro/contas_oferecidas.csv"),
    )
}

#[sqlx::test(migrations = false)]
async fn the_links_and_offers_name_the_other_company_and_never_give_its_ids(pool: PgPool) {
    let api = Api::new(&pool).await;

    let (links, offers) = shared(&api, api.farm).await;
    assert_eq!(links.len(), 1);
    assert_eq!(links[0]["Id"], api.link.to_string());
    assert_eq!(links[0]["Outra companhia"], "Cerealista Pioneiro");
    assert_eq!(links[0]["Removido em"], "");
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0]["Oferecida por"], "Esta companhia");
    assert_eq!(offers[0]["Id da conta"], api.card.to_string());

    let (links, offers) = shared(&api, api.grain).await;
    assert_eq!(links[0]["Outra companhia"], "Fazenda São Carlos");
    assert_eq!(offers[0]["Oferecida por"], "Outra companhia");
    assert_eq!(offers[0]["Nome da conta"], "Cartão SCVC");
    assert_eq!(offers[0]["Id da conta"], "");

    let (links, offers) = shared(&api, api.third).await;
    assert!(links.is_empty() && offers.is_empty());
}

#[sqlx::test(migrations = false)]
async fn an_account_no_longer_offered_is_exported_by_its_own_company_only(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (status, _) = api
        .call(
            api.farm,
            Who::Owner,
            Method::DELETE,
            &format!("/sharing-links/{}/offers/{}", api.link, api.card),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (_, offers) = shared(&api, api.farm).await;
    assert_eq!(offers.len(), 1);
    assert_ne!(offers[0]["Retirada em"], "");
    let (links, offers) = shared(&api, api.grain).await;
    assert_eq!(links.len(), 1);
    assert!(offers.is_empty());
}

#[sqlx::test(migrations = false)]
async fn without_a_shared_owner_or_with_the_other_removed_its_accounts_are_not_exported(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    api.owners.disown(api.farm, api.owner);
    let (links, offers) = shared(&api, api.grain).await;
    assert_eq!(links.len(), 1);
    assert!(offers.is_empty());
    assert_eq!(shared(&api, api.farm).await.1.len(), 1);

    api.owners.remove_company(api.farm);
    let (links, offers) = shared(&api, api.grain).await;
    assert!(links.is_empty() && offers.is_empty());
}
