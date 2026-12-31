use fiscal_core::newtypes::{Cents, Rate, Rate4};
use fiscal_core::tax_ibs_cbs::{
    GCbsData, GIbsCbsData, GIbsMunData, GIbsUfData, IbsCbsData, IbsCbsTotData,
};
use fiscal_core::types::InvoiceItemData;

use super::nfe_xml::{BuildError, engine};
use crate::application::gateways::nfe_gateway::NfeItem;
use crate::enterprise::value_objects::rule_taxes::{
    ContributionTax, IbsCbsRates, IcmsTax, Percent, RuleTaxes,
};

const EXEMPTION_VALUE_MISSING: &str = "O sistema ainda não calcula o valor do ICMS desonerado. Tire o motivo da desoneração da regra fiscal para emitir a nota.";

/// The CST the engine is given for every item: it has no reduced base and no deferral, so
/// [`finish`] writes the item's own ICMS group over this one.
const PLACEHOLDER_ICMS_CST: &str = "41";

#[derive(Debug, PartialEq, Eq)]
struct Icms {
    group: String,
    base: i64,
    value: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct IbsCbs {
    base: i64,
    state: i64,
    municipal: i64,
    cbs: i64,
}

pub struct TaxedItem {
    data: InvoiceItemData,
    unit_price: String,
    icms: Icms,
    has_ibs_cbs: bool,
    ibs_cbs: Option<IbsCbs>,
}

fn reais(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

fn tag(name: &str, text: &str) -> String {
    format!("<{name}>{text}</{name}>")
}

fn icms(tax: &IcmsTax, item_value: i64) -> Icms {
    let opening = tag("orig", &tax.origin) + &tag("CST", &tax.cst);
    let element = match tax.cst.as_str() {
        "40" | "41" | "50" => "ICMS40".to_string(),
        cst => format!("ICMS{cst}"),
    };
    let Some(taxed) = &tax.base else {
        return Icms {
            group: tag(&element, &opening),
            base: 0,
            value: 0,
        };
    };
    let base = item_value - taxed.reduction.map_or(0, |cut| cut.of(item_value));
    let operation = taxed.rate.of(base);
    let deferred = taxed.deferral.map(|share| (share, share.of(operation)));
    let value = operation - deferred.map_or(0, |(_, amount)| amount);

    let reduction = taxed
        .reduction
        .map(|cut| tag("pRedBC", &cut.text()))
        .unwrap_or_default();
    let base_text = tag("vBC", &reais(base));
    let base_fields = if tax.cst == "90" {
        base_text + &reduction
    } else {
        reduction + &base_text
    };
    let deferral = deferred
        .map(|(share, amount)| {
            tag("vICMSOp", &reais(operation))
                + &tag("pDif", &share.text())
                + &tag("vICMSDif", &reais(amount))
        })
        .unwrap_or_default();
    let fields = [
        opening,
        tag("modBC", &taxed.mode),
        base_fields,
        tag("pICMS", &taxed.rate.text()),
        deferral,
        tag("vICMS", &reais(value)),
    ]
    .concat();
    Icms {
        group: tag(&element, &fields),
        base,
        value,
    }
}

fn contribution(tax: &ContributionTax, item_value: i64) -> Option<(Percent, i64)> {
    tax.rate.map(|rate| (rate, rate.of(item_value)))
}

fn ibs_cbs(rates: &IbsCbsRates, base: i64) -> IbsCbs {
    IbsCbs {
        base,
        state: rates.ibs_state.of(base),
        municipal: rates.ibs_municipal.of(base),
        cbs: rates.cbs.of(base),
    }
}

fn ibs_cbs_group(rates: &IbsCbsRates, amounts: IbsCbs) -> GIbsCbsData {
    GIbsCbsData::new(
        reais(amounts.base),
        GIbsUfData::new(rates.ibs_state.text(), reais(amounts.state)),
        GIbsMunData::new(rates.ibs_municipal.text(), reais(amounts.municipal)),
        GCbsData::new(rates.cbs.text(), reais(amounts.cbs)),
    )
    .v_ibs(reais(amounts.state + amounts.municipal))
}

impl TaxedItem {
    pub fn new(number: u32, item: &NfeItem, quantity_kg: f64) -> Result<Self, BuildError> {
        let taxes = RuleTaxes::read(&item.taxes)
            .map_err(|_| engine("the taxes of the rule are not complete"))?;
        if taxes.icms.exemption_reason.is_some() {
            return Err(BuildError::Refused(EXEMPTION_VALUE_MISSING.to_string()));
        }
        let icms = icms(&taxes.icms, item.value);
        let mut data = InvoiceItemData::new(
            number,
            item.product_code.as_str(),
            item.description.as_str(),
            item.ncm.as_str(),
            item.cfop.as_str(),
            item.unit.as_str(),
            quantity_kg,
            Cents(item.unit_price),
            Cents(item.value),
            PLACEHOLDER_ICMS_CST,
            Rate(0),
            Cents(0),
            taxes.pis.cst.as_str(),
            taxes.cofins.cst.as_str(),
        );
        if let Some(code) = &taxes.benefit_code {
            data = data.c_benef(code.as_str());
        }
        let pis = contribution(&taxes.pis, item.value);
        if let Some((rate, amount)) = pis {
            data = data
                .pis_v_bc(Cents(item.value))
                .pis_p_pis(Rate4(rate.ten_thousandths()))
                .pis_v_pis(Cents(amount));
        }
        let cofins = contribution(&taxes.cofins, item.value);
        if let Some((rate, amount)) = cofins {
            data = data
                .cofins_v_bc(Cents(item.value))
                .cofins_p_cofins(Rate4(rate.ten_thousandths()))
                .cofins_v_cofins(Cents(amount));
        }
        let mut amounts = None;
        if let Some(tax) = &taxes.ibs_cbs {
            let mut group = IbsCbsData::new(tax.cst.as_str(), tax.class_code.as_str());
            if let Some(rates) = &tax.rates {
                let contributions: i64 = [pis, cofins]
                    .into_iter()
                    .flatten()
                    .map(|(_, amount)| amount)
                    .sum();
                let base = (item.value - icms.value - contributions).max(0);
                let calculated = ibs_cbs(rates, base);
                group = group.g_ibs_cbs(ibs_cbs_group(rates, calculated));
                amounts = Some(calculated);
            }
            data = data.ibs_cbs(group);
        }
        Ok(Self {
            data,
            unit_price: item.unit_price_decimal.clone(),
            icms,
            has_ibs_cbs: taxes.ibs_cbs.is_some(),
            ibs_cbs: amounts,
        })
    }

    pub fn data(&self) -> InvoiceItemData {
        self.data.clone()
    }

    pub fn has_ibs_cbs(&self) -> bool {
        self.has_ibs_cbs
    }
}

pub fn ibs_cbs_total(items: &[TaxedItem]) -> Option<IbsCbsTotData> {
    let total = items
        .iter()
        .filter_map(|item| item.ibs_cbs)
        .reduce(|sum, item| IbsCbs {
            base: sum.base + item.base,
            state: sum.state + item.state,
            municipal: sum.municipal + item.municipal,
            cbs: sum.cbs + item.cbs,
        })?;
    let mut data = IbsCbsTotData::new(reais(total.base));
    data.g_ibs_uf_v_ibs_uf = Some(reais(total.state));
    data.g_ibs_mun_v_ibs_mun = Some(reais(total.municipal));
    data.g_ibs_v_ibs = Some(reais(total.state + total.municipal));
    data.g_cbs_v_cbs = Some(reais(total.cbs));
    Some(data)
}

struct Rewriter<'a> {
    rest: &'a str,
    done: String,
}

impl Rewriter<'_> {
    fn pass(&mut self, opening: &str) -> Option<()> {
        let (passed, rest) = self.rest.split_at(self.rest.find(opening)? + opening.len());
        self.done.push_str(passed);
        self.rest = rest;
        Some(())
    }

    fn replace(&mut self, name: &str, content: &str) -> Option<()> {
        self.pass(&format!("<{name}>"))?;
        self.done.push_str(content);
        self.rest = &self.rest[self.rest.find(&format!("</{name}>"))?..];
        Some(())
    }
}

/// Writes over the engine's XML what the engine can't: the unit price beyond the cent, each
/// item's ICMS group, and the ICMS totals. The access key doesn't depend on any of them.
pub fn finish(xml: &str, items: &[TaxedItem]) -> Result<String, BuildError> {
    let mut rewriter = Rewriter {
        rest: xml,
        done: String::with_capacity(xml.len() + items.len() * 256),
    };
    write_values(&mut rewriter, items)
        .ok_or_else(|| engine("the built XML does not have the fields to write"))?;
    Ok(rewriter.done + rewriter.rest)
}

fn write_values(rewriter: &mut Rewriter<'_>, items: &[TaxedItem]) -> Option<()> {
    for item in items {
        rewriter.replace("vUnCom", &item.unit_price)?;
        rewriter.replace("vUnTrib", &item.unit_price)?;
        rewriter.replace("ICMS", &item.icms.group)?;
    }
    rewriter.pass("<ICMSTot>")?;
    let base: i64 = items.iter().map(|item| item.icms.base).sum();
    let value: i64 = items.iter().map(|item| item.icms.value).sum();
    rewriter.replace("vBC", &reais(base))?;
    rewriter.replace("vICMS", &reais(value))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const VALUE: i64 = 6_500_000;

    fn icms_of(value: Value) -> Icms {
        let taxes = json!({ "icms": value, "pis": { "cst": "07" }, "cofins": { "cst": "07" } });
        icms(&RuleTaxes::read(&taxes).unwrap().icms, VALUE)
    }

    #[test]
    fn each_icms_cst_has_its_group_base_and_value() {
        for (tax, group, base, value) in [
            (
                json!({ "cst": "00", "origin": "0", "base_mode": "3", "rate": "12" }),
                "<ICMS00><orig>0</orig><CST>00</CST><modBC>3</modBC><vBC>65000.00</vBC><pICMS>12.0000</pICMS><vICMS>7800.00</vICMS></ICMS00>",
                6_500_000,
                780_000,
            ),
            (
                json!({ "cst": "20", "origin": "0", "base_mode": "3", "base_reduction": "33.3333", "rate": "18" }),
                "<ICMS20><orig>0</orig><CST>20</CST><modBC>3</modBC><pRedBC>33.3333</pRedBC><vBC>43333.35</vBC><pICMS>18.0000</pICMS><vICMS>7800.00</vICMS></ICMS20>",
                4_333_335,
                780_000,
            ),
            (
                json!({ "cst": "40", "origin": "1" }),
                "<ICMS40><orig>1</orig><CST>40</CST></ICMS40>",
                0,
                0,
            ),
            (
                json!({ "cst": "50", "origin": "0" }),
                "<ICMS40><orig>0</orig><CST>50</CST></ICMS40>",
                0,
                0,
            ),
            (
                json!({ "cst": "51", "origin": "0" }),
                "<ICMS51><orig>0</orig><CST>51</CST></ICMS51>",
                0,
                0,
            ),
            (
                json!({ "cst": "51", "origin": "0", "base_mode": "3", "rate": "12", "deferral": "33.33" }),
                "<ICMS51><orig>0</orig><CST>51</CST><modBC>3</modBC><vBC>65000.00</vBC><pICMS>12.0000</pICMS><vICMSOp>7800.00</vICMSOp><pDif>33.3300</pDif><vICMSDif>2599.74</vICMSDif><vICMS>5200.26</vICMS></ICMS51>",
                6_500_000,
                520_026,
            ),
            (
                json!({ "cst": "90", "origin": "0", "base_mode": "3", "base_reduction": "10", "rate": "12" }),
                "<ICMS90><orig>0</orig><CST>90</CST><modBC>3</modBC><vBC>58500.00</vBC><pRedBC>10.0000</pRedBC><pICMS>12.0000</pICMS><vICMS>7020.00</vICMS></ICMS90>",
                5_850_000,
                702_000,
            ),
        ] {
            assert_eq!(
                icms_of(tax),
                Icms {
                    group: group.to_string(),
                    base,
                    value
                }
            );
        }
    }

    #[test]
    fn an_xml_without_the_fields_to_write_is_an_engine_error() {
        assert!(matches!(
            finish("<NFe></NFe>", &[]),
            Err(BuildError::Engine(_))
        ));
    }

    #[test]
    fn cents_are_written_with_two_decimals() {
        assert_eq!(reais(6_500_000), "65000.00");
        assert_eq!(reais(5), "0.05");
        assert_eq!(reais(0), "0.00");
    }
}
