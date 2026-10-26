use crate::enterprise::value_objects::observation_situation::ObservationSituation;

const TOP_TENTHS: i64 = 50;
const FLOOR_TENTHS: i64 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectorScore(i64);

impl SectorScore {
    pub fn of(situations: impl IntoIterator<Item = ObservationSituation>) -> Option<Self> {
        let mut seen = false;
        let mut tenths = TOP_TENTHS;
        for situation in situations {
            seen = true;
            tenths -= situation.penalty_tenths();
        }
        seen.then_some(Self(tenths.max(FLOOR_TENTHS)))
    }

    #[cfg(test)]
    pub fn tenths(&self) -> i64 {
        self.0
    }

    pub fn value(&self) -> f64 {
        self.0 as f64 / 10.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::value_objects::observation_situation::ObservationSituation::{
        Done, Minor, Moderate, Ok, Severe,
    };

    #[test]
    fn one_minor_and_one_moderate_score_three_and_a_half() {
        let score = SectorScore::of([Minor, Moderate]).unwrap();

        assert_eq!(score.tenths(), 35);
        assert_eq!(score.value(), 3.5);
    }

    #[test]
    fn three_severe_never_go_below_one() {
        assert_eq!(
            SectorScore::of([Severe, Severe, Severe]).unwrap().tenths(),
            10
        );
    }

    #[test]
    fn ok_and_done_keep_five() {
        assert_eq!(SectorScore::of([Ok, Done, Ok]).unwrap().tenths(), 50);
    }

    #[test]
    fn a_sector_without_observations_has_no_score() {
        assert_eq!(SectorScore::of([]), None);
    }

    #[test]
    fn each_situation_takes_its_own_penalty_from_five() {
        assert_eq!(SectorScore::of([Minor]).unwrap().tenths(), 45);
        assert_eq!(SectorScore::of([Moderate]).unwrap().tenths(), 40);
        assert_eq!(SectorScore::of([Severe]).unwrap().tenths(), 30);
        assert_eq!(SectorScore::of([Minor]).unwrap().value(), 4.5);
    }

    #[test]
    fn reaching_one_exactly_is_not_a_clamp_and_going_past_it_stays_at_one() {
        assert_eq!(
            SectorScore::of([Severe, Moderate, Moderate])
                .unwrap()
                .tenths(),
            10
        );
        assert_eq!(
            SectorScore::of([Severe, Moderate, Moderate, Minor])
                .unwrap()
                .tenths(),
            10
        );
        assert_eq!(
            SectorScore::of([Severe, Severe, Minor]).unwrap().tenths(),
            10
        );
        assert_eq!(SectorScore::of([Minor; 20]).unwrap().tenths(), 10);
    }

    #[test]
    fn four_moderate_reach_one_and_three_still_leave_two() {
        assert_eq!(SectorScore::of([Moderate; 3]).unwrap().tenths(), 20);
        assert_eq!(SectorScore::of([Moderate; 4]).unwrap().tenths(), 10);
    }

    #[test]
    fn many_ok_and_done_never_raise_it_above_five() {
        assert_eq!(SectorScore::of([Ok; 30]).unwrap().tenths(), 50);
        assert_eq!(
            SectorScore::of([Done, Ok, Done, Minor]).unwrap().tenths(),
            45
        );
    }

    #[test]
    fn the_order_of_the_observations_does_not_matter() {
        assert_eq!(
            SectorScore::of([Severe, Minor, Ok, Moderate]),
            SectorScore::of([Moderate, Ok, Minor, Severe])
        );
    }
}
