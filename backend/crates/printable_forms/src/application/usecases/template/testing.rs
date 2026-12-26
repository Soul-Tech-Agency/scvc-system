use std::collections::BTreeSet;

use chrono::Utc;
use shared_kernel::{Actor, AssistantReach, UseCaseError};
use uuid::Uuid;

use super::{ISSUE, MANAGE, READ};
use crate::application::repositories::fakes::template_repository::FakeTemplateRepository;
use crate::enterprise::entities::template::{
    Template, TemplateName, TemplateVersion, VersionStatus,
};
use crate::enterprise::value_objects::document_definition::DocumentDefinition;
use crate::enterprise::value_objects::template_kind::TemplateKind;

pub fn company() -> Uuid {
    Uuid::from_u128(0xC0)
}

pub fn other_company() -> Uuid {
    Uuid::from_u128(0xC1)
}

pub fn user() -> Uuid {
    Uuid::from_u128(0xA0)
}

fn permissions(list: &[&str]) -> BTreeSet<String> {
    list.iter()
        .map(|permission| permission.to_string())
        .collect()
}

pub fn actor(list: &[&str]) -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        user(),
        company(),
        false,
        permissions(list),
    )
}

pub fn manager() -> Actor {
    actor(&[MANAGE])
}

pub fn issuer() -> Actor {
    actor(&[ISSUE])
}

pub fn reader() -> Actor {
    actor(&[READ])
}

pub fn owner() -> Actor {
    Actor::user(
        Some(Uuid::now_v7()),
        user(),
        company(),
        true,
        BTreeSet::new(),
    )
}

pub fn assistant() -> Actor {
    Actor::assistant(
        Some(Uuid::now_v7()),
        user(),
        company(),
        true,
        permissions(&[MANAGE, ISSUE, READ]),
        AssistantReach::Member,
        Uuid::now_v7(),
    )
}

/// The assistant of a member who reads and issues, and doesn't manage templates.
pub fn reading_assistant() -> Actor {
    Actor::assistant(
        Some(Uuid::now_v7()),
        user(),
        company(),
        false,
        permissions(&[ISSUE, READ]),
        AssistantReach::Member,
        Uuid::now_v7(),
    )
}

pub fn integration() -> Actor {
    Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        company(),
        permissions(&[MANAGE, ISSUE, READ]),
    )
}

pub fn published(number: i32, definition: DocumentDefinition) -> TemplateVersion {
    TemplateVersion {
        status: VersionStatus::Published,
        layout_revision: Some(1),
        published_at: Some(Utc::now()),
        published_by: Some(user()),
        ..TemplateVersion::draft(number, definition, user(), Utc::now())
    }
}

pub fn draft(number: i32, definition: DocumentDefinition) -> TemplateVersion {
    TemplateVersion::draft(number, definition, user(), Utc::now())
}

pub fn seed(
    repository: &FakeTemplateRepository,
    company_id: Uuid,
    name: &str,
    versions: Vec<TemplateVersion>,
    archived: bool,
) -> Uuid {
    let mut template = Template::new(
        company_id,
        TemplateKind::Document,
        TemplateName::new(name).unwrap(),
        None,
        user(),
        Utc::now(),
    );
    if archived {
        template.archive(Utc::now());
    }
    let id = template.id();
    repository.seed(template, versions, 0);
    id
}

pub fn seed_form(
    repository: &FakeTemplateRepository,
    name: &str,
    versions: Vec<TemplateVersion>,
) -> Uuid {
    let form = Template::new(
        company(),
        TemplateKind::Form,
        TemplateName::new(name).unwrap(),
        None,
        user(),
        Utc::now(),
    );
    let id = form.id();
    repository.seed(form, versions, 0);
    id
}

pub fn code(error: &UseCaseError) -> &'static str {
    match error {
        UseCaseError::Detailed(detailed) => detailed.code,
        UseCaseError::Conflict { code, .. } => code,
        UseCaseError::NotFound(_) => "not_found",
        UseCaseError::Forbidden(_) | UseCaseError::ForbiddenBecause { .. } => "forbidden",
        UseCaseError::Unauthenticated => "unauthenticated",
        _ => "other",
    }
}

pub fn assert_forbidden_to_assistants_and_keys<T: std::fmt::Debug>(
    results: [Result<T, UseCaseError>; 2],
) {
    for result in results {
        assert_eq!(code(&result.unwrap_err()), "forbidden");
    }
}
