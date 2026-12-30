use chrono::FixedOffset;
use fiscal_core::FiscalError;
use fiscal_core::newtypes::{Cents, IbgeCode};
use fiscal_core::types::{
    AdditionalInfo, BillingData, BillingInvoice, CarrierData, Installment, InvoiceModel,
    IssuerData, PaymentData, RecipientData, SchemaVersion, SefazEnvironment,
    TaxRegime as CoreRegime, TechResponsibleData, TransportData, VehicleData,
};
use fiscal_core::xml_builder::InvoiceBuilder;

use shared_kernel::value_objects::Address;

use super::nfe_taxes::{TaxedItem, finish, ibs_cbs_total};
use crate::enterprise::value_objects::vehicle::{NFE_PLATE_LENGTH, VehicleRole, plate_key};

use crate::application::gateways::nfe_gateway::{FreightMode, NfeDocument};
use crate::enterprise::value_objects::destination::Destination;
use crate::enterprise::value_objects::nfe_environment::NfeEnvironment;
use crate::enterprise::value_objects::tax_regime::TaxRegime;
use crate::enterprise::value_objects::technical_supplier::SupplierGroup;

const BRASILIA_OFFSET_SECONDS: i32 = 3 * 3600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    Refused(String),
    Engine(&'static str),
}

pub struct UnsignedNfe {
    xml: String,
    access_key: String,
}

impl UnsignedNfe {
    pub fn xml(&self) -> &str {
        &self.xml
    }

    pub fn access_key(&self) -> &str {
        &self.access_key
    }
}

const NAME_LENGTH: usize = 60;
const ADDRESS_LENGTH: usize = 60;
const PRODUCT_LENGTH: usize = 120;
const UNIT_LENGTH: usize = 6;
const ADDITIONAL_INFO_LENGTH: usize = 5_000;

fn thousands(value: usize) -> String {
    let digits = value.to_string();
    match digits.len() {
        0..=3 => digits,
        length => format!("{}.{}", &digits[..length - 3], &digits[length - 3..]),
    }
}

fn within(label: &str, value: &str, max: usize) -> Result<(), BuildError> {
    if value.chars().count() > max {
        return Err(BuildError::Refused(format!(
            "{label} passa de {} caracteres, o limite da NF-e. Corrija antes de emitir a nota.",
            thousands(max)
        )));
    }
    Ok(())
}

fn address_within(whose: &str, address: &Address) -> Result<(), BuildError> {
    within(&format!("A rua {whose}"), address.street(), ADDRESS_LENGTH)?;
    within(
        &format!("O número do endereço {whose}"),
        address.number(),
        ADDRESS_LENGTH,
    )?;
    within(
        &format!("O complemento do endereço {whose}"),
        address.complement().unwrap_or_default(),
        ADDRESS_LENGTH,
    )?;
    within(
        &format!("O bairro {whose}"),
        address.district(),
        ADDRESS_LENGTH,
    )?;
    within(&format!("A cidade {whose}"), address.city(), ADDRESS_LENGTH)
}

pub fn check_limits(document: &NfeDocument) -> Result<(), BuildError> {
    let emitter = &document.emitter;
    within(
        "A razão social do emitente",
        &emitter.legal_name,
        NAME_LENGTH,
    )?;
    within(
        "O nome fantasia do emitente",
        emitter.trade_name.as_deref().unwrap_or_default(),
        NAME_LENGTH,
    )?;
    address_within("do emitente", &emitter.address)?;
    within("A natureza da operação", &document.nature, NAME_LENGTH)?;
    let party = &document.recipient.party;
    within("O nome do cliente", &party.name, NAME_LENGTH)?;
    address_within("do cliente", &party.address)?;
    for item in &document.items {
        within("O nome do produto", &item.description, PRODUCT_LENGTH)?;
        within("A unidade do produto", &item.unit, UNIT_LENGTH)?;
    }
    if let Some(carrier) = &document.transport.carrier {
        within("O nome da transportadora", &carrier.name, NAME_LENGTH)?;
        if let Some(address) = &carrier.address {
            within(
                "O endereço da transportadora",
                &format!("{}, {}", address.street(), address.number()),
                ADDRESS_LENGTH,
            )?;
            within("A cidade da transportadora", address.city(), ADDRESS_LENGTH)?;
        }
    }
    within(
        "O texto das informações complementares (o da regra fiscal e o seu)",
        document.additional_info.as_deref().unwrap_or_default(),
        ADDITIONAL_INFO_LENGTH,
    )
}

/// The engine's errors hold values of the note, of the certificate and of the supplier: only
/// these fixed texts are logged.
pub fn engine_detail(error: &FiscalError) -> &'static str {
    match error {
        FiscalError::MissingRequiredField { .. } => "a required field is missing",
        FiscalError::InvalidStateCode(_) => "invalid state code",
        FiscalError::UnsupportedIcmsCst(_) => "unsupported ICMS CST",
        FiscalError::UnsupportedIcmsCsosn(_) => "unsupported ICMS CSOSN",
        FiscalError::InvalidTaxData(_) => "invalid tax data",
        FiscalError::InvalidGtin(_) => "invalid GTIN",
        FiscalError::XmlGeneration(_) => "XML generation failed",
        FiscalError::XmlParsing(_) => "XML parsing failed",
        FiscalError::Certificate(_) => "the certificate could not sign the document",
        _ => "the engine refused the document",
    }
}

pub fn engine(reason: &'static str) -> BuildError {
    BuildError::Engine(reason)
}

pub fn environment(environment: NfeEnvironment) -> SefazEnvironment {
    match environment {
        NfeEnvironment::Homologation => SefazEnvironment::Homologation,
        NfeEnvironment::Production => SefazEnvironment::Production,
    }
}

fn regime(regime: TaxRegime) -> Result<CoreRegime, BuildError> {
    let refusal = match regime {
        TaxRegime::Normal => return Ok(CoreRegime::Normal),
        TaxRegime::Simples | TaxRegime::SimplesExcess => {
            "O motor de NF-e ainda não emite pelo Simples Nacional (CRT 1 e 2)."
        }
        TaxRegime::Mei => "O motor de NF-e ainda não emite pelo regime MEI (CRT 4).",
    };
    Err(BuildError::Refused(refusal.to_string()))
}

pub fn quantity_kg(grams: i64) -> f64 {
    grams as f64 / 1000.0
}

const MAX_TRAILERS: usize = 5;

fn technical_group(supplier: &SupplierGroup) -> TechResponsibleData {
    TechResponsibleData::new(
        supplier.cnpj.as_str(),
        supplier.contact.as_str(),
        supplier.email.as_str(),
    )
    .phone(supplier.phone.as_str())
    .csrt(supplier.code.expose(), supplier.code_id.as_str())
}

pub fn build(
    document: &NfeDocument,
    supplier: Option<&SupplierGroup>,
) -> Result<UnsignedNfe, BuildError> {
    check_limits(document)?;
    let emitter = &document.emitter;
    let address = &emitter.address;
    let mut issuer = IssuerData::new(
        emitter.document.as_str(),
        emitter.state_registration.as_str(),
        emitter.legal_name.as_str(),
        regime(emitter.tax_regime)?,
        address.state(),
        IbgeCode(address.city_code().to_string()),
        address.city(),
        address.street(),
        address.number(),
        address.district(),
        address.zip(),
    );
    if let Some(trade_name) = &emitter.trade_name {
        issuer = issuer.trade_name(trade_name.as_str());
    }
    if let Some(complement) = address.complement() {
        issuer = issuer.address_complement(complement);
    }

    let party = &document.recipient.party;
    let mut recipient = RecipientData::new(party.document.as_str(), party.name.as_str())
        .state_code(party.address.state())
        .street(party.address.street())
        .street_number(party.address.number())
        .district(party.address.district())
        .city_code(IbgeCode(party.address.city_code().to_string()))
        .city_name(party.address.city())
        .zip_code(party.address.zip())
        .ind_ie_dest(document.recipient.registration_indicator.to_string());
    if let Some(complement) = party.address.complement() {
        recipient = recipient.complement(complement);
    }
    if let Some(crate::enterprise::value_objects::state_registration::StateRegistration::Numeric(
        digits,
    )) = &party.state_registration
    {
        recipient = recipient.state_tax_id(digits.as_str());
    }

    let mut items = Vec::with_capacity(document.items.len());
    for (index, item) in document.items.iter().enumerate() {
        items.push(TaxedItem::new(
            u32::try_from(index + 1).map_err(|_| engine("too many items"))?,
            item,
            quantity_kg(item.quantity_grams),
        )?);
    }

    let mut transport = TransportData::new(match document.transport.mode {
        FreightMode::ByIssuer => "0",
        FreightMode::ByRecipient => "1",
        FreightMode::NoFreight => "9",
    });
    if let Some(carrier) = &document.transport.carrier {
        let mut data = CarrierData::new()
            .tax_id(carrier.document.as_str())
            .name(carrier.name.as_str());
        if let Some(
            crate::enterprise::value_objects::state_registration::StateRegistration::Numeric(
                digits,
            ),
        ) = &carrier.state_registration
        {
            data = data.state_tax_id(digits.as_str());
        }
        if let Some(address) = &carrier.address {
            data = data
                .address(format!("{}, {}", address.street(), address.number()))
                .municipality(address.city())
                .state_code(address.state());
        }
        transport = transport.carrier(data);
    }
    let mut trailers = Vec::new();
    for vehicle in &document.transport.vehicles {
        let Some(uf) = &vehicle.uf else {
            continue;
        };
        let plate = plate_key(&vehicle.plate);
        if plate.len() != NFE_PLATE_LENGTH {
            return Err(engine("a plate is not in the NF-e format"));
        }
        let data = VehicleData::new(plate, uf.as_str());
        match vehicle.role {
            VehicleRole::Tractor => transport = transport.vehicle(data),
            VehicleRole::Trailer => trailers.push(data),
        }
    }
    if trailers.len() > MAX_TRAILERS {
        return Err(engine("the note takes at most five trailers"));
    }
    if !trailers.is_empty() {
        transport = transport.trailers(trailers);
    }

    let mut builder =
        InvoiceBuilder::new(issuer, environment(document.environment), InvoiceModel::Nfe)
            .series(u32::try_from(document.series).map_err(|_| engine("the series does not fit"))?)
            .invoice_number(
                u32::try_from(document.number).map_err(|_| engine("the number does not fit"))?,
            )
            .issued_at(
                document.issued_at.with_timezone(
                    &FixedOffset::west_opt(BRASILIA_OFFSET_SECONDS)
                        .ok_or_else(|| engine("the Brasília offset is invalid"))?,
                ),
            )
            .operation_nature(document.nature.as_str())
            .operation_type(1)
            .destination_indicator(match document.destination {
                Destination::InState => "1",
                Destination::OutOfState => "2",
            })
            .consumer_type(if document.recipient.registration_indicator == 9 {
                "1"
            } else {
                "0"
            })
            .recipient(recipient)
            .items(items.iter().map(TaxedItem::data).collect())
            .transport(transport)
            .payments(vec![PaymentData::new(
                document.payment_means.as_str(),
                Cents(document.payment_means.paid(document.total)),
            )]);
    if items.iter().any(TaxedItem::has_ibs_cbs) {
        builder = builder.schema_version(SchemaVersion::PL010);
    }
    if let Some(total) = ibs_cbs_total(&items) {
        builder = builder.ibs_cbs_tot(total).v_nf_tot_override(Cents(0));
    }
    if !document.installments.is_empty() {
        builder = builder.billing(
            BillingData::new()
                .invoice(BillingInvoice::new(
                    document.number.to_string(),
                    Cents(document.total),
                    Cents(document.total),
                ))
                .installments(
                    document
                        .installments
                        .iter()
                        .map(|installment| {
                            Installment::new(
                                installment.number.as_str(),
                                installment.due_on.format("%Y-%m-%d").to_string(),
                                Cents(installment.amount),
                            )
                        })
                        .collect(),
                ),
        );
    }
    if let Some(info) = &document.additional_info {
        builder = builder.additional_info(AdditionalInfo::new().taxpayer_note(info.as_str()));
    }
    if let Some(supplier) = supplier {
        builder = builder.tech_responsible(technical_group(supplier));
    }
    let built = builder
        .build()
        .map_err(|error| engine(engine_detail(&error)))?;
    Ok(UnsignedNfe {
        xml: finish(built.xml(), &items)?,
        access_key: built.access_key().to_string(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use chrono::{TimeZone, Utc};
    use serde_json::json;
    use shared_kernel::value_objects::Document;

    use super::*;
    use crate::application::gateways::nfe_gateway::{
        NfeCarrier, NfeEmitter, NfeInstallment, NfeItem, NfeParty, NfeRecipient, NfeTransport,
        NfeVehicle,
    };
    use crate::application::usecases::fixtures::{address, date, taxes};
    use crate::enterprise::value_objects::payment_means::PaymentMeans;
    use crate::enterprise::value_objects::state_registration::StateRegistration;
    use crate::enterprise::value_objects::technical_supplier::tests::configured;
    use crate::enterprise::value_objects::vehicle::VehicleUf;

    fn build(document: &NfeDocument) -> Result<UnsignedNfe, BuildError> {
        super::build(document, None)
    }

    pub fn document() -> NfeDocument {
        NfeDocument {
            environment: NfeEnvironment::Homologation,
            series: 1,
            number: 42,
            issued_at: Utc.with_ymd_and_hms(2026, 10, 15, 13, 30, 0).unwrap(),
            nature: "Venda de produção do estabelecimento".to_string(),
            destination: Destination::InState,
            emitter: NfeEmitter {
                document: Document::new("11222333000181").unwrap(),
                legal_name: "Cerealista Boa Safra Ltda".to_string(),
                trade_name: Some("Boa Safra".to_string()),
                state_registration: "9012345678".to_string(),
                tax_regime: TaxRegime::Normal,
                address: address("PR"),
            },
            recipient: NfeRecipient {
                party: NfeParty {
                    document: Document::new("52998224725").unwrap(),
                    name: "NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL".to_string(),
                    state_registration: Some(StateRegistration::Numeric("9087654321".to_string())),
                    address: address("PR"),
                },
                registration_indicator: 1,
            },
            items: vec![NfeItem {
                product_code: "milho".to_string(),
                description: "Milho em grão".to_string(),
                ncm: "10059010".to_string(),
                unit: "KG".to_string(),
                cfop: "5101".to_string(),
                quantity_grams: 30_000_000,
                unit_price: 200,
                unit_price_decimal: "2.0000000000".to_string(),
                value: 6_000_000,
                taxes: taxes(),
            }],
            transport: NfeTransport {
                mode: FreightMode::ByRecipient,
                carrier: Some(NfeCarrier {
                    document: Document::new("45723174000110").unwrap(),
                    name: "Transportes Rápidos".to_string(),
                    state_registration: None,
                    address: Some(address("PR")),
                }),
                vehicles: Vec::new(),
            },
            payment_means: PaymentMeans::BankSlip,
            installments: vec![NfeInstallment {
                number: "001".to_string(),
                due_on: date("2026-11-15"),
                amount: 6_000_000,
            }],
            total: 6_000_000,
            additional_info: Some("Texto legal Pedido 123".to_string()),
        }
    }

    #[test]
    fn builds_an_nfe_with_the_issuer_recipient_items_transport_and_installments() {
        let built = build(&document()).unwrap();
        let xml = built.xml();

        assert_eq!(built.access_key().len(), 44);
        assert!(built.access_key().starts_with("41"));
        for expected in [
            "<mod>55</mod>",
            "<serie>1</serie>",
            "<nNF>42</nNF>",
            "<tpAmb>2</tpAmb>",
            "<idDest>1</idDest>",
            "<indFinal>0</indFinal>",
            "<natOp>Venda de produção do estabelecimento</natOp>",
            "<CNPJ>11222333000181</CNPJ>",
            "<CPF>52998224725</CPF>",
            "<indIEDest>1</indIEDest>",
            "<NCM>10059010</NCM>",
            "<CFOP>5101</CFOP>",
            "<uCom>KG</uCom>",
            "<qCom>30000.0000</qCom>",
            "<vUnCom>2.0000000000</vUnCom>",
            "<vProd>60000.00</vProd>",
            "<ICMS><ICMS40><orig>0</orig><CST>41</CST></ICMS40></ICMS>",
            "<tPag>15</tPag><vPag>60000.00</vPag>",
            "<modFrete>1</modFrete>",
            "<nDup>001</nDup>",
            "<dVenc>2026-11-15</dVenc>",
            "<infCpl>Texto legal Pedido 123</infCpl>",
            "<CRT>3</CRT>",
        ] {
            assert!(xml.contains(expected), "{expected} in {xml}");
        }
    }

    #[test]
    fn series_zero_and_the_last_number_go_into_the_note_and_its_access_key() {
        let mut document = document();
        document.series = 0;
        document.number = 999_999_999;

        let built = build(&document).unwrap();

        assert!(built.xml().contains("<serie>0</serie>"), "{}", built.xml());
        assert!(
            built.xml().contains("<nNF>999999999</nNF>"),
            "{}",
            built.xml()
        );
        let key = built.access_key();
        assert_eq!(&key[20..22], "55");
        assert_eq!(&key[22..25], "000");
        assert_eq!(&key[25..34], "999999999");
    }

    #[test]
    fn a_non_taxpayer_recipient_is_a_final_consumer_and_out_of_state_is_marked() {
        let mut document = document();
        document.recipient.registration_indicator = 9;
        document.recipient.party.state_registration = None;
        document.destination = Destination::OutOfState;

        let xml = build(&document).unwrap().xml().to_string();

        assert!(xml.contains("<indFinal>1</indFinal>"));
        assert!(xml.contains("<indIEDest>9</indIEDest>"));
        assert!(xml.contains("<idDest>2</idDest>"));
    }

    #[test]
    fn names_with_markup_characters_stay_text_and_the_note_stays_well_formed() {
        let mut document = document();
        document.environment = NfeEnvironment::Production;
        document.recipient.party.name = "Silva & Filhos <Cereais> \"Boa\" 'Safra'".to_string();
        document.emitter.legal_name = "Boa Safra & Cia".to_string();
        document.items[0].description = "Milho <b>em</b> grão & soja".to_string();
        document.additional_info =
            Some("</infCpl><infAdFisco>injetado</infAdFisco><infCpl>".to_string());
        document.transport.carrier.as_mut().unwrap().name = "Rápidos & </xNome>Cia".to_string();

        let xml = build(&document).unwrap().xml().to_string();

        let parsed = roxmltree::Document::parse(&xml).unwrap();
        let text_of = |tag: &str| {
            parsed
                .descendants()
                .find(|node| node.has_tag_name(tag))
                .and_then(|node| node.text())
                .map(str::to_string)
        };
        assert_eq!(
            text_of("infCpl").as_deref(),
            Some("</infCpl><infAdFisco>injetado</infAdFisco><infCpl>")
        );
        assert!(
            !parsed
                .descendants()
                .any(|node| node.has_tag_name("infAdFisco"))
        );
        assert!(!parsed.descendants().any(|node| node.has_tag_name("b")));
        let names: Vec<String> = parsed
            .descendants()
            .filter(|node| node.has_tag_name("xNome"))
            .filter_map(|node| node.text().map(str::to_string))
            .collect();
        assert!(names.contains(&"Silva & Filhos <Cereais> \"Boa\" 'Safra'".to_string()));
        assert!(names.contains(&"Rápidos & </xNome>Cia".to_string()));
    }

    #[test]
    fn an_exempt_recipient_is_indicated_as_two_and_carries_no_registration() {
        let mut document = document();
        document.recipient.registration_indicator = 2;
        document.recipient.party.state_registration =
            Some(crate::enterprise::value_objects::state_registration::StateRegistration::Exempt);

        let xml = build(&document).unwrap().xml().to_string();

        assert!(xml.contains("<indIEDest>2</indIEDest>"));
        let parsed = roxmltree::Document::parse(&xml).unwrap();
        let recipient = parsed
            .descendants()
            .find(|node| node.has_tag_name("dest"))
            .unwrap();
        assert!(!recipient.children().any(|node| node.has_tag_name("IE")));
    }

    #[test]
    fn the_production_environment_marks_tp_amb_one() {
        let mut document = document();
        document.environment = NfeEnvironment::Production;

        let xml = build(&document).unwrap().xml().to_string();

        assert!(xml.contains("<tpAmb>1</tpAmb>"));
    }

    #[test]
    fn only_the_normal_regime_is_built() {
        for (regime, expected) in [
            (TaxRegime::Simples, "Simples Nacional"),
            (TaxRegime::SimplesExcess, "Simples Nacional"),
            (TaxRegime::Mei, "MEI"),
        ] {
            let mut document = document();
            document.emitter.tax_regime = regime;

            let message = refusal(&document);

            assert!(message.contains(expected), "{message}");
        }
    }

    pub fn sixty_five_thousand() -> NfeDocument {
        let mut document = document();
        document.items[0].unit_price = 217;
        document.items[0].unit_price_decimal = "2.1666666667".to_string();
        document.items[0].value = 6_500_000;
        document.installments[0].amount = 6_500_000;
        document.total = 6_500_000;
        document
    }

    pub fn taxed() -> serde_json::Value {
        json!({
            "icms": { "cst": "51", "origin": "0", "base_mode": "3", "rate": "12", "deferral": "50" },
            "pis": { "cst": "01", "rate": "1.65" },
            "cofins": { "cst": "01", "rate": "7.6" },
            "ibs_cbs": {
                "cst": "000", "class_code": "000001",
                "ibs_state_rate": "0.1", "ibs_municipal_rate": "0", "cbs_rate": "0.9"
            },
            "benefit_code": "PR830001"
        })
    }

    fn assert_contains(xml: &str, expected: &[&str]) {
        for expected in expected {
            assert!(xml.contains(expected), "{expected} in {xml}");
        }
    }

    #[test]
    fn the_price_of_a_saca_goes_per_kilogram_with_ten_decimals_and_the_total_stays_exact() {
        let xml = build(&sixty_five_thousand()).unwrap().xml().to_string();

        assert_contains(
            &xml,
            &[
                "<qCom>30000.0000</qCom>",
                "<vUnCom>2.1666666667</vUnCom>",
                "<vUnTrib>2.1666666667</vUnTrib>",
                "<vProd>65000.00</vProd>",
                "<vNF>65000.00</vNF>",
            ],
        );
        assert!(!xml.contains("2.1700000000"), "{xml}");
    }

    #[test]
    fn the_taxes_of_the_rule_go_on_the_item_and_on_the_totals() {
        let mut document = sixty_five_thousand();
        document.items[0].taxes = taxed();

        let xml = build(&document).unwrap().xml().to_string();

        assert_contains(
            &xml,
            &[
                "<cBenef>PR830001</cBenef>",
                "<ICMS51><orig>0</orig><CST>51</CST><modBC>3</modBC><vBC>65000.00</vBC><pICMS>12.0000</pICMS><vICMSOp>7800.00</vICMSOp><pDif>50.0000</pDif><vICMSDif>3900.00</vICMSDif><vICMS>3900.00</vICMS></ICMS51>",
                "<CST>01</CST><vBC>65000.00</vBC><pPIS>1.6500</pPIS><vPIS>1072.50</vPIS>",
                "<CST>01</CST><vBC>65000.00</vBC><pCOFINS>7.6000</pCOFINS><vCOFINS>4940.00</vCOFINS>",
                "<CST>000</CST><cClassTrib>000001</cClassTrib>",
                "<vBC>55087.50</vBC>",
                "<pIBSUF>0.1000</pIBSUF><vIBSUF>55.09</vIBSUF>",
                "<pIBSMun>0.0000</pIBSMun><vIBSMun>0.00</vIBSMun>",
                "<pCBS>0.9000</pCBS><vCBS>495.79</vCBS>",
                "<ICMSTot><vBC>65000.00</vBC><vICMS>3900.00</vICMS>",
                "<vPIS>1072.50</vPIS>",
                "<vCOFINS>4940.00</vCOFINS>",
                "<vBCIBSCBS>55087.50</vBCIBSCBS>",
                "<vIBS>55.09</vIBS>",
                "<vNF>65000.00</vNF>",
            ],
        );
        assert!(!xml.contains("<vNFTot>"), "{xml}");
    }

    #[test]
    fn each_item_keeps_its_own_price_and_icms_and_the_totals_add_them() {
        let mut document = sixty_five_thousand();
        let mut second = document.items[0].clone();
        second.unit_price_decimal = "2.0000000000".to_string();
        second.value = 6_000_000;
        second.taxes["icms"] =
            json!({ "cst": "00", "origin": "0", "base_mode": "3", "rate": "12" });
        document.items[0].taxes["icms"] = json!({ "cst": "20", "origin": "0", "base_mode": "3", "base_reduction": "50", "rate": "12" });
        document.items.push(second);
        document.total = 12_500_000;

        let xml = build(&document).unwrap().xml().to_string();

        let parsed = roxmltree::Document::parse(&xml).unwrap();
        let texts = |name: &str| -> Vec<&str> {
            parsed
                .descendants()
                .filter(|node| node.tag_name().name() == name)
                .filter_map(|node| node.text())
                .collect()
        };
        assert_eq!(texts("vUnCom"), ["2.1666666667", "2.0000000000"]);
        assert_eq!(texts("vBC"), ["32500.00", "60000.00", "92500.00"]);
        assert_eq!(texts("vICMS"), ["3900.00", "7200.00", "11100.00"]);
    }

    #[test]
    fn without_the_ibs_and_cbs_fields_the_note_has_no_ibs_cbs_group() {
        let xml = build(&document()).unwrap().xml().to_string();

        assert!(!xml.contains("IBSCBS"), "{xml}");
    }

    #[test]
    fn a_note_without_payment_pays_zero() {
        let mut document = document();
        document.payment_means = PaymentMeans::NoPayment;

        let xml = build(&document).unwrap().xml().to_string();

        assert_contains(&xml, &["<tPag>90</tPag><vPag>0.00</vPag>"]);
    }

    #[test]
    fn an_exemption_reason_is_refused_and_incomplete_taxes_are_never_built() {
        let mut exempt = document();
        exempt.items[0].taxes["icms"]["exemption_reason"] = json!("9");
        let mut empty = document();
        empty.items[0].taxes = json!({});

        assert!(refusal(&exempt).starts_with("O sistema ainda não calcula o valor do ICMS"));
        assert!(matches!(build(&empty), Err(BuildError::Engine(_))));
    }

    fn refusal(document: &NfeDocument) -> String {
        match build(document).err() {
            Some(BuildError::Refused(message)) => message,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn texts_at_the_nfe_limits_are_built() {
        let mut document = document();
        document.recipient.party.name = "N".repeat(60);
        document.items[0].description = "Ç".repeat(120);
        document.additional_info = Some("a".repeat(5_000));

        assert!(build(&document).is_ok());
    }

    #[test]
    fn texts_over_the_nfe_limits_are_refused_saying_what_to_fix() {
        let mut long_name = document();
        long_name.recipient.party.name = "N".repeat(61);
        let mut long_product = document();
        long_product.items[0].description = "Ç".repeat(121);
        let mut long_info = document();
        long_info.additional_info = Some("a".repeat(5_001));
        let mut long_carrier = document();
        long_carrier.transport.carrier.as_mut().unwrap().name = "T".repeat(61);

        assert_eq!(
            refusal(&long_name),
            "O nome do cliente passa de 60 caracteres, o limite da NF-e. Corrija antes de emitir a nota."
        );
        assert!(refusal(&long_product).starts_with("O nome do produto passa de 120 caracteres"));
        assert!(refusal(&long_info).contains("passa de 5.000 caracteres"));
        assert!(refusal(&long_carrier).starts_with("O nome da transportadora"));
    }

    #[test]
    fn an_address_over_the_nfe_limit_is_refused_and_never_cut() {
        let mut document = document();
        let long = shared_kernel::value_objects::AddressFields {
            street: "R".repeat(61),
            number: "1".to_string(),
            complement: None,
            district: "Centro".to_string(),
            city: "Curitiba".to_string(),
            city_code: "4106902".to_string(),
            state: "PR".to_string(),
            zip: "80010000".to_string(),
        };
        document.recipient.party.address = Address::new(long).unwrap();

        assert!(refusal(&document).starts_with("A rua do cliente passa de 60 caracteres"));
    }

    fn vehicle(role: VehicleRole, plate: &str, uf: Option<&str>) -> NfeVehicle {
        NfeVehicle {
            role,
            plate: plate.to_string(),
            uf: uf.map(|uf| VehicleUf::new(plate, uf).unwrap()),
        }
    }

    fn text_of(xml: &str, parent: &str) -> Vec<(String, String)> {
        let parsed = roxmltree::Document::parse(xml).unwrap();
        parsed
            .descendants()
            .filter(|node| node.has_tag_name(parent))
            .map(|node| {
                let field = |name: &str| {
                    node.children()
                        .find(|child| child.has_tag_name(name))
                        .and_then(|child| child.text())
                        .unwrap_or_default()
                        .to_string()
                };
                (field("placa"), field("UF"))
            })
            .collect()
    }

    #[test]
    fn the_tractor_and_the_trailers_go_in_their_groups_with_their_uf_and_plates_in_nfe_format() {
        let mut document = document();
        document.transport.vehicles = vec![
            vehicle(VehicleRole::Tractor, "abc-1d23", Some("SP")),
            vehicle(VehicleRole::Trailer, "XYZ 9876", Some("PR")),
            vehicle(VehicleRole::Trailer, "DEF4G56", Some("MS")),
        ];

        let xml = build(&document).unwrap().xml().to_string();

        assert_eq!(
            text_of(&xml, "veicTransp"),
            [("ABC1D23".to_string(), "SP".to_string())]
        );
        assert_eq!(
            text_of(&xml, "reboque"),
            [
                ("XYZ9876".to_string(), "PR".to_string()),
                ("DEF4G56".to_string(), "MS".to_string())
            ]
        );
    }

    #[test]
    fn a_note_without_vehicles_has_no_vehicle_groups() {
        let xml = build(&document()).unwrap().xml().to_string();

        assert!(!xml.contains("<veicTransp>"));
        assert!(!xml.contains("<reboque>"));
    }

    #[test]
    fn a_plate_that_is_not_seven_characters_or_a_sixth_trailer_is_not_built() {
        let mut short = document();
        short.transport.vehicles = vec![vehicle(VehicleRole::Tractor, "AB-123", Some("SP"))];
        let mut many = document();
        many.transport.vehicles = (0..6)
            .map(|index| vehicle(VehicleRole::Trailer, &format!("ABC1D2{index}"), Some("SP")))
            .collect();

        for document in [short, many] {
            assert!(matches!(build(&document), Err(BuildError::Engine(_))));
        }
    }

    fn built_with(document: &NfeDocument, supplier: Option<&SupplierGroup>) -> (String, String) {
        let built = super::build(document, supplier).unwrap();
        (built.xml().to_string(), built.access_key().to_string())
    }

    fn without_random_parts((xml, key): (String, String)) -> String {
        xml.replace(&key, "KEY")
            .replace(&format!("<cNF>{}</cNF>", &key[35..43]), "<cNF/>")
            .replace(&format!("<cDV>{}</cDV>", &key[43..]), "<cDV/>")
    }

    fn supplier_of(document: &NfeDocument) -> Option<SupplierGroup> {
        configured()
            .group_for(document.emitter.address.state(), document.environment)
            .unwrap()
    }

    pub fn code_hash(code: &str, access_key: &str) -> String {
        use sha1::{Digest, Sha1};
        use x509_cert::der::pem::{LineEnding, encode_string};

        let digest = Sha1::digest(format!("{code}{access_key}").as_bytes());
        let armored = encode_string("SHA", LineEnding::LF, &digest).unwrap();
        armored.lines().nth(1).unwrap().to_string()
    }

    #[test]
    fn the_code_hash_is_the_one_of_the_example_of_nt_2018_005() {
        let key = "41180678393592000146558900000006041028190697";
        let code = "G8063VRTNDMO886SFNK5LDUDEI24XJ22YIPO";
        let group = fiscal_core::xml_builder::optional::build_tech_responsible_with_key(
            &TechResponsibleData::new(
                "99999999999999",
                "Nome do Contato",
                "email@empresaficticia.com.br",
            )
            .phone("41999999999")
            .csrt(code, "01"),
            key,
        );

        assert_eq!(
            group,
            "<infRespTec><CNPJ>99999999999999</CNPJ><xContato>Nome do Contato</xContato><email>email@empresaficticia.com.br</email><fone>41999999999</fone><idCSRT>01</idCSRT><hashCSRT>aWv6LeEM4X6u4+qBI2OYZ8grigw=</hashCSRT></infRespTec>"
        );
        assert_eq!(code_hash(code, key), "aWv6LeEM4X6u4+qBI2OYZ8grigw=");
    }

    #[test]
    fn a_note_of_parana_gains_only_the_group_with_the_hash_of_its_own_key() {
        let document = document();
        let supplier = supplier_of(&document).unwrap();

        let (xml, key) = built_with(&document, Some(&supplier));

        let group = format!(
            "<infRespTec><CNPJ>11222333000181</CNPJ><xContato>Contato Inventado</xContato><email>contato@example.com</email><fone>41999999999</fone><idCSRT>01</idCSRT><hashCSRT>{}</hashCSRT></infRespTec>",
            code_hash(supplier.code.expose(), &key)
        );
        assert!(xml.contains(&format!("{group}</infNFe>")), "{xml}");
        assert!(!xml.contains(supplier.code.expose()));
        assert_eq!(
            without_random_parts((xml.replace(&group, ""), key)),
            without_random_parts(built_with(&document, None))
        );
    }

    #[test]
    fn a_note_of_sao_paulo_is_the_same_with_the_supplier_configured() {
        let mut document = document();
        document.emitter.address = address("SP");
        let supplier = supplier_of(&document);

        let (xml, key) = built_with(&document, supplier.as_ref());

        assert!(key.starts_with("35"));
        assert!(!xml.contains("infRespTec"));
        let parsed = roxmltree::Document::parse(&xml).unwrap();
        let groups: Vec<&str> = parsed
            .descendants()
            .find(|node| node.has_tag_name("infNFe"))
            .unwrap()
            .children()
            .map(|node| node.tag_name().name())
            .collect();
        assert_eq!(
            groups,
            [
                "ide", "emit", "dest", "det", "total", "transp", "cobr", "pag", "infAdic"
            ]
        );
        assert_eq!(
            without_random_parts((xml, key)),
            without_random_parts(built_with(&document, None))
        );
    }

    #[test]
    fn the_engines_errors_are_described_without_their_values() {
        let detail = engine_detail(&FiscalError::InvalidTaxData(
            "CPF 52998224725 inválido".to_string(),
        ));

        assert_eq!(detail, "invalid tax data");
        assert_eq!(
            engine_detail(&FiscalError::MissingRequiredField {
                field: "xNome".to_string()
            }),
            "a required field is missing"
        );
    }

    #[test]
    fn a_quantity_in_grams_is_kilograms_on_the_note() {
        assert_eq!(quantity_kg(30_000_000), 30_000.0);
        assert_eq!(quantity_kg(1), 0.001);
    }
}
