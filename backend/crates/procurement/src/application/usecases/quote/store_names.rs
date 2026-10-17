use shared_kernel::{Actor, UseCaseError};

use crate::application::usecases::Repositories;

const LIMIT: i64 = 20;

pub struct StoreNamesRequest {
    pub search: Option<String>,
}

pub struct StoreNamesResponse {
    pub data: Vec<String>,
}

pub struct StoreNamesUseCase {
    repositories: Repositories,
}

impl StoreNamesUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: StoreNamesRequest,
    ) -> Result<StoreNamesResponse, UseCaseError> {
        actor.require("quote:read")?;

        let search = request
            .search
            .as_deref()
            .map(str::trim)
            .filter(|search| !search.is_empty());
        let data = self
            .repositories
            .requests
            .store_names(actor.company_id(), search, LIMIT)
            .await?;
        Ok(StoreNamesResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::application::usecases::today;
    use crate::enterprise::entities::purchase_request::{Purchase, Selection};
    use crate::enterprise::entities::quote::Quote;

    fn usecase(kit: &Kit) -> StoreNamesUseCase {
        StoreNamesUseCase::new(kit.repositories.clone())
    }

    fn search(term: &str) -> StoreNamesRequest {
        StoreNamesRequest {
            search: Some(term.to_string()),
        }
    }

    #[tokio::test]
    async fn suggests_the_stores_quoted_before() {
        let kit = Kit::new();
        let mut stored = kit.new_request(1, "Cimento");
        for store in ["Casa do Construtor", "Casa do Construtor", "Loja A"] {
            stored
                .add_quote(Quote::new(Some(store), 1_000, 0, Utc::now()).unwrap())
                .unwrap();
        }
        kit.seed(&stored);

        let found = usecase(&kit)
            .handle(&kit.member(&["quote:read"]), search("constru"))
            .await
            .unwrap()
            .data;

        assert_eq!(found, ["Casa do Construtor"]);
    }

    #[tokio::test]
    async fn suggests_the_stores_bought_without_a_quote_without_accents() {
        let kit = Kit::new();
        let mut stored = kit.new_request(1, "Areia");
        stored
            .buy(
                &Purchase {
                    selection: Selection {
                        store_name: Some("Agropecuária São José".to_string()),
                        amount: Some(38_000),
                        ..Selection::default()
                    },
                    bought_on: None,
                    bought_by: Some("Marquinho".to_string()),
                },
                false,
                None,
                today(),
                Utc::now(),
            )
            .unwrap();
        kit.seed(&stored);

        let found = usecase(&kit)
            .handle(&kit.owner(), search("AGROPECUARIA sao"))
            .await
            .unwrap()
            .data;

        assert_eq!(found, ["Agropecuária São José"]);
    }

    #[tokio::test]
    async fn suggests_only_the_companys_stores() {
        let kit = Kit::new();
        let other = Kit::new();
        other.quoted();
        kit.adopt(&other);
        let mut own = kit.new_request(1, "Prego");
        own.add_quote(Quote::new(Some("Loja Própria"), 1_000, 0, Utc::now()).unwrap())
            .unwrap();
        kit.seed(&own);

        let found = usecase(&kit)
            .handle(&kit.owner(), search("loja"))
            .await
            .unwrap()
            .data;

        assert_eq!(found, ["Loja Própria"]);
    }

    #[tokio::test]
    async fn needs_quote_read() {
        let kit = Kit::new();

        let result = usecase(&kit)
            .handle(&kit.member(&["purchase_request:read"]), search("loja"))
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden("quote:read"))));
    }
}
