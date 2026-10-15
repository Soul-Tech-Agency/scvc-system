#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineCost {
    Known(i64),
    Average,
    FromOrigin,
}

impl LineCost {
    pub fn known(&self) -> Option<i64> {
        match self {
            LineCost::Known(cost) => Some(*cost),
            LineCost::Average | LineCost::FromOrigin => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_known_cost_has_a_value() {
        assert_eq!(LineCost::Known(-5).known(), Some(-5));
        assert_eq!(LineCost::Average.known(), None);
        assert_eq!(LineCost::FromOrigin.known(), None);
    }
}
