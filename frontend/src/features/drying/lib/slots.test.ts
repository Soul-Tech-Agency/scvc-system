import { describe, expect, it } from "vitest";

import { aReading } from "../test/factories";
import { nextSlotAfter, slotState, slotsOf, suggestSlot, suggestedShift } from "./slots";

const DAY = "2026-03-15T07:00:00-03:00";
const NIGHT = "2026-03-15T19:00:00-03:00";
const at = (time: string, date = "2026-03-15") => Date.parse(`${date}T${time}:00-03:00`);

describe("slotsOf", () => {
  it("draws the 25 half hours of a day shift", () => {
    const slots = slotsOf(DAY);
    expect(slots).toHaveLength(25);
    expect(slots[0]).toMatchObject({ time: "07:00", at: "2026-03-15T07:00:00-03:00", nextDay: false });
    expect(slots[24]).toMatchObject({ time: "19:00", nextDay: false });
  });

  it("puts the night slots after midnight on the next date", () => {
    const slots = slotsOf(NIGHT);
    expect(slots[9]).toMatchObject({ time: "23:30", nextDay: false });
    expect(slots[11]).toMatchObject({ time: "00:30", date: "16/03", nextDay: true, at: "2026-03-16T00:30:00-03:00" });
    expect(slots[24].time).toBe("07:00");
  });
});

describe("slotState", () => {
  const slots = slotsOf(DAY);
  const readings = [aReading({ id: "r1", read_at: "2026-03-15T07:00:00-03:00" })];

  it("lets a reading take only the next slot after now", () => {
    const now = at("07:48");
    expect(slotState(slots[2], readings, now)).toBe("free");
    expect(slotState(slots[3], readings, now)).toBe("future");
    expect(slotState(slots[3], readings, at("08:02"))).toBe("free");
    expect(nextSlotAfter(slots, now)?.time).toBe("08:00");
  });

  it("marks a slot with a reading as taken, except for the reading being edited", () => {
    expect(slotState(slots[0], readings, at("09:00"))).toBe("taken");
    expect(slotState(slots[0], readings, at("09:00"), "r1")).toBe("free");
  });
});

describe("suggestSlot", () => {
  const slots = slotsOf(DAY);

  it("suggests the first empty slot after the last reading", () => {
    const readings = [
      aReading({ id: "a", read_at: "2026-03-15T07:00:00-03:00" }),
      aReading({ id: "b", read_at: "2026-03-15T07:30:00-03:00" }),
    ];
    expect(suggestSlot(slots, readings, at("08:12"))?.time).toBe("08:00");
  });

  it("goes back to a gap when nothing after the last reading is free", () => {
    const readings = [aReading({ id: "b", read_at: "2026-03-15T08:00:00-03:00" })];
    expect(suggestSlot(slots, readings, at("07:50"))?.time).toBe("07:00");
  });

  it("suggests the first slot of a shift with no reading and none when everything until now is taken", () => {
    expect(suggestSlot(slots, [], at("10:00"))?.time).toBe("07:00");
    const readings = [aReading({ id: "a", read_at: "2026-03-15T07:00:00-03:00" })];
    expect(suggestSlot(slots, readings, at("06:40"))).toBeUndefined();
  });

  it("follows the anchor after saving another", () => {
    const readings = [aReading({ id: "a", read_at: "2026-03-15T07:30:00-03:00" })];
    expect(suggestSlot(slots, readings, Date.parse("2026-03-17T00:00:00Z"), slots[1])?.time).toBe("08:00");
  });
});

describe("suggestedShift", () => {
  it("follows the clock in Brasília", () => {
    expect(suggestedShift(new Date("2026-03-15T09:12:00-03:00"))).toEqual({ period: "day", date: "2026-03-15", time: "09:12" });
    expect(suggestedShift(new Date("2026-03-15T19:00:00-03:00"))).toMatchObject({ period: "night", date: "2026-03-15" });
    expect(suggestedShift(new Date("2026-03-16T06:59:00-03:00"))).toMatchObject({ period: "night", date: "2026-03-15" });
  });
});
