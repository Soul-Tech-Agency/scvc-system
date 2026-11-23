use std::error::Error;
use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::events::{
    CompanyPurged, Event, EventEnvelope, EventSubscriber, InboxEntry, MemberRemoved, UserPurged,
};
use shared_kernel::{Actor, Caller};
use sqlx::PgPool;

use crate::application::repositories::LayoutRepository;
use crate::application::usecases::purge::company_purged::{
    PurgeCompanyLayoutsRequest, PurgeCompanyLayoutsUseCase,
};
use crate::application::usecases::purge::member_removed::{
    RemoveMemberLayoutRequest, RemoveMemberLayoutUseCase,
};
use crate::application::usecases::purge::user_purged::{
    PurgeUserLayoutsRequest, PurgeUserLayoutsUseCase,
};
use crate::infra::database::PgLayoutRepository;

pub(crate) fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>> {
    let layouts: Arc<dyn LayoutRepository> = Arc::new(PgLayoutRepository::new(pool));
    vec![
        Arc::new(MemberRemovedSubscriber {
            usecase: RemoveMemberLayoutUseCase::new(layouts.clone()),
        }),
        Arc::new(UserPurgedSubscriber {
            usecase: PurgeUserLayoutsUseCase::new(layouts.clone()),
        }),
        Arc::new(CompanyPurgedSubscriber {
            usecase: PurgeCompanyLayoutsUseCase::new(layouts),
        }),
    ]
}

fn decode<E: Event>(event: &EventEnvelope) -> Result<E, Box<dyn Error + Send + Sync>> {
    event
        .decode::<E>()
        .map_err(|_| format!("invalid {} payload", E::TYPE).into())
}

fn inbox(event: &EventEnvelope, subscriber: &'static str) -> InboxEntry {
    InboxEntry {
        event_id: event.id,
        subscriber,
    }
}

pub(crate) struct MemberRemovedSubscriber {
    usecase: RemoveMemberLayoutUseCase,
}

#[async_trait]
impl EventSubscriber for MemberRemovedSubscriber {
    fn name(&self) -> &'static str {
        "dashboard.MemberRemoved"
    }

    fn event_type(&self) -> &'static str {
        MemberRemoved::TYPE
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload = decode::<MemberRemoved>(event)?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                RemoveMemberLayoutRequest {
                    user_id: payload.user_id,
                    occurred_at: event.occurred_at,
                    inbox: inbox(event, self.name()),
                },
            )
            .await?;
        tracing::debug!(deleted = ?response.data, "member layouts deleted");
        Ok(())
    }
}

pub(crate) struct UserPurgedSubscriber {
    usecase: PurgeUserLayoutsUseCase,
}

#[async_trait]
impl EventSubscriber for UserPurgedSubscriber {
    fn name(&self) -> &'static str {
        "dashboard.UserPurged"
    }

    fn event_type(&self) -> &'static str {
        UserPurged::TYPE
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload = decode::<UserPurged>(event)?;
        let response = self
            .usecase
            .handle(
                &Caller::system(event.request_id),
                PurgeUserLayoutsRequest {
                    user_id: payload.user_id,
                    inbox: inbox(event, self.name()),
                },
            )
            .await?;
        tracing::debug!(deleted = ?response.data, "user layouts deleted");
        Ok(())
    }
}

pub(crate) struct CompanyPurgedSubscriber {
    usecase: PurgeCompanyLayoutsUseCase,
}

#[async_trait]
impl EventSubscriber for CompanyPurgedSubscriber {
    fn name(&self) -> &'static str {
        "dashboard.CompanyPurged"
    }

    fn event_type(&self) -> &'static str {
        CompanyPurged::TYPE
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload = decode::<CompanyPurged>(event)?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                PurgeCompanyLayoutsRequest {
                    inbox: inbox(event, self.name()),
                },
            )
            .await?;
        tracing::debug!(deleted = ?response.data, "company layouts deleted");
        Ok(())
    }
}
