import { describe, expect, it } from "vitest";

import { aPair, aPunch, anAdjustment } from "../test/factories";
import { managerLines, employeeLines, originalTime } from "./adjustments";
import { isSamePhone } from "./invitation";
import { brasiliaInstant, daysOfMonth, isClosed, marksOf, monthEnded, pairText, punchRoles, weekdayShort } from "./time";

describe("time helpers", () => {
  it("writes pairs in Brasília time, with the next day's date, (+1), or the open mark", () => {
    const day = aPair("2026-10-16T10:58:00Z", "2026-10-16T20:32:00Z");
    const night = aPair("2026-10-17T01:00:00Z", "2026-10-17T09:00:00Z");
    const open = aPair("2026-10-16T16:00:00Z", null);
    expect(pairText(day)).toBe("07:58 → 17:32");
    expect(pairText(night)).toBe("22:00 → 06:00 (17/10)");
    expect(pairText(night, { nextDay: "plus" })).toBe("22:00 → 06:00 (+1)");
    expect(pairText(open)).toBe("13:00 → —");
    expect(pairText(open, { open: "ellipsis" })).toBe("13:00 → …");
    expect(pairText(open, { open: "print" })).toBe("13:00 → sem saída");
    const adjusted = aPair("2026-10-16T10:50:00Z", "2026-10-16T20:30:00Z");
    adjusted.entrada.adjusted = true;
    const loneSaida = aPair("2026-10-16T15:00:00Z", null, { incomplete: true, without_entrada: true });
    expect(pairText(loneSaida)).toBe("— → 12:00");
    expect(pairText(loneSaida, { open: "print" })).toBe("sem entrada → 12:00");
    expect(punchRoles([loneSaida]).get(loneSaida.entrada.punch_id)).toBe("saida");
    expect(pairText(adjusted, { star: true })).toBe("07:50* → 17:30");
  });

  it("lists every day of a month and its weekday", () => {
    expect(daysOfMonth("2026-02")).toHaveLength(28);
    expect(daysOfMonth("2026-10").at(-1)).toBe("2026-10-31");
    expect(weekdayShort("2026-10-16")).toBe("sex");
  });

  it("builds the Brasília instant with its offset", () => {
    expect(Date.parse(brasiliaInstant("2026-10-16", "17:30"))).toBe(Date.parse("2026-10-16T20:30:00Z"));
  });

  it("collects the day's marks in a fixed order", () => {
    const long = aPair("2026-10-16T16:00:00Z", "2026-10-17T10:00:00Z", { long: true });
    long.saida = long.saida ? { ...long.saida, adjusted: true } : null;
    expect(marksOf({ pairs: [long], disregarded: [{ punch_id: "x", at: "2026-10-16T15:41:00Z" }] })).toEqual([
      "long",
      "adjusted",
      "disregarded",
    ]);
    expect(marksOf({ pairs: [aPair("2026-10-16T16:00:00Z", null, { in_progress: true })], disregarded: [] })).toEqual([
      "in_progress",
    ]);
  });

  it("maps each punch to its role and reads the month's state", () => {
    const pair = aPair("2026-10-16T10:58:00Z", "2026-10-16T14:30:00Z");
    const roles = punchRoles([pair]);
    expect(roles.get(pair.entrada.punch_id)).toBe("entrada");
    expect(pair.saida && roles.get(pair.saida.punch_id)).toBe("saida");
    expect(monthEnded("2026-10", "2026-10-31T23:00:00Z")).toBe(false);
    expect(monthEnded("2026-10", "2026-11-01T03:00:00Z")).toBe(true);
    expect(isClosed(null)).toBe(false);
  });
});

describe("isSamePhone", () => {
  it.each([
    ["+551488887777", "+5514988887777", true],
    ["+5514988887777", "+551488887777", true],
    ["+551498887777", "+5514998887777", true],
    ["+551433334444", "+5514933334444", false],
    ["+551488887777", "+5515988887777", false],
    ["+5514988887777", "+5514998887777", false],
    ["+14159665555", "+14159665556", false],
    [null, "+5514988887777", false],
  ])("compares %s and %s as the server does", (one, other, same) => {
    expect(isSamePhone(one, other)).toBe(same);
  });
});

describe("adjustment texts", () => {
  const changed = aPunch("p1", "2026-10-16T10:50:00Z", { adjusted: true, adjustments: [anAdjustment()] });
  const added = aPunch("p2", "2026-10-16T20:30:00Z", {
    origin: "manager",
    adjusted: true,
    adjustments: [anAdjustment({ id: "a2", kind: "add", before: null, after: "2026-10-16T20:30:00Z", reason: "Esqueceu de bater a saída" })],
  });

  it("tells the employee who changed or added a punch, when, and why", () => {
    expect(employeeLines(changed)).toEqual([
      "Você marcou 07:58; foi ajustado para 07:50 por Ana Souza em 17/10/2026 às 14:32. Motivo: Relógio do celular atrasado.",
    ]);
    expect(employeeLines(added)).toEqual(["Incluído por Ana Souza em 17/10/2026 às 14:32. Motivo: Esqueceu de bater a saída."]);
  });

  it("gives the manager the origin and the history, newest first", () => {
    expect(originalTime(changed)).toBe("07:58");
    expect(managerLines(changed)).toEqual([
      "Marcada às 07:58 pelo funcionário.",
      "07:58 → 07:50 · Ana Souza · 17/10/2026 14:32. Motivo: Relógio do celular atrasado.",
    ]);
    expect(managerLines(added)).toEqual(["Incluída por Ana Souza em 17/10/2026 às 14:32. Motivo: Esqueceu de bater a saída."]);
    const gone = aPunch("p3", "2026-10-16T10:50:00Z", { adjustments: [anAdjustment({ adjusted_by_name: null })] });
    expect(managerLines(gone)[1]).toContain("Gestor removido");
  });
});
