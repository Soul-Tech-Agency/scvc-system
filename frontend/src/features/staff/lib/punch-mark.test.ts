import { afterEach, describe, expect, it, vi } from "vitest";

import { clearPunchMark, keepPunchMark, readPunchMark } from "./punch-mark";

const ana = { userId: "u-ana", companyId: "c-1" };
const key = "time-clock-punch:u-ana:c-1";
const sentAt = Date.parse("2026-10-16T11:00:00Z");
const HOUR = 60 * 60 * 1000;

describe("punch mark", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.useRealTimers();
    clearPunchMark(ana);
  });

  function at(time: number) {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(time);
  }

  it("ignores an unconfirmed punch sent more than 12 hours ago, and keeps a confirmed one", () => {
    at(sentAt + 12 * HOUR);
    keepPunchMark(ana, { sentAt, saved: null });
    expect(readPunchMark(ana)).toEqual({ sentAt, saved: null });

    vi.setSystemTime(sentAt + 12 * HOUR + 1);
    expect(readPunchMark(ana)).toBeNull();
    const confirmed = { sentAt, saved: { id: "p1", punchedAt: "2026-10-16T11:00:00Z" } };
    keepPunchMark(ana, confirmed);
    expect(readPunchMark(ana)).toEqual(confirmed);
  });

  it("remembers the punch of each person and company when the browser refuses the storage", () => {
    at(sentAt);
    keepPunchMark(ana, { sentAt: sentAt - 1, saved: null });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new DOMException("full", "QuotaExceededError");
    });
    keepPunchMark(ana, { sentAt, saved: null });

    expect(readPunchMark(ana)).toEqual({ sentAt, saved: null });
    expect(readPunchMark({ ...ana, userId: "u-bruno" })).toBeNull();
    expect(readPunchMark({ ...ana, companyId: "c-2" })).toBeNull();
    clearPunchMark(ana);
    expect(readPunchMark(ana)).toBeNull();
  });

  it.each([
    "{",
    "7",
    "null",
    "{}",
    JSON.stringify({ sentAt: "agora", saved: null }),
    JSON.stringify({ sentAt }),
    JSON.stringify({ sentAt, lastPunchId: 7, saved: null }),
    JSON.stringify({ sentAt, saved: { id: 7, punchedAt: "2026-10-16T11:00:00Z" } }),
    JSON.stringify({ sentAt, saved: { id: "p1", punchedAt: "ontem" } }),
  ])("ignores a stored value it doesn't know: %s", (value) => {
    at(sentAt);
    window.sessionStorage.setItem(key, value);

    expect(readPunchMark(ana)).toBeNull();
  });
});
