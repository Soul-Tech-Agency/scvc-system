use super::document_definition::DocumentDefinition;
use super::template_limits::{DocumentLimits, TemplateLimits};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutRevision {
    First,
    Designed,
}

impl LayoutRevision {
    pub fn of(definition: &DocumentDefinition) -> Self {
        match definition.design {
            None => LayoutRevision::First,
            Some(_) => LayoutRevision::Designed,
        }
    }

    pub fn number(self) -> i32 {
        match self {
            LayoutRevision::First => 1,
            LayoutRevision::Designed => 2,
        }
    }

    pub fn limits(self) -> DocumentLimits {
        let TemplateLimits {
            document, designed, ..
        } = TemplateLimits::CURRENT;
        match self {
            LayoutRevision::First => document,
            LayoutRevision::Designed => DocumentLimits {
                pages: designed.pages,
                page_breaks: designed.page_breaks,
                render_budget: designed.render_budget,
                ..document
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::services::fixtures::{ac_72, designed};

    #[test]
    fn the_format_of_the_definition_chooses_the_revision() {
        assert_eq!(LayoutRevision::of(&ac_72()).number(), 1);
        assert_eq!(LayoutRevision::of(&ac_72().into_designed()).number(), 2);
        assert_eq!(LayoutRevision::of(&designed()).number(), 2);
    }

    #[test]
    fn each_revision_has_its_own_pages_and_budget() {
        let limits = TemplateLimits::CURRENT;
        assert_eq!(LayoutRevision::First.limits(), limits.document);
        let designed = LayoutRevision::Designed.limits();
        assert_eq!(designed.pages, limits.designed.pages);
        assert_eq!(designed.page_breaks, limits.designed.page_breaks);
        assert_eq!(designed.render_budget, limits.designed.render_budget);
        assert_eq!(designed.page_breaks + 1, designed.pages as usize);
    }
}
