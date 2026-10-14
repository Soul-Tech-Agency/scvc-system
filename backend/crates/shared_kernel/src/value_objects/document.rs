use crate::error::DomainError;

const CPF_LENGTH: usize = 11;
const CNPJ_LENGTH: usize = 14;
const CNPJ_ROOT_LENGTH: usize = 8;
const CNPJ_FIRST_WEIGHTS: [u32; 12] = [5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];
const CNPJ_SECOND_WEIGHTS: [u32; 13] = [6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocumentKind {
    Cpf,
    Cnpj,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Document {
    value: String,
    kind: DocumentKind,
}

impl Document {
    pub fn new(input: &str) -> Result<Self, DomainError> {
        let value: String = input
            .chars()
            .filter(|character| !matches!(character, '.' | '-' | '/' | ' '))
            .map(|character| character.to_ascii_uppercase())
            .collect();

        match value.len() {
            CPF_LENGTH if is_valid_cpf(value.as_bytes()) => Ok(Self {
                value,
                kind: DocumentKind::Cpf,
            }),
            CPF_LENGTH => Err(invalid("CPF inválido.")),
            CNPJ_LENGTH if is_valid_cnpj(value.as_bytes()) => Ok(Self {
                value,
                kind: DocumentKind::Cnpj,
            }),
            CNPJ_LENGTH => Err(invalid("CNPJ inválido.")),
            _ => Err(invalid("CPF ou CNPJ inválido.")),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }

    pub fn kind(&self) -> DocumentKind {
        self.kind
    }

    pub fn root(&self) -> &str {
        match self.kind {
            DocumentKind::Cpf => &self.value,
            DocumentKind::Cnpj => &self.value[..CNPJ_ROOT_LENGTH],
        }
    }
}

fn invalid(message: &str) -> DomainError {
    DomainError::Invalid {
        field: "document",
        message: message.to_string(),
    }
}

fn is_single_repeated_character(bytes: &[u8]) -> bool {
    bytes.iter().all(|byte| *byte == bytes[0])
}

fn check_digit(sum: u32) -> u32 {
    match sum % 11 {
        0 | 1 => 0,
        remainder => 11 - remainder,
    }
}

fn is_valid_cpf(bytes: &[u8]) -> bool {
    if !bytes.iter().all(u8::is_ascii_digit) || is_single_repeated_character(bytes) {
        return false;
    }

    let digits: Vec<u32> = bytes.iter().map(|byte| u32::from(byte - b'0')).collect();
    let first_sum: u32 = (0..9)
        .map(|index| digits[index] * (10 - index as u32))
        .sum();
    let second_sum: u32 = (0..10)
        .map(|index| digits[index] * (11 - index as u32))
        .sum();

    check_digit(first_sum) == digits[9] && check_digit(second_sum) == digits[10]
}

fn is_valid_cnpj(bytes: &[u8]) -> bool {
    let (base, check) = bytes.split_at(12);

    if !base
        .iter()
        .all(|byte| byte.is_ascii_digit() || byte.is_ascii_uppercase())
        || !check.iter().all(u8::is_ascii_digit)
        || is_single_repeated_character(bytes)
    {
        return false;
    }

    let values: Vec<u32> = bytes.iter().map(|byte| u32::from(byte - b'0')).collect();
    let first_sum: u32 = values
        .iter()
        .zip(CNPJ_FIRST_WEIGHTS)
        .map(|(value, weight)| value * weight)
        .sum();
    let second_sum: u32 = values
        .iter()
        .zip(CNPJ_SECOND_WEIGHTS)
        .map(|(value, weight)| value * weight)
        .sum();

    check_digit(first_sum) == values[12] && check_digit(second_sum) == values[13]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_invalid(input: &str) {
        assert!(
            matches!(
                Document::new(input),
                Err(DomainError::Invalid {
                    field: "document",
                    ..
                })
            ),
            "{input} should be invalid"
        );
    }

    #[test]
    fn accepts_a_valid_alphanumeric_cnpj() {
        let document = Document::new("12ABC34501DE35").unwrap();

        assert_eq!(document.as_str(), "12ABC34501DE35");
        assert_eq!(document.kind(), DocumentKind::Cnpj);
    }

    #[test]
    fn accepts_a_valid_numeric_cnpj() {
        let document = Document::new("11222333000181").unwrap();

        assert_eq!(document.kind(), DocumentKind::Cnpj);
    }

    #[test]
    fn accepts_a_valid_cpf() {
        let document = Document::new("52998224725").unwrap();

        assert_eq!(document.as_str(), "52998224725");
        assert_eq!(document.kind(), DocumentKind::Cpf);
    }

    #[test]
    fn rejects_an_alphanumeric_cnpj_with_a_wrong_check_digit() {
        assert_invalid("12ABC34501DE36");
    }

    #[test]
    fn rejects_a_numeric_cnpj_with_a_wrong_check_digit() {
        assert_invalid("11222333000182");
    }

    #[test]
    fn rejects_a_cpf_with_a_wrong_check_digit() {
        assert_invalid("52998224726");
    }

    #[test]
    fn removes_the_mask() {
        assert_eq!(
            Document::new("529.982.247-25").unwrap().as_str(),
            "52998224725"
        );
        assert_eq!(
            Document::new("11.222.333/0001-81").unwrap().as_str(),
            "11222333000181"
        );
        assert_eq!(
            Document::new("12.ABC.345/01DE-35").unwrap().as_str(),
            "12ABC34501DE35"
        );
    }

    #[test]
    fn keeps_letters_in_uppercase() {
        assert_eq!(
            Document::new("12abc34501de35").unwrap().as_str(),
            "12ABC34501DE35"
        );
    }

    #[test]
    fn rejects_sequences_of_a_single_repeated_character() {
        assert_invalid("00000000000000");
        assert_invalid("11111111111111");
        assert_invalid("11111111111");
        assert_invalid("00000000000");
    }

    #[test]
    fn rejects_letters_in_a_cpf() {
        assert_invalid("5299822472A");
    }

    #[test]
    fn rejects_letters_in_the_check_digits_of_a_cnpj() {
        assert_invalid("12ABC34501DE3A");
    }

    #[test]
    fn rejects_other_characters() {
        assert_invalid("11222333#00181");
    }

    #[test]
    fn rejects_other_lengths() {
        assert_invalid("");
        assert_invalid("5299822472");
        assert_invalid("112223330001811");
    }

    #[test]
    fn accepts_a_cpf_whose_check_digit_is_zero_for_remainder_zero_or_one() {
        for cpf in ["52601815906", "08301661305", "99603082430", "76842684650"] {
            let document = Document::new(cpf).unwrap();

            assert_eq!(document.as_str(), cpf);
            assert_eq!(document.kind(), DocumentKind::Cpf);
        }
    }

    #[test]
    fn accepts_a_cnpj_whose_check_digit_is_zero_for_remainder_zero_or_one() {
        for cnpj in [
            "HKM0UAQ6TCIS08",
            "FBU96HH2MNPB05",
            "6ZKM4Y620ZCF00",
            "NAVC1UZYKI4O50",
        ] {
            let document = Document::new(cnpj).unwrap();

            assert_eq!(document.as_str(), cnpj);
            assert_eq!(document.kind(), DocumentKind::Cnpj);
        }
    }

    #[test]
    fn rejects_a_cpf_with_check_digit_one_where_the_remainder_calls_for_zero() {
        assert_invalid("52601815916");
        assert_invalid("08301661315");
        assert_invalid("99603082431");
        assert_invalid("76842684651");
    }

    #[test]
    fn rejects_a_cnpj_with_check_digit_one_where_the_remainder_calls_for_zero() {
        assert_invalid("HKM0UAQ6TCIS18");
        assert_invalid("FBU96HH2MNPB15");
        assert_invalid("6ZKM4Y620ZCF01");
        assert_invalid("NAVC1UZYKI4O51");
    }

    #[test]
    fn rejects_multibyte_input_without_panicking() {
        assert_invalid("112223330001é");
        assert_invalid("529982247é");
        assert_invalid("ççççççç");
    }

    #[test]
    fn documents_with_and_without_the_mask_are_equal() {
        assert_eq!(
            Document::new("529.982.247-25").unwrap(),
            Document::new("52998224725").unwrap()
        );
        assert_eq!(
            Document::new(" 12.abc.345/01de-35 ").unwrap(),
            Document::new("12ABC34501DE35").unwrap()
        );
    }

    #[test]
    fn documents_of_different_values_are_different() {
        assert_ne!(
            Document::new("52998224725").unwrap(),
            Document::new("11222333000181").unwrap()
        );
    }

    #[test]
    fn root_of_a_cnpj_matriz_and_filial_is_the_same() {
        assert_eq!(
            Document::new("11222333000181").unwrap().root(),
            Document::new("11222333000262").unwrap().root()
        );
        assert_eq!(
            Document::new("12ABC34501DE35").unwrap().root(),
            Document::new("12ABC345000269").unwrap().root()
        );
    }

    #[test]
    fn root_of_a_cpf_is_the_whole_cpf() {
        assert_eq!(Document::new("52998224725").unwrap().root(), "52998224725");
    }

    #[test]
    fn root_of_a_cnpj_is_its_first_eight_characters() {
        assert_eq!(Document::new("11222333000181").unwrap().root(), "11222333");
        assert_eq!(Document::new("12ABC34501DE35").unwrap().root(), "12ABC345");
    }
}
