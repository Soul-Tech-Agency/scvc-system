import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Toaster } from "@/components/ui/sonner";
import { ticketKeys } from "@/features/weighing/api/keys";
import type { CompanyKind } from "@/lib/navigation";
import { GATHER_MS, forgetNoticeSounds } from "@/lib/notice-sound";
import { POSSIBLE_DUPLICATES_KEY } from "@/lib/records/possible-duplicates";
import { NEGATIVE_COUNT_PARAMS, stockBalanceKeys } from "@/lib/records/stock-balances";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { COUNT_REFRESH_MS } from "./count-notices";
import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CLERK = restrictedTo("ticket:read", "stock_balance:read");

const empty = (total: number) => ({ data: [], meta: { page: 1, per_page: 1, total } });

function serveCounts(duplicates: number, negatives: number) {
  const asked = { tickets: [] as string[], balances: [] as string[] };
  server.use(
    http.get("/tickets", ({ request, response }) => {
      asked.tickets.push(new URL(request.url).search);
      return response(200).json(empty(duplicates));
    }),
    http.get("/stock-balances", ({ request, response }) => {
      asked.balances.push(new URL(request.url).search);
      return response(200).json(empty(negatives));
    }),
  );
  return asked;
}

function renderBell(membership = CLERK, kind: CompanyKind = "grain_merchant") {
  return renderInCompany(
    <>
      <NoticeBell kind={kind} membership={membership} />
      <Toaster customAriaLabel="Notificações" />
    </>,
    { company: aCompany({ kind }), membership },
  );
}

async function openBell(name: string) {
  await userEvent.click(await screen.findByRole("button", { name }));
}

describe("the notices that count a list", () => {
  beforeEach(() => resetNavigation());

  afterEach(() => {
    act(() => void toast.dismiss());
    forgetNoticeSounds();
    vi.useRealTimers();
  });

  it("lead to the lists they counted, each in its category", async () => {
    const asked = serveCounts(3, 2);
    renderBell();

    await openBell("Avisos: 2");

    expect(
      screen.getByRole("link", { name: /^Tickets: ?Possíveis tickets repetidos, 3\. ?Confira antes de lançar$/ }),
    ).toHaveAttribute("href", "/balanca/tickets?situacao=conferir_duplicado&periodo=todos");
    expect(
      screen.getByRole("link", { name: /^Estoque: ?Saldos negativos, 2\. ?Há saldo abaixo de zero$/ }),
    ).toHaveAttribute("href", "/estoque/saldos?negativo=sim&safra=todas");
    expect(screen.getByRole("button", { name: "Estoque 1" })).toBeInTheDocument();
    expect(Object.fromEntries(new URLSearchParams(asked.tickets[0]))).toEqual({
      possible_duplicate: "true",
      per_page: "1",
    });
    expect(Object.fromEntries(new URLSearchParams(asked.balances[0]))).toEqual({
      negative: "true",
      exclude_closed_harvests: "true",
      per_page: "1",
    });
  });

  it("say one in the singular", async () => {
    serveCounts(1, 1);
    renderBell();

    await openBell("Avisos: 2");

    expect(screen.getByText("Possível ticket repetido")).toBeInTheDocument();
    expect(screen.getByText("Saldo negativo")).toBeInTheDocument();
  });

  it("ask nothing that the person cannot read", async () => {
    const asked = serveCounts(3, 2);
    renderBell(restrictedTo("ticket:read"));

    await screen.findByRole("button", { name: "Avisos: 1" });
    expect(asked.balances).toEqual([]);
  });

  it("show only the balances on a farm, which has no scale", async () => {
    const asked = serveCounts(3, 2);
    renderBell(CLERK, "farm");

    await openBell("Avisos: 1");
    expect(screen.getByText("Saldos negativos")).toBeInTheDocument();
    expect(asked.tickets).toEqual([]);
  });

  it("show a toast when the card appears, and not when its number goes up", async () => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-29T12:00:00Z") });
    serveCounts(0, 0);
    const { queryClient } = renderBell();
    const key = stockBalanceKeys.list(NEGATIVE_COUNT_PARAMS);
    await waitFor(() => {
      expect(queryClient.getQueryData(key)).toBeDefined();
      expect(queryClient.getQueryData(POSSIBLE_DUPLICATES_KEY)).toBeDefined();
    });
    const next = (negatives: number) => {
      vi.setSystemTime(Date.now() + 60_000);
      act(() => void queryClient.setQueryData(key, empty(negatives)));
    };

    next(1);
    expect(await screen.findByText("Saldo negativo.")).toBeInTheDocument();
    act(() => void toast.dismiss());
    await waitFor(() => expect(screen.queryByText("Saldo negativo.")).not.toBeInTheDocument());

    next(2);
    await act(() => new Promise((resolve) => setTimeout(resolve, GATHER_MS + 200)));
    expect(await screen.findByRole("button", { name: "Avisos: 1" })).toBeInTheDocument();
    expect(screen.queryByText("Saldos negativos.")).not.toBeInTheDocument();
  });

  it("are read again every 5 minutes, not every minute", async () => {
    expect(COUNT_REFRESH_MS).toBe(300_000);
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    const asked = serveCounts(1, 1);
    renderBell();
    await screen.findByRole("button", { name: "Avisos: 2" });

    await act(async () => {
      vi.advanceTimersByTime(COUNT_REFRESH_MS - 1_000);
      await new Promise((resolve) => setTimeout(resolve, 100));
    });
    expect([asked.tickets.length, asked.balances.length]).toEqual([1, 1]);

    await act(async () => void vi.advanceTimersByTime(2_000));
    await vi.waitFor(() => expect([asked.tickets.length, asked.balances.length]).toEqual([2, 2]));
  });

  it("share the count of the Tickets page", () => {
    expect(POSSIBLE_DUPLICATES_KEY).toEqual(ticketKeys.count("conferir_duplicado"));
  });
});
