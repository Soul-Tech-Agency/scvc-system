use shared_kernel::{Actor, PageMeta, UseCaseError};

use super::hides_payroll;
use crate::application::usecases::{Repositories, ensure_categories, page, parse};
use crate::enterprise::entities::category::Category;

pub struct ListCategoriesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub kind: Option<String>,
}

pub struct ListCategoriesResponse {
    pub data: Vec<Category>,
    pub meta: PageMeta,
}

pub struct ListCategoriesUseCase {
    repositories: Repositories,
}

impl ListCategoriesUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCategoriesRequest,
    ) -> Result<ListCategoriesResponse, UseCaseError> {
        actor.require("category:read")?;
        let page = page(request.page, request.per_page)?;
        let kind = parse(request.kind.as_deref())?;

        ensure_categories(&self.repositories, actor).await?;
        let categories = self
            .repositories
            .categories
            .list(actor.company_id(), kind, hides_payroll(actor), &page)
            .await?;

        Ok(ListCategoriesResponse {
            meta: PageMeta::new(&page, categories.total),
            data: categories.items,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::Kit;
    use crate::enterprise::value_objects::category_kind::CategoryKind;
    use crate::enterprise::value_objects::system_category::SystemCategory;

    fn request(kind: Option<&str>) -> ListCategoriesRequest {
        ListCategoriesRequest {
            page: None,
            per_page: Some(100),
            kind: kind.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn the_first_read_creates_the_defaults_once() {
        let kit = Kit::new();
        let usecase = ListCategoriesUseCase::new(kit.repositories.clone());

        let first = usecase
            .handle(&kit.member(&["category:read"]), request(None))
            .await
            .unwrap();
        let second = usecase.handle(&kit.owner(), request(None)).await.unwrap();

        assert_eq!(first.meta.total, 13);
        assert_eq!(second.meta.total, 13);
        assert_eq!(
            kit.store.action_names(),
            ["finance.category.register_defaults"]
        );
        assert_eq!(first.data[0].name(), "Combustível");
        assert_eq!(first.data[1].name(), "Comissão de corretagem");
        assert_eq!(first.data[12].name(), "Venda de grão");
    }

    fn without_withheld_tax(kit: &Kit) {
        let defaults = Category::defaults(kit.company_id).unwrap();
        kit.store.seed(|state| {
            state.categories.extend(
                defaults
                    .into_iter()
                    .filter(|category| category.system_key() != Some(SystemCategory::WithheldTax)),
            )
        });
    }

    #[tokio::test]
    async fn a_company_whose_categories_exist_gets_impostos_retidos_the_next_time_they_are_read() {
        let kit = Kit::new();
        without_withheld_tax(&kit);

        let listed = ListCategoriesUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), request(None))
            .await
            .unwrap();

        let added = listed
            .data
            .iter()
            .find(|category| category.system_key() == Some(SystemCategory::WithheldTax))
            .unwrap();
        assert_eq!(added.name(), "Impostos retidos");
        assert_eq!(added.kind(), CategoryKind::Expense);
        assert_eq!(listed.meta.total, 13);
        assert_eq!(
            kit.store.action_names(),
            ["finance.category.register_system"]
        );
    }

    #[tokio::test]
    async fn a_company_whose_categories_exist_gets_comissao_de_corretagem_the_next_time_they_are_read()
     {
        let kit = Kit::new();
        let defaults = Category::defaults(kit.company_id).unwrap();
        kit.store.seed(|state| {
            state.categories.extend(
                defaults.into_iter().filter(|category| {
                    category.system_key() != Some(SystemCategory::BrokerCommission)
                }),
            )
        });

        let listed = ListCategoriesUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), request(None))
            .await
            .unwrap();

        let added = listed
            .data
            .iter()
            .find(|category| category.system_key() == Some(SystemCategory::BrokerCommission))
            .unwrap();
        assert_eq!(added.name(), "Comissão de corretagem");
        assert_eq!(added.kind(), CategoryKind::Expense);
        assert_eq!(listed.meta.total, 13);
        assert_eq!(
            kit.store.action_names(),
            ["finance.category.register_system"]
        );
    }

    #[tokio::test]
    async fn a_user_category_of_that_name_and_kind_becomes_the_system_one() {
        let kit = Kit::new();
        without_withheld_tax(&kit);
        let own = Category::new(kit.company_id, "Impostos retidos", CategoryKind::Expense).unwrap();
        kit.store.seed(|state| state.categories.push(own.clone()));

        ListCategoriesUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), request(None))
            .await
            .unwrap();

        let state = kit.store.state();
        let system: Vec<&Category> = state
            .categories
            .iter()
            .filter(|category| category.system_key() == Some(SystemCategory::WithheldTax))
            .collect();
        assert_eq!(system.len(), 1);
        assert_eq!(system[0].id(), own.id());
        assert_eq!(state.actions[0].personal_fields, ["/name"]);
    }

    #[tokio::test]
    async fn a_category_of_that_name_and_another_kind_keeps_its_name_beside_the_system_one() {
        let kit = Kit::new();
        without_withheld_tax(&kit);
        let own = Category::new(kit.company_id, "Impostos retidos", CategoryKind::Income).unwrap();
        kit.store.seed(|state| state.categories.push(own.clone()));

        ListCategoriesUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), request(None))
            .await
            .unwrap();

        let state = kit.store.state();
        let system = state
            .categories
            .iter()
            .find(|category| category.system_key() == Some(SystemCategory::WithheldTax))
            .unwrap();
        assert_eq!(system.name(), "Impostos retidos (sistema)");
        assert_ne!(system.id(), own.id());
        assert!(
            state
                .categories
                .iter()
                .any(|category| category.id() == own.id() && category.system_key().is_none())
        );
    }

    #[tokio::test]
    async fn filters_by_kind() {
        let kit = Kit::new();

        let incomes = ListCategoriesUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), request(Some("income")))
            .await
            .unwrap();

        let names: Vec<&str> = incomes.data.iter().map(Category::name).collect();
        assert_eq!(
            names,
            [
                "Outras receitas",
                "Taxa de secagem e limpeza",
                "Venda de grão"
            ]
        );
    }

    #[tokio::test]
    async fn requires_category_read() {
        let kit = Kit::new();

        assert!(matches!(
            ListCategoriesUseCase::new(kit.repositories.clone())
                .handle(&kit.member(&[]), request(None))
                .await,
            Err(UseCaseError::Forbidden("category:read"))
        ));
        assert!(kit.store.state().categories.is_empty());
    }
}
