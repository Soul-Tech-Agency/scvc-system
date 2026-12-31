use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::application::ports::time_clock_limits::NameShown;
use crate::enterprise::entities::time_clock_invitation::TimeClockInvitation;

const VALID_FOR: Duration = Duration::minutes(10);

#[derive(Debug, Clone)]
pub struct ShownAccount {
    pub invitation: TimeClockInvitation,
    pub user_id: Uuid,
    pub name: NameShown,
    pub shown_at: DateTime<Utc>,
}

impl ShownAccount {
    fn is_valid_at(&self, now: DateTime<Utc>) -> bool {
        now - self.shown_at < VALID_FOR
    }
}

/// What each reference handed to a screen stands for. Kept in memory: after a restart the
/// references are refused and the name is shown again.
#[derive(Default)]
pub struct ShownAccounts {
    by_reference: Mutex<HashMap<Uuid, ShownAccount>>,
}

impl ShownAccounts {
    pub fn keep(&self, shown: ShownAccount) -> Uuid {
        let mut accounts = self
            .by_reference
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        accounts.retain(|_, kept| kept.is_valid_at(shown.shown_at));
        let reference = Uuid::now_v7();
        accounts.insert(reference, shown);
        reference
    }

    /// Hands out what `reference` stands for, once, to the member it was shown to.
    pub fn take(
        &self,
        reference: Uuid,
        member_id: Uuid,
        company_id: Uuid,
        employee_id: Uuid,
        now: DateTime<Utc>,
    ) -> Option<ShownAccount> {
        let mut accounts = self
            .by_reference
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let shown = accounts.get(&reference)?;
        if shown.name.member_id != member_id
            || shown.invitation.company_id() != company_id
            || shown.invitation.employee_id() != employee_id
        {
            return None;
        }
        accounts
            .remove(&reference)
            .filter(|shown| shown.is_valid_at(now))
    }
}
