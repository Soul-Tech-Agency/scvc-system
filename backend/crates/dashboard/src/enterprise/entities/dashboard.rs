use uuid::Uuid;

use super::card::Layout;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dashboard {
    id: Uuid,
    company_id: Uuid,
    user_id: Uuid,
    version: i32,
    layout: Layout,
}

impl Dashboard {
    pub fn new(company_id: Uuid, user_id: Uuid, layout: Layout) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            user_id,
            version: 1,
            layout,
        }
    }

    pub fn restore(
        id: Uuid,
        company_id: Uuid,
        user_id: Uuid,
        version: i32,
        layout: Layout,
    ) -> Self {
        Self {
            id,
            company_id,
            user_id,
            version,
            layout,
        }
    }

    pub fn replaced(&self, layout: Layout) -> Self {
        Self {
            version: self.version.saturating_add(1),
            layout,
            ..self.clone()
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn version(&self) -> i32 {
        self.version
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }
}
