import { describe, expect, it } from "vitest";

import { maskTime } from "@/lib/masks";

import { aTicket } from "../test/factories";
import { correctionDefaults } from "../lib/correction";
import {
  brasiliaInstant,
  brasiliaParts,
  canonicalDecimal,
  correctionIssues,
  correctionSchema,
  normalizePlate,
} from "./correction-schema";
import { reasonSchema, thirdPartySchema } from "./reason-schema";
import { scaleSchema } from "./scale-schema";

function issuesOf(input: ReturnType<typeof correctionDefaults>) {
  return correctionIssues(input).map((issue) => `${issue.path.join(".")}: ${issue.message}`);
}

describe("scaleSchema", () => {
  it("trims the name and asks for the responsible", () => {
    expect(scaleSchema.parse({ name: "  Matriz ", responsible_user_id: "u1" })).toEqual({
      name: "Matriz",
      responsible_user_id: "u1",
    });
    const result = scaleSchema.safeParse({ name: " ", responsible_user_id: null });
    expect(result.success).toBe(false);
    expect(result.error?.issues.map((issue) => issue.message)).toEqual([
      "Informe o nome da balança.",
      "Escolha o responsável.",
    ]);
    expect(scaleSchema.safeParse({ name: "x".repeat(201), responsible_user_id: "u1" }).error?.issues[0]?.message).toBe(
      "Use no máximo 200 caracteres.",
    );
  });
});

describe("reasonSchema", () => {
  it("counts without the spaces at the ends", () => {
    expect(reasonSchema.safeParse("   ").error?.issues[0]?.message).toBe("Informe o motivo da correção.");
    expect(reasonSchema.safeParse(" ab ").error?.issues[0]?.message).toBe("Use pelo menos 3 caracteres.");
    expect(reasonSchema.safeParse("x".repeat(501)).error?.issues[0]?.message).toBe("Use no máximo 500 caracteres.");
    expect(thirdPartySchema.parse({ reason: "  abc\ndef " })).toEqual({ reason: "abc\ndef" });
  });
});

describe("correction helpers", () => {
  it("normalizes plates and times as typed", () => {
    expect(normalizePlate("abc-1d 23")).toBe("ABC1D23");
    expect(maskTime("0841")).toBe("08:41");
    expect(brasiliaParts("2026-10-14T11:41:27Z")).toEqual({ date: "2026-10-14", time: "08:41" });
    expect(brasiliaInstant("2026-10-14", "08:41")).toBe("2026-10-14T08:41:00-03:00");
  });

  it("reads decimals with a comma, with up to 3 decimals, as strings", () => {
    expect(canonicalDecimal("")).toEqual({ ok: true, value: null });
    expect(canonicalDecimal("018,500")).toEqual({ ok: true, value: "18.5" });
    expect(canonicalDecimal("3.125")).toEqual({ ok: true, value: "3.125" });
    expect(canonicalDecimal("1,2345")).toEqual({ ok: false, message: "Use até 3 casas decimais." });
    expect(canonicalDecimal("-1")).toEqual({ ok: false, message: "Use um número maior ou igual a zero." });
    expect(canonicalDecimal("100,5", { percentage: true })).toEqual({
      ok: false,
      message: "Use um percentual de 0 a 100.",
    });
    expect(canonicalDecimal("100", { percentage: true })).toEqual({ ok: true, value: "100" });
  });
});

describe("correctionSchema", () => {
  it("refuses a gross weight changed to more than 100.000 kg and accepts one that did not change", () => {
    const input = correctionDefaults(aTicket({ gross_weight_kg: 132_500 }));
    expect(issuesOf(input)).toEqual([]);
    expect(issuesOf({ ...input, gross_weight_kg: 100_001 })).toEqual([
      "gross_weight_kg: O peso bruto não pode passar de 100.000 kg.",
    ]);
    expect(issuesOf({ ...input, gross_weight_kg: 100_000 })).toEqual([]);
  });

  it("mirrors the rules of a ticket", () => {
    const input = correctionDefaults(aTicket());
    input.tare_weight_kg = 0;
    input.second_date = "2026-10-13";
    input.discounts[0].alias = null;
    input.discounts[0].discount_percentage = "101";
    input.discounts[0].weight_kg = null;
    expect(issuesOf(input)).toEqual([
      "tare_weight_kg: A tara deve ser maior que zero.",
      "second_date: A 2ª pesagem não pode ser antes da 1ª.",
      "discounts.0.alias: Escolha o desconto.",
      "discounts.0.discount_percentage: Use um percentual de 0 a 100.",
      "discounts.0.weight_kg: Informe o peso descontado.",
    ]);
  });

  it("asks for the date and the hour of each weighing", () => {
    const input = correctionDefaults(aTicket());
    input.first_date = "";
    input.first_time = "25:00";
    input.gross_weight_kg = null;
    input.scale_code = " ";
    input.direction = "";
    expect(issuesOf(input)).toEqual([
      "scale_code: Informe o código do ticket.",
      "direction: Escolha o sentido.",
      "gross_weight_kg: Informe o peso bruto.",
      "first_date: Informe a data e a hora da 1ª pesagem.",
      "first_time: Hora inválida. Use hh:mm.",
    ]);
  });

  it("validates the reason with the rest", () => {
    const input = correctionDefaults(aTicket());
    const result = correctionSchema.safeParse(input);
    expect(result.error?.issues.map((issue) => issue.path.join("."))).toEqual(["reason"]);
    expect(correctionSchema.safeParse({ ...input, reason: "Placa errada" }).success).toBe(true);
  });
});
