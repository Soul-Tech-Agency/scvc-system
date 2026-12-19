use shared_kernel::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CorrectionSource {
    User,
    Scale,
    ScaleTransport,
    ScaleRedo,
}

text_enum!(CorrectionSource, "source", "Origem da correção inválida.", {
    User => "user",
    Scale => "scale",
    ScaleTransport => "scale_transport",
    ScaleRedo => "scale_redo",
});

impl CorrectionSource {
    pub fn restore(source: Option<&str>, user: bool) -> Result<Self, DomainError> {
        match source {
            Some(source) => source.parse(),
            None if user => Ok(CorrectionSource::User),
            None => Ok(CorrectionSource::Scale),
        }
    }

    pub fn marks_corrected(&self) -> bool {
        *self != CorrectionSource::ScaleTransport
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_reads_back_as_itself_and_old_rows_come_from_who_made_them() {
        for source in CorrectionSource::ALL {
            assert_eq!(
                source.as_str().parse::<CorrectionSource>().unwrap(),
                *source
            );
        }
        assert_eq!(
            CorrectionSource::restore(None, true).unwrap(),
            CorrectionSource::User
        );
        assert_eq!(
            CorrectionSource::restore(None, false).unwrap(),
            CorrectionSource::Scale
        );
        assert!(CorrectionSource::restore(Some("hand"), false).is_err());
        assert!(!CorrectionSource::ScaleTransport.marks_corrected());
        assert!(CorrectionSource::Scale.marks_corrected());
    }
}
