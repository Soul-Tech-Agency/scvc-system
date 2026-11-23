use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::enterprise::value_objects::{Layout, Scope};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SavedLayout {
    id: Uuid,
    company_id: Uuid,
    scope: Scope,
    layout: Layout,
    version: i32,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl SavedLayout {
    pub(crate) fn new(company_id: Uuid, scope: Scope, layout: Layout, now: DateTime<Utc>) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            scope,
            layout,
            version: 1,
            created_at: now,
            updated_at: now,
        }
    }

    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        scope: Scope,
        layout: Layout,
        version: i32,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id,
            company_id,
            scope,
            layout,
            version,
            created_at,
            updated_at,
        }
    }

    pub(crate) fn replaced(&self, layout: Layout, now: DateTime<Utc>) -> Self {
        Self {
            layout,
            version: self.version + 1,
            updated_at: now,
            ..self.clone()
        }
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn scope(&self) -> Scope {
        self.scope
    }

    pub(crate) fn layout(&self) -> &Layout {
        &self.layout
    }

    pub(crate) fn version(&self) -> i32 {
        self.version
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn updated_at(&self) -> DateTime<Utc> {
        self.updated_at
    }
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn a_new_layout_starts_at_version_one_and_a_replacement_bumps_it() {
        let now = Utc::now();
        let layout = Layout::new(1, vec![]).unwrap();
        let saved = SavedLayout::new(Uuid::now_v7(), Scope::Company, layout.clone(), now);

        let later = now + Duration::minutes(5);
        let replaced = saved.replaced(layout, later);

        assert_eq!(saved.version(), 1);
        assert_eq!(saved.created_at(), saved.updated_at());
        assert_eq!(replaced.version(), 2);
        assert_eq!(replaced.id(), saved.id());
        assert_eq!(replaced.created_at(), now);
        assert_eq!(replaced.updated_at(), later);
    }
}
