pub trait FontCoverage: Send + Sync {
    fn covers(&self, text: &str) -> Option<usize>;
}
