import { describe, expect, it } from "vitest";

import { scaleRemovalReasonSchema } from "./scale-removal-reason-schema";

function issues(input: { reason: string; note: string }) {
  const result = scaleRemovalReasonSchema.safeParse(input);
  return result.success ? [] : result.error.issues.map((issue) => `${issue.path.join(".")}: ${issue.message}`);
}

describe("scaleRemovalReasonSchema", () => {
  it("needs a reason from the list", () => {
    expect(issues({ reason: "", note: "" })).toEqual(["reason: Informe o motivo da exclusão para continuar."]);
    expect(issues({ reason: "redone", note: "" })).toEqual(["reason: Informe o motivo da exclusão para continuar."]);
  });

  it("drops the note unless the reason is Outro", () => {
    expect(scaleRemovalReasonSchema.parse({ reason: "test", note: "qualquer coisa" })).toEqual({ reason: "test" });
  });

  it("sends the new ticket only with Peso errado (refeito em outro ticket)", () => {
    expect(
      scaleRemovalReasonSchema.parse({ reason: "wrong_weight_redone", note: "", redo_ticket_id: "t-2" }),
    ).toEqual({ reason: "wrong_weight_redone", redo_ticket_id: "t-2" });
    expect(scaleRemovalReasonSchema.parse({ reason: "wrong_weight_redone", note: "", redo_ticket_id: "" })).toEqual({
      reason: "wrong_weight_redone",
    });
    expect(scaleRemovalReasonSchema.parse({ reason: "duplicate", note: "", redo_ticket_id: "t-2" })).toEqual({
      reason: "duplicate",
    });
  });

  it("asks Outro for 10 to 10.000 characters after trimming", () => {
    expect(issues({ reason: "other", note: "   curto    " })).toEqual([
      "note: Descreva o motivo com pelo menos 10 caracteres.",
    ]);
    expect(issues({ reason: "other", note: "x".repeat(10_001) })).toEqual(["note: Use no máximo 10.000 caracteres."]);
    expect(scaleRemovalReasonSchema.parse({ reason: "other", note: "  Dez letras  " })).toEqual({
      reason: "other",
      note: "Dez letras",
    });
  });
});
