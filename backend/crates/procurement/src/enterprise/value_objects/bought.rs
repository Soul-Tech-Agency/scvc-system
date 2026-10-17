use chrono::NaiveDate;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bought {
    bought_on: NaiveDate,
    bought_by: String,
}

impl Bought {
    pub fn new(bought_on: NaiveDate, bought_by: String) -> Self {
        Self {
            bought_on,
            bought_by,
        }
    }

    pub fn bought_on(&self) -> NaiveDate {
        self.bought_on
    }

    pub fn bought_by(&self) -> &str {
        &self.bought_by
    }
}
