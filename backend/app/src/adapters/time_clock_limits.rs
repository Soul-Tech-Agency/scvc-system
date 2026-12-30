use std::collections::HashMap;
use std::error::Error;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use shared_kernel::events::{Event, EventEnvelope, EventSubscriber, MemberRemoved};
use uuid::Uuid;

use crate::middleware::rate_limit::RateLimiter;

const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

const INVITES_PER_MEMBER: usize = 40;
const INVITES_PER_COMPANY: usize = 80;
const STATES_PER_MEMBER: usize = 300;
const STATES_PER_COMPANY: usize = 900;
const NAMES_PER_MEMBER_HOUR: usize = 20;
const NAMES_PER_MEMBER_DAY: usize = 60;
const NAMES_PER_COMPANY_HOUR: usize = 60;
const NAMES_PER_COMPANY_DAY: usize = 120;

struct Limits {
    member: Arc<RateLimiter<Uuid>>,
    company: Arc<RateLimiter<Uuid>>,
}

impl Limits {
    fn new(member: usize, company: usize, window: Duration) -> Self {
        Self {
            member: RateLimiter::shared(member, window),
            company: RateLimiter::shared(company, window),
        }
    }

    fn allow(&self, member_id: Uuid, company_id: Uuid, now: Instant) -> bool {
        if !self.member.allow(member_id, now) {
            return false;
        }
        if !self.company.allow(company_id, now) {
            self.member.refund(&member_id, now);
            return false;
        }
        true
    }

    fn refund(&self, member_id: Uuid, company_id: Uuid, at: Instant) {
        self.member.refund(&member_id, at);
        self.company.refund(&company_id, at);
    }

    fn restore(&self, member_id: Uuid, company_id: Uuid, at: Instant) {
        self.member.restore(member_id, at);
        self.company.restore(company_id, at);
    }
}

struct Release {
    shown: staff::NameShown,
    user_id: Uuid,
}

/// The limits of the invitation to the time clock, kept in the memory of the process as the other
/// limits of the API.
pub struct TimeClockLimits {
    invites: Limits,
    states: Limits,
    names_per_hour: Limits,
    names_per_day: Limits,
    releases: Mutex<HashMap<(Uuid, Uuid), Release>>,
}

impl TimeClockLimits {
    pub fn new() -> Self {
        Self {
            invites: Limits::new(INVITES_PER_MEMBER, INVITES_PER_COMPANY, HOUR),
            states: Limits::new(STATES_PER_MEMBER, STATES_PER_COMPANY, HOUR),
            names_per_hour: Limits::new(NAMES_PER_MEMBER_HOUR, NAMES_PER_COMPANY_HOUR, HOUR),
            names_per_day: Limits::new(NAMES_PER_MEMBER_DAY, NAMES_PER_COMPANY_DAY, DAY),
            releases: Mutex::new(HashMap::new()),
        }
    }

    fn show_name_at(
        &self,
        member_id: Uuid,
        company_id: Uuid,
        at: Instant,
    ) -> Option<staff::NameShown> {
        if !self.names_per_hour.allow(member_id, company_id, at) {
            return None;
        }
        if !self.names_per_day.allow(member_id, company_id, at) {
            self.names_per_hour.refund(member_id, company_id, at);
            return None;
        }
        Some(staff::NameShown {
            member_id,
            company_id,
            at,
        })
    }

    fn undo(&self, undone: impl Fn(&(Uuid, Uuid), &Release) -> bool) {
        let mut releases = self.releases.lock().unwrap_or_else(PoisonError::into_inner);
        releases.retain(|key, release| {
            let undone = undone(key, release);
            if undone {
                self.names_per_day.restore(
                    release.shown.member_id,
                    release.shown.company_id,
                    release.shown.at,
                );
            }
            !undone
        });
    }

    fn membership_ended(&self, company_id: Uuid, user_id: Uuid) {
        self.undo(|(company, _), release| *company == company_id && release.user_id == user_id);
    }
}

impl staff::TimeClockLimits for TimeClockLimits {
    fn invite(&self, member_id: Uuid, company_id: Uuid) -> bool {
        self.invites.allow(member_id, company_id, Instant::now())
    }

    fn read_state(&self, member_id: Uuid, company_id: Uuid) -> bool {
        self.states.allow(member_id, company_id, Instant::now())
    }

    fn show_name(&self, member_id: Uuid, company_id: Uuid) -> Option<staff::NameShown> {
        self.show_name_at(member_id, company_id, Instant::now())
    }

    fn released(&self, shown: staff::NameShown, employee_id: Uuid, user_id: Uuid) {
        let mut releases = self.releases.lock().unwrap_or_else(PoisonError::into_inner);
        releases.retain(|_, release| release.shown.at.elapsed() < DAY);
        self.names_per_day
            .refund(shown.member_id, shown.company_id, shown.at);
        releases.insert((shown.company_id, employee_id), Release { shown, user_id });
    }

    fn linked(&self, company_id: Uuid, employee_id: Uuid, user_id: Option<Uuid>) {
        self.undo(|key, release| {
            *key == (company_id, employee_id) && user_id != Some(release.user_id)
        });
    }
}

/// Counts the name again when the released person leaves the company. Handling the event again
/// changes nothing.
pub struct MemberRemovedSubscriber {
    limits: Arc<TimeClockLimits>,
}

impl MemberRemovedSubscriber {
    pub fn new(limits: Arc<TimeClockLimits>) -> Self {
        Self { limits }
    }
}

#[async_trait]
impl EventSubscriber for MemberRemovedSubscriber {
    fn name(&self) -> &'static str {
        "time_clock_limits.MemberRemoved"
    }

    fn event_type(&self) -> &'static str {
        MemberRemoved::TYPE
    }

    async fn handle(&self, event: &EventEnvelope) -> Result<(), Box<dyn Error + Send + Sync>> {
        let payload: MemberRemoved = event
            .decode()
            .map_err(|_| "could not decode the MemberRemoved payload")?;
        self.limits
            .membership_ended(payload.company_id, payload.user_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::Caller;
    use staff::TimeClockLimits as _;

    use super::*;

    fn ids<const N: usize>() -> [Uuid; N] {
        std::array::from_fn(|_| Uuid::now_v7())
    }

    fn hours_ago(hours: u64) -> Instant {
        Instant::now()
            .checked_sub(Duration::from_secs(hours * 60 * 60 + 60))
            .unwrap()
    }

    #[tokio::test]
    async fn invites_forty_times_an_hour_per_member_in_all_the_companies() {
        let limits = TimeClockLimits::new();
        let [ana, bruno, first, second] = ids();

        for turn in 0..40 {
            assert!(limits.invite(ana, if turn % 2 == 0 { first } else { second }));
        }

        assert!(!limits.invite(ana, first));
        assert!(!limits.invite(ana, second));
        assert!(limits.invite(bruno, first));
    }

    #[tokio::test]
    async fn invites_eighty_times_an_hour_per_company_and_refuses_the_third_member() {
        let limits = TimeClockLimits::new();
        let [ana, bruno, carla, company, other] = ids();

        for member in [ana, bruno] {
            for _ in 0..40 {
                assert!(limits.invite(member, company));
            }
        }

        assert!(!limits.invite(carla, company));
        for _ in 0..40 {
            assert!(limits.invite(carla, other), "a refusal costs nothing");
        }
    }

    #[tokio::test]
    async fn reads_the_state_three_hundred_times_per_member_and_nine_hundred_per_company() {
        let limits = TimeClockLimits::new();
        let [company, late, other] = ids();

        for _ in 0..3 {
            let [member] = ids();
            for _ in 0..300 {
                assert!(limits.read_state(member, company));
            }
            assert!(!limits.read_state(member, other));
        }

        assert!(!limits.read_state(late, company));
        assert!(limits.read_state(late, other));
    }

    #[tokio::test]
    async fn shows_twenty_names_an_hour_per_member_and_sixty_per_company() {
        let limits = TimeClockLimits::new();
        let [company, late, other] = ids();

        for _ in 0..3 {
            let [member] = ids();
            for _ in 0..20 {
                assert!(limits.show_name(member, company).is_some());
            }
            assert!(limits.show_name(member, other).is_none());
        }

        assert!(limits.show_name(late, company).is_none());
        assert!(limits.show_name(late, other).is_some());
    }

    fn show(limits: &TimeClockLimits, member: Uuid, company: Uuid) -> Vec<staff::NameShown> {
        [4, 3, 2]
            .into_iter()
            .flat_map(|hours| (0..20).map(move |_| hours_ago(hours)))
            .map(|at| limits.show_name_at(member, company, at).unwrap())
            .collect()
    }

    #[tokio::test]
    async fn sixty_names_shown_in_a_day_block_the_next_one_and_sixty_released_do_not() {
        let [ana, bruno, company] = ids();
        let kept = TimeClockLimits::new();
        show(&kept, ana, company);
        let released = TimeClockLimits::new();
        for name in show(&released, bruno, company) {
            let [employee, user] = ids();
            released.released(name, employee, user);
        }

        assert!(kept.show_name(ana, company).is_none());
        assert!(released.show_name(bruno, company).is_some());
    }

    #[tokio::test]
    async fn a_hundred_and_twenty_names_in_a_day_block_the_company() {
        let limits = TimeClockLimits::new();
        let [ana, bruno, carla, company, other] = ids();
        for hours in [4, 3, 2] {
            for member in [ana, bruno] {
                for _ in 0..20 {
                    let shown = limits.show_name_at(member, company, hours_ago(hours));
                    assert!(shown.is_some());
                }
            }
        }

        assert!(limits.show_name(carla, company).is_none());
        assert!(limits.show_name(carla, other).is_some());
    }

    #[tokio::test]
    async fn a_released_name_is_not_given_back_to_the_hour() {
        let limits = TimeClockLimits::new();
        let [ana, company] = ids();
        for _ in 0..20 {
            let [employee, user] = ids();
            let name = limits.show_name(ana, company).unwrap();
            limits.released(name, employee, user);
        }

        assert!(limits.show_name(ana, company).is_none());
    }

    #[tokio::test]
    async fn a_release_undone_counts_again_once() {
        let [ana, company, employee, user, someone] = ids();
        let undo: [fn(&TimeClockLimits, [Uuid; 4]); 3] = [
            |limits, [company, employee, _, _]| limits.linked(company, employee, None),
            |limits, [company, employee, _, someone]| {
                limits.linked(company, employee, Some(someone));
            },
            |limits, [company, _, user, _]| limits.membership_ended(company, user),
        ];
        for undo in undo {
            let limits = TimeClockLimits::new();
            let mut names = show(&limits, ana, company);
            limits.released(names.remove(0), employee, user);
            limits.released(names.remove(0), someone, someone);

            limits.linked(company, employee, Some(user));
            limits.membership_ended(company, ana);
            undo(&limits, [company, employee, user, someone]);
            undo(&limits, [company, employee, user, someone]);

            assert!(limits.show_name(ana, company).is_some());
            assert!(limits.show_name(ana, company).is_none());
        }
    }

    #[tokio::test]
    async fn the_end_of_the_membership_reaches_the_limits_by_its_event() {
        let limits = Arc::new(TimeClockLimits::new());
        let [ana, company, employee, user] = ids();
        let mut names = show(&limits, ana, company);
        limits.released(names.remove(0), employee, user);

        MemberRemovedSubscriber::new(limits.clone())
            .handle(&EventEnvelope::new(
                &Caller::system(None),
                &MemberRemoved {
                    company_id: company,
                    user_id: user,
                    removed_at: Utc::now(),
                },
            ))
            .await
            .unwrap();

        assert!(limits.show_name(ana, company).is_none());
    }
}
