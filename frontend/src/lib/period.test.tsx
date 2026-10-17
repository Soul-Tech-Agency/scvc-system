import { act, renderHook, waitFor } from "@testing-library/react";
import {
  NuqsTestingAdapter,
  type OnUrlUpdateFunction,
} from "nuqs/adapters/testing";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import {
  periodApiParams,
  periodDateParams,
  periodLabel,
  periodPresets,
  periodRange,
  todayInBrasilia,
  usePeriodParams,
  type PeriodValue,
} from "./period";

const TODAY = "2026-10-14";

const preset = (value: PeriodValue["preset"]): PeriodValue => ({
  preset: value,
  from: null,
  to: null,
});

describe("periodPresets", () => {
  it("lists the past presets, with Todo o período only when enabled", () => {
    expect(periodPresets("past")).toEqual([
      "hoje",
      "ontem",
      "7d",
      "30d",
      "mes",
      "mes-passado",
      "personalizado",
    ]);
    expect(periodPresets("past", { allowAll: true })).toEqual([
      "hoje",
      "ontem",
      "7d",
      "30d",
      "mes",
      "mes-passado",
      "todos",
      "personalizado",
    ]);
  });

  it("lists the due-date presets", () => {
    expect(periodPresets("due")).toEqual([
      "hoje",
      "amanha",
      "proximos-7d",
      "proximos-30d",
      "mes",
      "todos",
      "personalizado",
    ]);
  });
});

describe("periodRange", () => {
  it.each([
    ["hoje", "2026-10-14", "2026-10-14"],
    ["ontem", "2026-10-13", "2026-10-13"],
    ["amanha", "2026-10-15", "2026-10-15"],
    ["7d", "2026-10-08", "2026-10-14"],
    ["30d", "2026-09-15", "2026-10-14"],
    ["proximos-7d", "2026-10-14", "2026-10-20"],
    ["proximos-30d", "2026-10-14", "2026-11-12"],
    ["mes", "2026-10-01", "2026-10-31"],
    ["mes-passado", "2026-09-01", "2026-09-30"],
  ] as const)("resolves %s on the day it is used", (value, start, end) => {
    expect(periodRange(preset(value), TODAY)).toEqual({ start, end });
  });

  it("has no dates for the whole period and the typed ones for a custom one", () => {
    expect(periodRange(preset("todos"), TODAY)).toEqual({ start: null, end: null });
    expect(
      periodRange({ preset: "personalizado", from: "2026-10-01", to: "2026-10-05" }, TODAY),
    ).toEqual({ start: "2026-10-01", end: "2026-10-05" });
  });

  it("takes last month across the turn of the year, on its first and last days", () => {
    expect(periodRange(preset("mes-passado"), "2027-01-01")).toEqual({
      start: "2026-12-01",
      end: "2026-12-31",
    });
    expect(periodRange(preset("mes-passado"), "2028-03-31")).toEqual({
      start: "2028-02-01",
      end: "2028-02-29",
    });
  });

  it("knows the end of February", () => {
    expect(periodRange(preset("mes"), "2028-02-10")).toEqual({
      start: "2028-02-01",
      end: "2028-02-29",
    });
  });
});

describe("periodApiParams", () => {
  it("sends the start of the first day and the end of the last, in Brasília", () => {
    expect(periodApiParams(preset("7d"), TODAY)).toEqual({
      from: "2026-10-08T00:00:00.000-03:00",
      to: "2026-10-14T23:59:59.999-03:00",
    });
  });

  it("sends nothing for the whole period", () => {
    expect(periodApiParams(preset("todos"), TODAY)).toEqual({});
  });
});

describe("periodLabel", () => {
  it("names the preset, the dates, or the whole period", () => {
    expect(periodLabel(preset("7d"))).toBe("Últimos 7 dias");
    expect(periodLabel(preset("mes-passado"))).toBe("Mês passado");
    expect(
      periodLabel({ preset: "personalizado", from: "2026-10-01", to: "2026-10-14" }),
    ).toBe("01/10/2026 a 14/10/2026");
    expect(periodLabel(preset("todos"))).toBe("Período: Todo o período");
  });
  it("uses the list's own name for the whole period", () => {
    expect(periodLabel(preset("todos"), "Vencimento")).toBe("Vencimento: Todo o período");
    expect(periodLabel(preset("proximos-7d"), "Vencimento")).toBe("Próximos 7 dias");
  });
});

describe("periodDateParams", () => {
  it("sends the first and the last day as dates, with no time", () => {
    expect(periodDateParams(preset("7d"), TODAY)).toEqual({ from: "2026-10-08", to: "2026-10-14" });
    expect(periodDateParams(preset("mes"), TODAY)).toEqual({ from: "2026-10-01", to: "2026-10-31" });
    expect(periodDateParams(preset("mes-passado"), TODAY)).toEqual({
      from: "2026-09-01",
      to: "2026-09-30",
    });
    expect(
      periodDateParams({ preset: "personalizado", from: "2026-09-01", to: "2026-09-30" }, TODAY),
    ).toEqual({ from: "2026-09-01", to: "2026-09-30" });
  });

  it("sends nothing for the whole period", () => {
    expect(periodDateParams(preset("todos"), TODAY)).toEqual({});
  });
});

describe("todayInBrasilia", () => {
  it("is the calendar day in Brasília", () => {
    expect(todayInBrasilia(new Date("2026-10-15T02:30:00Z"))).toBe("2026-10-14");
  });
});

function wrapperWith(searchParams: string, onUrlUpdate?: OnUrlUpdateFunction) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate}>
        {children}
      </NuqsTestingAdapter>
    );
  };
}

describe("usePeriodParams", () => {
  it("uses the default when the URL has no period", () => {
    const { result } = renderHook(() => usePeriodParams({ defaultPreset: "7d" }), {
      wrapper: wrapperWith(""),
    });

    expect(result.current.value).toEqual(preset("7d"));
  });

  it("reads a custom period from the URL", () => {
    const { result } = renderHook(() => usePeriodParams({ defaultPreset: "hoje" }), {
      wrapper: wrapperWith("?periodo=personalizado&de=2026-10-01&ate=2026-10-05"),
    });

    expect(result.current.value).toEqual({
      preset: "personalizado",
      from: "2026-10-01",
      to: "2026-10-05",
    });
  });

  it("ignores a preset the screen does not offer, and a broken custom period", () => {
    const notOffered = renderHook(() => usePeriodParams({ defaultPreset: "hoje" }), {
      wrapper: wrapperWith("?periodo=todos"),
    });
    const broken = renderHook(() => usePeriodParams({ defaultPreset: "hoje" }), {
      wrapper: wrapperWith("?periodo=personalizado&de=2026-10-05&ate=2026-10-01"),
    });

    expect(notOffered.result.current.value).toEqual(preset("hoje"));
    expect(broken.result.current.value).toEqual(preset("hoje"));
  });

  it("writes periodo, de, and ate to the URL", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const { result } = renderHook(() => usePeriodParams({ defaultPreset: "hoje" }), {
      wrapper: wrapperWith("", onUrlUpdate),
    });

    await act(async () => {
      result.current.setValue({ preset: "personalizado", from: "2026-10-01", to: "2026-10-05" });
    });

    await waitFor(() =>
      expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?periodo=personalizado&de=2026-10-01&ate=2026-10-05"),
    );

    await act(async () => {
      result.current.setValue(preset("hoje"));
    });

    await waitFor(() =>
      expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe(""),
    );
  });
});

describe("the day boundaries in Brasília", () => {
  it("sends the offset the zone had on that day, including the years with summer time", () => {
    expect(periodApiParams({ preset: "personalizado", from: "2026-01-15", to: "2026-01-15" }, TODAY)).toEqual({
      from: "2026-01-15T00:00:00.000-03:00",
      to: "2026-01-15T23:59:59.999-03:00",
    });
    expect(periodApiParams({ preset: "personalizado", from: "2018-12-20", to: "2018-12-20" }, TODAY)).toEqual({
      from: "2018-12-20T00:00:00.000-02:00",
      to: "2018-12-20T23:59:59.999-02:00",
    });
  });

  it("is still the same day at 23:59 in Brasília and already the next one at 00:00", () => {
    expect(todayInBrasilia(new Date("2026-10-15T02:59:59Z"))).toBe("2026-10-14");
    expect(todayInBrasilia(new Date("2026-10-15T03:00:00Z"))).toBe("2026-10-15");
    expect(todayInBrasilia(new Date("2026-12-31T23:30:00-03:00"))).toBe("2026-12-31");
    expect(todayInBrasilia(new Date("2027-01-01T00:30:00-03:00"))).toBe("2027-01-01");
  });

  it("crosses the end of the year and of a month", () => {
    expect(periodRange(preset("7d"), "2027-01-03")).toEqual({ start: "2026-12-28", end: "2027-01-03" });
    expect(periodRange(preset("proximos-7d"), "2026-12-30")).toEqual({ start: "2026-12-30", end: "2027-01-05" });
    expect(periodRange(preset("amanha"), "2026-12-31")).toEqual({ start: "2027-01-01", end: "2027-01-01" });
    expect(periodRange(preset("ontem"), "2026-03-01")).toEqual({ start: "2026-02-28", end: "2026-02-28" });
    expect(periodRange(preset("mes"), "2026-12-15")).toEqual({ start: "2026-12-01", end: "2026-12-31" });
    expect(periodRange(preset("mes"), "2026-02-10")).toEqual({ start: "2026-02-01", end: "2026-02-28" });
    expect(periodRange(preset("30d"), "2028-03-01")).toEqual({ start: "2028-02-01", end: "2028-03-01" });
    expect(periodRange(preset("30d"), "2027-03-01")).toEqual({ start: "2027-01-31", end: "2027-03-01" });
  });
});

describe("usePeriodParams, what the URL can hold", () => {
  const valueFor = (search: string, options: Parameters<typeof usePeriodParams>[0] = { defaultPreset: "30d" }) =>
    renderHook(() => usePeriodParams(options), { wrapper: wrapperWith(search) }).result.current.value;

  it("falls back to the default for each kind of bad value", () => {
    for (const search of [
      "?periodo=xyz",
      "?periodo=",
      "?periodo=HOJE",
      "?periodo=personalizado",
      "?periodo=personalizado&de=2026-10-01",
      "?periodo=personalizado&de=2026-02-30&ate=2026-03-05",
      "?periodo=personalizado&de=01/10/2026&ate=05/10/2026",
      "?periodo=personalizado&de=2026-10-06&ate=2026-10-05",
      "?de=2026-10-01&ate=2026-10-05",
    ]) {
      expect(valueFor(search), search).toEqual(preset("30d"));
    }
  });

  it("accepts a custom period of one day", () => {
    expect(valueFor("?periodo=personalizado&de=2026-10-05&ate=2026-10-05")).toEqual({
      preset: "personalizado",
      from: "2026-10-05",
      to: "2026-10-05",
    });
  });

  it("offers the due-date presets only where the screen asks for them", () => {
    expect(valueFor("?periodo=amanha")).toEqual(preset("30d"));
    expect(valueFor("?periodo=amanha", { defaultPreset: "hoje", kind: "due" })).toEqual(preset("amanha"));
    expect(valueFor("?periodo=ontem", { defaultPreset: "hoje", kind: "due" })).toEqual(preset("hoje"));
    expect(valueFor("?periodo=todos", { defaultPreset: "hoje", allowAll: true })).toEqual(preset("todos"));
  });

  it("drops de and ate from the URL when a preset replaces a custom period", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const { result } = renderHook(() => usePeriodParams({ defaultPreset: "30d" }), {
      wrapper: wrapperWith("?periodo=personalizado&de=2026-10-01&ate=2026-10-05", onUrlUpdate),
    });

    await act(async () => {
      result.current.setValue(preset("7d"));
    });

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?periodo=7d"));
  });

  it("goes back to page 1 when the period changes", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const { result } = renderHook(() => usePeriodParams({ defaultPreset: "hoje" }), {
      wrapper: wrapperWith("?pagina=3", onUrlUpdate),
    });

    await act(async () => {
      result.current.setValue(preset("7d"));
    });

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?periodo=7d"));
  });
});
