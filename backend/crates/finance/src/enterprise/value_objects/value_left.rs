/// What contracts by value still lack to deliver, never turned into sacas. A complete one isn't
/// counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ValueLeft {
    pub contracts: i64,
    /// Cents.
    pub value: i64,
}
