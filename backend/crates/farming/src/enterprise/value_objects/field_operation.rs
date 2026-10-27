#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldOperation {
    Planting,
    Fertilizing,
    Spraying,
    Fueling,
    Other,
}

text_enum!(FieldOperation, "operation", "Operação inválida.", {
    Planting => "planting",
    Fertilizing => "fertilizing",
    Spraying => "spraying",
    Fueling => "fueling",
    Other => "other",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_operation_round_trips_through_its_stored_value() {
        assert_eq!(FieldOperation::ALL.len(), 5);
        for operation in FieldOperation::ALL {
            assert_eq!(
                operation.as_str().parse::<FieldOperation>().unwrap(),
                *operation
            );
        }
    }
}
