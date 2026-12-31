use std::collections::HashSet;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::labels::Lookups;
use crate::enterprise::value_objects::people::{PeopleRules, not_a_current_person};
use crate::enterprise::value_objects::person_ref::{Me, PersonRef};

const BOTH_SENT: &str = "Envie os responsáveis em um só campo.";

pub struct Choice {
    pub rules: &'static PeopleRules,
    pub people: Vec<PersonRef>,
}

pub fn choice(
    references: Option<Vec<PersonRef>>,
    user_ids: Option<Vec<Uuid>>,
    rules: &'static PeopleRules,
    legacy_rules: &'static PeopleRules,
) -> Result<Option<Choice>, DomainError> {
    match (references, user_ids) {
        (Some(_), Some(_)) => Err(DomainError::Invalid {
            field: rules.field,
            message: BOTH_SENT.to_string(),
        }),
        (Some(people), None) => Ok(Some(Choice { rules, people })),
        (None, Some(user_ids)) => Ok(Some(Choice {
            rules: legacy_rules,
            people: user_ids.into_iter().map(PersonRef::Member).collect(),
        })),
        (None, None) => Ok(None),
    }
}

pub async fn canonical(
    lookups: &Lookups,
    company_id: Uuid,
    people: &[PersonRef],
    today: NaiveDate,
) -> Result<Vec<PersonRef>, UseCaseError> {
    let user_ids: Vec<Uuid> = people
        .iter()
        .filter_map(|person| person.user_id())
        .collect();
    if user_ids.is_empty() {
        return Ok(people.to_vec());
    }
    let partner_of = lookups
        .employees
        .partners_of_users(company_id, &user_ids, today)
        .await?;
    Ok(people
        .iter()
        .map(|person| match person {
            PersonRef::Member(user_id) => partner_of
                .get(user_id)
                .map_or(*person, |partner_id| PersonRef::Employee(*partner_id)),
            PersonRef::Employee(_) => *person,
        })
        .collect())
}

/// The people still active among `people`, read-normalized, in order, one person once: a member
/// still in the company, or an employee with a current record (with or without login).
pub async fn active(
    lookups: &Lookups,
    company_id: Uuid,
    people: &[PersonRef],
    today: NaiveDate,
) -> Result<Vec<PersonRef>, UseCaseError> {
    if people.is_empty() {
        return Ok(Vec::new());
    }
    let mut seen = HashSet::with_capacity(people.len());
    let people: Vec<PersonRef> = canonical(lookups, company_id, people, today)
        .await?
        .into_iter()
        .filter(|person| seen.insert(*person))
        .collect();
    let user_ids: Vec<Uuid> = people.iter().filter_map(|p| p.user_id()).collect();
    let partner_ids: Vec<Uuid> = people.iter().filter_map(|p| p.partner_id()).collect();
    let members = if user_ids.is_empty() {
        HashSet::new()
    } else {
        lookups.members.members(company_id, &user_ids).await?
    };
    let employees = if partner_ids.is_empty() {
        Default::default()
    } else {
        lookups
            .employees
            .people(company_id, &partner_ids, today)
            .await?
    };
    Ok(people
        .into_iter()
        .filter(|person| match person {
            PersonRef::Member(user_id) => members.contains(user_id),
            PersonRef::Employee(partner_id) => employees
                .get(partner_id)
                .is_some_and(|employee| employee.current),
        })
        .collect())
}

pub async fn chosen(
    lookups: &Lookups,
    company_id: Uuid,
    choice: &Choice,
    today: NaiveDate,
) -> Result<Vec<PersonRef>, UseCaseError> {
    choice.rules.guard(choice.people.len())?;
    let people = canonical(lookups, company_id, &choice.people, today).await?;
    Ok(choice.rules.check(&people)?)
}

pub async fn require_current(
    lookups: &Lookups,
    company_id: Uuid,
    people: &[PersonRef],
    field: &'static str,
    today: NaiveDate,
) -> Result<(), UseCaseError> {
    let user_ids: Vec<Uuid> = people
        .iter()
        .filter_map(|person| person.user_id())
        .collect();
    let partner_ids: Vec<Uuid> = people
        .iter()
        .filter_map(|person| person.partner_id())
        .collect();
    if !user_ids.is_empty() {
        let members = lookups.members.members(company_id, &user_ids).await?;
        if !user_ids.iter().all(|id| members.contains(id)) {
            return Err(not_a_current_person(field).into());
        }
    }
    if !partner_ids.is_empty() {
        let current: HashSet<Uuid> = lookups
            .employees
            .current(company_id, today)
            .await?
            .into_iter()
            .map(|employee| employee.partner_id)
            .collect();
        if !partner_ids.iter().all(|id| current.contains(id)) {
            return Err(not_a_current_person(field).into());
        }
    }
    Ok(())
}

/// The employees (partner ids) among `people` who have no login today.
pub async fn without_login(
    lookups: &Lookups,
    company_id: Uuid,
    people: &[PersonRef],
    today: NaiveDate,
) -> Result<Vec<Uuid>, UseCaseError> {
    let mut partner_ids: Vec<Uuid> = people.iter().filter_map(|p| p.partner_id()).collect();
    if !partner_ids.is_empty() {
        let employees = lookups
            .employees
            .people(company_id, &partner_ids, today)
            .await?;
        partner_ids.retain(|id| {
            employees
                .get(id)
                .is_none_or(|person| person.user_id.is_none())
        });
    }
    Ok(partner_ids)
}

pub async fn me(
    lookups: &Lookups,
    actor: &Actor,
    today: NaiveDate,
) -> Result<Option<Me>, UseCaseError> {
    let Some(user_id) = actor.user_id() else {
        return Ok(None);
    };
    let partner_id = lookups
        .employees
        .partners_of_users(actor.company_id(), &[user_id], today)
        .await?
        .get(&user_id)
        .copied();
    Ok(Some(Me {
        user_id,
        partner_id,
    }))
}

pub async fn same_person(
    lookups: &Lookups,
    company_id: Uuid,
    id: Uuid,
    employee: bool,
    today: NaiveDate,
) -> Result<Vec<PersonRef>, UseCaseError> {
    if employee {
        let found = lookups.employees.people(company_id, &[id], today).await?;
        let mut people = vec![PersonRef::Employee(id)];
        people.extend(
            found
                .get(&id)
                .and_then(|person| person.user_id)
                .map(PersonRef::Member),
        );
        return Ok(people);
    }
    let mut people = vec![PersonRef::Member(id)];
    let partners = lookups
        .employees
        .partners_of_users(company_id, &[id], today)
        .await?;
    people.extend(partners.get(&id).copied().map(PersonRef::Employee));
    Ok(people)
}

/// The person a list is filtered by, when one was sent (see `same_person`).
pub async fn sent_person(
    lookups: &Lookups,
    company_id: Uuid,
    id: Option<Uuid>,
    employee: bool,
    today: NaiveDate,
) -> Result<Option<Vec<PersonRef>>, UseCaseError> {
    match id {
        Some(id) => same_person(lookups, company_id, id, employee, today)
            .await
            .map(Some),
        None => Ok(None),
    }
}

pub fn added(before: &[PersonRef], after: &[PersonRef]) -> Vec<PersonRef> {
    after
        .iter()
        .filter(|person| !before.contains(person))
        .copied()
        .collect()
}
