import { describe, expect, it } from "vitest";

import { aScaleRemoval } from "../test/factories";
import { aB3Ticket, aScaleChange, aScaleRedo } from "../test/scale-b3";
import {
  changeLines,
  changedLine,
  differenceText,
  historyEntries,
  lastTransportFill,
  redoNoticeParts,
  redoNoticeText,
} from "./scale-change";

const clean = (text: string) => text.replace(/\u00a0/g, " ");

describe("differenceText", () => {
  it("writes the sign, the minus sign and the no difference text", () => {
    expect(clean(differenceText("120"))).toBe("+120 kg");
    expect(clean(differenceText("-340.5"))).toBe("−340,5 kg");
    expect(differenceText("0")).toBe("sem diferença de peso");
  });
});

describe("changeLines", () => {
  it("writes participants by name, weights in kg, dates, and empty sides as null", () => {
    const lines = changeLines([
      {
        field: "participants.producer",
        before: { alias_id: "a1", external_id: "15", name: "Beltrano Exemplo" },
        after: { alias_id: "a2", external_id: "16", name: null },
      },
      { field: "gross_weight_kg", before: "34300", after: 34180.5 },
      { field: "tractor_plate", before: null, after: "ABC1D23" },
      { field: "direction", before: "inbound", after: "outbound" },
      { field: "trailer_plates", before: ["DEF2G34"], after: ["DEF2G34", "HIJ3K45"] },
    ]);
    expect(lines.map((line) => [line.label, line.before && clean(line.before), line.after && clean(line.after)])).toEqual([
      ["Produtor", "Beltrano Exemplo", "Código 16"],
      ["Peso bruto", "34.300 kg", "34.180,5 kg"],
      ["Placa do cavalo", null, "ABC1D23"],
      ["Sentido", "Entrada", "Saída"],
      ["Placas da carreta", "DEF2G34", "DEF2G34, HIJ3K45"],
    ]);
  });

  it("writes one line per discount that changed", () => {
    const lines = changeLines([
      {
        field: "discounts",
        before: [
          { alias_id: "d1", name: "Umidade", measured_value: "18", discount_percentage: "3", weight_kg: "1020.5" },
          { alias_id: "d2", name: "Impureza", measured_value: "1", discount_percentage: "1", weight_kg: "10" },
        ],
        after: [
          { alias_id: "d1", name: "Umidade", measured_value: "16.50", discount_percentage: "2", weight_kg: "935.2" },
          { alias_id: "d2", name: "Impureza", measured_value: "1", discount_percentage: "1", weight_kg: "10" },
        ],
      },
    ]);
    expect(lines).toHaveLength(1);
    expect(lines[0]?.label).toBe("Umidade");
    expect(clean(lines[0]?.before ?? "")).toBe("18% (1.020,5 kg)");
    expect(clean(lines[0]?.after ?? "")).toBe("16,5% (935,2 kg)");
  });
});

describe("the redo and change texts", () => {
  it("says the pair from each side", () => {
    expect(clean(redoNoticeText(aScaleRedo()))).toBe("Possível substituto: ticket 48214 (+120 kg). Confirmar?");
    expect(clean(redoNoticeText(aScaleRedo({ status: "confirmed" })))).toMatch(
      /^Substituído pelo ticket 48214 em .* Diferença no peso final: \+120 kg\.$/,
    );
    expect(
      clean(
        redoNoticeText(
          aScaleRedo({ role: "new", status: "confirmed", other_scale_code: "4", other_removed_at: "2026-12-03T13:47:00Z" }),
        ),
      ),
    ).toBe("Substitui o ticket 4 (excluído na balança em 03/12/2026 10:47). Diferença no peso final: +120 kg.");
    expect(redoNoticeParts(aScaleRedo({ status: "confirmed", other_scale_code: "1" })).before).toBe("Substituído pelo ticket ");
    expect(redoNoticeText(aScaleRedo({ role: "new", other_scale_code: "48213" }))).toBe(
      "Possível substituto: este ticket pode ser a nova pesagem do ticket 48213, excluído na balança. Confirmar?",
    );
  });

  it("says when the scale changed it, or only the detection", () => {
    expect(changedLine(aScaleChange())).toMatch(/^Alterado na balança em .* · detectado em /);
    expect(changedLine(aScaleChange({ changed_at_scale_at: null }))).toMatch(/^Detectado em /);
  });
});

describe("historyEntries", () => {
  it("merges corrections, change episodes, deletion events and pairs, newest first", () => {
    const ticket = aB3Ticket({
      corrections: [
        {
          corrected_at: "2026-12-01T10:00:00Z",
          fields: ["gross_weight_kg"],
          reason: "Peso digitado errado",
          user_id: "u1",
          user_name: "Ana Souza",
          source: "user",
          changes: [{ field: "gross_weight_kg", before: "34300", after: "34200" }],
        },
        {
          corrected_at: "2026-12-02T10:00:00Z",
          fields: ["participants.driver"],
          reason: "Transporte completado pela balança",
          user_id: null,
          user_name: null,
          source: "scale_transport",
          changes: [{ field: "participants.driver", before: null, after: { alias_id: "m", external_id: "41", name: "Motorista Exemplo" } }],
        },
        {
          corrected_at: "2026-12-02T11:00:00Z",
          fields: ["tare_weight_kg"],
          reason: "Corrigido pela balança",
          user_id: null,
          user_name: null,
          source: "scale_redo",
          changes: [{ field: "tare_weight_kg", before: "14500", after: "14400" }],
        },
        {
          corrected_at: "2026-11-30T10:00:00Z",
          fields: ["gross_weight_kg", "tare_weight_kg"],
          reason: "Ajuste",
          user_id: "u2",
          user_name: null,
          changes: null,
        },
      ],
      scale_changes: [
        aScaleChange({
          status: "declined",
          resolved_at: "2026-12-03T17:40:00Z",
          resolved_by: { user_id: "u1", name: "Ana Souza" },
          decision_reason: "Conferido no papel",
        }),
      ],
      scale_removals: [
        aScaleRemoval({
          status: "kept",
          events: [
            { at: "2026-12-03T13:50:00Z", kind: "detected", actor: { kind: "integration", user_id: null, name: null } },
            { at: "2026-12-03T14:30:00Z", kind: "kept", actor: { kind: "user", user_id: "u1", name: "Ana Souza" } },
            {
              at: "2026-12-03T14:31:00Z",
              kind: "reason_changed",
              actor: { kind: "user", user_id: "u1", name: "Ana Souza" },
              reason: "test",
              before_reason: "duplicate",
            },
          ],
        }),
      ],
      scale_redos: [aScaleRedo({ status: "confirmed", confirmed_by: { kind: "system", user_id: null, name: null } })],
    });

    const entries = historyEntries(ticket);
    expect(entries.map((entry) => entry.header.replace(/\d\d\/\d\d\/\d{4} \d\d:\d\d/g, "D"))).toEqual([
      "Alterado na balança em D",
      "Motivo da exclusão alterado por Ana Souza: de Pesagem duplicada para Teste.",
      "Mantido no sistema por Ana Souza em D.",
      "Ligado ao ticket 48214: substitui este ticket. Pelo sistema.",
      "Excluído na balança em D por Operador Teste. Detectado em D pelo aplicativo da balança.",
      "Alterado na balança em D",
      "Transporte completado pela balança em D",
      "Corrigido por Ana Souza em D",
      "Corrigido por um ex-membro em D",
    ]);
    expect(entries[0]?.outcomes).toEqual(["Enviado para revisão: Troca de produtor.", "Mantido como estava por Ana Souza em 03/12/2026 14:40. Motivo: Conferido no papel"]);
    expect(entries[5]?.reason).toBe("Motivo: Corrigido pela balança");
    expect(entries[5]?.outcomes).toEqual(["Estoque estornado e relançado automaticamente."]);
    expect(entries[6]?.reason).toBeUndefined();
    expect(entries[7]?.reason).toBe("Motivo: Peso digitado errado");
    expect(entries[8]?.fields).toEqual(["Peso bruto", "Tara"]);
    expect(lastTransportFill(ticket)).toBe("2026-12-02T10:00:00Z");
  });

  it("joins a correction to the change it applied, by scale_change_id", () => {
    const ticket = aB3Ticket({
      corrections: [
        {
          corrected_at: "2026-12-03T19:00:00Z",
          fields: ["participants.producer"],
          reason: "Corrigido pela balança",
          user_id: null,
          user_name: null,
          source: "scale",
          scale_change_id: "ep-person",
          changes: [],
        },
      ],
      scale_changes: [
        aScaleChange({ id: "ep-person", status: "applied", applied_at: "2026-12-03T18:00:00Z", resolved_by: { user_id: "u1", name: "Ana Souza" } }),
      ],
    });
    const entries = historyEntries(ticket);
    expect(entries).toHaveLength(1);
    expect(entries[0]?.header).toBe("Alterado na balança em 03/12/2026 14:20");
    expect(entries[0]?.outcomes).toEqual(["Enviado para revisão: Troca de produtor.", "Aceito por Ana Souza."]);
  });

  it("draws an applied change with no correction, and names nobody when resolved_by is null", () => {
    const ticket = aB3Ticket({
      scale_changes: [
        aScaleChange({ id: "ep-a", status: "applied", reasons: [], applied_at: "2026-12-03T18:00:00Z", resolved_by: null }),
        aScaleChange({ id: "ep-b", status: "declined", reasons: [], detected_at: "2026-12-04T10:00:00Z", resolved_by: null }),
      ],
    });
    const entries = historyEntries(ticket);
    expect(entries.map((entry) => entry.key)).toEqual(["change-ep-b", "change-ep-a"]);
    expect(entries[0]?.outcomes).toEqual([]);
    expect(entries[1]?.reason).toBe("Motivo: Corrigido pela balança");
    expect(entries[1]?.outcomes).toBeUndefined();
  });

  it("says which month sent it to review and who reopens it, only while the month is closed", () => {
    const held = (closed_month: string | null) =>
      historyEntries(
        aB3Ticket({
          closed_month,
          scale_changes: [aScaleChange({ reasons: ["month_closed"], closed_month, detected_at: "2026-12-03T17:00:00Z" })],
          scale_removals: [
            aScaleRemoval({
              reasons: ["auto_off", "month_closed"],
              events: [{ at: "2026-12-03T14:00:00Z", kind: "to_review", actor: { kind: "system", user_id: null, name: null } }],
            }),
          ],
        }),
      );
    const [change, removal] = held("2026-12");
    expect(change?.outcomes).toEqual(["Enviado para revisão: O mês 12/2026 está fechado. Um dono precisa reabrir o mês."]);
    expect(removal?.header).toBe(
      "Enviado para revisão em 03/12/2026 11:00: O sistema não estorna sozinho: uma pessoa precisa decidir; O mês 12/2026 está fechado. Um dono precisa reabrir o mês.",
    );
    expect(held(null)[0]?.outcomes).toEqual(["Enviado para revisão: Mês fechado no financeiro."]);
  });

  it("orders by the server's time, not the scale's clock", () => {
    const ticket = aB3Ticket({
      corrections: [
        {
          corrected_at: "2026-12-03T17:22:00Z",
          fields: ["scale_code"],
          reason: "x",
          user_id: "u1",
          user_name: "Ana Souza",
          source: "user",
          changes: [],
        },
      ],
      scale_changes: [aScaleChange({ changed_at_scale_at: "2026-12-09T00:00:00Z", detected_at: "2026-12-03T17:21:00Z" })],
    });
    expect(historyEntries(ticket).map((entry) => entry.icon)).toEqual(["pencil", "scale"]);
  });

  it("shows a rejected pair and a reversal by its event's actor", () => {
    const ticket = aB3Ticket({
      scale_redos: [
        aScaleRedo({ status: "rejected", rejected_at: "2026-12-03T15:00:00Z", rejected_by: { user_id: "u2", name: "Lauro Tavares" } }),
      ],
      scale_removals: [
        aScaleRemoval({
          automatic: false,
          resolved_by: { user_id: "u9", name: "Outra Pessoa" },
          events: [{ at: "2026-12-03T14:00:00Z", kind: "reversed", actor: { kind: "user", user_id: "u1", name: "Ana Souza" } }],
        }),
      ],
    });
    const byWhom = (rejected_by: { user_id: string; name: string | null } | null) =>
      historyEntries(aB3Ticket({ scale_redos: [aScaleRedo({ status: "rejected", rejected_at: "2026-12-03T15:00:00Z", rejected_by })] }))[0]
        ?.header;
    expect(byWhom(null)).toBe("Ligação com o ticket 48214 desfeita pelo sistema.");
    expect(byWhom({ user_id: "u3", name: null })).toBe("Ligação com o ticket 48214 desfeita por um ex-membro.");
    expect(historyEntries(ticket).map((entry) => entry.header)).toEqual([
      "Ligação com o ticket 48214 desfeita por Lauro Tavares.",
      "Estoque estornado na revisão por Ana Souza em 03/12/2026 11:00.",
    ]);
  });
});
