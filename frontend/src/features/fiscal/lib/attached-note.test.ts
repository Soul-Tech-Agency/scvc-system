import { describe, expect, it } from "vitest";

import { noteInXml } from "./attached-note";

const NFE_KEY = "35261011222333000181550010000000121000000120";
const CTE_KEY = "35261052998224725000570010000000991000000994";

describe("noteInXml", () => {
  it("reads the key, who issued it and the day as written in an NF-e", () => {
    const xml = `<?xml version="1.0"?><nfeProc xmlns="http://www.portalfiscal.inf.br/nfe"><NFe><infNFe Id="NFe${NFE_KEY}"><ide><dhEmi>2026-10-14T23:12:00-03:00</dhEmi></ide><emit><CNPJ>11222333000181</CNPJ></emit><dest><CPF>52998224725</CPF></dest></infNFe></NFe></nfeProc>`;
    expect(noteInXml(xml)).toEqual({ accessKey: NFE_KEY, issuerDocument: "11222333000181", issuedOn: "2026-10-14" });
  });

  it("reads a CT-e issued by a person", () => {
    const xml = `<cteProc xmlns="http://www.portalfiscal.inf.br/cte"><CTe><infCte Id="CTe${CTE_KEY}"><ide><dhEmi>2026-10-15T07:00:00-03:00</dhEmi></ide><emit><CPF>52998224725</CPF></emit></infCte></CTe></cteProc>`;
    expect(noteInXml(xml)).toEqual({ accessKey: CTE_KEY, issuerDocument: "52998224725", issuedOn: "2026-10-15" });
  });

  it.each(["", "isto não é um XML", "<nfe/>", `<NFe><infNFe Id="NFe${NFE_KEY}"/></NFe>`])(
    "finds nothing to look for in %j",
    (text) => {
      expect(noteInXml(text)).toBeNull();
    },
  );
});
