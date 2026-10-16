import { focusManager } from "@tanstack/react-query";
import { configure, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { aBoardPrice } from "../test/factories";
import { renderPage, serveBoardPrices } from "../test/helpers";
import { BoardPricesPage } from "./board-prices-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

afterEach(() => {
  vi.useRealTimers();
  focusManager.setFocused(undefined);
});

describe("Lousa: Em vigor agora", () => {
  it("asks for the lousa in effect at the moment it is read again, not at the moment the page opened", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const prices = serveBoardPrices(() => [aBoardPrice()]);
    renderPage(<BoardPricesPage />);
    await screen.findByRole("table", { name: "Lousa em vigor agora" });
    const first = prices.queries.filter((query) => query.has("in_effect_at"));
    expect(first.length).toBeGreaterThan(0);
    const openedAt = Date.parse(first[0]?.get("in_effect_at") ?? "");

    await vi.advanceTimersByTimeAsync(10 * 60_000);
    focusManager.setFocused(false);
    focusManager.setFocused(true);
    await waitFor(() => {
      const all = prices.queries.filter((query) => query.has("in_effect_at"));
      expect(all.length).toBeGreaterThan(first.length);
    });
    const latest = prices.queries.filter((query) => query.has("in_effect_at")).at(-1);
    const readAt = Date.parse(latest?.get("in_effect_at") ?? "");
    expect(readAt - openedAt).toBeGreaterThanOrEqual(9 * 60_000);
  });
});
