use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::list::{ListCardLabelsRequest, ListCardLabelsUseCase};
use super::register::{RegisterCardLabelRequest, RegisterCardLabelUseCase};
use super::remove::{RemoveCardLabelRequest, RemoveCardLabelUseCase};
use super::update::{UpdateCardLabelRequest, UpdateCardLabelUseCase};
use crate::application::usecases::fixtures::{Kit, owner, personal_values};
use crate::enterprise::entities::person_card_label::PersonCardLabel;

const NAME: &str = "Cartão da Pessoa Exemplo";

async fn register(kit: &Kit, actor: &Actor, name: &str) -> Result<PersonCardLabel, UseCaseError> {
    RegisterCardLabelUseCase::new(kit.repositories.clone())
        .offering_credit()
        .handle(
            actor,
            RegisterCardLabelRequest {
                name: name.to_string(),
                retry: None,
            },
        )
        .await
        .map(|response| response.data)
}

async fn rename(
    kit: &Kit,
    actor: &Actor,
    id: Uuid,
    version: Option<i64>,
    name: &str,
) -> Result<PersonCardLabel, UseCaseError> {
    UpdateCardLabelUseCase::new(kit.repositories.clone())
        .handle(
            actor,
            UpdateCardLabelRequest {
                id,
                version,
                name: name.to_string(),
            },
        )
        .await
        .map(|response| response.data)
}

async fn remove(kit: &Kit, actor: &Actor, id: Uuid) -> Result<(), UseCaseError> {
    RemoveCardLabelUseCase::new(kit.repositories.clone())
        .handle(actor, RemoveCardLabelRequest { id })
        .await
}

async fn names(kit: &Kit, actor: &Actor) -> Result<Vec<String>, UseCaseError> {
    ListCardLabelsUseCase::new(kit.repositories.clone())
        .handle(
            actor,
            ListCardLabelsRequest {
                page: None,
                per_page: None,
            },
        )
        .await
        .map(|response| {
            response
                .data
                .iter()
                .map(|label| label.name().to_string())
                .collect()
        })
}

fn not_found<T>(result: Result<T, UseCaseError>) -> bool {
    matches!(result, Err(UseCaseError::NotFound("card_label")))
}

#[tokio::test]
async fn a_label_is_registered_renamed_and_removed_with_its_name_marked_personal() {
    let kit = Kit::new();
    let owner = kit.owner();

    let label = register(&kit, &owner, NAME).await.unwrap();
    rename(&kit, &owner, label.id(), Some(0), "Cartão de terceiro")
        .await
        .unwrap();
    assert_eq!(names(&kit, &owner).await.unwrap(), ["Cartão de terceiro"]);
    remove(&kit, &owner, label.id()).await.unwrap();

    assert!(names(&kit, &owner).await.unwrap().is_empty());
    assert!(not_found(remove(&kit, &owner, label.id()).await));
    let actions = kit.store.actions();
    assert_eq!(actions.len(), 3);
    assert!(
        actions
            .iter()
            .all(|action| !personal_values(action).is_empty())
    );
}

#[tokio::test]
async fn each_route_asks_its_permission() {
    let kit = Kit::new();
    let owner = kit.owner();
    let label = register(&kit, &owner, NAME).await.unwrap();
    let forbidden = |result: Result<(), UseCaseError>| {
        assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
    };

    let reader = kit.member(&["account:read"]);
    forbidden(register(&kit, &reader, "Outro").await.map(|_| ()));
    forbidden(
        rename(&kit, &reader, label.id(), None, "Outro")
            .await
            .map(|_| ()),
    );
    forbidden(remove(&kit, &reader, label.id()).await);
    forbidden(
        names(&kit, &kit.member(&["account:create"]))
            .await
            .map(|_| ()),
    );
}

#[tokio::test]
async fn refuses_the_name_of_another_label_until_that_one_is_removed() {
    let kit = Kit::new();
    let owner = kit.owner();
    let first = register(&kit, &owner, NAME).await.unwrap();

    let error = register(&kit, &owner, NAME).await.unwrap_err();
    assert!(
        format!("{error:?}").contains("card_label_name_in_use"),
        "{error:?}"
    );

    remove(&kit, &owner, first.id()).await.unwrap();
    register(&kit, &owner, NAME).await.unwrap();
}

#[tokio::test]
async fn refuses_a_card_number_in_the_name() {
    let kit = Kit::new();

    let refused = register(&kit, &kit.owner(), "Cartão 4111 1111 1111 1111").await;

    assert!(matches!(refused, Err(UseCaseError::Domain(_))));
    assert!(kit.store.actions().is_empty());
}

#[tokio::test]
async fn a_removed_label_can_still_lose_the_name_of_a_person() {
    let kit = Kit::new();
    let owner = kit.owner();
    let label = register(&kit, &owner, NAME).await.unwrap();
    remove(&kit, &owner, label.id()).await.unwrap();

    let renamed = rename(&kit, &owner, label.id(), None, "Cartão de terceiro")
        .await
        .unwrap();

    assert_eq!(renamed.name(), "Cartão de terceiro");
    assert!(renamed.is_removed());
}

#[tokio::test]
async fn refuses_a_stale_version_and_the_label_of_another_company() {
    let kit = Kit::new();
    let owner_here = kit.owner();
    let label = register(&kit, &owner_here, NAME).await.unwrap();
    rename(&kit, &owner_here, label.id(), Some(0), "Novo")
        .await
        .unwrap();

    let stale = rename(&kit, &owner_here, label.id(), Some(0), "Velho").await;
    assert!(matches!(stale, Err(UseCaseError::Repository(_))));

    let elsewhere = owner(Uuid::now_v7());
    assert!(not_found(
        rename(&kit, &elsewhere, label.id(), None, "Outro").await
    ));
    assert!(not_found(remove(&kit, &elsewhere, label.id()).await));
    assert!(names(&kit, &elsewhere).await.unwrap().is_empty());
}
