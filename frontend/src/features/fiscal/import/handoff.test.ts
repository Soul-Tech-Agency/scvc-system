import { beforeEach, describe, expect, it, vi } from "vitest";

import { eraseHandoff, peekHandoff, saveHandoff } from "./handoff";

describe("hand-off to the partner form", () => {
  beforeEach(() => {
    window.sessionStorage.clear();
    vi.useRealTimers();
  });

  it("brings back only the rows left out, never a risk confirmation", () => {
    const decisions = { a: { skip: true }, b: { restore: true, keepSignature: true, upgrade: true, skip: false } } as never;
    saveHandoff("u", "c", "b1", decisions);
    expect(peekHandoff("u", "c", "b1")).toEqual({ a: { skip: true } });
  });

  it("drops a hand-off that was left behind", () => {
    saveHandoff("u", "c", "b1", { a: { skip: true } });
    vi.useFakeTimers();
    vi.setSystemTime(Date.now() + 16 * 60 * 1000);
    expect(peekHandoff("u", "c", "b1")).toBeNull();
    vi.useRealTimers();
    expect(peekHandoff("u", "c", "b1")).toBeNull();
  });

  it("is gone once erased", () => {
    saveHandoff("u", "c", "b1", { a: { skip: true } });
    eraseHandoff("u", "c", "b1");
    expect(peekHandoff("u", "c", "b1")).toBeNull();
  });
});
