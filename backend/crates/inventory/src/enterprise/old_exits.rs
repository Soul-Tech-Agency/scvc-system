use std::collections::{BTreeSet, HashMap, HashSet};

use chrono::{Datelike, NaiveDate};
use uuid::Uuid;

use super::outbound_harvest::{self, Portion};

/// A product and its owner, `None` for the company's own.
pub type Holding = (Uuid, Option<Uuid>);

/// Every holding with its places in the order an exit takes from them: sem safra, then the harvests
/// from the oldest.
pub type Places = HashMap<Holding, Vec<Place>>;

/// Where a holding keeps grain: a harvest, or sem safra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub harvest_id: Option<Uuid>,
    /// `None` for sem safra.
    pub starts_on: Option<NaiveDate>,
    /// Grams, now.
    pub balance: i64,
    /// Each day that changed it, with the least it held at the end of a day from that one to now.
    least: Vec<(NaiveDate, i64)>,
}

impl Place {
    /// `days`: what each one changed, from the first, without the movements undone later.
    pub fn new(
        harvest_id: Option<Uuid>,
        starts_on: Option<NaiveDate>,
        balance: i64,
        days: &[(NaiveDate, i64)],
    ) -> Self {
        let (mut held, mut lowest) = (balance, balance);
        let mut least: Vec<_> = days
            .iter()
            .rev()
            .map(|(day, change)| {
                lowest = lowest.min(held);
                held -= change;
                (*day, lowest)
            })
            .collect();
        least.reverse();
        Self {
            harvest_id,
            starts_on,
            balance,
            least,
        }
    }

    /// The least it held at the end of a day, from this one to now; nothing before its first.
    fn least_since(&self, day: NaiveDate) -> i64 {
        let days = self.least.partition_point(|(on, _)| *on <= day);
        days.checked_sub(1).map_or(0, |last| self.least[last].1)
    }
}

/// The exit of a ticket, in force, that left one harvest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldExit {
    pub ticket_id: Uuid,
    pub movement_id: Uuid,
    pub day: NaiveDate,
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Uuid,
    /// Grams, positive.
    pub quantity: i64,
}

impl OldExit {
    fn holding(&self) -> Holding {
        (self.product_id, self.owner_id)
    }

    /// Its month, as the first day.
    pub fn month(&self) -> NaiveDate {
        self.day.with_day(1).unwrap_or(self.day)
    }

    /// The places before the one it left that had started by its day, each with what it has had
    /// since then.
    fn older(&self, places: &Places) -> Vec<(Option<Uuid>, i64)> {
        let places = places.get(&self.holding()).map_or(&[][..], Vec::as_slice);
        let left = places
            .iter()
            .position(|place| place.harvest_id == Some(self.harvest_id))
            .unwrap_or_default();
        places[..left]
            .iter()
            .filter(|place| {
                place
                    .starts_on
                    .is_none_or(|starts_on| starts_on <= self.day)
            })
            .map(|place| (place.harvest_id, place.least_since(self.day)))
            .collect()
    }

    /// Whether some older place still has grain it could have left.
    pub fn may_change(&self, places: &Places) -> bool {
        self.older(places).iter().any(|(_, had)| *had > 0)
    }

    /// Where it would leave, given what each older place has. A partner's load takes what there is
    /// and keeps the rest where it was; one of the company moves whole or not at all, because its
    /// sale isn't divided.
    fn portions(&self, had: &[(Option<Uuid>, i64)]) -> Vec<Portion> {
        if self.owner_id.is_some() {
            return outbound_harvest::oldest_first(self.quantity, had, Some(self.harvest_id), true)
                .unwrap_or_default();
        }
        had.iter()
            .find(|(_, had)| *had >= self.quantity)
            .map(|(harvest_id, _)| Portion {
                harvest_id: *harvest_id,
                quantity: self.quantity,
                covered: true,
            })
            .into_iter()
            .collect()
    }
}

/// Why an exit that older grain could have covered stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptReason {
    /// The stock is still working on its ticket.
    StockWorking,
    /// Its ticket has a harvest of its own since it was corrected at the scale.
    HarvestFixed,
    /// A load of the company: the most an older place has of it.
    Partial {
        fits: i64,
    },
    /// Its sale is in a contract, which is of one harvest.
    Contract,
    ClosedHarvest(Uuid),
    ClosedMonth,
}

/// What keeps an exit where it is, whatever the balances say.
#[derive(Debug, Clone, Default)]
pub struct Obstacles {
    /// Tickets the stock is still working on.
    pub working: HashSet<Uuid>,
    /// Tickets with a harvest of their own since a correction at the scale.
    pub harvest_fixed: HashSet<Uuid>,
    /// Movements whose sale is in a contract.
    pub in_contract: HashSet<Uuid>,
    pub closed_harvests: HashSet<Uuid>,
    /// Each as its first day.
    pub closed_months: BTreeSet<NaiveDate>,
}

impl Obstacles {
    /// What only a person can lift comes last, so that the line asks to reopen a harvest or a month
    /// only when nothing else holds the exit.
    fn against(&self, exit: &OldExit, portions: &[Portion], fits: i64) -> Option<KeptReason> {
        if self.working.contains(&exit.ticket_id) {
            return Some(KeptReason::StockWorking);
        }
        if self.harvest_fixed.contains(&exit.ticket_id) {
            return Some(KeptReason::HarvestFixed);
        }
        if portions.is_empty() {
            return Some(KeptReason::Partial { fits });
        }
        if self.in_contract.contains(&exit.movement_id) {
            return Some(KeptReason::Contract);
        }
        let closed = portions
            .iter()
            .filter_map(|portion| portion.harvest_id)
            .chain([exit.harvest_id])
            .find(|harvest_id| self.closed_harvests.contains(harvest_id));
        if let Some(harvest_id) = closed {
            return Some(KeptReason::ClosedHarvest(harvest_id));
        }
        self.closed_months
            .contains(&exit.month())
            .then_some(KeptReason::ClosedMonth)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Examined {
    pub exit: OldExit,
    /// Where it would leave, what stays in the harvest it left included; empty when no older place
    /// has the company's whole load.
    pub portions: Vec<Portion>,
    /// `None` when it would change.
    pub kept: Option<KeptReason>,
}

/// #175: the exits, from the oldest, that would leave an older place by today's rule (ADR 0055),
/// and the ones that would but stay. Each takes only what the ones before it that change left; what
/// a change gives back to the harvest it left counts for none, so any of them can be done alone, and
/// a count made after a change may find exits that weren't there.
pub fn examine(exits: Vec<OldExit>, places: &Places, obstacles: &Obstacles) -> Vec<Examined> {
    let mut taken: HashMap<(Holding, Option<Uuid>), i64> = HashMap::new();
    let mut examined = Vec::new();
    for exit in exits {
        let had: Vec<_> = exit
            .older(places)
            .into_iter()
            .map(|(harvest_id, had)| {
                let taken = taken.get(&(exit.holding(), harvest_id)).copied();
                (harvest_id, had - taken.unwrap_or_default())
            })
            .collect();
        let most = had.iter().map(|(_, had)| *had).max().unwrap_or_default();
        if most <= 0 {
            continue;
        }
        let portions = exit.portions(&had);
        let kept = obstacles.against(&exit, &portions, most);
        if kept.is_none() {
            for portion in portions.iter().filter(|portion| portion.covered) {
                *taken
                    .entry((exit.holding(), portion.harvest_id))
                    .or_default() += portion.quantity;
            }
        }
        examined.push(Examined {
            exit,
            portions,
            kept,
        });
    }
    examined
}

/// What one place would hold with every change made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceChange {
    pub product_id: Uuid,
    pub owner_id: Option<Uuid>,
    pub harvest_id: Option<Uuid>,
    pub before: i64,
    pub after: i64,
}

/// Only the places a change touches, each holding's from the oldest.
pub fn balance_changes(examined: &[Examined], places: &Places) -> Vec<BalanceChange> {
    let mut moved: HashMap<Holding, HashMap<Option<Uuid>, i64>> = HashMap::new();
    for Examined { exit, portions, .. } in examined.iter().filter(|line| line.kept.is_none()) {
        let moved = moved.entry(exit.holding()).or_default();
        for portion in portions.iter().filter(|portion| portion.covered) {
            *moved.entry(portion.harvest_id).or_default() -= portion.quantity;
            *moved.entry(Some(exit.harvest_id)).or_default() += portion.quantity;
        }
    }
    moved
        .into_iter()
        .flat_map(|((product_id, owner_id), moved)| {
            places
                .get(&(product_id, owner_id))
                .into_iter()
                .flatten()
                .filter_map(move |place| {
                    let change = moved.get(&place.harvest_id)?;
                    Some(BalanceChange {
                        product_id,
                        owner_id,
                        harvest_id: place.harvest_id,
                        before: place.balance,
                        after: place.balance + change,
                    })
                })
        })
        .collect()
}

/// What the company would hold in each closed harvest with the exits the closings hold changed too.
/// They are counted again, because one that stays takes no grain from the ones after it.
pub fn closed_harvest_changes(
    exits: Vec<OldExit>,
    places: &Places,
    mut obstacles: Obstacles,
) -> Vec<BalanceChange> {
    let closed = std::mem::take(&mut obstacles.closed_harvests);
    let mut changes = balance_changes(&examine(exits, places, &obstacles), places);
    changes.retain(|change| {
        let harvest_id = change.harvest_id;
        change.owner_id.is_none() && harvest_id.is_some_and(|id| closed.contains(&id))
    });
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    const SACK: i64 = 60_000;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    /// Milho 2025 and Milho 2026 of one cerealista.
    struct Corn {
        product: Uuid,
        old: Uuid,
        current: Uuid,
        joao: Uuid,
        places: Places,
    }

    impl Corn {
        fn new() -> Self {
            Self {
                product: Uuid::now_v7(),
                old: Uuid::now_v7(),
                current: Uuid::now_v7(),
                joao: Uuid::now_v7(),
                places: Places::new(),
            }
        }

        /// The sacks each day put in or took out of a place, and what is left of them.
        fn with(
            mut self,
            owner_id: Option<Uuid>,
            harvest: Option<(Uuid, &str)>,
            days: &[(&str, i64)],
        ) -> Self {
            let days: Vec<_> = days
                .iter()
                .map(|(day, sacks)| (date(day), sacks * SACK))
                .collect();
            self.places
                .entry((self.product, owner_id))
                .or_default()
                .push(Place::new(
                    harvest.map(|(id, _)| id),
                    harvest.map(|(_, starts_on)| date(starts_on)),
                    days.iter().map(|(_, change)| change).sum(),
                    &days,
                ));
            self
        }

        /// These sacks of the owner in each of the two harvests since they began.
        fn holding(self, owner_id: Option<Uuid>, old: i64, current: i64) -> Self {
            let (first, second) = ((self.old, "2025-01-01"), (self.current, "2026-01-01"));
            self.with(owner_id, Some(first), &[("2025-03-01", old)])
                .with(owner_id, Some(second), &[("2026-03-01", current)])
        }

        fn exit(&self, owner_id: Option<Uuid>, day: &str, sacks: i64) -> OldExit {
            OldExit {
                ticket_id: Uuid::now_v7(),
                movement_id: Uuid::now_v7(),
                day: date(day),
                product_id: self.product,
                owner_id,
                harvest_id: self.current,
                quantity: sacks * SACK,
            }
        }

        fn examine(&self, exits: &[&OldExit], obstacles: &Obstacles) -> Vec<Examined> {
            let exits = exits.iter().map(|exit| (*exit).clone()).collect();
            examine(exits, &self.places, obstacles)
        }
    }

    /// The sacks it would take from each harvest, or why it stays.
    type Line = Result<Vec<(Option<Uuid>, i64)>, KeptReason>;

    fn lines(examined: &[Examined]) -> Vec<Line> {
        examined
            .iter()
            .map(|line| match line.kept {
                Some(reason) => Err(reason),
                None => Ok(line
                    .portions
                    .iter()
                    .map(|portion| (portion.harvest_id, portion.quantity / SACK))
                    .collect()),
            })
            .collect()
    }

    #[test]
    fn the_partner_takes_what_the_older_harvest_has_and_the_company_only_a_whole_load() {
        let corn = Corn::new();
        let joao = Some(corn.joao);
        let corn = corn.holding(joao, 300, 100).holding(None, 1_000, 200);
        let (old, current) = (Some(corn.old), Some(corn.current));
        let exits = [
            corn.exit(joao, "2026-10-02", 500),
            corn.exit(None, "2026-11-05", 600),
            corn.exit(None, "2026-11-06", 500),
            corn.exit(None, "2026-11-07", 400),
        ];
        let obstacles = Obstacles {
            in_contract: HashSet::from([exits[3].movement_id]),
            ..Obstacles::default()
        };

        let examined = corn.examine(&exits.each_ref(), &obstacles);

        assert_eq!(
            lines(&examined),
            [
                Ok(vec![(old, 300), (current, 200)]),
                Ok(vec![(old, 600)]),
                Err(KeptReason::Partial { fits: 400 * SACK }),
                Err(KeptReason::Contract),
            ]
        );
        assert_eq!(examined[2].portions, []);
        assert_eq!(examined[3].portions[0].harvest_id, old);
        let mut balances: Vec<_> = balance_changes(&examined, &corn.places)
            .into_iter()
            .map(|change| {
                let sacks = (change.before / SACK, change.after / SACK);
                (change.owner_id, change.harvest_id, sacks)
            })
            .collect();
        balances.sort_by_key(|(owner_id, ..)| *owner_id);
        assert_eq!(
            balances,
            [
                (None, old, (1_000, 400)),
                (None, current, (200, 800)),
                (joao, old, (300, 0)),
                (joao, current, (100, 400)),
            ]
        );
    }

    #[test]
    fn sem_safra_comes_first_and_a_harvest_that_had_not_started_is_left_out() {
        let corn = Corn::new();
        let joao = Some(corn.joao);
        let between = Uuid::now_v7();
        let (old, current) = (corn.old, corn.current);
        let corn = corn
            .with(joao, None, &[("2026-01-10", 50)])
            .with(joao, Some((old, "2025-01-01")), &[("2025-03-01", 80)])
            .with(joao, Some((between, "2026-06-01")), &[("2026-02-01", 90)])
            .with(joao, Some((current, "2026-07-01")), &[("2026-02-01", 10)]);

        let before = corn.exit(joao, "2026-05-31", 500);
        let after = corn.exit(joao, "2026-06-01", 500);

        assert_eq!(
            lines(&corn.examine(&[&before], &Obstacles::default())),
            [Ok(vec![(None, 50), (Some(old), 80), (Some(current), 370)])]
        );
        assert_eq!(
            lines(&corn.examine(&[&after], &Obstacles::default())),
            [Ok(vec![
                (None, 50),
                (Some(old), 80),
                (Some(between), 90),
                (Some(current), 280)
            ])]
        );
    }

    #[test]
    fn only_the_grain_that_was_there_on_the_day_and_never_left_since_counts() {
        let corn = Corn::new();
        let joao = Some(corn.joao);
        let (old, current) = (corn.old, corn.current);
        let corn = corn
            .with(
                joao,
                Some((old, "2025-01-01")),
                &[
                    ("2026-04-01", 100),
                    ("2026-04-20", -70),
                    ("2026-05-10", 200),
                ],
            )
            .with(joao, Some((current, "2026-01-01")), &[("2026-03-01", 900)]);
        let on = |day| lines(&corn.examine(&[&corn.exit(joao, day, 500)], &Obstacles::default()));
        let takes = |sacks: i64| vec![Ok(vec![(Some(old), sacks), (Some(current), 500 - sacks)])];

        assert_eq!(on("2026-03-31"), [], "nothing was there yet");
        assert_eq!(on("2026-04-01"), takes(30), "the 70 sacks left later");
        assert_eq!(on("2026-04-20"), takes(30));
        assert_eq!(on("2026-05-09"), takes(30));
        assert_eq!(on("2026-05-10"), takes(230));
    }

    #[test]
    fn a_line_takes_only_what_the_changes_before_it_leave_and_a_kept_one_takes_nothing() {
        let corn = Corn::new();
        let corn = corn.holding(None, 700, 0);
        let old = Some(corn.old);
        let exits = [
            corn.exit(None, "2026-11-05", 600),
            corn.exit(None, "2026-11-06", 600),
            corn.exit(None, "2026-11-07", 100),
            corn.exit(None, "2026-11-08", 1),
        ];
        let all = lines(&corn.examine(&exits.each_ref(), &Obstacles::default()));
        let first_in_contract = Obstacles {
            in_contract: HashSet::from([exits[0].movement_id]),
            ..Obstacles::default()
        };
        let kept = lines(&corn.examine(&exits.each_ref(), &first_in_contract));

        assert_eq!(
            all,
            [
                Ok(vec![(old, 600)]),
                Err(KeptReason::Partial { fits: 100 * SACK }),
                Ok(vec![(old, 100)]),
            ],
            "nothing is left for the last one, which isn't even a line"
        );
        assert_eq!(
            kept,
            [
                Err(KeptReason::Contract),
                Ok(vec![(old, 600)]),
                Ok(vec![(old, 100)]),
            ]
        );
    }

    #[test]
    fn a_line_asks_to_reopen_something_only_when_nothing_else_holds_the_exit() {
        let corn = Corn::new().holding(None, 1_000, 0);
        let exit = corn.exit(None, "2026-11-05", 600);
        let too_big = corn.exit(None, "2026-11-05", 1_001);
        let reason = |exit: &OldExit, obstacles: &Obstacles| {
            corn.examine(&[exit], obstacles)[0].kept.unwrap()
        };
        let mut obstacles = Obstacles {
            working: HashSet::from([exit.ticket_id, too_big.ticket_id]),
            harvest_fixed: HashSet::from([too_big.ticket_id]),
            in_contract: HashSet::from([exit.movement_id, too_big.movement_id]),
            closed_harvests: HashSet::from([corn.old, corn.current]),
            closed_months: BTreeSet::from([date("2026-11-01")]),
        };

        assert_eq!(reason(&too_big, &obstacles), KeptReason::StockWorking);
        assert_eq!(reason(&exit, &obstacles), KeptReason::StockWorking);
        obstacles.working.clear();
        assert_eq!(reason(&too_big, &obstacles), KeptReason::HarvestFixed);
        obstacles.harvest_fixed.clear();
        assert_eq!(
            reason(&too_big, &obstacles),
            KeptReason::Partial { fits: 1_000 * SACK }
        );
        assert_eq!(reason(&exit, &obstacles), KeptReason::Contract);
        obstacles.in_contract.clear();
        assert_eq!(
            reason(&exit, &obstacles),
            KeptReason::ClosedHarvest(corn.old)
        );
        obstacles.closed_harvests.remove(&corn.old);
        assert_eq!(
            reason(&exit, &obstacles),
            KeptReason::ClosedHarvest(corn.current)
        );
        obstacles.closed_harvests.clear();
        assert_eq!(reason(&exit, &obstacles), KeptReason::ClosedMonth);
        obstacles.closed_months.clear();
        assert_eq!(corn.examine(&[&exit], &obstacles)[0].kept, None);
    }

    #[test]
    fn an_exit_of_the_oldest_place_or_of_a_harvest_unknown_to_the_balances_never_changes() {
        let corn = Corn::new().holding(None, 1_000, 200);
        let mut oldest = corn.exit(None, "2026-11-05", 100);
        oldest.harvest_id = corn.old;
        let mut unknown = corn.exit(None, "2026-11-05", 100);
        unknown.harvest_id = Uuid::now_v7();
        let of_another = corn.exit(Some(corn.joao), "2026-11-05", 100);

        for exit in [&oldest, &unknown, &of_another] {
            assert!(!exit.may_change(&corn.places));
        }
        assert!(corn.exit(None, "2026-11-05", 1).may_change(&corn.places));
        assert_eq!(
            corn.examine(&[&oldest, &unknown, &of_another], &Obstacles::default()),
            []
        );
    }
}
