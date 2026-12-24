pub const MAX_CARDS: usize = 24;
pub const CARDS: &str = "cards";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardField {
    pub id: &'static str,
    pub title: &'static str,
    pub width: &'static str,
    pub format: &'static str,
    pub formula: &'static str,
}

pub const PREVIEW: CardField = CardField {
    id: "card/id",
    title: "card/title",
    width: "card/width",
    format: "card/format",
    formula: "card/formula",
};

macro_rules! fields {
    ($($index:literal),+ $(,)?) => {
        [$(CardField {
            id: concat!("cards/", $index, "/id"),
            title: concat!("cards/", $index, "/title"),
            width: concat!("cards/", $index, "/width"),
            format: concat!("cards/", $index, "/format"),
            formula: concat!("cards/", $index, "/formula"),
        }),+]
    };
}

const FIELDS: [CardField; MAX_CARDS] = fields!(
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23
);

const BEYOND: CardField = CardField {
    id: CARDS,
    title: CARDS,
    width: CARDS,
    format: CARDS,
    formula: CARDS,
};

impl CardField {
    pub fn at(index: usize) -> Self {
        FIELDS.get(index).copied().unwrap_or(BEYOND)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_card_by_its_position() {
        for index in 0..MAX_CARDS {
            assert_eq!(
                CardField::at(index).formula,
                format!("cards/{index}/formula")
            );
        }
        assert_eq!(CardField::at(MAX_CARDS).formula, "cards");
    }
}
