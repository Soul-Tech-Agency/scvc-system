#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RunSituation {
    /// Its day is today and it isn't concluded.
    Pending,
    /// Its day is past and it isn't concluded.
    NotDone,
    Done,
}

text_enum!(RunSituation, "status", "Escolha a situação: pendente, não feita ou feita.", {
    Pending => "pending",
    NotDone => "not_done",
    Done => "done",
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_its_text() {
        for situation in RunSituation::ALL {
            assert_eq!(
                situation.as_str().parse::<RunSituation>().unwrap(),
                *situation
            );
        }
    }
}
