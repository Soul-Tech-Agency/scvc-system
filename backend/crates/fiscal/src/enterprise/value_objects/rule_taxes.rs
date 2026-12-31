use serde_json::{Map, Value};
use shared_kernel::DomainError;

const FULL_PERCENT: i64 = 1_000_000;

const FIELDS: &[(&str, &str)] = &[
    ("taxes.icms.cst", "o CST do ICMS"),
    ("taxes.icms.origin", "a origem da mercadoria"),
    (
        "taxes.icms.base_mode",
        "a modalidade da base de cálculo do ICMS",
    ),
    (
        "taxes.icms.base_reduction",
        "o percentual de redução da base do ICMS",
    ),
    ("taxes.icms.rate", "a alíquota do ICMS"),
    ("taxes.icms.deferral", "o percentual do diferimento do ICMS"),
    (
        "taxes.icms.exemption_reason",
        "o motivo da desoneração do ICMS",
    ),
    ("taxes.pis.cst", "o CST do PIS"),
    ("taxes.pis.rate", "a alíquota do PIS"),
    ("taxes.cofins.cst", "o CST da COFINS"),
    ("taxes.cofins.rate", "a alíquota da COFINS"),
    ("taxes.ibs_cbs.cst", "o CST do IBS e da CBS"),
    (
        "taxes.ibs_cbs.class_code",
        "a classificação tributária do IBS e da CBS",
    ),
    (
        "taxes.ibs_cbs.ibs_state_rate",
        "a alíquota do IBS do estado",
    ),
    (
        "taxes.ibs_cbs.ibs_municipal_rate",
        "a alíquota do IBS do município",
    ),
    ("taxes.ibs_cbs.cbs_rate", "a alíquota da CBS"),
    ("taxes.benefit_code", "o código de benefício fiscal"),
];

const GROUPS: [&str; 4] = ["icms", "pis", "cofins", "ibs_cbs"];
const ICMS_CSTS: &[&str] = &["00", "20", "40", "41", "50", "51", "90"];
const ORIGINS: &[&str] = &["0", "1", "2", "3", "4", "5", "6", "7", "8"];
const BASE_MODES: &[&str] = &["0", "1", "2", "3"];
const REDUCTION_REASONS: &[&str] = &["3", "9", "12"];
const EXEMPTION_REASONS: &[&str] = &[
    "1", "3", "4", "5", "6", "7", "8", "9", "10", "11", "16", "90",
];
const UNTAXED_CONTRIBUTION_CSTS: &[&str] = &["04", "05", "06", "07", "08", "09"];
const CONTRIBUTION_CSTS: &[&str] = &[
    "01", "02", "04", "05", "06", "07", "08", "09", "49", "50", "51", "52", "53", "54", "55", "56",
    "60", "61", "62", "63", "64", "65", "66", "67", "70", "71", "72", "73", "74", "75", "98", "99",
];
const NO_BENEFIT: &str = "SEM CBENEF";

/// A percentage in ten-thousandths of one percent (12% = `Percent(120_000)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Percent(i64);

impl Percent {
    pub fn parse(text: &str) -> Option<Self> {
        let (whole, fraction) = text.split_once('.').unwrap_or((text, "0"));
        let digits = |part: &str, most: usize| {
            !part.is_empty() && part.len() <= most && part.bytes().all(|byte| byte.is_ascii_digit())
        };
        if !digits(whole, 3) || !digits(fraction, 4) {
            return None;
        }
        let value =
            whole.parse::<i64>().ok()? * 10_000 + format!("{fraction:0<4}").parse::<i64>().ok()?;
        (value <= FULL_PERCENT).then_some(Self(value))
    }

    pub fn ten_thousandths(self) -> i64 {
        self.0
    }

    /// With four decimals and a point, as the NF-e writes it.
    pub fn text(self) -> String {
        format!("{}.{:04}", self.0 / 10_000, self.0 % 10_000)
    }

    /// This share of an amount in cents, rounded half up. The amount is never negative.
    pub fn of(self, amount: i64) -> i64 {
        let full = i128::from(FULL_PERCENT);
        let share = (i128::from(amount) * i128::from(self.0) + full / 2) / full;
        i64::try_from(share).unwrap_or(i64::MAX)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcmsBase {
    pub mode: String,
    pub reduction: Option<Percent>,
    pub rate: Percent,
    pub deferral: Option<Percent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IcmsTax {
    pub cst: String,
    pub origin: String,
    pub base: Option<IcmsBase>,
    pub exemption_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContributionTax {
    pub cst: String,
    pub rate: Option<Percent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IbsCbsRates {
    pub ibs_state: Percent,
    pub ibs_municipal: Percent,
    pub cbs: Percent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IbsCbsTax {
    pub cst: String,
    pub class_code: String,
    pub rates: Option<IbsCbsRates>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleTaxes {
    pub icms: IcmsTax,
    pub pis: ContributionTax,
    pub cofins: ContributionTax,
    pub ibs_cbs: Option<IbsCbsTax>,
    pub benefit_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaxIssue {
    pub field: &'static str,
    pub message: String,
}

impl From<TaxIssue> for DomainError {
    fn from(issue: TaxIssue) -> Self {
        Self::Invalid {
            field: issue.field,
            message: issue.message,
        }
    }
}

impl RuleTaxes {
    pub fn read(taxes: &Value) -> Result<Self, Vec<TaxIssue>> {
        let empty = Map::new();
        let mut reader = Reader {
            taxes: taxes.as_object().unwrap_or(&empty),
            issues: Vec::new(),
        };
        reader.check_shape();
        let icms = reader.icms();
        let pis = reader.contribution("taxes.pis.cst", "taxes.pis.rate");
        let cofins = reader.contribution("taxes.cofins.cst", "taxes.cofins.rate");
        let ibs_cbs = reader.ibs_cbs();
        let benefit_code = reader.benefit_code();
        match (icms, pis, cofins) {
            (Some(icms), Some(pis), Some(cofins)) if reader.issues.is_empty() => Ok(Self {
                icms,
                pis,
                cofins,
                ibs_cbs,
                benefit_code,
            }),
            _ => Err(reader.issues),
        }
    }

    pub fn check(taxes: &Value) -> Result<(), DomainError> {
        match Self::read(taxes) {
            Ok(_) => Ok(()),
            Err(issues) => Err(issues.into_iter().next().map_or_else(
                || DomainError::Invalid {
                    field: "taxes",
                    message: "Informe os impostos da regra.".to_string(),
                },
                DomainError::from,
            )),
        }
    }

    pub fn pending_fields(taxes: &Value) -> Vec<&'static str> {
        Self::read(taxes)
            .err()
            .unwrap_or_default()
            .into_iter()
            .map(|issue| issue.field)
            .collect()
    }
}

fn label(field: &str) -> &'static str {
    FIELDS
        .iter()
        .find(|(name, _)| *name == field)
        .map(|(_, label)| *label)
        .unwrap_or("os impostos")
}

struct Reader<'a> {
    taxes: &'a Map<String, Value>,
    issues: Vec<TaxIssue>,
}

impl Reader<'_> {
    fn issue(&mut self, field: &'static str, message: impl Into<String>) {
        if self.issues.iter().all(|issue| issue.field != field) {
            self.issues.push(TaxIssue {
                field,
                message: message.into(),
            });
        }
    }

    fn check_shape(&mut self) {
        let known = |path: &str| FIELDS.iter().any(|(field, _)| *field == path);
        let shaped = self.taxes.iter().all(|(key, value)| {
            if !GROUPS.contains(&key.as_str()) {
                return known(&format!("taxes.{key}"));
            }
            match value {
                Value::Null => true,
                Value::Object(group) => group
                    .keys()
                    .all(|name| known(&format!("taxes.{key}.{name}"))),
                _ => false,
            }
        });
        if !shaped {
            self.issue("taxes", "Os impostos da regra têm um campo desconhecido.");
        }
    }

    fn text(&mut self, field: &'static str) -> Option<String> {
        let mut path = field.split('.').skip(1);
        let first = path.next().and_then(|key| self.taxes.get(key));
        let value = match path.next() {
            Some(key) => first.and_then(|group| group.get(key)),
            None => first,
        };
        match value {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) => (!text.is_empty()).then(|| text.clone()),
            Some(_) => {
                self.issue(field, format!("Informe {} como texto.", label(field)));
                None
            }
        }
    }

    fn choice(&mut self, field: &'static str, allowed: &[&str]) -> Option<String> {
        let text = self.text(field)?;
        if allowed.contains(&text.as_str()) {
            return Some(text);
        }
        self.issue(
            field,
            format!(
                "Valor inválido para {}. Use {}.",
                label(field),
                allowed.join(", ")
            ),
        );
        None
    }

    fn percent(&mut self, field: &'static str) -> Option<Percent> {
        let text = self.text(field)?;
        let percent = Percent::parse(&text);
        if percent.is_none() {
            self.issue(
                field,
                format!(
                    "Informe {} de 0 a 100, com até 4 casas decimais, por exemplo \"7.6\".",
                    label(field)
                ),
            );
        }
        percent
    }

    fn digits(&mut self, field: &'static str, length: usize) -> Option<String> {
        let text = self.text(field)?;
        if text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit()) {
            return Some(text);
        }
        self.issue(
            field,
            format!("Informe {} com {length} números.", label(field)),
        );
        None
    }

    fn required<T>(&mut self, field: &'static str, value: Option<T>) -> Option<T> {
        if value.is_none() {
            self.issue(field, format!("Informe {}.", label(field)));
        }
        value
    }

    fn refuse(&mut self, field: &'static str, cst: &str) {
        if self.text(field).is_some() {
            self.issue(field, format!("O CST {cst} não leva {}.", label(field)));
        }
    }

    fn icms(&mut self) -> Option<IcmsTax> {
        const MODE: &str = "taxes.icms.base_mode";
        const REDUCTION: &str = "taxes.icms.base_reduction";
        const RATE: &str = "taxes.icms.rate";
        const DEFERRAL: &str = "taxes.icms.deferral";
        const REASON: &str = "taxes.icms.exemption_reason";

        let cst = self.choice("taxes.icms.cst", ICMS_CSTS);
        let cst = self.required("taxes.icms.cst", cst);
        let origin = self.choice("taxes.icms.origin", ORIGINS);
        let origin = self.required("taxes.icms.origin", origin);
        let cst = cst?;
        let filled = [MODE, REDUCTION, RATE, DEFERRAL]
            .into_iter()
            .any(|field| self.text(field).is_some());
        let taxed = match cst.as_str() {
            "00" | "20" => true,
            "51" | "90" => filled,
            _ => false,
        };
        if !matches!(cst.as_str(), "20" | "90") {
            self.refuse(REDUCTION, &cst);
        }
        if cst != "51" {
            self.refuse(DEFERRAL, &cst);
        }
        let base = if taxed {
            let mode = self.choice(MODE, BASE_MODES);
            let mode = self.required(MODE, mode);
            let rate = self.percent(RATE);
            let rate = self.required(RATE, rate);
            let reduction = match cst.as_str() {
                "20" => {
                    let reduction = self.percent(REDUCTION);
                    self.required(REDUCTION, reduction)
                }
                "90" => self.percent(REDUCTION),
                _ => None,
            };
            let deferral = if cst == "51" {
                let deferral = self.percent(DEFERRAL);
                self.required(DEFERRAL, deferral)
            } else {
                None
            };
            mode.zip(rate).map(|(mode, rate)| IcmsBase {
                mode,
                reduction,
                rate,
                deferral,
            })
        } else {
            self.refuse(MODE, &cst);
            self.refuse(RATE, &cst);
            None
        };
        let exemption_reason = match cst.as_str() {
            "20" | "90" => self.choice(REASON, REDUCTION_REASONS),
            "40" | "41" | "50" => self.choice(REASON, EXEMPTION_REASONS),
            _ => {
                self.refuse(REASON, &cst);
                None
            }
        };
        Some(IcmsTax {
            cst,
            origin: origin?,
            base,
            exemption_reason,
        })
    }

    fn contribution(
        &mut self,
        cst_field: &'static str,
        rate_field: &'static str,
    ) -> Option<ContributionTax> {
        let cst = self.choice(cst_field, CONTRIBUTION_CSTS);
        let cst = self.required(cst_field, cst)?;
        let rate = if UNTAXED_CONTRIBUTION_CSTS.contains(&cst.as_str()) {
            self.refuse(rate_field, &cst);
            None
        } else {
            let rate = self.percent(rate_field);
            self.required(rate_field, rate)
        };
        Some(ContributionTax { cst, rate })
    }

    fn ibs_cbs(&mut self) -> Option<IbsCbsTax> {
        const CST: &str = "taxes.ibs_cbs.cst";
        const CLASS: &str = "taxes.ibs_cbs.class_code";
        const STATE: &str = "taxes.ibs_cbs.ibs_state_rate";
        const MUNICIPAL: &str = "taxes.ibs_cbs.ibs_municipal_rate";
        const CBS: &str = "taxes.ibs_cbs.cbs_rate";

        let has_rates = [STATE, MUNICIPAL, CBS]
            .into_iter()
            .any(|field| self.text(field).is_some());
        let has_codes = [CST, CLASS]
            .into_iter()
            .any(|field| self.text(field).is_some());
        if !has_rates && !has_codes {
            return None;
        }
        let cst = self.digits(CST, 3);
        let cst = self.required(CST, cst);
        let class_code = self.digits(CLASS, 6);
        let class_code = self.required(CLASS, class_code);
        let rates = if has_rates {
            let ibs_state = self.percent(STATE);
            let ibs_state = self.required(STATE, ibs_state);
            let ibs_municipal = self.percent(MUNICIPAL);
            let ibs_municipal = self.required(MUNICIPAL, ibs_municipal);
            let cbs = self.percent(CBS);
            let cbs = self.required(CBS, cbs);
            Some(IbsCbsRates {
                ibs_state: ibs_state?,
                ibs_municipal: ibs_municipal?,
                cbs: cbs?,
            })
        } else {
            None
        };
        Some(IbsCbsTax {
            cst: cst?,
            class_code: class_code?,
            rates,
        })
    }

    fn benefit_code(&mut self) -> Option<String> {
        const FIELD: &str = "taxes.benefit_code";
        let code = self.text(FIELD)?;
        let coded = matches!(code.len(), 8 | 10)
            && code
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit());
        if coded || code == NO_BENEFIT {
            return Some(code);
        }
        self.issue(
            FIELD,
            format!(
                "Informe {} com 8 ou 10 letras maiúsculas e números, ou \"{NO_BENEFIT}\".",
                label(FIELD)
            ),
        );
        None
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn with(path: &str, value: Value) -> Value {
        let mut taxes = json!({
            "icms": { "cst": "41", "origin": "0" },
            "pis": { "cst": "07" },
            "cofins": { "cst": "07" }
        });
        merge(&mut taxes, path, value);
        taxes
    }

    fn merge(taxes: &mut Value, path: &str, value: Value) {
        *taxes.pointer_mut(path).unwrap() = value;
    }

    fn icms(value: Value) -> Value {
        with("/icms", value)
    }

    fn first_issue(taxes: &Value) -> &'static str {
        match RuleTaxes::check(taxes) {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn a_percent_takes_its_share_rounded_half_up_and_writes_four_decimals() {
        let percent = |text: &str| Percent::parse(text).unwrap();

        assert_eq!(percent("12").of(6_500_000), 780_000);
        assert_eq!(percent("50").of(1), 1);
        assert_eq!(percent("49.9999").of(1), 0);
        assert_eq!(percent("100").of(i64::MAX), i64::MAX);
        assert_eq!(percent("7.6").text(), "7.6000");
        assert_eq!(percent("0.05").text(), "0.0500");
        assert_eq!(percent("1.65").ten_thousandths(), 16_500);
    }

    #[test]
    fn reads_the_fields_of_each_icms_cst() {
        for value in [
            json!({ "cst": "00", "origin": "0", "base_mode": "3", "rate": "12" }),
            json!({ "cst": "20", "origin": "0", "base_mode": "3", "base_reduction": "33.3333", "rate": "18.00" }),
            json!({ "cst": "20", "origin": "0", "base_mode": "3", "base_reduction": "60", "rate": "12", "exemption_reason": "9" }),
            json!({ "cst": "40", "origin": "0", "exemption_reason": "90" }),
            json!({ "cst": "41", "origin": "0" }),
            json!({ "cst": "50", "origin": "1", "rate": null, "base_mode": "" }),
            json!({ "cst": "51", "origin": "0" }),
            json!({ "cst": "51", "origin": "0", "base_mode": "3", "rate": "12", "deferral": "100" }),
            json!({ "cst": "90", "origin": "0" }),
            json!({ "cst": "90", "origin": "0", "base_mode": "3", "rate": "12", "base_reduction": "10" }),
        ] {
            assert!(RuleTaxes::read(&icms(value.clone())).is_ok(), "{value}");
        }
    }

    #[test]
    fn refuses_on_its_field_what_the_icms_cst_does_not_carry() {
        for (value, field) in [
            (json!({ "cst": "60", "origin": "0" }), "taxes.icms.cst"),
            (json!({ "cst": "102", "origin": "0" }), "taxes.icms.cst"),
            (json!({ "cst": "41", "origin": "9" }), "taxes.icms.origin"),
            (
                json!({ "cst": "41", "origin": "0", "rate": "12" }),
                "taxes.icms.rate",
            ),
            (
                json!({ "cst": "40", "origin": "0", "base_mode": "3" }),
                "taxes.icms.base_mode",
            ),
            (
                json!({ "cst": "00", "origin": "0", "base_mode": "3", "rate": "12", "base_reduction": "10" }),
                "taxes.icms.base_reduction",
            ),
            (
                json!({ "cst": "00", "origin": "0", "base_mode": "3", "rate": "12", "deferral": "10" }),
                "taxes.icms.deferral",
            ),
            (
                json!({ "cst": "51", "origin": "0", "exemption_reason": "9" }),
                "taxes.icms.exemption_reason",
            ),
            (
                json!({ "cst": "20", "origin": "0", "base_mode": "3", "base_reduction": "10", "rate": "12", "exemption_reason": "7" }),
                "taxes.icms.exemption_reason",
            ),
            (
                json!({ "cst": "00", "origin": "0", "base_mode": "3", "rate": "100.01" }),
                "taxes.icms.rate",
            ),
            (
                json!({ "cst": "00", "origin": "0", "base_mode": "3", "rate": 12 }),
                "taxes.icms.rate",
            ),
        ] {
            assert_eq!(first_issue(&icms(value.clone())), field, "{value}");
        }
    }

    #[test]
    fn asks_for_what_the_icms_cst_needs() {
        for (value, field) in [
            (json!({}), "taxes.icms.cst"),
            (json!({ "cst": "41" }), "taxes.icms.origin"),
            (
                json!({ "cst": "00", "origin": "0", "rate": "12" }),
                "taxes.icms.base_mode",
            ),
            (
                json!({ "cst": "20", "origin": "0", "base_mode": "3", "rate": "12" }),
                "taxes.icms.base_reduction",
            ),
            (
                json!({ "cst": "51", "origin": "0", "base_mode": "3", "rate": "12" }),
                "taxes.icms.deferral",
            ),
            (
                json!({ "cst": "90", "origin": "0", "base_reduction": "10" }),
                "taxes.icms.base_mode",
            ),
        ] {
            assert_eq!(first_issue(&icms(value.clone())), field, "{value}");
        }
    }

    #[test]
    fn pis_and_cofins_carry_a_rate_only_when_taxed() {
        for (group, value, field) in [
            ("/pis", json!({ "cst": "01" }), "taxes.pis.rate"),
            (
                "/pis",
                json!({ "cst": "07", "rate": "0" }),
                "taxes.pis.rate",
            ),
            ("/pis", json!({ "cst": "03", "rate": "1" }), "taxes.pis.cst"),
            ("/cofins", json!(null), "taxes.cofins.cst"),
            ("/cofins", json!({ "cst": "49" }), "taxes.cofins.rate"),
        ] {
            assert_eq!(first_issue(&with(group, value.clone())), field, "{value}");
        }
        let taxes = RuleTaxes::read(&with("/pis", json!({ "cst": "01", "rate": "1.65" }))).unwrap();
        assert_eq!(taxes.pis.rate, Percent::parse("1.6500"));
    }

    #[test]
    fn an_empty_ibs_cbs_group_is_a_choice_and_a_partial_one_is_refused() {
        let mut taxes = icms(json!({ "cst": "41", "origin": "0" }));
        for empty in [
            json!(null),
            json!({}),
            json!({ "cst": "", "class_code": null, "cbs_rate": "" }),
        ] {
            taxes["ibs_cbs"] = empty;
            assert_eq!(RuleTaxes::read(&taxes).unwrap().ibs_cbs, None);
        }
        for (value, field) in [
            (json!({ "cst": "000" }), "taxes.ibs_cbs.class_code"),
            (
                json!({ "cst": "00", "class_code": "000001" }),
                "taxes.ibs_cbs.cst",
            ),
            (
                json!({ "cst": "000", "class_code": "000001", "cbs_rate": "0.9" }),
                "taxes.ibs_cbs.ibs_state_rate",
            ),
        ] {
            taxes["ibs_cbs"] = value;
            assert_eq!(first_issue(&taxes), field);
        }
        taxes["ibs_cbs"] = json!({
            "cst": "000", "class_code": "000001",
            "ibs_state_rate": "0.1", "ibs_municipal_rate": "0", "cbs_rate": "0.9"
        });
        assert!(RuleTaxes::read(&taxes).unwrap().ibs_cbs.is_some());
    }

    #[test]
    fn the_benefit_code_is_optional_and_checked_by_its_format() {
        let mut taxes = icms(json!({ "cst": "41", "origin": "0" }));
        assert_eq!(RuleTaxes::read(&taxes).unwrap().benefit_code, None);
        for code in ["AB123456", "AB12345678", "SEM CBENEF"] {
            taxes["benefit_code"] = json!(code);
            assert_eq!(
                RuleTaxes::read(&taxes).unwrap().benefit_code.as_deref(),
                Some(code)
            );
        }
        for code in ["AB12345", "ab123456", "AB 12345"] {
            taxes["benefit_code"] = json!(code);
            assert_eq!(first_issue(&taxes), "taxes.benefit_code");
        }
    }

    #[test]
    fn an_unknown_field_is_refused_and_the_pending_fields_are_named() {
        assert_eq!(
            first_issue(&icms(json!({ "cst": "41", "origin": "0", "fcp": "2" }))),
            "taxes"
        );
        assert_eq!(
            RuleTaxes::pending_fields(&json!({ "any": ["shape", 1] })),
            [
                "taxes",
                "taxes.icms.cst",
                "taxes.icms.origin",
                "taxes.pis.cst",
                "taxes.cofins.cst"
            ]
        );
        assert!(RuleTaxes::pending_fields(&icms(json!({ "cst": "41", "origin": "0" }))).is_empty());
    }

    #[test]
    fn the_message_names_the_field() {
        match RuleTaxes::check(&with("/pis", json!({ "cst": "01" }))) {
            Err(DomainError::Invalid { message, .. }) => {
                assert_eq!(message, "Informe a alíquota do PIS.")
            }
            other => panic!("expected invalid, got {other:?}"),
        }
    }
}
