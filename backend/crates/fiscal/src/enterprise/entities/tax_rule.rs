use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::cfop::Cfop;
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::fiscal_operation::FiscalOperation;
use crate::enterprise::value_objects::ncm::Ncm;
use crate::enterprise::value_objects::rule_taxes::RuleTaxes;
use crate::enterprise::value_objects::text::{ADDITIONAL_INFO, NAME, NATURE};

const MAX_TAXES_BYTES: usize = 16 * 1024;

pub const VERSION_IN_USE: &str =
    "Esta vigência já foi usada em nota e não muda. Crie uma nova vigência.";
pub const LAST_VERSION: &str =
    "A regra precisa de ao menos uma vigência. Para tirá-la, remova a regra.";
pub const VALID_FROM_PAST: &str = "A vigência deve começar hoje ou depois.";
pub const RULE_CHANGED: &str = "A regra fiscal mudou enquanto a nota era emitida. Emita de novo.";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TaxRuleScope {
    pub operation: FiscalOperation,
    pub profile_id: Uuid,
    pub destination: Destination,
    pub ncm: Option<Ncm>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaxRuleData {
    pub name: String,
    pub scope: TaxRuleScope,
    pub nature: String,
    pub cfop: Cfop,
    pub taxes: serde_json::Value,
    pub additional_info: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VersionData {
    pub valid_from: Option<NaiveDate>,
    pub nature: String,
    pub cfop: Cfop,
    pub taxes: serde_json::Value,
    pub additional_info: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaxRuleVersion {
    id: Uuid,
    company_id: Uuid,
    rule_id: Uuid,
    valid_from: Option<NaiveDate>,
    nature: String,
    cfop: Cfop,
    taxes: serde_json::Value,
    additional_info: Option<String>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct TaxRuleVersionRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub rule_id: Uuid,
    pub data: VersionData,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaxRule {
    id: Uuid,
    company_id: Uuid,
    name: String,
    scope: TaxRuleScope,
    revision: i64,
    version: Option<TaxRuleVersion>,
    next_change_on: Option<NaiveDate>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct TaxRuleRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub name: String,
    pub scope: TaxRuleScope,
    pub revision: i64,
    pub version: Option<TaxRuleVersion>,
    pub next_change_on: Option<NaiveDate>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

fn check_version(data: VersionData) -> Result<VersionData, DomainError> {
    let nature = NATURE.required(&data.nature)?;
    let additional_info = ADDITIONAL_INFO.optional(data.additional_info.as_deref())?;
    if !data.taxes.is_object() || data.taxes.to_string().len() > MAX_TAXES_BYTES {
        return Err(DomainError::Invalid {
            field: "taxes",
            message: "Informe os impostos da regra como um objeto JSON de até 16 KB.".to_string(),
        });
    }
    Ok(VersionData {
        nature,
        additional_info,
        ..data
    })
}

fn check_written(data: VersionData) -> Result<VersionData, DomainError> {
    let data = check_version(data)?;
    RuleTaxes::check(&data.taxes)?;
    Ok(data)
}

pub fn check_valid_from(
    valid_from: Option<NaiveDate>,
    today: NaiveDate,
) -> Result<Option<NaiveDate>, DomainError> {
    match valid_from {
        Some(date) if date < today => Err(DomainError::Invalid {
            field: "valid_from",
            message: VALID_FROM_PAST.to_string(),
        }),
        other => Ok(other),
    }
}

pub fn missing_rule(
    operation: FiscalOperation,
    profile_name: &str,
    destination: Destination,
) -> DomainError {
    DomainError::Rule {
        code: "tax_rule_missing",
        message: format!(
            "Não há regra fiscal para {} a {} {}. Cadastre-a com o seu contador.",
            operation.label(),
            profile_name,
            destination.label()
        ),
    }
}

impl TaxRuleData {
    fn version(&self, valid_from: Option<NaiveDate>) -> VersionData {
        VersionData {
            valid_from,
            nature: self.nature.clone(),
            cfop: self.cfop.clone(),
            taxes: self.taxes.clone(),
            additional_info: self.additional_info.clone(),
        }
    }
}

impl TaxRuleVersion {
    pub fn new(company_id: Uuid, rule_id: Uuid, data: VersionData) -> Result<Self, DomainError> {
        Self::with_id(Uuid::now_v7(), company_id, rule_id, data)
    }

    fn with_id(
        id: Uuid,
        company_id: Uuid,
        rule_id: Uuid,
        data: VersionData,
    ) -> Result<Self, DomainError> {
        let data = check_written(data)?;
        Ok(Self {
            id,
            company_id,
            rule_id,
            valid_from: data.valid_from,
            nature: data.nature,
            cfop: data.cfop,
            taxes: data.taxes,
            additional_info: data.additional_info,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: TaxRuleVersionRecord) -> Result<Self, DomainError> {
        let data = check_version(record.data)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            rule_id: record.rule_id,
            valid_from: data.valid_from,
            nature: data.nature,
            cfop: data.cfop,
            taxes: data.taxes,
            additional_info: data.additional_info,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn rule_id(&self) -> Uuid {
        self.rule_id
    }

    pub fn valid_from(&self) -> Option<NaiveDate> {
        self.valid_from
    }

    pub fn nature(&self) -> &str {
        &self.nature
    }

    pub fn cfop(&self) -> &Cfop {
        &self.cfop
    }

    pub fn taxes(&self) -> &serde_json::Value {
        &self.taxes
    }

    pub fn pending_taxes(&self) -> Vec<&'static str> {
        RuleTaxes::pending_fields(&self.taxes)
    }

    pub fn additional_info(&self) -> Option<&str> {
        self.additional_info.as_deref()
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    #[cfg(test)]
    pub fn is_in_force_on(&self, day: NaiveDate) -> bool {
        self.deleted_at.is_none() && self.valid_from.is_none_or(|from| from <= day)
    }

    pub fn data(&self) -> VersionData {
        VersionData {
            valid_from: self.valid_from,
            nature: self.nature.clone(),
            cfop: self.cfop.clone(),
            taxes: self.taxes.clone(),
            additional_info: self.additional_info.clone(),
        }
    }

    pub fn change(&mut self, data: VersionData) -> Result<(), DomainError> {
        let data = check_written(data)?;
        self.valid_from = data.valid_from;
        self.nature = data.nature;
        self.cfop = data.cfop;
        self.taxes = data.taxes;
        self.additional_info = data.additional_info;
        Ok(())
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }
}

#[cfg(test)]
pub fn in_force(versions: &[TaxRuleVersion], day: NaiveDate) -> Option<&TaxRuleVersion> {
    versions
        .iter()
        .filter(|version| version.is_in_force_on(day))
        .max_by_key(|version| version.valid_from)
}

#[cfg(test)]
pub fn next_change<'a>(
    versions: impl IntoIterator<Item = &'a TaxRuleVersion>,
    day: NaiveDate,
) -> Option<NaiveDate> {
    versions
        .into_iter()
        .filter(|version| version.deleted_at.is_none())
        .filter_map(|version| version.valid_from)
        .filter(|from| *from > day)
        .min()
}

impl TaxRule {
    #[cfg(test)]
    pub fn new(company_id: Uuid, data: TaxRuleData) -> Result<Self, DomainError> {
        Self::starting(company_id, data, None)
    }

    pub fn starting(
        company_id: Uuid,
        data: TaxRuleData,
        valid_from: Option<NaiveDate>,
    ) -> Result<Self, DomainError> {
        let id = Uuid::now_v7();
        let version = TaxRuleVersion::with_id(id, company_id, id, data.version(valid_from))?;
        Ok(Self {
            id,
            company_id,
            name: NAME.required(&data.name)?,
            scope: data.scope,
            revision: 0,
            version: Some(version),
            next_change_on: None,
            created_at: Utc::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: TaxRuleRecord) -> Result<Self, DomainError> {
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            name: NAME.required(&record.name)?,
            scope: record.scope,
            revision: record.revision,
            version: record.version,
            next_change_on: record.next_change_on,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    pub fn choose<'a>(rules: &'a [TaxRule], ncm: &Ncm) -> Option<&'a TaxRule> {
        let usable = || {
            rules
                .iter()
                .filter(|rule| !rule.is_removed() && rule.version.is_some())
        };
        usable()
            .find(|rule| rule.scope.ncm.as_ref() == Some(ncm))
            .or_else(|| usable().find(|rule| rule.scope.ncm.is_none()))
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn scope(&self) -> &TaxRuleScope {
        &self.scope
    }

    pub fn revision(&self) -> i64 {
        self.revision
    }

    pub fn version(&self) -> Option<&TaxRuleVersion> {
        self.version.as_ref()
    }

    pub fn version_mut(&mut self) -> Option<&mut TaxRuleVersion> {
        self.version.as_mut()
    }

    pub fn next_change_on(&self) -> Option<NaiveDate> {
        self.next_change_on
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn rename(&mut self, name: &str, scope: TaxRuleScope) -> Result<(), DomainError> {
        self.name = NAME.required(name)?;
        self.scope = scope;
        Ok(())
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::usecases::fixtures::taxes;

    fn data(profile_id: Uuid, ncm: Option<&str>, cfop: &str) -> TaxRuleData {
        TaxRuleData {
            name: format!("Venda {cfop} {ncm:?}"),
            scope: TaxRuleScope {
                operation: FiscalOperation::Sale,
                profile_id,
                destination: Destination::InState,
                ncm: ncm.map(|ncm| Ncm::new(ncm).unwrap()),
            },
            nature: "Venda de produção".to_string(),
            cfop: Cfop::new(cfop).unwrap(),
            taxes: taxes(),
            additional_info: None,
        }
    }

    fn rule(profile_id: Uuid, ncm: Option<&str>, cfop: &str) -> TaxRule {
        TaxRule::new(Uuid::now_v7(), data(profile_id, ncm, cfop)).unwrap()
    }

    #[test]
    fn the_rule_with_the_products_ncm_wins_over_the_one_for_every_product() {
        let profile_id = Uuid::now_v7();
        let rules = [
            rule(profile_id, None, "5101"),
            rule(profile_id, Some("10059010"), "5102"),
        ];

        let chosen = TaxRule::choose(&rules, &Ncm::new("10059010").unwrap()).unwrap();

        assert_eq!(chosen.version().unwrap().cfop().as_str(), "5102");
    }

    #[test]
    fn without_one_for_the_ncm_the_rule_for_every_product_is_used() {
        let profile_id = Uuid::now_v7();
        let rules = [
            rule(profile_id, Some("12019000"), "5102"),
            rule(profile_id, None, "5101"),
        ];

        let chosen = TaxRule::choose(&rules, &Ncm::new("10059010").unwrap()).unwrap();

        assert_eq!(chosen.version().unwrap().cfop().as_str(), "5101");
    }

    #[test]
    fn with_neither_nothing_is_chosen_and_removed_rules_never_are() {
        let profile_id = Uuid::now_v7();
        let mut removed = rule(profile_id, None, "5101");
        removed.remove();

        assert!(TaxRule::choose(&[removed], &Ncm::new("10059010").unwrap()).is_none());
        assert!(TaxRule::choose(&[], &Ncm::new("10059010").unwrap()).is_none());
    }

    #[test]
    fn the_missing_rule_message_names_the_operation_the_profile_and_the_destination() {
        match missing_rule(
            FiscalOperation::Sale,
            "Produtor rural",
            Destination::InState,
        ) {
            DomainError::Rule { code, message } => {
                assert_eq!(code, "tax_rule_missing");
                assert_eq!(
                    message,
                    "Não há regra fiscal para venda a Produtor rural dentro do estado. Cadastre-a com o seu contador."
                );
            }
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    #[test]
    fn a_rule_is_written_only_with_its_taxes_filled() {
        let profile_id = Uuid::now_v7();
        let with = |taxes| {
            TaxRule::new(
                Uuid::now_v7(),
                TaxRuleData {
                    taxes,
                    ..data(profile_id, None, "5101")
                },
            )
        };

        assert_eq!(with(taxes()).unwrap().version().unwrap().taxes(), &taxes());
        for (refused, field) in [
            (json!([1, 2]), "taxes"),
            (json!({ "any": ["shape", 1] }), "taxes"),
            (json!({}), "taxes.icms.cst"),
        ] {
            assert!(matches!(
                with(refused),
                Err(DomainError::Invalid { field: got, .. }) if got == field
            ));
        }
    }

    #[test]
    fn a_version_stored_without_the_fields_reads_says_what_is_missing_and_is_not_written_again() {
        let stored = version(None);
        let mut old = TaxRuleVersion::restore(TaxRuleVersionRecord {
            id: stored.id(),
            company_id: stored.company_id(),
            rule_id: stored.rule_id(),
            data: VersionData {
                taxes: json!({}),
                ..stored.data()
            },
            created_at: stored.created_at(),
            deleted_at: None,
        })
        .unwrap();

        assert_eq!(
            old.pending_taxes(),
            [
                "taxes.icms.cst",
                "taxes.icms.origin",
                "taxes.pis.cst",
                "taxes.cofins.cst"
            ]
        );
        assert!(matches!(
            old.change(old.data()),
            Err(DomainError::Invalid {
                field: "taxes.icms.cst",
                ..
            })
        ));
        old.change(stored.data()).unwrap();
        assert!(old.pending_taxes().is_empty());
    }

    #[test]
    fn the_nature_is_limited_to_the_sixty_characters_of_the_nfe() {
        let profile_id = Uuid::now_v7();

        assert!(matches!(
            TaxRule::new(
                Uuid::now_v7(),
                TaxRuleData {
                    nature: "a".repeat(61),
                    ..data(profile_id, None, "5101")
                }
            ),
            Err(DomainError::Invalid {
                field: "nature",
                ..
            })
        ));
    }

    fn version(valid_from: Option<&str>) -> TaxRuleVersion {
        TaxRuleVersion::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            VersionData {
                valid_from: valid_from.map(|day| day.parse().unwrap()),
                ..data(Uuid::now_v7(), None, "5101").version(None)
            },
        )
        .unwrap()
    }

    #[test]
    fn the_version_in_force_is_the_latest_that_started_on_or_before_the_day() {
        let versions = [
            version(None),
            version(Some("2027-01-01")),
            version(Some("2027-03-01")),
        ];
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();

        assert_eq!(
            in_force(&versions, day("2026-12-31")).unwrap().valid_from(),
            None
        );
        assert_eq!(
            in_force(&versions, day("2027-01-01")).unwrap().valid_from(),
            Some(day("2027-01-01"))
        );
        assert_eq!(
            in_force(&versions, day("2027-05-10")).unwrap().valid_from(),
            Some(day("2027-03-01"))
        );
        assert_eq!(
            next_change(&versions, day("2026-12-31")),
            Some(day("2027-01-01"))
        );
        assert_eq!(next_change(&versions, day("2027-03-01")), None);
    }

    #[test]
    fn a_removed_version_is_never_in_force_and_none_may_be_in_force_yet() {
        let mut removed = version(None);
        removed.remove();
        let later = version(Some("2027-01-01"));
        let day = "2026-12-31".parse::<NaiveDate>().unwrap();

        assert!(in_force(&[removed, later], day).is_none());
    }

    #[test]
    fn a_new_version_starts_today_or_later() {
        let today = "2026-12-17".parse::<NaiveDate>().unwrap();

        assert_eq!(check_valid_from(None, today).unwrap(), None);
        assert_eq!(check_valid_from(Some(today), today).unwrap(), Some(today));
        assert!(matches!(
            check_valid_from(Some("2026-12-16".parse().unwrap()), today),
            Err(DomainError::Invalid {
                field: "valid_from",
                ..
            })
        ));
    }

    #[test]
    fn a_new_rule_s_first_version_takes_the_rule_s_id() {
        let rule = rule(Uuid::now_v7(), None, "5101");

        assert_eq!(rule.version().unwrap().id(), rule.id());
        assert_eq!(rule.version().unwrap().rule_id(), rule.id());
        assert_eq!(rule.revision(), 0);
    }
}
