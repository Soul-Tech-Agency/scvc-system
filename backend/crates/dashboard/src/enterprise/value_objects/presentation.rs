use serde_json::{Map, Value, json};

const COLUMNS: u16 = 12;
const LAST: u16 = 999;
const MODEL_LENGTH: usize = 40;

pub const GRID: &str = "grid";
pub const MODEL: &str = "model";
pub const PHONE: &str = "phone";

/// The sizes a card may have, in cells.
#[derive(Debug, Clone, Copy)]
pub struct Bounds {
    width: (u16, u16),
    height: (u16, u16),
}

pub const NUMBER_BOUNDS: Bounds = Bounds {
    width: (3, COLUMNS),
    height: (2, 6),
};

pub const CHART_BOUNDS: Bounds = Bounds {
    width: (4, COLUMNS),
    height: (3, 8),
};

/// For a card of a kind this build does not know.
pub const GRID_BOUNDS: Bounds = Bounds {
    width: (1, COLUMNS),
    height: (1, LAST),
};

/// A place as it was sent or stored, not checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cells {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

/// A card's place, in whole cells of a grid of 12 columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    x: u16,
    y: u16,
    w: u16,
    h: u16,
}

impl Grid {
    pub fn new(cells: Cells, bounds: Bounds) -> Option<Self> {
        let within = |value: i64, (least, most): (u16, u16)| {
            u16::try_from(value)
                .ok()
                .filter(|value| (least..=most).contains(value))
        };
        let grid = Self {
            x: within(cells.x, (0, COLUMNS - 1))?,
            y: within(cells.y, (0, LAST))?,
            w: within(cells.w, bounds.width)?,
            h: within(cells.h, bounds.height)?,
        };
        (grid.x + grid.w <= COLUMNS).then_some(grid)
    }

    pub fn read(stored: &Value, bounds: Bounds) -> Option<Self> {
        let cell = |name: &str| stored.get(name)?.as_i64();
        let cells = Cells {
            x: cell("x")?,
            y: cell("y")?,
            w: cell("w")?,
            h: cell("h")?,
        };
        let only_cells = stored.as_object()?.len() == 4;
        Self::new(cells, bounds).filter(|_| only_cells)
    }

    pub fn state(self) -> Value {
        json!({ "x": self.x, "y": self.y, "w": self.w, "h": self.h })
    }

    pub fn overlaps(self, other: Self) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }

    /// The width of 1 to 3 columns that versions without the grid read.
    pub fn card_width(self) -> u8 {
        match self.w {
            0..=4 => 1,
            5..=8 => 2,
            _ => 3,
        }
    }
}

pub fn is_model(text: &str) -> bool {
    (1..=MODEL_LENGTH).contains(&text.len())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
}

pub fn phone_order(order: i64) -> Option<u16> {
    u16::try_from(order).ok().filter(|order| *order <= LAST)
}

pub fn stored_grid(fields: &Map<String, Value>, bounds: Bounds) -> Option<Grid> {
    Grid::read(fields.get(GRID)?, bounds)
}

pub fn stored_model(fields: &Map<String, Value>) -> Option<&str> {
    fields.get(MODEL)?.as_str().filter(|model| is_model(model))
}

pub fn stored_phone(fields: &Map<String, Value>) -> Option<u16> {
    phone_order(fields.get(PHONE)?.as_i64()?)
}

/// The names of the stored fields that this build does not accept.
pub fn unaccepted(fields: &Map<String, Value>, bounds: Bounds) -> impl Iterator<Item = &str> {
    fields
        .keys()
        .map(String::as_str)
        .filter(move |name| match *name {
            GRID => stored_grid(fields, bounds).is_none(),
            MODEL => stored_model(fields).is_none(),
            _ => stored_phone(fields).is_none(),
        })
}

/// What a save says of a card's presentation. What is absent stays as it is stored.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SentPresentation {
    pub grid: Option<Cells>,
    /// `Some(None)` goes back to the automatic model.
    pub model: Option<Option<String>>,
    pub phone: Option<u16>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(x: i64, y: i64, w: i64, h: i64) -> Option<Grid> {
        Grid::new(Cells { x, y, w, h }, NUMBER_BOUNDS)
    }

    #[test]
    fn a_number_stays_in_the_grid_and_in_its_sizes() {
        for (x, y, w, h) in [(0, 0, 3, 2), (9, 999, 3, 6), (0, 5, 12, 6)] {
            assert!(grid(x, y, w, h).is_some(), "{x} {y} {w} {h}");
        }
        for (x, y, w, h) in [
            (-1, 0, 3, 2),
            (10, 0, 3, 2),
            (12, 0, 3, 2),
            (0, -1, 3, 2),
            (0, 1000, 3, 2),
            (0, 0, 2, 2),
            (0, 0, 13, 2),
            (0, 0, 3, 1),
            (0, 0, 3, 7),
            (i64::MAX, 0, 3, 2),
            (0, 0, i64::MIN, 2),
        ] {
            assert!(grid(x, y, w, h).is_none(), "{x} {y} {w} {h}");
        }
    }

    #[test]
    fn a_chart_has_its_own_sizes() {
        let chart = |w, h| Grid::new(Cells { x: 0, y: 0, w, h }, CHART_BOUNDS);
        for (w, h) in [(4, 3), (12, 8), (6, 4)] {
            assert!(chart(w, h).is_some(), "{w} {h}");
        }
        for (w, h) in [(3, 3), (4, 2), (4, 9), (13, 3)] {
            assert!(chart(w, h).is_none(), "{w} {h}");
        }
    }

    #[test]
    fn places_that_only_touch_do_not_overlap() {
        let middle = grid(4, 2, 4, 2).unwrap();
        for (x, y) in [(0, 2), (8, 2), (4, 0), (4, 4), (0, 0), (8, 4)] {
            let other = grid(x, y, 4, 2).unwrap();
            assert!(
                !middle.overlaps(other) && !other.overlaps(middle),
                "{x} {y}"
            );
        }
        for (x, y) in [(4, 2), (1, 2), (7, 2), (4, 1), (4, 3), (1, 1), (7, 3)] {
            let other = grid(x, y, 4, 2).unwrap();
            assert!(middle.overlaps(other) && other.overlaps(middle), "{x} {y}");
        }
    }

    #[test]
    fn a_model_is_a_short_token() {
        assert!(is_model("number_chart") && is_model(&"x".repeat(40)));
        let long = "x".repeat(41);
        for text in ["", "Number", "número", "a b", "a1", long.as_str()] {
            assert!(!is_model(text), "{text}");
        }
    }
}
