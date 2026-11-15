use std::collections::HashSet;

use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::charge_profile::Stamp;
use crate::enterprise::value_objects::competence::Competence;
use chrono::Datelike;

use crate::enterprise::value_objects::kinds::{GuideKind, GuidePeriod, TitleRole};
use crate::enterprise::value_objects::money::cents;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideTitle {
    pub id: Uuid,
    pub title_id: Uuid,
    pub role: TitleRole,
    pub linked_by: Uuid,
    pub linked_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideLine {
    pub id: Uuid,
    pub revenue_code_id: Uuid,
    pub amount: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleInput {
    pub title_id: Uuid,
    pub role: TitleRole,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineInput {
    pub revenue_code_id: Uuid,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guide {
    id: Uuid,
    company_id: Uuid,
    competence: Competence,
    kind: GuideKind,
    period: GuidePeriod,
    version: i64,
    titles: Vec<GuideTitle>,
    lines: Vec<GuideLine>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    removed: Option<Stamp>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

fn titles_of(
    inputs: &[TitleInput],
    by: Uuid,
    at: DateTime<Utc>,
) -> Result<Vec<GuideTitle>, DomainError> {
    if inputs.is_empty() {
        return Err(invalid(
            "titles",
            "Vincule ao menos uma conta a pagar à guia.",
        ));
    }
    let mut seen = HashSet::new();
    if !inputs.iter().all(|input| seen.insert(input.title_id)) {
        return Err(invalid("titles", "Cada conta aparece uma vez na guia."));
    }
    Ok(inputs
        .iter()
        .map(|input| GuideTitle {
            id: Uuid::now_v7(),
            title_id: input.title_id,
            role: input.role,
            linked_by: by,
            linked_at: at,
        })
        .collect())
}

fn lines_of(inputs: &[LineInput]) -> Result<Vec<GuideLine>, DomainError> {
    let mut seen = HashSet::new();
    let mut lines = Vec::with_capacity(inputs.len());
    for input in inputs {
        if !seen.insert(input.revenue_code_id) {
            return Err(invalid(
                "lines",
                "Cada código de receita aparece uma vez na guia.",
            ));
        }
        let amount = cents("lines", input.amount)?;
        if amount == 0 {
            return Err(invalid("lines", "O valor de cada código é maior que zero."));
        }
        lines.push(GuideLine {
            id: Uuid::now_v7(),
            revenue_code_id: input.revenue_code_id,
            amount,
        });
    }
    Ok(lines)
}

impl Guide {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        company_id: Uuid,
        competence: Competence,
        kind: GuideKind,
        period: GuidePeriod,
        titles: &[TitleInput],
        lines: &[LineInput],
        by: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        let thirteenth_allowed = matches!(kind, GuideKind::DctfwebDarf | GuideKind::DarfIrrf)
            && competence.first_day().month() == 12;
        if period == GuidePeriod::Thirteenth && !thirteenth_allowed {
            return Err(invalid(
                "period",
                "A guia do 13º é um DARF da DCTFWeb de dezembro.",
            ));
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            competence,
            kind,
            period,
            version: 1,
            titles: titles_of(titles, by, now)?,
            lines: lines_of(lines)?,
            created_by: by,
            created_at: now,
            removed: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        id: Uuid,
        company_id: Uuid,
        competence: Competence,
        kind: GuideKind,
        period: GuidePeriod,
        version: i64,
        titles: Vec<GuideTitle>,
        lines: Vec<GuideLine>,
        created_by: Uuid,
        created_at: DateTime<Utc>,
        removed: Option<Stamp>,
    ) -> Self {
        Self {
            id,
            company_id,
            competence,
            kind,
            period,
            version,
            titles,
            lines,
            created_by,
            created_at,
            removed,
        }
    }

    pub fn replace(
        &mut self,
        titles: Option<&[TitleInput]>,
        lines: Option<&[LineInput]>,
        by: Uuid,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        self.check_live()?;
        if let Some(titles) = titles {
            let kept: Vec<GuideTitle> = titles_of(titles, by, now)?
                .into_iter()
                .map(|title| {
                    self.titles
                        .iter()
                        .find(|old| old.title_id == title.title_id && old.role == title.role)
                        .cloned()
                        .unwrap_or(title)
                })
                .collect();
            self.titles = kept;
        }
        if let Some(lines) = lines {
            self.lines = lines_of(lines)?;
        }
        Ok(())
    }

    pub fn remove(&mut self, by: Uuid, at: DateTime<Utc>) -> Result<(), DomainError> {
        self.check_live()?;
        self.removed = Some(Stamp { at, by });
        Ok(())
    }

    fn check_live(&self) -> Result<(), DomainError> {
        if self.removed.is_some() {
            return Err(DomainError::Rule {
                code: "guide_removed",
                message: "Esta guia já foi removida.".to_string(),
            });
        }
        Ok(())
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn competence(&self) -> Competence {
        self.competence
    }

    pub fn kind(&self) -> GuideKind {
        self.kind
    }

    pub fn period(&self) -> GuidePeriod {
        self.period
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn titles(&self) -> &[GuideTitle] {
        &self.titles
    }

    pub fn lines(&self) -> &[GuideLine] {
        &self.lines
    }

    pub fn created_by(&self) -> Uuid {
        self.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn removed(&self) -> Option<Stamp> {
        self.removed
    }

    pub fn is_live(&self) -> bool {
        self.removed.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(role: TitleRole) -> TitleInput {
        TitleInput {
            title_id: Uuid::now_v7(),
            role,
        }
    }

    fn line(amount: i64) -> LineInput {
        LineInput {
            revenue_code_id: Uuid::now_v7(),
            amount,
        }
    }

    fn guide(titles: &[TitleInput], lines: &[LineInput]) -> Result<Guide, DomainError> {
        Guide::new(
            Uuid::nil(),
            Competence::of(2026, 10).unwrap(),
            GuideKind::DctfwebDarf,
            GuidePeriod::Monthly,
            titles,
            lines,
            Uuid::nil(),
            Utc::now(),
        )
    }

    #[test]
    fn a_guide_needs_distinct_titles_and_positive_distinct_codes() {
        let personnel = title(TitleRole::Personnel);
        assert!(guide(&[], &[]).is_err());
        assert!(guide(&[personnel, personnel], &[]).is_err());
        assert!(guide(&[personnel], &[line(0)]).is_err());
        let repeated = line(10);
        assert!(guide(&[personnel], &[repeated, repeated]).is_err());
        assert!(guide(&[personnel], &[]).is_ok());
        assert!(
            guide(
                &[personnel, title(TitleRole::FunruralProduction)],
                &[line(36_691)]
            )
            .is_ok()
        );
    }

    #[test]
    fn only_a_december_darf_may_be_the_13th_guide() {
        let personnel = [title(TitleRole::Personnel)];
        let new = |month, kind| {
            Guide::new(
                Uuid::nil(),
                Competence::of(2026, month).unwrap(),
                kind,
                GuidePeriod::Thirteenth,
                &personnel,
                &[],
                Uuid::nil(),
                Utc::now(),
            )
        };

        assert!(new(12, GuideKind::DctfwebDarf).is_ok());
        assert!(new(12, GuideKind::DarfIrrf).is_ok());
        assert!(matches!(
            new(11, GuideKind::DctfwebDarf),
            Err(DomainError::Invalid {
                field: "period",
                ..
            })
        ));
        assert!(new(12, GuideKind::FgtsDigital).is_err());
    }

    #[test]
    fn replacing_keeps_the_links_of_unchanged_titles_and_a_removed_guide_is_frozen() {
        let personnel = title(TitleRole::Personnel);
        let mut guide = guide(&[personnel], &[line(10)]).unwrap();
        let link = guide.titles()[0].id;

        guide
            .replace(
                Some(&[personnel, title(TitleRole::OtherTax)]),
                None,
                Uuid::nil(),
                Utc::now(),
            )
            .unwrap();

        assert_eq!(guide.titles()[0].id, link);
        assert_eq!(guide.titles().len(), 2);
        assert_eq!(guide.lines().len(), 1);
        guide.remove(Uuid::nil(), Utc::now()).unwrap();
        assert!(
            guide
                .replace(None, Some(&[line(5)]), Uuid::nil(), Utc::now())
                .is_err()
        );
        assert!(guide.remove(Uuid::nil(), Utc::now()).is_err());
    }
}
