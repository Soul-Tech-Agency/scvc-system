import { describe, expect, it } from "vitest";

import { certificateState } from "./certificate";

const at = (iso: string) => Date.parse(iso);

describe("certificateState", () => {
  it("is valid with more than 30 days left on the Brasília calendar", () => {
    expect(certificateState("2026-11-16T15:00:00Z", at("2026-10-16T12:00:00Z")).label).toBe("Válido");
  });

  it("counts the days from 30 down, then tomorrow and today", () => {
    expect(certificateState("2026-11-15T15:00:00Z", at("2026-10-16T12:00:00Z")).label).toBe("Vence em 30 dias");
    expect(certificateState("2026-10-18T15:00:00Z", at("2026-10-16T12:00:00Z")).label).toBe("Vence em 2 dias");
    expect(certificateState("2026-10-17T15:00:00Z", at("2026-10-16T12:00:00Z")).label).toBe("Vence amanhã");
    expect(certificateState("2026-10-16T20:00:00Z", at("2026-10-16T12:00:00Z")).label).toBe("Vence hoje");
  });

  it("uses Brasília's date, not UTC's, near midnight", () => {
    expect(certificateState("2026-10-17T02:00:00Z", at("2026-10-16T12:00:00Z")).label).toBe("Vence hoje");
  });

  it("is expired once the moment has passed", () => {
    expect(certificateState("2026-10-16T11:00:00Z", at("2026-10-16T12:00:00Z"))).toEqual({
      kind: "expired",
      label: "Vencido",
    });
  });
});
