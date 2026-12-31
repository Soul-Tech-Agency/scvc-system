use fiscal::{NfeEnvironment, SupplierField, TechnicalSupplier};

use super::optional;

fn variable(field: SupplierField) -> &'static str {
    match field {
        SupplierField::Cnpj => "NFE_SUPPLIER_CNPJ",
        SupplierField::Contact => "NFE_SUPPLIER_CONTACT",
        SupplierField::Email => "NFE_SUPPLIER_EMAIL",
        SupplierField::Phone => "NFE_SUPPLIER_PHONE",
        SupplierField::CodeId(NfeEnvironment::Homologation) => "NFE_CSRT_PR_HOMOLOGATION_ID",
        SupplierField::Code(NfeEnvironment::Homologation) => "NFE_CSRT_PR_HOMOLOGATION_CODE",
        SupplierField::CodeId(NfeEnvironment::Production) => "NFE_CSRT_PR_PRODUCTION_ID",
        SupplierField::Code(NfeEnvironment::Production) => "NFE_CSRT_PR_PRODUCTION_CODE",
    }
}

fn read(lookup: &impl Fn(&str) -> Option<String>) -> (TechnicalSupplier, Vec<&'static str>) {
    let (supplier, refused) = TechnicalSupplier::read(|field| optional(lookup, variable(field)));
    (supplier, refused.into_iter().map(variable).collect())
}

pub fn technical_supplier(lookup: &impl Fn(&str) -> Option<String>) -> TechnicalSupplier {
    let (supplier, refused) = read(lookup);
    for name in refused {
        tracing::warn!(
            variable = name,
            "missing or invalid: the notes of Paraná that need it are refused"
        );
    }
    supplier
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILLED: [(&str, &str); 8] = [
        ("NFE_SUPPLIER_CNPJ", "11222333000181"),
        ("NFE_SUPPLIER_CONTACT", "Contato Inventado"),
        ("NFE_SUPPLIER_EMAIL", "contato@example.com"),
        ("NFE_SUPPLIER_PHONE", "41999999999"),
        ("NFE_CSRT_PR_HOMOLOGATION_ID", "01"),
        ("NFE_CSRT_PR_HOMOLOGATION_CODE", "CODIGO-INVENTADO-DE-TESTE"),
        ("NFE_CSRT_PR_PRODUCTION_ID", "02"),
        ("NFE_CSRT_PR_PRODUCTION_CODE", "OUTRO-CODIGO-INVENTADO"),
    ];

    fn read_with(changed: &str, value: &str) -> (TechnicalSupplier, Vec<&'static str>) {
        read(&|name: &str| {
            FILLED
                .iter()
                .find(|(filled, _)| *filled == name)
                .map(|(_, filled)| if name == changed { value } else { *filled })
                .map(str::to_string)
        })
    }

    #[test]
    fn reads_the_eight_variables() {
        let (supplier, refused) = read_with("", "");

        assert!(refused.is_empty());
        for environment in [NfeEnvironment::Homologation, NfeEnvironment::Production] {
            assert!(supplier.group_for("PR", environment).is_ok());
        }
    }

    #[test]
    fn a_variable_missing_or_invalid_is_told_by_its_name_only() {
        for (name, _) in FILLED {
            for value in ["", "?"] {
                assert_eq!(read_with(name, value).1, [name]);
            }
        }
    }

    #[test]
    fn nothing_set_warns_about_nothing_and_refuses_parana() {
        let (supplier, refused) = read(&|_: &str| None);

        assert!(refused.is_empty());
        assert!(
            supplier
                .group_for("PR", NfeEnvironment::Production)
                .is_err()
        );
    }
}
