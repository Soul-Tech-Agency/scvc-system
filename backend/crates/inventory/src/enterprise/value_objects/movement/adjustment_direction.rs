#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AdjustmentDirection {
    Increase,
    Decrease,
}

text_enum!(AdjustmentDirection, "direction", "Direção do ajuste inválida.", {
    Increase => "increase",
    Decrease => "decrease",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_its_stored_value() {
        for direction in AdjustmentDirection::ALL {
            assert_eq!(
                direction.as_str().parse::<AdjustmentDirection>().unwrap(),
                *direction
            );
        }
        assert!("up".parse::<AdjustmentDirection>().is_err());
    }
}
