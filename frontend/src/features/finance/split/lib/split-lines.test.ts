import { describe, expect, it } from "vitest";

import { aCandidate, sc } from "../test/factories";
import {
  contractLineQuantity,
  excessTarget,
  fillRest,
  gramsOfValue,
  gramsToKgText,
  lineRooms,
  moveExcess,
  summaryState,
} from "./split-lines";

const A = aCandidate({ contract_id: "a", number: "001/2026", quantity: sc(1000), delivered: sc(900), remaining: sc(100) });
const B = aCandidate({ contract_id: "b", number: "002/2026", quantity: sc(1000), delivered: 0, remaining: sc(1000) });
const FULL = aCandidate({ contract_id: "f", number: "008/2026", remaining: 0, complete: true });

describe("kg text", () => {
  it("turns grams into the decimal kg text and back, never through a float", () => {
    expect(gramsToKgText(6_000_000)).toBe("6000");
    expect(gramsToKgText(35_760_500)).toBe("35760.5");
    expect(gramsToKgText(0)).toBeNull();
    expect(gramsOfValue("35760.5")).toBe(35_760_500);
    expect(gramsOfValue({ invalid: "x" })).toBe(0);
    expect(gramsOfValue(null)).toBe(0);
  });
});

describe("summary state", () => {
  it("compares integer grams", () => {
    expect(summaryState(sc(400), sc(400))).toBe("exact");
    expect(summaryState(sc(400), sc(100))).toBe("under");
    expect(summaryState(53_680_000, 53_680_100)).toBe("over");
  });
});

describe("rooms and the excess (AC-11, purchase AC-6)", () => {
  it("warns the part above the contract's room and tags the line that uses it up", () => {
    const rooms = lineRooms(
      [
        { contractId: "a", grams: sc(100) },
        { contractId: "b", grams: sc(1100) },
      ],
      [A, B],
    );
    expect(rooms[0]).toEqual({ room: sc(100), excess: 0, completes: true });
    expect(rooms[1]).toEqual({ room: sc(1000), excess: sc(100), completes: false });
  });

  it("counts the earlier lines of the same contract (purchase lines may repeat it)", () => {
    const rooms = lineRooms(
      [
        { contractId: "a", grams: sc(60) },
        { contractId: "a", grams: sc(60) },
      ],
      [A],
    );
    expect(rooms[1]).toEqual({ room: sc(40), excess: sc(20), completes: false });
  });

  it("never offers a complete contract as the target and passes the excess to the next with room", () => {
    const lines = [{ contractId: "f", grams: 8_640_000 }];
    expect(excessTarget(lines, 0, [FULL, B])).toEqual({ contractId: "b", number: "002/2026" });
    const moved = moveExcess(lines, 0, [FULL, B]);
    expect(moved?.lines).toEqual([
      { contractId: "f", grams: 0 },
      { contractId: "b", grams: 8_640_000 },
    ]);
    expect(moved?.targetIndex).toBe(1);
  });

  it("adds to the target's existing line", () => {
    const moved = moveExcess(
      [
        { contractId: "a", grams: sc(150) },
        { contractId: "b", grams: sc(250) },
      ],
      0,
      [A, B],
    );
    expect(moved?.lines.map((line) => line.grams)).toEqual([sc(100), sc(300)]);
  });

  it("has no target when no later contract has room", () => {
    expect(excessTarget([{ contractId: "b", grams: sc(2000) }], 0, [A, B])).toBeNull();
  });
});

describe("Sugerir o resto", () => {
  it("fills oldest first, one up to its room before the next: the user's example A 100 sc, B 300 sc", () => {
    expect(fillRest([], [FULL, A, B], sc(400))).toEqual([
      { contractId: "a", grams: sc(100) },
      { contractId: "b", grams: sc(300) },
    ]);
  });

  it("skips contracts already in a line", () => {
    expect(fillRest([{ contractId: "b", grams: sc(50) }], [A, B], sc(400))).toEqual([
      { contractId: "b", grams: sc(50) },
      { contractId: "a", grams: sc(100) },
    ]);
  });

  it("offers this contract what is unallocated up to its room", () => {
    expect(contractLineQuantity([{ contractId: "b", grams: sc(350) }], A, sc(400))).toBe(sc(50));
    expect(contractLineQuantity([], A, sc(400))).toBe(sc(100));
  });
});
