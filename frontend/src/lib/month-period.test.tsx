import { act, renderHook, waitFor } from "@testing-library/react";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";

import {
  monthApiParams,
  monthPeriodLabel,
  monthPeriodPresets,
  monthRange,
  useMonthPeriodParams,
} from "./month-period";

function wrapperWith(searchParams: string, onUrlUpdate?: OnUrlUpdateFunction) {
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate}>
        {children}
      </NuqsTestingAdapter>
    );
  };
}

describe("the months filter (6.2)", () => {
  it("offers its presets, with Todo o período only where the screen enables it", () => {
    expect(monthPeriodPresets()).toEqual(["mes", "mes-passado", "3m", "6m", "ano", "personalizado"]);
    expect(monthPeriodPresets({ allowAll: true })).toContain("todos");
  });

  it("resolves each preset to months", () => {
    const current = "2026-02";
    const range = (preset: Parameters<typeof monthRange>[0]["preset"]) =>
      monthRange({ preset, from: null, to: null }, current);
    expect(range("mes")).toEqual({ start: "2026-02", end: "2026-02" });
    expect(range("mes-passado")).toEqual({ start: "2026-01", end: "2026-01" });
    expect(range("3m")).toEqual({ start: "2025-12", end: "2026-02" });
    expect(range("6m")).toEqual({ start: "2025-09", end: "2026-02" });
    expect(range("ano")).toEqual({ start: "2026-01", end: "2026-02" });
    expect(range("todos")).toEqual({ start: null, end: null });
  });

  it("sends from_month and to_month, and nothing for the whole period", () => {
    expect(monthApiParams({ preset: "3m", from: null, to: null }, "2026-10")).toEqual({
      from_month: "2026-08",
      to_month: "2026-10",
    });
    expect(monthApiParams({ preset: "todos", from: null, to: null }, "2026-10")).toEqual({});
  });

  it("names the period in words or in months", () => {
    expect(monthPeriodLabel({ preset: "3m", from: null, to: null })).toBe("Últimos 3 meses");
    expect(monthPeriodLabel({ preset: "personalizado", from: "2026-07", to: "2026-09" })).toBe(
      "07/2026 a 09/2026",
    );
    expect(monthPeriodLabel({ preset: "todos", from: null, to: null })).toBe("Meses: Todo o período");
  });

  it("reads periodo, mes_de, and mes_ate from the address", () => {
    const { result } = renderHook(() => useMonthPeriodParams({ defaultPreset: "mes" }), {
      wrapper: wrapperWith("?periodo=personalizado&mes_de=2026-07&mes_ate=2026-09"),
    });
    expect(result.current.value).toEqual({ preset: "personalizado", from: "2026-07", to: "2026-09" });
    expect(result.current.apiParams("2026-10")).toEqual({ from_month: "2026-07", to_month: "2026-09" });
  });

  it("falls back to the default for a broken or not offered period", () => {
    const backwards = renderHook(() => useMonthPeriodParams({ defaultPreset: "mes" }), {
      wrapper: wrapperWith("?periodo=personalizado&mes_de=2026-09&mes_ate=2026-07"),
    });
    const all = renderHook(() => useMonthPeriodParams({ defaultPreset: "mes" }), {
      wrapper: wrapperWith("?periodo=todos"),
    });
    expect(backwards.result.current.value.preset).toBe("mes");
    expect(all.result.current.value.preset).toBe("mes");
  });

  it("writes the choice to the address, dropping the default and the page", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const { result } = renderHook(() => useMonthPeriodParams({ defaultPreset: "mes" }), {
      wrapper: wrapperWith("?pagina=3", onUrlUpdate),
    });

    await act(async () => {
      result.current.setValue({ preset: "personalizado", from: "2026-01", to: "2026-03" });
    });

    await waitFor(() =>
      expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe(
        "?periodo=personalizado&mes_de=2026-01&mes_ate=2026-03",
      ),
    );
  });
});
