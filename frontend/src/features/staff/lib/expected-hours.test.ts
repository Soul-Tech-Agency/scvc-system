import { describe, expect, it } from "vitest";

import { aDay, aSheet } from "../test/factories";
import {
  comingAbsences,
  comparedPeriod,
  countsText,
  differenceText,
  parseHours,
  removalText,
  spokenDifference,
  unexplainedText,
} from "./expected-hours";

describe("parseHours", () => {
  it.each([
    ["8", 480],
    ["08", 480],
    ["800", 480],
    ["0800", 480],
    ["8h", 480],
    ["8h00", 480],
    ["7:30", 450],
    ["730", 450],
    ["0", 0],
    ["0h00", 0],
    ["24", 1_440],
    ["2400", 1_440],
    ["2430", 1_470],
    [" 4H15 ", 255],
  ])("reads %s as %i minutes", (text, minutes) => {
    expect(parseHours(text)).toBe(minutes);
  });

  it.each(["", "h", "7,5", "7.5", "8h5", "1h75", "175", "12345", "-8", "oito"])("doesn't guess the hours of «%s»", (text) => {
    expect(parseHours(text)).toBeNull();
  });
});

describe("the difference", () => {
  it.each([
    [4, "+0h04", "4 minutos a mais"],
    [300, "+5h00", "5 horas a mais"],
    [-61, "−1h01", "1 hora e 1 minuto a menos"],
    [-656, "−10h56", "10 horas e 56 minutos a menos"],
    [0, "0h00", "nenhuma"],
  ])("writes %i minutes as %s and says «%s»", (minutes, written, spoken) => {
    expect(differenceText(minutes)).toBe(written);
    expect(spokenDifference(minutes)).toBe(spoken);
  });
});

describe("the month's totals", () => {
  it("counts the days of each situation, one or many", () => {
    expect(
      countsText([
        { situation: "holiday", days: 1 },
        { situation: "day_off", days: 1 },
        { situation: "vacation", days: 12 },
        { situation: "justified_absence", days: 1 },
        { situation: "missing", days: 1 },
      ]),
    ).toBe("1 feriado, 1 folga, 12 dias de férias, 1 falta justificada, 1 dia sem marcação");
    expect(
      countsText([
        { situation: "holiday", days: 2 },
        { situation: "vacation", days: 1 },
        { situation: "absence", days: 2 },
      ]),
    ).toBe("2 feriados, 1 dia de férias, 2 faltas");
  });

  it.each([
    ["2026-10-01", "2026-10-31", "Outubro"],
    ["2026-10-01", "2026-10-15", "Outubro, até 15/10"],
    ["2026-10-05", "2026-10-31", "Outubro, de 05/10 até 31/10"],
  ])("names the days from %s until %s as «%s»", (from, until, name) => {
    expect(comparedPeriod("2026-10", from, until)).toBe(name);
  });
});

describe("the absences", () => {
  it("says which days go when one is removed", () => {
    expect(removalText({ id: "a1", kind: "vacation", starts_on: "2026-10-19", ends_on: "2026-10-30" })).toBe(
      "Férias de 19/10 a 30/10. O período inteiro é removido. Para mudar, registre de novo.",
    );
    expect(removalText({ id: "a2", kind: "day_off", starts_on: "2026-10-17", ends_on: "2026-10-17" })).toBe(
      "Folga em 17/10. Para mudar, registre de novo.",
    );
  });

  it("tells the ones still ahead, the one under way included, once each", () => {
    const absence = (id: string, starts_on: string, ends_on: string) => ({ id, kind: "vacation" as const, starts_on, ends_on });
    const over = absence("a1", "2026-10-05", "2026-10-16");
    const underWay = absence("a2", "2026-10-15", "2026-10-17");
    const crossing = absence("a3", "2026-10-28", "2026-11-06");
    const next = absence("a4", "2026-11-20", "2026-11-20");
    const october = aSheet({ absences: [over, underWay, crossing] });
    const november = aSheet({ month: "2026-11", absences: [crossing, next] });
    expect(comingAbsences([october, november], "2026-10-16")).toEqual([underWay, crossing, next]);
    expect(comingAbsences([october, undefined], "2026-10-16")).toEqual([underWay, crossing]);
  });

  it("lists up to eight days without a punch and without an absence", () => {
    const missing = (day: number) => aDay(`2026-10-${String(day).padStart(2, "0")}`, [], { situation: "missing" });
    expect(unexplainedText([aDay("2026-10-12", [], { situation: "holiday" }), aDay("2026-10-14")])).toBeNull();
    expect(unexplainedText([missing(13)])).toBe("Sem marcação e sem ausência registrada: 13/10. A folha fecha assim.");
    expect(unexplainedText([1, 2, 5, 6, 7, 8, 9, 13, 14, 15].map(missing))).toBe(
      "Sem marcação e sem ausência registrada: 01/10, 02/10, 05/10, 06/10, 07/10, 08/10, 09/10, 13/10 e mais 2. A folha fecha assim.",
    );
  });
});
