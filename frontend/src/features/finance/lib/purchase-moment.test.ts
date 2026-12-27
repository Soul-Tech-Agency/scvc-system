import { describe, expect, it } from "vitest";

import { purchaseMomentOf } from "./purchase-moment";

const NOW = Date.parse("2026-03-10T14:32:40Z");

describe("purchaseMomentOf", () => {
  it("is now while nothing was typed, also when today was typed as the date", () => {
    const automatic = { date: "2026-03-10", time: "11:32", at: "latest" };
    expect(purchaseMomentOf({ date: null, time: null }, NOW)).toEqual(automatic);
    expect(purchaseMomentOf({ date: "2026-03-10", time: null }, NOW)).toEqual(automatic);
  });

  it("follows the day of Brasília after midnight", () => {
    expect(purchaseMomentOf({ date: null, time: null }, Date.parse("2026-03-11T02:59:00Z")).date).toBe("2026-03-10");
    expect(purchaseMomentOf({ date: null, time: null }, Date.parse("2026-03-11T03:00:00Z")).date).toBe("2026-03-11");
  });

  it("empties the time of another day until it is typed", () => {
    expect(purchaseMomentOf({ date: "2026-03-09", time: null }, NOW)).toEqual({ date: "2026-03-09", time: "", at: null });
    expect(purchaseMomentOf({ date: "2026-03-09", time: "11:00" }, NOW).at).toBe(Date.parse("2026-03-09T14:00:00Z"));
  });

  it("has no moment for a date or a time typed in part or cleared", () => {
    for (const date of ["", "1", "10/0", "10/03/202", "31/02/2026"]) {
      expect(purchaseMomentOf({ date, time: null }, NOW).at).toBeNull();
      expect(purchaseMomentOf({ date, time: "11:00" }, NOW).at).toBeNull();
    }
    for (const time of ["", "1", "11:", "11:0", "25:00"]) {
      expect(purchaseMomentOf({ date: null, time }, NOW)).toEqual({ date: "2026-03-10", time, at: null });
    }
  });
});
