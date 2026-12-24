#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TemplateKind {
    Document,
    Form,
}

impl TemplateKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TemplateKind::Document => "document",
            TemplateKind::Form => "form",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "document" => Some(TemplateKind::Document),
            "form" => Some(TemplateKind::Form),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_both_kinds() {
        for kind in [TemplateKind::Document, TemplateKind::Form] {
            assert_eq!(TemplateKind::parse(kind.as_str()), Some(kind));
        }
    }

    #[test]
    fn refuses_an_unknown_kind() {
        assert_eq!(TemplateKind::parse("ficha"), None);
    }
}
