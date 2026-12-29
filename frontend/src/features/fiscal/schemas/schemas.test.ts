import { describe, expect, it } from "vitest";

import { ruleTaxesBody, ruleTaxesInput } from "../lib/rule-taxes";
import { cancelInvoiceSchema } from "./cancel-invoice-schema";
import { certificateSchema } from "./certificate-schema";
import { issuerSchema } from "./fiscal-profile-schema";
import { EMPTY_INVOICE_NOTE, invoiceNoteSchema } from "./invoice-attach-schema";
import { AUTOMATIC_PROFILE, partnerTaxProfileSchema } from "./partner-tax-profile-schema";
import { productTaxSchema } from "./product-tax-schema";
import { taxProfileSchema } from "./tax-profile-schema";
import { taxRuleSchema } from "./tax-rule-schema";

const VALID_KEY = "35261011222333000181550010000000121000000120";

function messages(result: { success: boolean; error?: { issues: { path: PropertyKey[]; message: string }[] } }) {
  return Object.fromEntries((result.error?.issues ?? []).map((issue) => [issue.path.join("."), issue.message]));
}

const address = {
  zip: "18000-000",
  street: "Rua das Flores",
  number: "100",
  complement: "",
  district: "Centro",
  state: "SP",
  city: "Sorocaba",
  city_code: "3552205",
};

describe("issuerSchema", () => {
  const valid = {
    legal_name: " Cerealista ",
    trade_name: "",
    state_registration: "123.456",
    tax_regime: "normal",
    payment_means: null,
    address,
    series: "1",
    last_homologation_number: "12",
    last_production_number: "",
  };

  it("cleans the values the API takes", () => {
    expect(issuerSchema("cnpj").parse(valid)).toEqual({
      legal_name: "Cerealista",
      trade_name: null,
      state_registration: "123456",
      tax_regime: "normal",
      payment_means: null,
      address: { ...address, zip: "18000000", complement: null },
      series: 1,
      last_homologation_number: 12,
      last_production_number: null,
    });
  });

  it("names the producer for a CPF and keeps the API's ranges", () => {
    const result = issuerSchema("cpf").safeParse({
      ...valid,
      legal_name: "",
      state_registration: "",
      tax_regime: null,
      series: "890",
      last_homologation_number: "999999999",
      last_production_number: "1a",
    });
    expect(messages(result)).toMatchObject({
      legal_name: "Informe o nome do produtor.",
      state_registration: "Informe a inscrição estadual. Use só números.",
      tax_regime: "Escolha o regime tributário.",
      series: "Informe uma série de 0 a 889.",
      last_homologation_number: "Informe um número de 0 a 999.999.998.",
      last_production_number: "Informe um número de 0 a 999.999.998.",
    });
    expect(messages(issuerSchema("cnpj").safeParse({ ...valid, legal_name: " " }))).toMatchObject({
      legal_name: "Informe a razão social.",
    });
  });
});

describe("issuerSchema numbering", () => {
  const base = {
    legal_name: "Cerealista",
    trade_name: "",
    state_registration: "123",
    tax_regime: "normal",
    payment_means: null,
    address,
  };

  it("keeps an empty series and empty last numbers empty, never 1 or 0", () => {
    const parsed = issuerSchema("cnpj").parse({
      ...base,
      series: "",
      last_homologation_number: " ",
      last_production_number: "",
    });
    expect(parsed).toMatchObject({ series: null, last_homologation_number: null, last_production_number: null });
  });

  it("takes the edges 0, 889 and 999.999.998", () => {
    const parsed = issuerSchema("cnpj").parse({
      ...base,
      series: "889",
      last_homologation_number: "0",
      last_production_number: "999999998",
    });
    expect(parsed).toMatchObject({ series: 889, last_homologation_number: 0, last_production_number: 999_999_998 });
    expect(issuerSchema("cnpj").parse({ ...base, series: "0", last_homologation_number: "", last_production_number: "" }))
      .toMatchObject({ series: 0 });
  });

  it("does not refuse a stored series above 889 that was left as it is", () => {
    const values = { ...base, series: "895", last_homologation_number: "", last_production_number: "" };
    expect(issuerSchema("cnpj", 895).parse(values)).toMatchObject({ series: 895 });
    expect(messages(issuerSchema("cnpj", 895).safeParse({ ...values, series: "896" }))).toMatchObject({
      series: "Informe uma série de 0 a 889.",
    });
  });
});

describe("certificateSchema", () => {
  it("asks for the file and the password", () => {
    expect(messages(certificateSchema.safeParse({ file: null, password: "" }))).toEqual({
      file: "Escolha o arquivo do certificado (.pfx).",
      password: "Informe a senha do certificado.",
    });
    expect(messages(certificateSchema.safeParse({ file: { invalid: "O arquivo passa de 64 KB: não parece um certificado A1 (.pfx)." }, password: "x" }))).toEqual({
      file: "O arquivo passa de 64 KB: não parece um certificado A1 (.pfx).",
    });
  });
});

describe("cancelInvoiceSchema", () => {
  it("takes a reason of 15 to 255 characters", () => {
    expect(messages(cancelInvoiceSchema.safeParse({ reason: " " }))).toEqual({ reason: "Informe o motivo do cancelamento." });
    expect(messages(cancelInvoiceSchema.safeParse({ reason: "curto" }))).toEqual({
      reason: "Escreva pelo menos 15 caracteres.",
    });
    expect(messages(cancelInvoiceSchema.safeParse({ reason: "a".repeat(256) }))).toEqual({
      reason: "O motivo pode ter no máximo 255 caracteres.",
    });
    expect(cancelInvoiceSchema.parse({ reason: "  Venda desfeita pelo comprador  " })).toEqual({
      reason: "Venda desfeita pelo comprador",
    });
  });
});

describe("invoiceNoteSchema", () => {
  const attach = invoiceNoteSchema({ files: true, typed: "without-xml" });

  it("needs a file, and the typed data without an XML", () => {
    expect(messages(attach.safeParse(EMPTY_INVOICE_NOTE))).toMatchObject({
      xml: "Envie o XML, o PDF ou os dois.",
      access_key: "Informe a chave de acesso.",
      number: "Informe o número da nota.",
      issuer_name: "Informe o nome de quem emitiu a nota.",
      issuer_document: "Informe um CPF ou CNPJ.",
      issued_on: "Informe uma data.",
      total: "Informe o valor total.",
    });
  });

  it("reads nothing typed when there is an XML", () => {
    const xml = new File(["<nfe/>"], "n.xml");
    expect(attach.parse({ ...EMPTY_INVOICE_NOTE, xml })).toEqual({
      xml,
      pdf: null,
      typed: null,
      operation: null,
      operation_id: null,
    });
  });

  it("keeps the access key optional for Outra and checks its digit otherwise", () => {
    const pdf = new File(["%PDF"], "n.pdf");
    const typed = {
      ...EMPTY_INVOICE_NOTE,
      pdf,
      number: "4821",
      issuer_name: "Agro",
      issuer_document: "11.222.333/0001-81",
      issued_on: "2026-10-14",
      total: 2_196_000,
    };
    expect(attach.parse({ ...typed, kind: "other" }).typed?.access_key).toBeNull();
    expect(messages(attach.safeParse({ ...typed, access_key: `${VALID_KEY.slice(0, 43)}9` }))).toEqual({
      access_key: "Chave de acesso inválida. Confira os números.",
    });
    expect(attach.parse({ ...typed, access_key: VALID_KEY }).typed).toMatchObject({
      kind: "nfe",
      access_key: VALID_KEY,
      issuer_document: "11222333000181",
      series: null,
      recipient_document: null,
    });
  });

  it("asks for the record once a kind of link is chosen", () => {
    const edit = invoiceNoteSchema({ files: false, typed: "never" });
    expect(messages(edit.safeParse({ ...EMPTY_INVOICE_NOTE, operation: "purchase" }))).toEqual({
      operation_id: "Escolha a que a nota se refere, ou deixe sem vínculo.",
    });
    expect(edit.parse({ ...EMPTY_INVOICE_NOTE, operation: "purchase", operation_id: "p1" })).toMatchObject({
      operation: "purchase",
      operation_id: "p1",
    });
  });
});

describe("taxRuleSchema", () => {
  it("asks for the scope and what goes on the note", () => {
    const result = taxRuleSchema().safeParse({
      operation: null,
      profile_id: null,
      destination: null,
      ncm: "1005",
      name: "",
      nature: " ",
      cfop: "51",
      additional_info: "",
      taxes: ruleTaxesInput(null),
    });
    expect(messages(result)).toEqual({
      operation: "Escolha a operação.",
      profile_id: "Escolha o tipo de cliente.",
      destination: "Escolha o destino.",
      ncm: "NCM inválido. Use 8 números.",
      name: "Informe o nome da regra.",
      nature: "Informe a natureza da operação.",
      cfop: "Informe o CFOP com 4 números.",
      "taxes.icms.cst": "Escolha o CST do ICMS.",
      "taxes.icms.origin": "Escolha a origem da mercadoria.",
      "taxes.pis.cst": "Escolha o CST do PIS.",
      "taxes.cofins.cst": "Escolha o CST da COFINS.",
    });
  });

  it("sends null for an empty NCM and an empty legal text", () => {
    expect(
      taxRuleSchema(ruleTaxesInput(null)).parse({
        operation: "sale",
        profile_id: "p",
        destination: "in_state",
        ncm: "",
        name: "Venda",
        nature: "Venda",
        cfop: "5101",
        additional_info: " ",
        taxes: ruleTaxesInput(null),
      }),
    ).toMatchObject({ ncm: null, additional_info: null });
  });

  const rule = {
    operation: "sale",
    profile_id: "p",
    destination: "in_state",
    ncm: "",
    name: "Venda",
    nature: "Venda",
    cfop: "5101",
    additional_info: "",
  };
  const simple = { icms: { cst: "40", origin: "0" }, pis: { cst: "06" }, cofins: { cst: "06" } };

  function taxErrors(taxes: Record<string, unknown>) {
    return messages(taxRuleSchema().safeParse({ ...rule, taxes: ruleTaxesInput({ ...simple, ...taxes }) }));
  }

  it("asks for what each ICMS CST takes", () => {
    expect(taxErrors({})).toEqual({});
    expect(taxErrors({ icms: { cst: "20", origin: "0" } })).toEqual({
      "taxes.icms.base_mode": "Escolha a modalidade da base de cálculo do ICMS.",
      "taxes.icms.base_reduction": "Informe o percentual de redução da base do ICMS.",
      "taxes.icms.rate": "Informe a alíquota do ICMS.",
    });
    expect(taxErrors({ icms: { cst: "51", origin: "0" } })).toEqual({});
    expect(taxErrors({ icms: { cst: "51", origin: "0", rate: "12" } })).toEqual({
      "taxes.icms.base_mode": "Escolha a modalidade da base de cálculo do ICMS.",
      "taxes.icms.deferral": "Informe o percentual do diferimento do ICMS.",
    });
    expect(taxErrors({ icms: { cst: "90", origin: "0", exemption_reason: "1" } })).toEqual({
      "taxes.icms.exemption_reason": "Escolha o motivo da desoneração do ICMS.",
    });
  });

  it("asks for the rates, the whole IBS and CBS group, and valid percentages", () => {
    expect(taxErrors({ pis: { cst: "01" }, cofins: { cst: "01", rate: "100.1" } })).toEqual({
      "taxes.pis.rate": "Informe a alíquota do PIS.",
      "taxes.cofins.rate": "Informe um percentual de 0 a 100, com até 4 casas decimais. Exemplo: 1,2345.",
    });
    expect(taxErrors({ ibs_cbs: { cbs_rate: "0.9" }, benefit_code: "PR1" })).toEqual({
      "taxes.ibs_cbs.cst": "Informe o CST do IBS e da CBS com 3 números.",
      "taxes.ibs_cbs.class_code": "Informe a classificação tributária do IBS e da CBS com 6 números.",
      "taxes.ibs_cbs.ibs_state_rate": "Informe a alíquota do IBS do estado.",
      "taxes.ibs_cbs.ibs_municipal_rate": "Informe a alíquota do IBS do município.",
      "taxes.benefit_code": "Informe 8 ou 10 letras maiúsculas e números, ou SEM CBENEF.",
    });
  });

  it("sends only the filled fields that the CST takes, with a point in the percentages", () => {
    const taxes = ruleTaxesInput({
      icms: { cst: "40", origin: "0", base_mode: "3", rate: "12" },
      pis: { cst: "01", rate: "1.65" },
      cofins: { cst: "06", rate: "7.6" },
    });

    expect(taxes.pis.rate).toBe("1,65");
    expect(ruleTaxesBody(taxes)).toEqual({
      icms: { cst: "40", origin: "0" },
      pis: { cst: "01", rate: "1.65" },
      cofins: { cst: "06" },
    });
  });
});

describe("small schemas", () => {
  it("validates the profile name, the partner's profile, and the product's fiscal data", () => {
    expect(messages(taxProfileSchema.safeParse({ name: " " }))).toEqual({ name: "Informe o nome do perfil." });
    expect(partnerTaxProfileSchema.parse({ profile: AUTOMATIC_PROFILE })).toEqual({ profile: null });
    expect(messages(partnerTaxProfileSchema.safeParse({ profile: null }))).toEqual({ profile: "Escolha o perfil." });
    expect(productTaxSchema.parse({ ncm: "1201.90.00", unit: " kg " })).toEqual({ ncm: "12019000", unit: "KG" });
    expect(messages(productTaxSchema.safeParse({ ncm: "", unit: "" }))).toEqual({
      ncm: "Informe o NCM.",
      unit: "Informe a unidade da nota.",
    });
    expect(messages(productTaxSchema.safeParse({ ncm: "12019000", unit: "CAIXAS" + "X" }))).toEqual({
      unit: "A unidade na nota deve ter de 1 a 6 caracteres.",
    });
  });
});
