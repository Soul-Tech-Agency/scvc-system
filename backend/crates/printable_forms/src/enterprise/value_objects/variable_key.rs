use super::document_definition::DataSource;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VariableGroup {
    Company,
    Partner,
    Contract,
    Date,
    Document,
}

impl VariableGroup {
    pub fn as_str(self) -> &'static str {
        match self {
            VariableGroup::Company => "company",
            VariableGroup::Partner => "partner",
            VariableGroup::Contract => "contract",
            VariableGroup::Date => "date",
            VariableGroup::Document => "document",
        }
    }
}

macro_rules! variable_keys {
    ($($variant:ident => $group:ident, $key:literal),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum VariableKey {
            $($variant),+
        }

        impl VariableKey {
            pub const ALL: &'static [VariableKey] = &[$(VariableKey::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self {
                    $(VariableKey::$variant => $key),+
                }
            }

            pub fn group(self) -> VariableGroup {
                match self {
                    $(VariableKey::$variant => VariableGroup::$group),+
                }
            }

            pub fn parse(key: &str) -> Option<Self> {
                match key {
                    $($key => Some(VariableKey::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

variable_keys! {
    CompanyName => Company, "company.name",
    CompanyDocument => Company, "company.document",
    CompanyLegalName => Company, "company.legal_name",
    CompanyTradeName => Company, "company.trade_name",
    CompanyStateRegistration => Company, "company.state_registration",
    CompanyAddress => Company, "company.address",
    CompanyCity => Company, "company.city",
    CompanyState => Company, "company.state",
    CompanyZip => Company, "company.zip",
    PartnerName => Partner, "partner.name",
    PartnerDocument => Partner, "partner.document",
    PartnerStateRegistration => Partner, "partner.state_registration",
    PartnerAddress => Partner, "partner.address",
    PartnerCity => Partner, "partner.city",
    PartnerState => Partner, "partner.state",
    PartnerZip => Partner, "partner.zip",
    PartnerPhone => Partner, "partner.phone",
    ContractNumber => Contract, "contract.number",
    ContractDate => Contract, "contract.date",
    ContractProduct => Contract, "contract.product",
    ContractHarvest => Contract, "contract.harvest",
    ContractQuantitySacks => Contract, "contract.quantity_sacks",
    ContractQuantityKg => Contract, "contract.quantity_kg",
    ContractQuantityOrValue => Contract, "contract.quantity_or_value",
    ContractPricing => Contract, "contract.pricing",
    ContractPricePerSack => Contract, "contract.price_per_sack",
    ContractPricePerSackWords => Contract, "contract.price_per_sack_words",
    ContractTotal => Contract, "contract.total",
    ContractTotalWords => Contract, "contract.total_words",
    ContractPremiumPerSack => Contract, "contract.premium_per_sack",
    ContractPaymentModality => Contract, "contract.payment_modality",
    ContractPaymentCondition => Contract, "contract.payment_condition",
    ContractPaymentTermDays => Contract, "contract.payment_term_days",
    ContractPaymentDueOn => Contract, "contract.payment_due_on",
    ContractDeliveryFrom => Contract, "contract.delivery_from",
    ContractDeliveryUntil => Contract, "contract.delivery_until",
    ContractDeliveryPeriod => Contract, "contract.delivery_period",
    ContractNotes => Contract, "contract.notes",
    ContractBroker => Contract, "contract.broker",
    ContractBrokerCommission => Contract, "contract.broker_commission",
    DateToday => Date, "date.today",
    DateTodayWords => Date, "date.today_words",
    DocumentNumber => Document, "document.number",
}

/// Turned on one release after the first that reads the key, so that going back a release
/// always finds templates it can read.
const QUANTITY_OR_VALUE_OPEN: bool = false;

impl VariableKey {
    /// A key that isn't open is read and printed, but in no catalog and refused in a template.
    pub fn is_open(self) -> bool {
        self != VariableKey::ContractQuantityOrValue || QUANTITY_OR_VALUE_OPEN
    }

    pub fn offered_by(self, source: DataSource) -> bool {
        match (self.group(), source) {
            (VariableGroup::Company | VariableGroup::Date | VariableGroup::Document, _) => true,
            (VariableGroup::Partner, DataSource::None) => false,
            (VariableGroup::Partner, _) => true,
            (_, DataSource::PurchaseContract) => true,
            (VariableGroup::Contract, DataSource::SaleContract) => {
                self != VariableKey::ContractPremiumPerSack
            }
            (VariableGroup::Contract, _) => false,
        }
    }

    pub fn sources(self) -> Vec<DataSource> {
        DataSource::ALL
            .iter()
            .copied()
            .filter(|source| self.offered_by(*source))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_round_trips_and_starts_with_its_group() {
        for key in VariableKey::ALL {
            assert_eq!(VariableKey::parse(key.as_str()), Some(*key));
            assert!(
                key.as_str()
                    .starts_with(&format!("{}.", key.group().as_str())),
                "{}",
                key.as_str()
            );
        }
    }

    #[test]
    fn knows_the_forty_two_keys_of_slice_one_and_one_not_open_yet() {
        let closed: Vec<&str> = VariableKey::ALL
            .iter()
            .filter(|key| !key.is_open())
            .map(|key| key.as_str())
            .collect();
        assert_eq!(VariableKey::ALL.len(), 43);
        assert_eq!(closed, ["contract.quantity_or_value"]);
    }

    #[test]
    fn a_slice_two_key_is_unknown() {
        assert_eq!(VariableKey::parse("contract.additional_buyers"), None);
        assert_eq!(VariableKey::parse("purchase.date"), None);
    }

    #[test]
    fn company_date_and_document_keys_are_offered_by_every_source() {
        for key in [
            VariableKey::CompanyLegalName,
            VariableKey::DateTodayWords,
            VariableKey::DocumentNumber,
        ] {
            assert_eq!(key.sources(), DataSource::ALL);
        }
    }

    #[test]
    fn partner_keys_need_a_record_with_a_partner() {
        assert_eq!(
            VariableKey::PartnerDocument.sources(),
            [
                DataSource::Partner,
                DataSource::PurchaseContract,
                DataSource::SaleContract
            ]
        );
    }

    #[test]
    fn contract_keys_need_a_contract_source() {
        assert_eq!(
            VariableKey::ContractTotalWords.sources(),
            [DataSource::PurchaseContract, DataSource::SaleContract]
        );
    }

    #[test]
    fn the_premium_is_offered_only_with_a_purchase_contract() {
        assert_eq!(
            VariableKey::ContractPremiumPerSack.sources(),
            [DataSource::PurchaseContract]
        );
    }

    #[test]
    fn the_offering_matrix_of_every_key_follows_the_adr_table() {
        use DataSource::{None as Nothing, Partner, PurchaseContract, SaleContract};
        let every = [Nothing, Partner, PurchaseContract, SaleContract];
        let with_partner = [Partner, PurchaseContract, SaleContract];
        let contracts = [PurchaseContract, SaleContract];
        for key in VariableKey::ALL {
            let expected: &[DataSource] = match key.as_str() {
                "contract.premium_per_sack" => &[PurchaseContract],
                name if name.starts_with("company.")
                    || name.starts_with("date.")
                    || name.starts_with("document.") =>
                {
                    &every
                }
                name if name.starts_with("partner.") => &with_partner,
                name if name.starts_with("contract.") => &contracts,
                other => panic!("{other}"),
            };
            assert_eq!(key.sources(), expected, "{}", key.as_str());
        }
    }

    #[test]
    fn the_catalog_keys_are_exactly_the_adr_list() {
        let adr = [
            "company.name",
            "company.document",
            "company.legal_name",
            "company.trade_name",
            "company.state_registration",
            "company.address",
            "company.city",
            "company.state",
            "company.zip",
            "partner.name",
            "partner.document",
            "partner.state_registration",
            "partner.address",
            "partner.city",
            "partner.state",
            "partner.zip",
            "partner.phone",
            "contract.number",
            "contract.date",
            "contract.product",
            "contract.harvest",
            "contract.quantity_sacks",
            "contract.quantity_kg",
            "contract.quantity_or_value",
            "contract.pricing",
            "contract.price_per_sack",
            "contract.price_per_sack_words",
            "contract.total",
            "contract.total_words",
            "contract.payment_modality",
            "contract.payment_condition",
            "contract.payment_term_days",
            "contract.payment_due_on",
            "contract.delivery_from",
            "contract.delivery_until",
            "contract.delivery_period",
            "contract.notes",
            "contract.broker",
            "contract.broker_commission",
            "contract.premium_per_sack",
            "date.today",
            "date.today_words",
            "document.number",
        ];
        let mut ours: Vec<&str> = VariableKey::ALL.iter().map(|key| key.as_str()).collect();
        let mut theirs = adr.to_vec();
        ours.sort_unstable();
        theirs.sort_unstable();
        assert_eq!(ours, theirs);
    }

    #[test]
    fn keys_of_other_slices_margins_and_links_are_unknown() {
        for key in [
            "contract.margin",
            "contract.links",
            "contract.average_linked_price",
            "contract.fixations",
            "contract.cadpro",
            "contract.quality_standard",
            "purchase.number",
            "Partner.Name",
            "partner.name ",
            "",
        ] {
            assert_eq!(VariableKey::parse(key), None, "{key:?}");
        }
    }
}
