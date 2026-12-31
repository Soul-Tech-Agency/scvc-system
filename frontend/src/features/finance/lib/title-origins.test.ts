import { describe, expect, it } from "vitest";

import { createdByNotice, generatedTitleHint, titleOriginLabel } from "./labels";
import { originPath } from "./paths";

describe("bills from a service or a contract closing", () => {
  it.each([
    ["service_statement", "Medição de serviço", /estorne a medição/],
    ["waiver_shortfall_charge", "Isenção excedida", /não pode ser desfeita.*Não cobrar/],
    ["contract_shortfall", "Diferença de contrato", /reabrir o contrato.*Não cobrar/],
    ["broker_debit", "Débito do corretor", /devolução de comissão confirmada.*Não cobrar/],
  ])("names %s and says what can be done", (origin, label, notice) => {
    expect(titleOriginLabel(origin)).toBe(label);
    expect(createdByNotice(origin)).toMatch(notice);
    expect(createdByNotice(origin)).not.toContain("desfaça a operação");
    expect(generatedTitleHint(origin)).not.toContain("operação");
  });

  it("links a contract difference to its contract", () => {
    expect(originPath("contract_shortfall", "c1")).toBe("/comercial/contratos/c1");
  });
});
