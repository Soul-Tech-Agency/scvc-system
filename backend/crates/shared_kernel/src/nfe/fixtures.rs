use super::check_digit;

pub const ISSUER_CNPJ: &str = "11222333000181";
pub const RECIPIENT_CNPJ: &str = "45723174000110";
pub const FARMER_CPF: &str = "52998224725";
pub const DIGEST: &str = "c2lnbmVkLWRpZ2VzdA==";

pub fn nfe_key(issuer: &str, number: u32) -> String {
    let body = format!(
        "412610{issuer:0>14}55001{number:09}1{:08}",
        number % 100_000_000
    );
    format!("{body}{}", check_digit(body.as_bytes()))
}

pub fn signature(digest: &str) -> String {
    format!(
        r##"<Signature xmlns="http://www.w3.org/2000/09/xmldsig#"><SignedInfo><CanonicalizationMethod Algorithm="http://www.w3.org/TR/2001/REC-xml-c14n-20010315"/><SignatureMethod Algorithm="http://www.w3.org/2000/09/xmldsig#rsa-sha1"/><Reference URI="#NFe"><DigestMethod Algorithm="http://www.w3.org/2000/09/xmldsig#sha1"/><DigestValue>{digest}</DigestValue></Reference></SignedInfo><SignatureValue>AAAA</SignatureValue><KeyInfo><X509Data><X509Certificate>AAAA</X509Certificate></X509Data></KeyInfo></Signature>"##
    )
}

pub fn info(key: &str) -> String {
    format!(
        r#"<infNFe Id="NFe{key}" versao="4.00">
      <ide><cUF>41</cUF><mod>55</mod><serie>1</serie><nNF>1234</nNF><dhEmi>2026-10-01T22:30:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb></ide>
      <emit><CNPJ>{ISSUER_CNPJ}</CNPJ><xNome>Cerealista Boa Safra Ltda</xNome><xFant>Boa Safra</xFant>
        <enderEmit><xLgr>Rua das Flores</xLgr><nro>100</nro><xCpl>Sala 2</xCpl><xBairro>Centro</xBairro><cMun>4106902</cMun><xMun>Curitiba</xMun><UF>PR</UF><CEP>80010000</CEP><fone>4133334444</fone></enderEmit>
        <IE>9012345678</IE></emit>
      <dest><CNPJ>{RECIPIENT_CNPJ}</CNPJ><xNome>Fazenda Dois Irmãos</xNome>
        <enderDest><xLgr>Estrada Rural</xLgr><nro>S/N</nro><xBairro>Zona Rural</xBairro><cMun>4104808</cMun><xMun>Cascavel</xMun><UF>PR</UF></enderDest>
        <IE>ISENTO</IE></dest>
      <total><ICMSTot><vProd>21960.00</vProd><vNF>21960.5</vNF></ICMSTot></total>
      <cobr><fat><nFat>1234</nFat></fat>
        <dup><nDup>001</nDup><dVenc>2026-11-01</dVenc><vDup>10980.25</vDup></dup>
        <dup><nDup>002</nDup><dVenc>2026-12-01</dVenc><vDup>10980.25</vDup></dup>
      </cobr>
    </infNFe>"#
    )
}

pub fn protocol(key: &str, digest: &str) -> String {
    format!(
        r#"<protNFe versao="4.00"><infProt><tpAmb>1</tpAmb><chNFe>{key}</chNFe><dhRecbto>2026-10-01T22:31:00-03:00</dhRecbto><nProt>141260000012345</nProt><digVal>{digest}</digVal><cStat>100</cStat><xMotivo>Autorizado o uso da NF-e</xMotivo></infProt></protNFe>"#
    )
}

pub fn processed(key: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00">
  <NFe>
    {}
    {}
  </NFe>
  {}
</nfeProc>"#,
        info(key),
        signature(DIGEST),
        protocol(key, DIGEST)
    )
}

pub fn bare(key: &str) -> String {
    format!(
        r#"<NFe xmlns="http://www.portalfiscal.inf.br/nfe">{}{}</NFe>"#,
        info(key),
        signature(DIGEST)
    )
}

pub fn cte(key: &str) -> String {
    format!(
        r#"<cteProc xmlns="http://www.portalfiscal.inf.br/cte"><CTe><infCte Id="CTe{key}">
<ide><mod>57</mod><serie>1</serie><nCT>77</nCT><dhEmi>2026-09-30T08:00:00-03:00</dhEmi><tpAmb>1</tpAmb></ide>
<emit><CNPJ>{RECIPIENT_CNPJ}</CNPJ><xNome>Transportes Rápidos</xNome></emit>
<vPrest><vTPrest>1500.00</vTPrest></vPrest></infCte></CTe></cteProc>"#
    )
}

pub fn cte_key(number: u32) -> String {
    let body = format!("412609{RECIPIENT_CNPJ}57001{number:09}1{:08}", number);
    format!("{body}{}", check_digit(body.as_bytes()))
}
