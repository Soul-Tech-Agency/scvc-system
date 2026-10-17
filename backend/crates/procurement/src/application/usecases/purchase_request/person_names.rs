use shared_kernel::{Actor, UseCaseError};

use crate::application::usecases::Repositories;

const LIMIT: i64 = 20;

pub struct PersonNamesRequest {
    pub search: Option<String>,
}

pub struct PersonNamesResponse {
    pub data: Vec<String>,
}

pub struct PersonNamesUseCase {
    repositories: Repositories,
}

impl PersonNamesUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PersonNamesRequest,
    ) -> Result<PersonNamesResponse, UseCaseError> {
        actor.require("purchase_request:read")?;

        let search = request
            .search
            .as_deref()
            .map(str::trim)
            .filter(|search| !search.is_empty());
        let data = self
            .repositories
            .requests
            .person_names(actor.company_id(), search, LIMIT)
            .await?;
        Ok(PersonNamesResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, input, year};
    use crate::application::usecases::today;
    use crate::enterprise::entities::purchase_request::PurchaseRequest;
    use crate::enterprise::value_objects::request_number::RequestNumber;

    fn usecase(kit: &Kit) -> PersonNamesUseCase {
        PersonNamesUseCase::new(kit.repositories.clone())
    }

    fn search(term: &str) -> PersonNamesRequest {
        PersonNamesRequest {
            search: Some(term.to_string()),
        }
    }

    fn asked_by(kit: &Kit, sequence: i32, name: &str) {
        let mut data = input("Prego");
        data.requested_by = Some(name.to_string());
        kit.seed(
            &PurchaseRequest::new(
                kit.company_id,
                RequestNumber::new(year(), sequence).unwrap(),
                data,
                today(),
                Utc::now(),
            )
            .unwrap(),
        );
    }

    #[tokio::test]
    async fn suggests_who_asked_and_who_bought_without_case_or_accents() {
        let kit = Kit::new();
        kit.bought();
        asked_by(&kit, 20, "José Marques");
        asked_by(&kit, 21, "Ana");

        let found = usecase(&kit)
            .handle(&kit.owner(), search("MAR"))
            .await
            .unwrap()
            .data;
        let accent = usecase(&kit)
            .handle(&kit.owner(), search("jose"))
            .await
            .unwrap()
            .data;

        assert_eq!(found, ["José Marques", "Marquinho"]);
        assert_eq!(accent, ["José Marques"]);
    }

    #[tokio::test]
    async fn each_name_comes_once_and_at_most_twenty() {
        let kit = Kit::new();
        for sequence in 1..=25 {
            asked_by(&kit, sequence, &format!("Pessoa {sequence:02}"));
        }
        asked_by(&kit, 30, "Pessoa 01");

        let found = usecase(&kit)
            .handle(&kit.owner(), search("pessoa"))
            .await
            .unwrap()
            .data;

        assert_eq!(found.len(), 20);
        assert_eq!(found[0], "Pessoa 01");
        assert_eq!(found[1], "Pessoa 02");
    }

    #[tokio::test]
    async fn suggests_only_the_companys_names() {
        let kit = Kit::new();
        let other = Kit::new();
        asked_by(&other, 1, "Zé de outra");
        kit.adopt(&other);
        asked_by(&kit, 1, "Zé da casa");

        let found = usecase(&kit)
            .handle(&kit.owner(), search("ze"))
            .await
            .unwrap()
            .data;

        assert_eq!(found, ["Zé da casa"]);
    }

    #[tokio::test]
    async fn needs_purchase_request_read() {
        let kit = Kit::new();

        let result = usecase(&kit)
            .handle(&kit.member(&["quote:read"]), search("ze"))
            .await;

        assert!(matches!(
            result,
            Err(UseCaseError::Forbidden("purchase_request:read"))
        ));
    }
}
