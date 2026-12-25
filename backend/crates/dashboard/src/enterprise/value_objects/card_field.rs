pub const MAX_CARDS: usize = 24;
pub const CARDS: &str = "cards";
pub const USES: &str = "uses";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardField {
    pub id: &'static str,
    pub title: &'static str,
    pub width: &'static str,
    pub format: &'static str,
    pub formula: &'static str,
    pub grid: &'static str,
    pub model: &'static str,
    pub phone: &'static str,
    pub kind: &'static str,
    pub options: OptionField,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionField {
    pub months: &'static str,
    pub period: &'static str,
    pub account_id: &'static str,
    pub category_id: &'static str,
    pub product_id: &'static str,
    pub harvest: &'static str,
    pub crop: &'static str,
}

macro_rules! option_field {
    ($card:expr) => {
        OptionField {
            months: concat!($card, "/ready/options/months"),
            period: concat!($card, "/ready/options/period"),
            account_id: concat!($card, "/ready/options/account_id"),
            category_id: concat!($card, "/ready/options/category_id"),
            product_id: concat!($card, "/ready/options/product_id"),
            harvest: concat!($card, "/ready/options/harvest"),
            crop: concat!($card, "/ready/options/crop"),
        }
    };
}

pub const PREVIEW: CardField = CardField {
    id: "card/id",
    title: "card/title",
    width: "card/width",
    format: "card/format",
    formula: "card/formula",
    grid: "card/grid",
    model: "card/model",
    phone: "card/phone",
    kind: "card/kind",
    options: option_field!("card"),
};

pub const PREVIEW_USES: CardField = CardField::all(USES);

macro_rules! fields {
    ($($index:literal),+ $(,)?) => {
        [$(CardField {
            id: concat!("cards/", $index, "/id"),
            title: concat!("cards/", $index, "/title"),
            width: concat!("cards/", $index, "/width"),
            format: concat!("cards/", $index, "/format"),
            formula: concat!("cards/", $index, "/formula"),
            grid: concat!("cards/", $index, "/grid"),
            model: concat!("cards/", $index, "/model"),
            phone: concat!("cards/", $index, "/phone"),
            kind: concat!("cards/", $index, "/kind"),
            options: option_field!(concat!("cards/", $index)),
        }),+]
    };
}

const FIELDS: [CardField; MAX_CARDS] = fields!(
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23
);

const BEYOND: CardField = CardField::all(CARDS);

impl CardField {
    const fn all(name: &'static str) -> Self {
        Self {
            id: name,
            title: name,
            width: name,
            format: name,
            formula: name,
            grid: name,
            model: name,
            phone: name,
            kind: name,
            options: OptionField {
                months: name,
                period: name,
                account_id: name,
                category_id: name,
                product_id: name,
                harvest: name,
                crop: name,
            },
        }
    }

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
            assert_eq!(
                CardField::at(index).options.months,
                format!("cards/{index}/ready/options/months")
            );
        }
        assert_eq!(CardField::at(MAX_CARDS).formula, "cards");
    }
}
