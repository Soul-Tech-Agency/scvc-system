import { describe, expect, it } from "vitest";

import { minutesBetween, serverTimeOf } from "./server-time";

describe("the server's time of an answer", () => {
  it("reads meta.server_time and nothing else", () => {
    expect(serverTimeOf({ data: [], meta: { server_time: "2026-10-17T11:04:00Z" } })).toBe(
      "2026-10-17T11:04:00Z",
    );
    expect(serverTimeOf({ data: [], meta: { page: 1 } })).toBeNull();
    expect(serverTimeOf({ meta: { server_time: "ontem" } })).toBeNull();
    expect(serverTimeOf(null)).toBeNull();
  });

  it("counts whole minutes between two times", () => {
    expect(minutesBetween("2026-10-17T11:00:00Z", "2026-10-17T11:04:59Z")).toBe(4);
    expect(minutesBetween("2026-10-17T11:00:00Z", "2026-10-17T11:05:00Z")).toBe(5);
  });
});
