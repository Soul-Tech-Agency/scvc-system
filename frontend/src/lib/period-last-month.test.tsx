import { act, renderHook, waitFor } from "@testing-library/react";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import {
  PERIOD_PRESETS,
  PERIOD_PRESET_LABELS,
  periodApiParams,
  periodDateParams,
  periodPresets,
  periodRange,
  usePeriodParams,
  type PeriodValue,
} from "./period";

const lastMonth: PeriodValue = { preset: "mes-passado", from: null, to: null };

function wrapperWith(searchParams: string, onUrlUpdate?: OnUrlUpdateFunction) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
        {children}
      </NuqsTestingAdapter>
    );
  };
}

describe("Mês passado, the first to the last day of the previous calendar month", () => {
  it.each([
    ["the first day of a month", "2026-10-01", "2026-09-01", "2026-09-30"],
    ["the last day of a month", "2026-10-31", "2026-09-01", "2026-09-30"],
    ["the middle of a month", "2026-10-14", "2026-09-01", "2026-09-30"],
    ["the first day of January, into December of the year before", "2027-01-01", "2026-12-01", "2026-12-31"],
    ["the first day of March of a common year", "2026-03-01", "2026-02-01", "2026-02-28"],
    ["the first day of March of a leap year", "2028-03-01", "2028-02-01", "2028-02-29"],
    ["the last day of March, into a short February", "2027-03-31", "2027-02-01", "2027-02-28"],
    ["a month after a 31-day month", "2026-12-15", "2026-11-01", "2026-11-30"],
    ["the first day of February", "2026-02-01", "2026-01-01", "2026-01-31"],
  ])("on %s (%s) is %s to %s", (_name, today, start, end) => {
    expect(periodRange(lastMonth, today)).toEqual({ start, end });
  });

  it("sends dates, with no time, to the lists that filter by day", () => {
    expect(periodDateParams(lastMonth, "2026-10-01")).toEqual({ from: "2026-09-01", to: "2026-09-30" });
  });

  it("sends the instants of Brasília time, from the start of the first day to the end of the last", () => {
    expect(periodApiParams(lastMonth, "2026-10-14")).toEqual({
      from: "2026-09-01T00:00:00.000-03:00",
      to: "2026-09-30T23:59:59.999-03:00",
    });
  });

  it("is named in words, after Este mês", () => {
    expect(PERIOD_PRESET_LABELS["mes-passado"]).toBe("Mês passado");
    const past = periodPresets("past");
    expect(past.indexOf("mes-passado")).toBe(past.indexOf("mes") + 1);
    expect(periodPresets("past", { allowAll: true }).at(-2)).toBe("todos");
  });

  it("is a value of the URL parameter", () => {
    expect(PERIOD_PRESETS).toContain("mes-passado");
  });

  it("is not in the due-date set, which looks forward", () => {
    expect(periodPresets("due")).not.toContain("mes-passado");
    expect(periodPresets("due", { allowAll: true })).not.toContain("mes-passado");
  });
});

describe("Mês passado in the address of a list", () => {
  it("is read from the URL by a list of the past", () => {
    const { result } = renderHook(() => usePeriodParams({ defaultPreset: "mes" }), {
      wrapper: wrapperWith("?periodo=mes-passado"),
    });

    expect(result.current.value).toEqual(lastMonth);
    expect(result.current.apiParams("2026-10-14")).toEqual({
      from: "2026-09-01T00:00:00.000-03:00",
      to: "2026-09-30T23:59:59.999-03:00",
    });
  });

  it("ignores stray dates in the URL", () => {
    const { result } = renderHook(() => usePeriodParams({ defaultPreset: "mes" }), {
      wrapper: wrapperWith("?periodo=mes-passado&de=2026-01-01&ate=2026-01-31"),
    });

    expect(result.current.value).toEqual(lastMonth);
  });

  it("is ignored by a list of due dates, which falls back to its default", () => {
    const { result } = renderHook(() => usePeriodParams({ defaultPreset: "proximos-7d", kind: "due" }), {
      wrapper: wrapperWith("?periodo=mes-passado"),
    });

    expect(result.current.value).toEqual({ preset: "proximos-7d", from: null, to: null });
  });

  it("is written to the URL when chosen, and leaves it when the default comes back", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const { result } = renderHook(() => usePeriodParams({ defaultPreset: "7d" }), {
      wrapper: wrapperWith("", onUrlUpdate),
    });

    act(() => result.current.setValue(lastMonth));
    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?periodo=mes-passado"));

    act(() => result.current.setValue({ preset: "7d", from: null, to: null }));
    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe(""));
  });
});
