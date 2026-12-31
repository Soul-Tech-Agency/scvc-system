import { focusManager } from "@tanstack/react-query";
import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useToday } from "./use-now";

function openAt(instant: string): string[] {
  vi.setSystemTime(new Date(instant));
  const days: string[] = [];
  renderHook(() => days.push(useToday()));
  return days;
}

describe("useToday", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    focusManager.setFocused(undefined);
    vi.useRealTimers();
  });

  it("turns the day of Brasília by itself, and draws nothing while it is the same", () => {
    const days = openAt("2026-10-18T02:50:30Z");
    act(() => {
      vi.advanceTimersByTime(9 * 60_000);
    });
    expect(days).toEqual(["2026-10-17"]);
    act(() => {
      vi.advanceTimersByTime(60_000);
    });
    expect(days).toEqual(["2026-10-17", "2026-10-18"]);
  });

  it("turns it at once when the person comes back to the page", () => {
    const days = openAt("2026-10-17T22:00:00Z");
    vi.setSystemTime(new Date("2026-10-18T10:00:00Z"));
    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });
    expect(days).toEqual(["2026-10-17", "2026-10-18"]);
  });
});
