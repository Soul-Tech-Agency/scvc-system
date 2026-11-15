use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{
    Event, EventEnvelope, EventSubscriber, InboxEntry, ScheduledSalaryAmountChangeRefused,
    ScheduledSalaryAmountChanged, ScheduledSalaryCancelRefused, ScheduledSalaryCanceled,
    ScheduledSalaryRegistered, ScheduledSalaryRejected, ScheduledSalaryReplacedByManual,
    ScheduledSalarySettled,
};
use uuid::Uuid;

use crate::application::usecases::salary::answer::{
    RecordSalaryAnswerRequest, RecordSalaryAnswerUseCase,
};
use crate::application::usecases::salary::replaced::{
    ReplacedByManualRequest, ReplacedByManualUseCase,
};
use crate::application::usecases::salary::settled::{
    LaunchOnSettlementRequest, LaunchOnSettlementUseCase,
};
use crate::enterprise::services::salary_ledger::LedgerCommand;

/// One of finance's four answers about a launch (ADR 0015, Decisions 1 and 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Registered,
    Rejected,
    Canceled,
    CancelRefused,
    AmountChanged,
    AmountChangeRefused,
}

impl Answer {
    pub const ALL: [Self; 6] = [
        Self::Registered,
        Self::Rejected,
        Self::Canceled,
        Self::CancelRefused,
        Self::AmountChanged,
        Self::AmountChangeRefused,
    ];

    fn event_type(self) -> &'static str {
        match self {
            Self::Registered => ScheduledSalaryRegistered::TYPE,
            Self::Rejected => ScheduledSalaryRejected::TYPE,
            Self::Canceled => ScheduledSalaryCanceled::TYPE,
            Self::CancelRefused => ScheduledSalaryCancelRefused::TYPE,
            Self::AmountChanged => ScheduledSalaryAmountChanged::TYPE,
            Self::AmountChangeRefused => ScheduledSalaryAmountChangeRefused::TYPE,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Registered => "staff.ScheduledSalaryRegistered",
            Self::Rejected => "staff.ScheduledSalaryRejected",
            Self::Canceled => "staff.ScheduledSalaryCanceled",
            Self::CancelRefused => "staff.ScheduledSalaryCancelRefused",
            Self::AmountChanged => "staff.ScheduledSalaryAmountChanged",
            Self::AmountChangeRefused => "staff.ScheduledSalaryAmountChangeRefused",
        }
    }

    fn decode(self, event: &EventEnvelope) -> Result<(Uuid, LedgerCommand), serde_json::Error> {
        Ok(match self {
            Self::Registered => {
                let payload: ScheduledSalaryRegistered = event.decode()?;
                (
                    payload.company_id,
                    LedgerCommand::Registered {
                        launch_id: payload.launch_id,
                        employee_payment_id: payload.employee_payment_id,
                        title_id: payload.title_id,
                    },
                )
            }
            Self::Rejected => {
                let payload: ScheduledSalaryRejected = event.decode()?;
                (
                    payload.company_id,
                    LedgerCommand::Rejected {
                        launch_id: payload.launch_id,
                        code: payload.code,
                    },
                )
            }
            Self::Canceled => {
                let payload: ScheduledSalaryCanceled = event.decode()?;
                (
                    payload.company_id,
                    LedgerCommand::Canceled {
                        launch_id: payload.launch_id,
                    },
                )
            }
            Self::CancelRefused => {
                let payload: ScheduledSalaryCancelRefused = event.decode()?;
                (
                    payload.company_id,
                    LedgerCommand::CancelRefused {
                        launch_id: payload.launch_id,
                        code: payload.code,
                    },
                )
            }
            Self::AmountChanged => {
                let payload: ScheduledSalaryAmountChanged = event.decode()?;
                (
                    payload.company_id,
                    LedgerCommand::AmountChanged {
                        launch_id: payload.launch_id,
                        change_id: payload.change_id,
                        amount: payload.amount,
                    },
                )
            }
            Self::AmountChangeRefused => {
                let payload: ScheduledSalaryAmountChangeRefused = event.decode()?;
                (
                    payload.company_id,
                    LedgerCommand::AmountChangeRefused {
                        launch_id: payload.launch_id,
                        change_id: payload.change_id,
                        code: payload.code,
                    },
                )
            }
        })
    }
}

pub struct ScheduledSalarySubscriber {
    answer: Answer,
    usecase: RecordSalaryAnswerUseCase,
}

impl ScheduledSalarySubscriber {
    pub fn new(answer: Answer, usecase: RecordSalaryAnswerUseCase) -> Self {
        Self { answer, usecase }
    }
}

#[async_trait]
impl EventSubscriber for ScheduledSalarySubscriber {
    fn name(&self) -> &'static str {
        self.answer.name()
    }

    fn event_type(&self) -> &'static str {
        self.answer.event_type()
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let (company_id, command) = self
            .answer
            .decode(event)
            .map_err(|_| format!("could not decode the {} payload", self.answer.event_type()))?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, company_id),
                RecordSalaryAnswerRequest {
                    command,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                    answered_at: event.occurred_at,
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            applied = response.data,
            "{} handled",
            self.answer.event_type()
        );
        Ok(())
    }
}

/// `ScheduledSalarySettled` (ADR 0015 Change 1, S2): launches the next months on settlement.
pub struct ScheduledSalarySettledSubscriber {
    usecase: LaunchOnSettlementUseCase,
}

impl ScheduledSalarySettledSubscriber {
    pub fn new(usecase: LaunchOnSettlementUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for ScheduledSalarySettledSubscriber {
    fn name(&self) -> &'static str {
        "staff.ScheduledSalarySettled"
    }

    fn event_type(&self) -> &'static str {
        ScheduledSalarySettled::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: ScheduledSalarySettled = event.decode().map_err(|_| {
            format!(
                "could not decode the {} payload",
                ScheduledSalarySettled::TYPE
            )
        })?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                LaunchOnSettlementRequest {
                    launch_id: payload.launch_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(
            event_id = %event.id,
            applied = response.data,
            "{} handled",
            ScheduledSalarySettled::TYPE
        );
        Ok(())
    }
}

/// `ScheduledSalaryReplacedByManual` (ADR 0015 Change 1, S1b): a manual Salário replaced the
/// launch.
pub struct ScheduledSalaryReplacedSubscriber {
    usecase: ReplacedByManualUseCase,
}

impl ScheduledSalaryReplacedSubscriber {
    pub fn new(usecase: ReplacedByManualUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for ScheduledSalaryReplacedSubscriber {
    fn name(&self) -> &'static str {
        "staff.ScheduledSalaryReplacedByManual"
    }

    fn event_type(&self) -> &'static str {
        ScheduledSalaryReplacedByManual::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: ScheduledSalaryReplacedByManual = event.decode().map_err(|_| {
            format!(
                "could not decode the {} payload",
                ScheduledSalaryReplacedByManual::TYPE
            )
        })?;
        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                ReplacedByManualRequest {
                    launch_id: payload.launch_id,
                    inbox: InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    },
                },
            )
            .await?;
        tracing::debug!(
            event_id = %event.id,
            applied = response.data,
            "{} handled",
            ScheduledSalaryReplacedByManual::TYPE
        );
        Ok(())
    }
}
