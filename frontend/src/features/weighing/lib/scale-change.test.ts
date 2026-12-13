import { describe, expect, it } from "vitest";

import { aScaleRemoval } from "../test/factories";
import { aB3Ticket, aScaleChange, aScaleRedo } from "../test/scale-b3";
import {
  changeLines,
  changedLine,
  differenceText,
  historyEntries,
  lastTransportFill,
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
      { field: "gross_weight_kg", before: "34300", after: "34180" },
      { field: "tractor_plate", before: null, after: "ABC1D23" },
      { field: "direction", before: "inbound", after: "outbound" },
      { field: "trailer_plates", before: ["DEF2G34"], after: ["DEF2G34", "HIJ3K45"] },
    ]);
    expect(lines.map((line) => [line.label, line.before && clean(line.before), line.after && clean(line.after)])).toEqual([
      ["Produtor", "Beltrano Exemplo", "Código 16"],
      ["Peso bruto", "34.300 kg", "34.180 kg"],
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
          { alias_id: "d1", name: "Umidade", measured_value: "16.5", discount_percentage: "2", weight_kg: "935.2" },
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
    expect(clean(redoNoticeText(aScaleRedo(), null))).toBe("Possível substituto: ticket 48214 (+120 kg). Confirmar?");
    expect(clean(redoNoticeText(aScaleRedo({ status: "confirmed" }), null))).toMatch(
      /^Substituído pelo ticket 48214 em .* Diferença no peso final: \+120 kg\.$/,
    );
    expect(redoNoticeText(aScaleRedo({ role: "new", other_scale_code: "48213" }), null)).toBe(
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
      scale_changes: [aScaleChange({ status: "declined", resolved_by: { user_id: "u1", name: "Ana Souza" } })],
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
    expect(entries[0]?.outcomes).toEqual(["Enviado para revisão: Troca de produtor.", "Mantida a versão do sistema por Ana Souza."]);
    expect(entries[5]?.reason).toBe("Motivo: Corrigido pela balança");
    expect(entries[5]?.outcomes).toEqual(["Estoque estornado e relançado automaticamente."]);
    expect(entries[6]?.reason).toBeUndefined();
    expect(entries[7]?.reason).toBe("Motivo: Peso digitado errado");
    expect(entries[8]?.fields).toEqual(["Peso bruto", "Tara"]);
    expect(lastTransportFill(ticket)).toBe("2026-12-02T10:00:00Z");
  });

  it("closes a person's applied change with the review outcome", () => {
    const ticket = aB3Ticket({
      corrections: [
        {
          corrected_at: "2026-12-03T18:00:01Z",
          fields: ["participants.producer"],
          reason: "Corrigido pela balança",
          user_id: null,
          user_name: null,
          source: "scale",
          changes: [],
        },
      ],
      scale_changes: [
        aScaleChange({ status: "applied", applied_at: "2026-12-03T18:00:00Z", resolved_by: { user_id: "u1", name: "Ana Souza" } }),
      ],
    });
    expect(historyEntries(ticket)[0]?.outcomes).toEqual([
      "Enviado para revisão: Troca de produtor.",
      "Aplicado na revisão por Ana Souza.",
    ]);
  });
});
