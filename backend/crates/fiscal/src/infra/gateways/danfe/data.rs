use roxmltree::{Document as Xml, Node};

use crate::application::usecases::invoice::xml_depth;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Party {
    pub name: String,
    pub document: String,
    pub state_registration: String,
    pub street: String,
    pub district: String,
    pub zip: String,
    pub city: String,
    pub state: String,
    pub phone: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Item {
    pub code: String,
    pub description: String,
    pub ncm: String,
    pub cst: String,
    pub cfop: String,
    pub unit: String,
    pub quantity: String,
    pub unit_price: String,
    pub total: String,
    pub icms_base: String,
    pub icms_value: String,
    pub icms_rate: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Duplicate {
    pub number: String,
    pub due: String,
    pub amount: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Totals {
    pub icms_base: String,
    pub icms: String,
    pub icms_st_base: String,
    pub icms_st: String,
    pub products: String,
    pub freight: String,
    pub insurance: String,
    pub discount: String,
    pub other: String,
    pub ipi: String,
    pub total: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DanfeData {
    pub access_key: String,
    pub number: String,
    pub series: String,
    pub operation_type: String,
    pub nature: String,
    pub issued_on: String,
    pub issued_time: String,
    pub protocol: String,
    pub homologation: bool,
    pub emitter: Party,
    pub recipient: Party,
    pub totals: Totals,
    pub freight_mode: String,
    pub carrier: Party,
    pub items: Vec<Item>,
    pub duplicates: Vec<Duplicate>,
    pub additional_info: String,
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|child| child.is_element() && child.tag_name().name() == name)
}

fn at<'a, 'input>(node: Node<'a, 'input>, path: &[&str]) -> Option<Node<'a, 'input>> {
    path.iter().try_fold(node, |node, name| child(node, name))
}

fn text(node: Node<'_, '_>, path: &[&str]) -> String {
    at(node, path)
        .and_then(|node| node.text())
        .map(str::trim)
        .unwrap_or_default()
        .to_string()
}

pub fn group_thousands(digits: &str) -> String {
    let count = digits.chars().count();
    let mut out = String::new();
    for (index, character) in digits.chars().enumerate() {
        if index > 0 && (count - index).is_multiple_of(3) {
            out.push('.');
        }
        out.push(character);
    }
    out
}

pub fn decimal(value: &str, places: usize) -> String {
    if value.is_empty() {
        return String::new();
    }
    let (units, fraction) = value.split_once('.').unwrap_or((value, ""));
    let fraction: String = fraction
        .chars()
        .chain(std::iter::repeat('0'))
        .take(places)
        .collect();
    if places == 0 {
        group_thousands(units)
    } else {
        format!("{},{fraction}", group_thousands(units))
    }
}

/// Every decimal the note has, without the zeros at the end, and never fewer than two.
fn unit_price(value: &str) -> String {
    let decimals = value
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.trim_end_matches('0').len());
    decimal(value, decimals.max(2))
}

pub fn document(value: &str) -> String {
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return value.to_string();
    }
    match value.len() {
        14 => format!(
            "{}.{}.{}/{}-{}",
            &value[..2],
            &value[2..5],
            &value[5..8],
            &value[8..12],
            &value[12..]
        ),
        11 => format!(
            "{}.{}.{}-{}",
            &value[..3],
            &value[3..6],
            &value[6..9],
            &value[9..]
        ),
        _ => value.to_string(),
    }
}

fn date(value: &str) -> String {
    match (value.get(..4), value.get(5..7), value.get(8..10)) {
        (Some(year), Some(month), Some(day)) => format!("{day}/{month}/{year}"),
        _ => value.to_string(),
    }
}

fn time(value: &str) -> String {
    value.get(11..19).unwrap_or_default().to_string()
}

fn party(node: Option<Node<'_, '_>>, address: &str) -> Party {
    let Some(node) = node else {
        return Party::default();
    };
    let address_node = child(node, address);
    let field = |name: &str| {
        address_node
            .map(|address| text(address, &[name]))
            .unwrap_or_default()
    };
    let street = [field("xLgr"), field("nro"), field("xCpl")]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let document = [text(node, &["CNPJ"]), text(node, &["CPF"])]
        .into_iter()
        .find(|value| !value.is_empty())
        .unwrap_or_default();
    Party {
        name: text(node, &["xNome"]),
        document: self::document(&document),
        state_registration: text(node, &["IE"]),
        street,
        district: field("xBairro"),
        zip: field("CEP"),
        city: field("xMun"),
        state: field("UF"),
        phone: field("fone"),
    }
}

fn icms_field<'a>(item: Node<'a, '_>, name: &str) -> String {
    at(item, &["imposto", "ICMS"])
        .and_then(|icms| icms.children().find(|node| node.is_element()))
        .map(|group| text(group, &[name]))
        .unwrap_or_default()
}

fn freight_mode(code: &str) -> String {
    match code {
        "0" => "0 - POR CONTA DO EMITENTE",
        "1" => "1 - POR CONTA DO DESTINATARIO",
        "2" => "2 - POR CONTA DE TERCEIROS",
        "3" => "3 - PROPRIO POR CONTA DO REMETENTE",
        "4" => "4 - PROPRIO POR CONTA DO DESTINATARIO",
        "9" => "9 - SEM TRANSPORTE",
        other => other,
    }
    .to_string()
}

pub fn read(xml: &str) -> Result<DanfeData, String> {
    if !xml_depth::within_limit(xml.as_bytes()) {
        return Err("the XML nests deeper than a note can".to_string());
    }
    let document = Xml::parse(xml).map_err(|error| error.to_string())?;
    let info = document
        .descendants()
        .find(|node| node.tag_name().name() == "infNFe")
        .ok_or("the XML has no infNFe")?;
    let access_key = info
        .attribute("Id")
        .and_then(|id| id.strip_prefix("NFe"))
        .unwrap_or_default()
        .to_string();
    let ide = child(info, "ide").ok_or("the XML has no ide")?;
    let protocol = document
        .descendants()
        .find(|node| node.tag_name().name() == "infProt")
        .map(|prot| {
            let received = text(prot, &["dhRecbto"]);
            format!(
                "{} - {} {}",
                text(prot, &["nProt"]),
                date(&received),
                time(&received)
            )
        })
        .unwrap_or_default();
    let issued = text(ide, &["dhEmi"]);
    let totals = at(info, &["total", "ICMSTot"]);
    let total = |name: &str| {
        decimal(
            &totals.map(|node| text(node, &[name])).unwrap_or_default(),
            2,
        )
    };

    let items = info
        .children()
        .filter(|node| node.is_element() && node.tag_name().name() == "det")
        .map(|det| {
            let product = child(det, "prod");
            let field = |name: &str| product.map(|prod| text(prod, &[name])).unwrap_or_default();
            let cst = [icms_field(det, "CST"), icms_field(det, "CSOSN")]
                .into_iter()
                .find(|value| !value.is_empty())
                .unwrap_or_default();
            Item {
                code: field("cProd"),
                description: field("xProd"),
                ncm: field("NCM"),
                cst: format!("{}{cst}", icms_field(det, "orig")),
                cfop: field("CFOP"),
                unit: field("uCom"),
                quantity: decimal(&field("qCom"), 4),
                unit_price: unit_price(&field("vUnCom")),
                total: decimal(&field("vProd"), 2),
                icms_base: decimal(&icms_field(det, "vBC"), 2),
                icms_value: decimal(&icms_field(det, "vICMS"), 2),
                icms_rate: decimal(&icms_field(det, "pICMS"), 2),
            }
        })
        .collect();
    let duplicates = at(info, &["cobr"])
        .map(|cobr| {
            cobr.children()
                .filter(|node| node.is_element() && node.tag_name().name() == "dup")
                .map(|dup| Duplicate {
                    number: text(dup, &["nDup"]),
                    due: date(&text(dup, &["dVenc"])),
                    amount: decimal(&text(dup, &["vDup"]), 2),
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(DanfeData {
        access_key,
        number: group_thousands(&format!("{:0>9}", text(ide, &["nNF"]))),
        series: format!("{:0>3}", text(ide, &["serie"])),
        operation_type: text(ide, &["tpNF"]),
        nature: text(ide, &["natOp"]),
        issued_on: date(&issued),
        issued_time: time(&issued),
        protocol,
        homologation: text(ide, &["tpAmb"]) == "2",
        emitter: party(child(info, "emit"), "enderEmit"),
        recipient: party(child(info, "dest"), "enderDest"),
        totals: Totals {
            icms_base: total("vBC"),
            icms: total("vICMS"),
            icms_st_base: total("vBCST"),
            icms_st: total("vST"),
            products: total("vProd"),
            freight: total("vFrete"),
            insurance: total("vSeg"),
            discount: total("vDesc"),
            other: total("vOutro"),
            ipi: total("vIPI"),
            total: total("vNF"),
        },
        freight_mode: freight_mode(&text(info, &["transp", "modFrete"])),
        carrier: party(at(info, &["transp", "transporta"]), "enderTransporta"),
        items,
        duplicates,
        additional_info: text(info, &["infAdic", "infCpl"]),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn authorized_xml() -> String {
        r#"<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><NFe><infNFe Id="NFe41261011222333000181550010000000421123456784" versao="4.00">
<ide><cUF>41</cUF><natOp>Venda de produção</natOp><mod>55</mod><serie>1</serie><nNF>42</nNF><dhEmi>2026-10-15T10:30:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>2</tpAmb></ide>
<emit><CNPJ>11222333000181</CNPJ><xNome>Cerealista Boa Safra Ltda</xNome><enderEmit><xLgr>Rodovia PR 317</xLgr><nro>km 12</nro><xBairro>Zona Rural</xBairro><xMun>Toledo</xMun><UF>PR</UF><CEP>85900000</CEP></enderEmit><IE>9012345678</IE></emit>
<dest><CPF>52998224725</CPF><xNome>NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL</xNome><enderDest><xLgr>Linha Sao Joao</xLgr><nro>s/n</nro><xBairro>Interior</xBairro><xMun>Toledo</xMun><UF>PR</UF><CEP>85900000</CEP></enderDest><indIEDest>1</indIEDest><IE>9087654321</IE></dest>
<det nItem="1"><prod><cProd>milho</cProd><xProd>Milho em grão</xProd><NCM>10059010</NCM><CFOP>5101</CFOP><uCom>KG</uCom><qCom>30000.0000</qCom><vUnCom>2.0000000000</vUnCom><vProd>60000.00</vProd></prod><imposto><ICMS><ICMS40><orig>0</orig><CST>41</CST></ICMS40></ICMS></imposto></det>
<total><ICMSTot><vBC>0.00</vBC><vICMS>0.00</vICMS><vProd>60000.00</vProd><vNF>60000.00</vNF></ICMSTot></total>
<transp><modFrete>1</modFrete><transporta><CNPJ>45723174000110</CNPJ><xNome>Transportes Rápidos</xNome></transporta></transp>
<cobr><dup><nDup>001</nDup><dVenc>2026-11-15</dVenc><vDup>60000.00</vDup></dup></cobr>
<infAdic><infCpl>Texto legal Pedido 123</infCpl></infAdic>
</infNFe></NFe><protNFe versao="4.00"><infProt><nProt>141260000000001</nProt><dhRecbto>2026-10-15T10:31:05-03:00</dhRecbto><cStat>100</cStat></infProt></protNFe></nfeProc>"#
            .to_string()
    }

    #[test]
    fn reads_what_the_danfe_shows_from_the_authorized_xml() {
        let data = read(&authorized_xml()).unwrap();

        assert_eq!(
            data.access_key,
            "41261011222333000181550010000000421123456784"
        );
        assert_eq!(data.number, "000.000.042");
        assert_eq!(data.series, "001");
        assert_eq!(data.issued_on, "15/10/2026");
        assert_eq!(data.protocol, "141260000000001 - 15/10/2026 10:31:05");
        assert!(data.homologation);
        assert_eq!(data.emitter.document, "11.222.333/0001-81");
        assert_eq!(data.recipient.document, "529.982.247-25");
        assert_eq!(data.items[0].quantity, "30.000,0000");
        assert_eq!(data.items[0].unit_price, "2,00");
        assert_eq!(data.items[0].total, "60.000,00");
        assert_eq!(data.items[0].cst, "041");
        assert_eq!(data.totals.total, "60.000,00");
        assert_eq!(data.freight_mode, "1 - POR CONTA DO DESTINATARIO");
        assert_eq!(data.carrier.name, "Transportes Rápidos");
        assert_eq!(data.duplicates[0].due, "15/11/2026");
        assert_eq!(data.additional_info, "Texto legal Pedido 123");
    }

    #[test]
    fn formats_numbers_and_documents_the_brazilian_way() {
        assert_eq!(decimal("1234567.5", 2), "1.234.567,50");
        assert_eq!(decimal("0.00", 2), "0,00");
        assert_eq!(decimal("", 2), "");
        assert_eq!(group_thousands("1000"), "1.000");
        assert_eq!(document("11222333000181"), "11.222.333/0001-81");
        assert_eq!(document("52998224725"), "529.982.247-25");
    }

    #[test]
    fn the_unit_price_keeps_the_decimals_of_the_note() {
        assert_eq!(unit_price("2.1666666667"), "2,1666666667");
        assert_eq!(unit_price("2.0050000000"), "2,005");
        assert_eq!(unit_price("2.0000000000"), "2,00");
        assert_eq!(unit_price("2"), "2,00");
        assert_eq!(unit_price(""), "");
    }

    #[test]
    fn refuses_an_xml_without_a_note() {
        assert!(read("<html/>").is_err());
        assert!(read("not xml").is_err());
    }

    #[test]
    fn refuses_a_deeply_nested_xml_before_parsing_it() {
        let depth = 50_000;
        let deep = format!(
            "{}{}{}",
            "<a>".repeat(depth),
            authorized_xml(),
            "</a>".repeat(depth)
        );

        assert!(read(&deep).is_err());
    }
}
