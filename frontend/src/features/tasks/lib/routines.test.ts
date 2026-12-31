import { describe, expect, it } from "vitest";

import { longDay, nextDueDays, recurrenceText } from "./routines";

const SATURDAY = "2026-10-17";

describe("longDay", () => {
  it("spells the weekday out before the date", () => {
    expect(longDay(SATURDAY)).toBe("Sábado, 17/10/2026");
    expect(longDay("2026-10-18")).toBe("Domingo, 18/10/2026");
  });
});

describe("recurrenceText", () => {
  it("says when a routine repeats, as the export does", () => {
    expect(recurrenceText({ kind: "daily", every_days: null, weekdays: [] })).toBe("Todo dia");
    expect(recurrenceText({ kind: "every_n_days", every_days: 3, weekdays: [] })).toBe("A cada 3 dias");
    expect(recurrenceText({ kind: "weekly", every_days: null, weekdays: [1, 4] })).toBe("Semanal: seg, qui");
  });
});

describe("nextDueDays", () => {
  it("counts from the start date (AC-26)", () => {
    expect(nextDueDays({ kind: "weekly", weekdays: [1, 4] }, SATURDAY, SATURDAY)).toEqual(["2026-10-19", "2026-10-22", "2026-10-26"]);
    expect(nextDueDays({ kind: "every_n_days", every_days: 3 }, SATURDAY, SATURDAY)).toEqual([SATURDAY, "2026-10-20", "2026-10-23"]);
    expect(nextDueDays({ kind: "daily" }, SATURDAY, SATURDAY)).toEqual([SATURDAY, "2026-10-18", "2026-10-19"]);
    expect(nextDueDays({ kind: "weekly", weekdays: [7] }, SATURDAY, SATURDAY, 1)).toEqual(["2026-10-18"]);
  });

  it("keeps the count of a start date in the past, and waits for one in the future", () => {
    expect(nextDueDays({ kind: "every_n_days", every_days: 3 }, "2026-10-01", "2026-10-18")).toEqual([
      "2026-10-19",
      "2026-10-22",
      "2026-10-25",
    ]);
    expect(nextDueDays({ kind: "daily" }, "2026-12-30", SATURDAY)).toEqual(["2026-12-30", "2026-12-31", "2027-01-01"]);
  });

  it("has no days while the choice is incomplete", () => {
    expect(nextDueDays({ kind: "weekly", weekdays: [] }, SATURDAY, SATURDAY)).toEqual([]);
    expect(nextDueDays({ kind: "every_n_days", every_days: null }, SATURDAY, SATURDAY)).toEqual([]);
  });
});
