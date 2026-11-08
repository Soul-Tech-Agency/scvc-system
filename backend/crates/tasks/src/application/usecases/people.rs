use std::collections::HashSet;

use shared_kernel::{Actor, UseCaseError};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use uuid::Uuid;

use crate::application::usecases::labels::Lookups;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::person_ref::PersonRef;
use crate::enterprise::value_objects::text::SEARCH;

pub struct ListPeopleRequest {
    pub search: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickablePerson {
    pub person: PersonRef,
    pub name: String,
    pub access: bool,
}

pub struct ListPeopleResponse {
    pub data: Vec<PickablePerson>,
}

pub struct ListPeopleUseCase {
    lookups: Lookups,
}

impl ListPeopleUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPeopleRequest,
    ) -> Result<ListPeopleResponse, UseCaseError> {
        actor.caller().require_user()?;
        let search = SEARCH.optional(request.search.as_deref())?;
        let company_id = actor.company_id();

        let members = self.lookups.members.all(company_id).await?;
        let member_ids: HashSet<Uuid> = members.iter().map(|(id, _)| *id).collect();
        let employees = self.lookups.employees.current(company_id, today()).await?;
        let linked: HashSet<Uuid> = employees
            .iter()
            .filter_map(|employee| employee.user_id)
            .collect();

        let mut people: Vec<PickablePerson> = members
            .into_iter()
            .filter(|(id, _)| !linked.contains(id))
            .map(|(id, name)| PickablePerson {
                person: PersonRef::Member(id),
                name,
                access: true,
            })
            .collect();
        people.extend(employees.into_iter().filter_map(|employee| {
            Some(PickablePerson {
                person: PersonRef::Employee(employee.partner_id),
                name: employee.name?,
                access: employee
                    .user_id
                    .is_some_and(|user_id| member_ids.contains(&user_id)),
            })
        }));
        if let Some(search) = search.as_deref() {
            let needle = folded(search);
            people.retain(|person| folded(&person.name).contains(&needle));
        }
        people.sort_by_key(|person| (folded(&person.name), person.person));
        Ok(ListPeopleResponse { data: people })
    }
}

/// The name as `GET /member-names` compares it: lowercase, without accents or punctuation, with
/// single spaces, so "joao" finds "João".
fn folded(text: &str) -> String {
    let kept: String = text
        .nfd()
        .flat_map(char::to_lowercase)
        .filter(|character| !is_combining_mark(*character))
        .filter(|character| character.is_alphanumeric() || character.is_whitespace())
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;
    use crate::enterprise::value_objects::brasilia::today;

    fn usecase(world: &World) -> ListPeopleUseCase {
        ListPeopleUseCase::new(world.lookups())
    }

    fn search(text: Option<&str>) -> ListPeopleRequest {
        ListPeopleRequest {
            search: text.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn lists_members_and_current_employees_once_each_by_name() {
        let world = World::new();
        let (luiz, pedro_partner, gone) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        world.members.add(world.company_id, luiz, "Luiz");
        world.employees.hire(
            world.company_id,
            Uuid::now_v7(),
            "Luiz (func.)",
            today(),
            Some(luiz),
        );
        world
            .employees
            .hire(world.company_id, pedro_partner, "Marcos", today(), None);
        world
            .employees
            .hire(world.company_id, gone, "Zé", today(), None);
        world
            .employees
            .terminate(world.company_id, gone, today() - chrono::Days::new(1));

        let response = usecase(&world)
            .handle(&world.member(world.ana, &[]), search(None))
            .await
            .unwrap();

        let names: Vec<(&str, bool, &str)> = response
            .data
            .iter()
            .map(|p| (p.name.as_str(), p.access, p.person.kind()))
            .collect();
        assert_eq!(
            names,
            [
                ("Ana", true, "member"),
                ("João", true, "member"),
                ("Luiz (func.)", true, "employee"),
                ("Marcos", false, "employee"),
                ("Pedro", true, "member"),
            ]
        );
    }

    #[tokio::test]
    async fn search_narrows_by_name_and_never_lists_another_company() {
        let world = World::new();
        let other = Uuid::now_v7();
        world
            .employees
            .hire(other, Uuid::now_v7(), "Marcos Alheio", today(), None);
        world
            .employees
            .hire(world.company_id, Uuid::now_v7(), "Marcos", today(), None);

        let response = usecase(&world)
            .handle(&world.member(world.ana, &[]), search(Some("marc")))
            .await
            .unwrap();

        let names: Vec<&str> = response.data.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Marcos"]);
    }

    #[tokio::test]
    async fn search_ignores_case_accents_and_punctuation_like_member_names() {
        let world = World::new();
        world.employees.hire(
            world.company_id,
            Uuid::now_v7(),
            "João Conceição",
            today(),
            None,
        );
        world
            .employees
            .hire(world.company_id, Uuid::now_v7(), "Marcos", today(), None);

        let found = usecase(&world)
            .handle(
                &world.member(world.ana, &[]),
                search(Some("  JOAO  conceicao ")),
            )
            .await
            .unwrap();
        let everyone = usecase(&world)
            .handle(&world.member(world.ana, &[]), search(Some("...")))
            .await
            .unwrap();
        let all = usecase(&world)
            .handle(&world.member(world.ana, &[]), search(None))
            .await
            .unwrap();

        let names: Vec<&str> = found.data.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["João Conceição"]);
        assert_eq!(everyone.data, all.data);
    }

    #[tokio::test]
    async fn an_integration_key_is_refused() {
        let world = World::new();

        let result = usecase(&world)
            .handle(
                &crate::application::usecases::fixtures::integration(world.company_id, &[]),
                search(None),
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::Forbidden(_))));
    }
}
