#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CodecPolicy {
    h265_enabled: bool,
}

impl CodecPolicy {
    pub fn new(h265_enabled: bool) -> Self {
        Self { h265_enabled }
    }

    pub fn allows(&self, codec: &str) -> bool {
        codec == "H264" || (self.h265_enabled && codec == "H265")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn h264_is_always_allowed() {
        assert!(CodecPolicy::new(false).allows("H264"));
        assert!(CodecPolicy::new(true).allows("H264"));
    }

    #[test]
    fn h265_only_when_enabled() {
        assert!(!CodecPolicy::new(false).allows("H265"));
        assert!(CodecPolicy::new(true).allows("H265"));
    }

    #[test]
    fn any_other_codec_is_refused() {
        for codec in ["MPEG-4 Video", "h264", "", "AV1", "VP8"] {
            assert!(!CodecPolicy::new(true).allows(codec), "{codec}");
        }
    }
}
