use uuid::Uuid;

const SACK_KG: i128 = 60;

pub fn div_half_up(numerator: i128, denominator: i128) -> i128 {
    (2 * numerator + denominator).div_euclid(2 * denominator)
}

fn narrow(value: i128) -> i64 {
    i64::try_from(value).unwrap_or(if value < 0 { i64::MIN } else { i64::MAX })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CostLine {
    pub category_id: Uuid,
    pub total: i64,
    pub share: i16,
    pub counted: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrainLine {
    pub product_id: Uuid,
    pub received_kg: i64,
    pub dried_kg: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DryingCost {
    pub lines: Vec<CostLine>,
    pub cost: i64,
    pub received_kg: i64,
    pub dried_kg: i64,
    pub received_sacks: i64,
    pub dried_sacks: i64,
    pub cost_per_received_sack: Option<i64>,
    pub cost_per_dried_sack: Option<i64>,
    pub fee_per_sack: Option<i64>,
    pub difference_per_sack: Option<i64>,
}

fn sacks(kg: i128) -> i64 {
    narrow(div_half_up(kg * 100, SACK_KG))
}

fn per_sack(cost: i128, kg: i128) -> Option<i64> {
    (kg > 0).then(|| narrow(div_half_up(cost * SACK_KG, kg)))
}

impl DryingCost {
    pub fn new(
        expenses: &[(Uuid, i64, i16)],
        grain: &[GrainLine],
        fee_per_sack: Option<i64>,
    ) -> Self {
        let lines: Vec<CostLine> = expenses
            .iter()
            .map(|&(category_id, total, share)| CostLine {
                category_id,
                total,
                share,
                counted: narrow(div_half_up(i128::from(total) * i128::from(share), 100)),
            })
            .collect();
        let cost: i128 = lines.iter().map(|line| i128::from(line.counted)).sum();
        let received: i128 = grain.iter().map(|line| i128::from(line.received_kg)).sum();
        let dried: i128 = grain.iter().map(|line| i128::from(line.dried_kg)).sum();
        let cost_per_received_sack = per_sack(cost, received);
        Self {
            lines,
            cost: narrow(cost),
            received_kg: narrow(received),
            dried_kg: narrow(dried),
            received_sacks: sacks(received),
            dried_sacks: sacks(dried),
            cost_per_received_sack,
            cost_per_dried_sack: per_sack(cost, dried),
            fee_per_sack,
            difference_per_sack: fee_per_sack
                .zip(cost_per_received_sack)
                .map(|(fee, cost)| fee.saturating_sub(cost)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_half_up() {
        assert_eq!(div_half_up(5, 10), 1);
        assert_eq!(div_half_up(4, 10), 0);
        assert_eq!(div_half_up(15, 10), 2);
        assert_eq!(div_half_up(-5, 10), 0);
        assert_eq!(div_half_up(-6, 10), -1);
    }

    #[test]
    fn computes_the_spec_example() {
        let (lenha, energia, agua, salarios) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        let grain = [GrainLine {
            product_id: Uuid::now_v7(),
            received_kg: 12_000_000,
            dried_kg: 7_500_000,
        }];

        let cost = DryingCost::new(
            &[
                (lenha, 5_000_000, 100),
                (energia, 3_000_000, 80),
                (agua, 200_000, 100),
                (salarios, 2_400_000, 100),
            ],
            &grain,
            Some(120),
        );

        assert_eq!(
            cost.lines
                .iter()
                .map(|line| line.counted)
                .collect::<Vec<_>>(),
            [5_000_000, 2_400_000, 200_000, 2_400_000]
        );
        assert_eq!(cost.cost, 10_000_000);
        assert_eq!(cost.received_sacks, 20_000_000);
        assert_eq!(cost.dried_sacks, 12_500_000);
        assert_eq!(cost.cost_per_received_sack, Some(50));
        assert_eq!(cost.cost_per_dried_sack, Some(80));
        assert_eq!(cost.difference_per_sack, Some(70));
    }

    #[test]
    fn a_fee_below_the_cost_gives_a_negative_difference() {
        let grain = [GrainLine {
            product_id: Uuid::now_v7(),
            received_kg: 60,
            dried_kg: 0,
        }];

        let cost = DryingCost::new(&[(Uuid::now_v7(), 200, 100)], &grain, Some(150));

        assert_eq!(cost.cost_per_received_sack, Some(200));
        assert_eq!(cost.cost_per_dried_sack, None);
        assert_eq!(cost.difference_per_sack, Some(-50));
    }

    #[test]
    fn without_grain_or_fee_the_figures_per_sack_are_none() {
        let cost = DryingCost::new(&[(Uuid::now_v7(), 1_000, 100)], &[], None);

        assert_eq!(cost.cost, 1_000);
        assert_eq!(cost.received_sacks, 0);
        assert_eq!(cost.cost_per_received_sack, None);
        assert_eq!(cost.cost_per_dried_sack, None);
        assert_eq!(cost.difference_per_sack, None);

        let with_fee = DryingCost::new(&[], &[], Some(120));
        assert_eq!(with_fee.fee_per_sack, Some(120));
        assert_eq!(with_fee.difference_per_sack, None);
    }

    #[test]
    fn sums_beyond_i64_saturate_and_the_figures_per_sack_still_divide_exactly() {
        let grain = [
            GrainLine {
                product_id: Uuid::now_v7(),
                received_kg: i64::MAX,
                dried_kg: i64::MAX,
            },
            GrainLine {
                product_id: Uuid::now_v7(),
                received_kg: i64::MAX,
                dried_kg: 0,
            },
        ];
        let expenses: Vec<(Uuid, i64, i16)> =
            (0..50).map(|_| (Uuid::now_v7(), i64::MAX, 100)).collect();

        let cost = DryingCost::new(&expenses, &grain, Some(i64::MIN));

        assert!(cost.lines.iter().all(|line| line.counted == i64::MAX));
        assert_eq!(cost.cost, i64::MAX);
        assert_eq!(cost.received_kg, i64::MAX);
        assert_eq!(cost.received_sacks, i64::MAX);
        assert_eq!(cost.cost_per_received_sack, Some(1_500));
        assert_eq!(cost.cost_per_dried_sack, Some(3_000));
        assert_eq!(cost.difference_per_sack, Some(i64::MIN));
    }

    #[test]
    fn rounds_each_counted_part_and_each_figure_half_up() {
        let grain = [GrainLine {
            product_id: Uuid::now_v7(),
            received_kg: 70,
            dried_kg: 0,
        }];

        let cost = DryingCost::new(&[(Uuid::now_v7(), 333, 50)], &grain, None);

        assert_eq!(cost.lines[0].counted, 167);
        assert_eq!(cost.received_sacks, 117);
        assert_eq!(cost.cost_per_received_sack, Some(143));
    }
}
