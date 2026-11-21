pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod register;
pub(crate) mod update;

use uuid::Uuid;

pub(crate) struct SpotFields {
    pub(crate) board_price_id: Option<Uuid>,
    pub(crate) premium: i64,
}
