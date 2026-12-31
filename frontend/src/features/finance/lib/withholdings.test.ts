import { describe, expect, it } from "vitest";

import { generatedTitleHint, titleOriginLabel } from "./labels";
import {
  competenceText,
  monthsRedoneText,
  monthWithholdingsPath,
  ratesReachWhole,
  sameTaxes,
  taxMonthNotice,
  withholdingBreakdown,
  withholdingCountText,
  withholdingLabel,
  withholdingSourceLine,
} from "./withholdings";

const funrural = { tax_id: "f", name: "Funrural", rate: "1.63" };

describe("withholdings lib", () => {
  it("names a tax with the rate it carries", () => {
    expect(withholdingLabel("Funrural", "1.63")).toBe("Funrural · 1,63%");
    expect(withholdingLabel("Imposto B", "0.2")).toBe("Imposto B · 0,20%");
  });

  it("says where the starting choice came from, the producer's setting beating the tax's", () => {
    expect(withholdingSourceLine({ setting: true, withheld_by_default: false })).toBe(
      "Padrão do produtor: retido na nota.",
    );
    expect(withholdingSourceLine({ setting: false, withheld_by_default: true })).toBe(
      "Padrão do produtor: na folha, não retido.",
    );
    expect(withholdingSourceLine({ setting: null, withheld_by_default: true })).toBe("Padrão do imposto: retido.");
    expect(withholdingSourceLine({ setting: null, withheld_by_default: false })).toBe(
      "Padrão do imposto: não retido.",
    );
  });

  it("works each tax out on the gross, rounded half up on its own (AC-2, AC-5, AC-6)", () => {
    expect(withholdingBreakdown(3_000_000, [funrural])).toMatchObject({ withheld: 48_900, net: 2_951_100 });
    const two = withholdingBreakdown(3_000_000, [
      { tax_id: "a", name: "A", rate: "1.50" },
      { tax_id: "b", name: "B", rate: "0.20" },
    ]);
    expect(two.lines.map((line) => line.amount)).toEqual([45_000, 6_000]);
    expect(two.net).toBe(2_949_000);
    expect(withholdingBreakdown(2_196_000, [funrural])).toMatchObject({ withheld: 35_795, net: 2_160_205 });
    expect(withholdingBreakdown(null, [funrural])).toMatchObject({ withheld: null, net: null });
    expect(withholdingBreakdown(1_000, [])).toMatchObject({ withheld: 0, net: 1_000 });
  });

  it("tells when the rates together reach 100%", () => {
    expect(ratesReachWhole([{ rate: "60" }, { rate: "39.99" }])).toBe(false);
    expect(ratesReachWhole([{ rate: "60" }, { rate: "40" }])).toBe(true);
  });

  it("compares two sets of taxes without their order", () => {
    expect(sameTaxes([{ tax_id: "a" }, { tax_id: "b" }], [{ tax_id: "b" }, { tax_id: "a" }])).toBe(true);
    expect(sameTaxes([{ tax_id: "a" }], [{ tax_id: "b" }])).toBe(false);
    expect(sameTaxes([], [{ tax_id: "a" }])).toBe(false);
  });

  it("names the competence, with nothing to say while no other month waits", () => {
    expect(competenceText("2026-11-01")).toBe("Competência 11/2026");
    expect(
      taxMonthNotice({ competence: "2026-11-01", competence_pending: null, competence_pending_reason: null }),
    ).toBeNull();
  });

  it.each([
    [
      "held_leaving_settled",
      "Mantida no mês já pago",
      "a guia desse mês já tinha pagamento. Pela nota, o mês seria 12/2026.",
    ],
    [
      "emptying_settled_month",
      "Mantida no mês já pago",
      "a guia desse mês já tinha pagamento. Pela nota, o mês seria 12/2026.",
    ],
    [
      "held_entering_settled",
      "Não mudou de mês",
      "a guia de 12/2026 já tinha pagamento. Pela nota, o mês seria 12/2026.",
    ],
    [
      "held_installments",
      "Não mudou de mês",
      "as parcelas da conta desse mês não deixam tirar o valor. Acerte as parcelas e simule de novo.",
    ],
    [
      "held_period_closed",
      "Não mudou de mês",
      "um dos dois meses, 11/2026 ou 12/2026, estava fechado. Com os dois abertos, o dono simula a mudança.",
    ],
  ])("says why the tax stayed in its month: %s (#172, AC-1)", (reason, mark, why) => {
    expect(
      taxMonthNotice({
        competence: "2026-11-01",
        competence_pending: "2026-12-01",
        competence_pending_reason: reason,
      }),
    ).toEqual({ mark, sentence: `O imposto desta compra continua em 11/2026, porque ${why}`, movesTo: null });
  });

  it("reads the month's state now: closed asks for the reopening, reopened only waits for the owner", () => {
    const waiting = {
      competence: "2026-11-01",
      competence_pending: "2026-12-01",
      competence_pending_reason: "held_period_closed",
    };
    expect(taxMonthNotice(waiting, true)).toEqual({
      mark: "Mês fechado",
      sentence:
        "O imposto desta compra continua em 11/2026, porque um dos dois meses, 11/2026 ou 12/2026, está fechado. O dono precisa reabrir o mês e simular a mudança.",
      movesTo: null,
    });
    expect(taxMonthNotice(waiting, false)).toEqual({
      mark: "Passa para 12/2026",
      sentence: "Pela nota, o mês é 12/2026. Falta o dono confirmar a mudança.",
      movesTo: "2026-12-01",
    });
  });

  it.each([
    ["awaiting_recompute", "Pela nota, o mês é 12/2026. Falta o dono confirmar a mudança."],
    [
      "a_reason_of_a_newer_api",
      "As notas fiscais indicam a competência 12/2026, mas esta compra ainda não foi movida para lá.",
    ],
  ])("says the month the tax goes to while the move waits: %s", (reason, sentence) => {
    expect(
      taxMonthNotice({
        competence: "2026-11-01",
        competence_pending: "2026-12-01",
        competence_pending_reason: reason,
      }),
    ).toEqual({ mark: "Passa para 12/2026", sentence, movesTo: "2026-12-01" });
  });

  it.each([
    [
      "held_leaving_settled",
      "Esta compra foi desfeita, mas a guia de 12/2026 já foi paga, então o valor continua no mês. Confira com o contador.",
    ],
    [
      "emptying_settled_month",
      "Esta compra foi desfeita, mas a guia de 12/2026 já foi paga, então o valor continua no mês. Confira com o contador.",
    ],
    [
      "held_installments",
      "Esta compra foi desfeita, mas as parcelas da conta de 12/2026 não permitem tirar o valor. Acerte as parcelas e simule de novo.",
    ],
  ])("says why an undone purchase still counts in the month: %s", (reason, sentence) => {
    expect(
      taxMonthNotice({
        competence: "2026-12-01",
        competence_pending: "2026-12-01",
        competence_pending_reason: reason,
      }),
    ).toEqual({ mark: "Compra desfeita", sentence, movesTo: null });
  });

  it.each([
    [true, "O dono precisa reabrir o mês e simular a mudança."],
    [false, "O mês já foi reaberto: falta o dono confirmar a mudança."],
    [undefined, "Com o mês aberto, o dono simula a mudança."],
  ])("says what is left to do for a purchase undone after its month closed, closed now: %s", (closedNow, next) => {
    expect(
      taxMonthNotice(
        {
          competence: "2026-12-01",
          competence_pending: "2026-12-01",
          competence_pending_reason: "held_period_closed",
        },
        closedNow,
      ),
    ).toEqual({
      mark: "Compra desfeita",
      sentence: `Esta compra foi desfeita depois que o mês 12/2026 fechou, e o valor continua na conta do mês. ${next}`,
      movesTo: null,
    });
  });

  it.each([
    [1, 0, "Alterações salvas. Vencimentos refeitos em 1 mês."],
    [2, 0, "Alterações salvas. Vencimentos refeitos em 2 meses."],
    [1, 1, "Alterações salvas. Vencimentos refeitos em 1 mês. 1 mês pago ou parcelado manteve a data."],
    [2, 1, "Alterações salvas. Vencimentos refeitos em 2 meses. 1 mês pago ou parcelado manteve a data."],
    [1, 2, "Alterações salvas. Vencimentos refeitos em 1 mês. 2 meses pagos ou parcelados mantiveram a data."],
    [2, 2, "Alterações salvas. Vencimentos refeitos em 2 meses. 2 meses pagos ou parcelados mantiveram a data."],
    [0, 0, "Alterações salvas. Nenhum vencimento precisou ser refeito."],
    [0, 1, "Alterações salvas. Nenhum vencimento precisou ser refeito. 1 mês pago ou parcelado manteve a data."],
    [0, 2, "Alterações salvas. Nenhum vencimento precisou ser refeito. 2 meses pagos ou parcelados mantiveram a data."],
  ])("says what a due date change redid: %i recalculated, %i kept", (recalculated, kept, text) => {
    expect(monthsRedoneText(recalculated, kept)).toBe(text);
  });

  it("links the month's withholdings", () => {
    expect(monthWithholdingsPath("2026-02-10")).toBe(
      "/financeiro/impostos-retidos?periodo=personalizado&de=2026-02-01&ate=2026-02-28",
    );
  });

  it("counts the withholdings found", () => {
    expect(withholdingCountText(1)).toBe("1 retenção encontrada");
    expect(withholdingCountText(12)).toBe("12 retenções encontradas");
  });

  it("labels the conta of a month's withheld tax", () => {
    expect(titleOriginLabel("monthly_withholding")).toBe("Imposto retido");
    expect(generatedTitleHint("monthly_withholding")).toBe("Vem dos impostos retidos.");
  });
});
