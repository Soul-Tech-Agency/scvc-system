use std::collections::HashSet;

use shared_kernel::DomainError;
use shared_kernel::value_objects::Phone;

pub const MAX_PHONES: usize = 5;
const MAX_LABEL: usize = 30;
const FORMAT_CHARACTERS: [(char, char); 21] = [
    ('\u{AD}', '\u{AD}'),
    ('\u{600}', '\u{605}'),
    ('\u{61C}', '\u{61C}'),
    ('\u{6DD}', '\u{6DD}'),
    ('\u{70F}', '\u{70F}'),
    ('\u{890}', '\u{891}'),
    ('\u{8E2}', '\u{8E2}'),
    ('\u{180E}', '\u{180E}'),
    ('\u{200B}', '\u{200F}'),
    ('\u{202A}', '\u{202E}'),
    ('\u{2060}', '\u{2064}'),
    ('\u{2066}', '\u{206F}'),
    ('\u{FEFF}', '\u{FEFF}'),
    ('\u{FFF9}', '\u{FFFB}'),
    ('\u{110BD}', '\u{110BD}'),
    ('\u{110CD}', '\u{110CD}'),
    ('\u{13430}', '\u{1343F}'),
    ('\u{1BCA0}', '\u{1BCA3}'),
    ('\u{1D173}', '\u{1D17A}'),
    ('\u{E0001}', '\u{E0001}'),
    ('\u{E0020}', '\u{E007F}'),
];

pub(crate) fn is_format(character: char) -> bool {
    FORMAT_CHARACTERS
        .iter()
        .any(|(first, last)| (*first..=*last).contains(&character))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneLabel(String);

impl PhoneLabel {
    pub fn new(input: &str) -> Result<Option<Self>, DomainError> {
        let value = input.trim();
        if value.is_empty() {
            return Ok(None);
        }
        if value
            .chars()
            .any(|character| character.is_control() || is_format(character))
        {
            return Err(invalid("O rótulo do telefone tem caracteres inválidos."));
        }
        if value.chars().count() > MAX_LABEL {
            return Err(invalid(
                "O rótulo do telefone deve ter no máximo 30 caracteres.",
            ));
        }
        Ok(Some(Self(value.to_string())))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerPhone {
    phone: Phone,
    label: Option<PhoneLabel>,
    is_main: bool,
}

impl PartnerPhone {
    pub fn new(phone: Phone, label: Option<PhoneLabel>, is_main: bool) -> Self {
        Self {
            phone,
            label,
            is_main,
        }
    }

    pub fn phone(&self) -> &Phone {
        &self.phone
    }

    pub fn label(&self) -> Option<&PhoneLabel> {
        self.label.as_ref()
    }

    pub fn is_main(&self) -> bool {
        self.is_main
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartnerPhones(Vec<PartnerPhone>);

impl PartnerPhones {
    pub fn new(phones: Vec<PartnerPhone>) -> Result<Self, DomainError> {
        if phones.is_empty() {
            return Ok(Self(phones));
        }
        if phones.len() > MAX_PHONES {
            return Err(invalid("Um parceiro pode ter até 5 telefones."));
        }
        match phones.iter().filter(|phone| phone.is_main).count() {
            0 => return Err(invalid("Escolha qual telefone é o principal.")),
            1 => {}
            _ => return Err(invalid("Marque só um telefone como principal.")),
        }
        let mut seen = HashSet::new();
        if !phones.iter().all(|phone| seen.insert(phone.phone.as_str())) {
            return Err(invalid("Este telefone já está na lista."));
        }

        let (main, others): (Vec<_>, Vec<_>) = phones.into_iter().partition(|phone| phone.is_main);
        Ok(Self(main.into_iter().chain(others).collect()))
    }

    pub fn empty() -> Self {
        Self(Vec::new())
    }

    pub fn single(phone: Phone) -> Self {
        Self(vec![PartnerPhone::new(phone, None, true)])
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The principal phone; `None` when the partner has no phone.
    pub fn main(&self) -> Option<&PartnerPhone> {
        self.0.first()
    }

    pub fn others(&self) -> &[PartnerPhone] {
        self.0.get(1..).unwrap_or_default()
    }

    pub fn as_slice(&self) -> &[PartnerPhone] {
        &self.0
    }

    pub fn with_main(&self, phone: Phone) -> Result<Self, DomainError> {
        let Some(main) = self.main() else {
            return Ok(Self::single(phone));
        };
        if main.phone == phone {
            return Ok(self.clone());
        }
        if self.others().iter().any(|other| other.phone == phone) {
            return Err(DomainError::Invalid {
                field: "phone",
                message: "Este telefone já está na lista.".to_string(),
            });
        }
        let mut phones = self.0.clone();
        phones[0].phone = phone;
        Ok(Self(phones))
    }
}

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "phones",
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phone(number: &str) -> Phone {
        Phone::new(number).unwrap()
    }

    fn item(number: &str, is_main: bool) -> PartnerPhone {
        PartnerPhone::new(phone(number), None, is_main)
    }

    fn message(result: Result<PartnerPhones, DomainError>) -> String {
        match result {
            Err(DomainError::Invalid {
                field: "phones",
                message,
            }) => message,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn puts_the_main_phone_first_and_keeps_the_order_of_the_others() {
        let phones = PartnerPhones::new(vec![
            item("(14) 3222-1111", false),
            item("(14) 98888-7777", true),
            item("(14) 3222-2222", false),
        ])
        .unwrap();

        assert_eq!(phones.main().unwrap().phone().as_str(), "+5514988887777");
        assert!(phones.main().unwrap().is_main());
        assert_eq!(
            phones
                .others()
                .iter()
                .map(|other| other.phone().as_str())
                .collect::<Vec<_>>(),
            ["+551432221111", "+551432222222"]
        );
    }

    #[test]
    fn accepts_five_phones_and_refuses_six() {
        let numbers = [
            "14988887771",
            "14988887772",
            "14988887773",
            "14988887774",
            "14988887775",
            "14988887776",
        ];
        let list = |count: usize| {
            numbers[..count]
                .iter()
                .enumerate()
                .map(|(index, number)| item(number, index == 0))
                .collect::<Vec<_>>()
        };

        assert_eq!(PartnerPhones::new(list(5)).unwrap().as_slice().len(), 5);
        assert_eq!(
            message(PartnerPhones::new(list(6))),
            "Um parceiro pode ter até 5 telefones."
        );
    }

    #[test]
    fn accepts_no_phone_but_a_non_empty_list_needs_exactly_one_main() {
        let none = PartnerPhones::new(vec![]).unwrap();
        assert!(none.is_empty());
        assert!(none.main().is_none());
        assert!(none.others().is_empty());
        assert_eq!(none, PartnerPhones::empty());
        assert_eq!(
            message(PartnerPhones::new(vec![
                item("14988887771", false),
                item("14988887772", false)
            ])),
            "Escolha qual telefone é o principal."
        );
        assert_eq!(
            message(PartnerPhones::new(vec![
                item("14988887771", true),
                item("14988887772", true)
            ])),
            "Marque só um telefone como principal."
        );
    }

    #[test]
    fn refuses_the_same_number_twice_after_normalizing() {
        assert_eq!(
            message(PartnerPhones::new(vec![
                item("(14) 98888-7777", true),
                item("+55 14 98888 7777", false)
            ])),
            "Este telefone já está na lista."
        );
    }

    #[test]
    fn a_label_is_trimmed_blank_is_none_and_it_is_limited() {
        assert_eq!(
            PhoneLabel::new("  Celular ").unwrap().unwrap().as_str(),
            "Celular"
        );
        assert_eq!(PhoneLabel::new("   ").unwrap(), None);
        assert!(PhoneLabel::new(&"a".repeat(30)).unwrap().is_some());
        assert!(PhoneLabel::new(&"ã".repeat(30)).unwrap().is_some());
        assert!(matches!(
            PhoneLabel::new(&"a".repeat(31)),
            Err(DomainError::Invalid {
                field: "phones",
                ..
            })
        ));
        assert!(PhoneLabel::new("Casa\nFazenda").is_err());
        for format in ['\u{202E}', '\u{200B}', '\u{FEFF}', '\u{AD}', '\u{E0041}'] {
            assert!(
                PhoneLabel::new(&format!("Casa{format}Roça")).is_err(),
                "{format:?}"
            );
        }
    }

    #[test]
    fn with_main_on_an_empty_list_makes_it_the_only_phone() {
        let changed = PartnerPhones::empty()
            .with_main(phone("14988887773"))
            .unwrap();

        assert_eq!(changed, PartnerPhones::single(phone("14988887773")));
    }

    #[test]
    fn with_main_replaces_only_the_main_number() {
        let phones = PartnerPhones::new(vec![
            PartnerPhone::new(
                phone("14988887771"),
                PhoneLabel::new("Celular").unwrap(),
                true,
            ),
            item("14988887772", false),
        ])
        .unwrap();

        let changed = phones.with_main(phone("14988887773")).unwrap();

        assert_eq!(changed.main().unwrap().phone().as_str(), "+5514988887773");
        assert_eq!(changed.main().unwrap().label().unwrap().as_str(), "Celular");
        assert_eq!(changed.others(), phones.others());
        assert_eq!(phones.with_main(phone("14988887771")).unwrap(), phones);
        assert!(matches!(
            phones.with_main(phone("14988887772")),
            Err(DomainError::Invalid { field: "phone", .. })
        ));
    }
}
