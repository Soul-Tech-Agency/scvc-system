import { describe, expect, it } from "vitest";

import type { AttachTargetItem } from "../api/paths";
import { ATTACH_TEXTS, describeTarget, forbiddenText, sharedLine, titleOfPage } from "./texts";

const base = { id: "i", state: "ok", message: null, offset: false, documents_count: 0, limit: 10, partner_ids: [] as string[] } as const;

describe("attach texts", () => {
  it("describes a settlement in words (AC-6)", () => {
    const item: AttachTargetItem = {
      ...base,
      label: { net: 5000000, settled_on: "2026-10-03", installment_number: 2, title_id: "t", title_kind: "receivable", title_description: "Venda soja TX", partner_id: "p1", partner_name: "TX" },
    };
    expect(describeTarget("baixa", item).replace(/ /g, " ")).toBe("Baixa de R$ 50.000,00 de 03/10/2026 · parcela 2 · Venda soja TX · TX");
  });

  it("says Sem favorecido without a partner and names the account kind", () => {
    const item: AttachTargetItem = { ...base, label: { kind: "payable", description: "Energia", partner_id: null, partner_name: null } };
    expect(describeTarget("conta", item)).toBe("Conta a pagar Energia · Sem favorecido");
  });

  it("describes a contract", () => {
    const item: AttachTargetItem = { ...base, label: { kind: "sale", number: "004/2026", status: "open", partner_id: "p2", partner_name: "Agro Comércio" } };
    expect(describeTarget("contrato", item)).toBe("Contrato de venda 004/2026 · Agro Comércio");
  });

  it("counts the attached files, one or many", () => {
    expect(ATTACH_TEXTS.progress(1, 1)).toBe("1 de 1 arquivo anexado.");
    expect(ATTACH_TEXTS.progress(1, 2)).toBe("1 de 2 arquivos anexados.");
    expect(ATTACH_TEXTS.retryAll(1)).toBe("Tentar de novo");
    expect(ATTACH_TEXTS.retryAll(2)).toBe("Tentar de novo os 2");
  });

  it("titles, the shared line and the 403 text follow the design", () => {
    expect(titleOfPage("contrato", null)).toBe("Anexar via assinada");
    expect(titleOfPage("baixa", "comprovante")).toBe("Anexar comprovante");
    expect(titleOfPage("conta", "boleto")).toBe("Anexar documento");
    expect(sharedLine("baixa", 5)).toBe("Cada arquivo fica ligado às 5 baixas.");
    expect(forbiddenText("baixa")).toBe("Você não tem permissão para anexar arquivos nesta baixa.");
  });
});
