pub use shared_kernel::nfe::depth::within_limit;

#[cfg(test)]
mod tests {
    //! Hotfix 868c803d checks, kept against the shared reader's pre-scan.
    use shared_kernel::nfe::depth::{MAX_ATTRIBUTES, MAX_DEPTH, within_limits};

    use super::within_limit;

    fn nested(depth: usize) -> String {
        format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth))
    }

    #[test]
    fn attributes_are_capped_per_element() {
        let element = |count: usize| -> String {
            format!(
                "<r{}/>",
                (0..count)
                    .map(|index| format!(" a{index}='>'"))
                    .collect::<String>()
            )
        };

        assert!(within_limits(element(MAX_ATTRIBUTES).as_bytes()));
        assert!(!within_limits(element(MAX_ATTRIBUTES + 1).as_bytes()));
        assert!(within_limit(element(MAX_ATTRIBUTES + 1).as_bytes()));
    }

    #[test]
    fn the_strict_scan_keeps_the_depth_limit() {
        assert!(within_limits(nested(MAX_DEPTH).as_bytes()));
        assert!(!within_limits(nested(MAX_DEPTH + 1).as_bytes()));
    }
}
