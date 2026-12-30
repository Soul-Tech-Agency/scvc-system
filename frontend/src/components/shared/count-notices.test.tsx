import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Toaster } from "@/components/ui/sonner";
import { ticketKeys } from "@/features/weighing/api/keys";
import type { CompanyKind } from "@/lib/navigation";
import { GATHER_MS, forgetNoticeSounds } from "@/lib/notice-sound";
import { POSSIBLE_DUPLICATES_KEY } from "@/lib/records/possible-duplicates";
import { NEGATIVE_NOTICE_PARAMS, stockBalanceKeys } from "@/lib/records/stock-balances";
import { aCompany, aStockBalance } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { COUNT_REFRESH_MS } from "./count-notices";
import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CLERK = restrictedTo("ticket:read", "stock_balance:read");

const empty = (total: number) => ({ data: [], meta: { page: 1, per_page: 1, total } });
const seen = (index: number) => ({
  product_id: "01960000-0000-7000-8000-0000000000d1",
  owner_id: `01960000-0000-7000-8000-0000000000a${index}`,
  harvest_id: null,
  quantity: -700 - index,
});
const owing = (total: number) => ({
  data: Array.from({ length: total }, (_, index) => aStockBalance({ ...seen(index), negative: true })),
  meta: { page: 1, per_page: 100, total },
});

function serveCounts(duplicates: number, negatives: number, singleDiscounts = 0) {
  const asked = { tickets: [] as string[], balances: [] as string[] };
  server.use(
    http.get("/tickets", ({ request, response }) => {
      if (new URL(request.url).searchParams.has("single_discount_waiting")) {
        return response(200).json(empty(singleDiscounts));
      }
      asked.tickets.push(new URL(request.url).search);
      return response(200).json(empty(duplicates));
    }),
    http.get("/stock-balances", ({ request, response }) => {
      asked.balances.push(new URL(request.url).search);
      return response(200).json(owing(negatives));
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
      exclude_dismissed: "true",
      per_page: "100",
    });
  });

  it("lead to the tickets with one discount or none that wait to be checked", async () => {
    serveCounts(0, 0, 2);
    renderBell();

    await openBell("Avisos: 1");

    expect(
      screen.getByRole("link", { name: /^Tickets: ?Tickets com desconto para conferir, 2\. ?Confira se não faltou algum$/ }),
    ).toHaveAttribute("href", "/balanca/tickets?desconto=conferir&periodo=todos");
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
    const key = stockBalanceKeys.list(NEGATIVE_NOTICE_PARAMS);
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

  it("hide the negative balances for the person, sending the balances seen, and focus the next card", async () => {
    let negatives = 2;
    const sent: unknown[] = [];
    serveCounts(1, 0);
    server.use(
      http.get("/stock-balances", ({ response }) => response(200).json(owing(negatives))),
      http.post("/stock-balances/dismiss-negative", async ({ request, response }) => {
        sent.push(await request.json());
        negatives = 0;
        return response(200).json({ data: { dismissed: 2 } });
      }),
    );
    renderBell();
    await openBell("Avisos: 2");
    expect(screen.queryByRole("button", { name: /^Estou ciente: Possível/ })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Estou ciente: Saldos negativos" }));

    expect(await screen.findByText("Aviso escondido para você.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Saldos negativos")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("link", { name: /Possível ticket repetido/ })).toHaveFocus());
    expect(sent).toEqual([{ balances: [seen(0), seen(1)] }]);
  });

  it("give the focus to the title when the last card is hidden", async () => {
    let negatives = 1;
    server.use(
      http.get("/stock-balances", ({ response }) => response(200).json(owing(negatives))),
      http.post("/stock-balances/dismiss-negative", ({ response }) => {
        negatives = 0;
        return response(200).json({ data: { dismissed: 1 } });
      }),
    );
    renderBell();
    await openBell("Avisos: 1");

    await userEvent.click(screen.getByRole("button", { name: "Estou ciente: Saldo negativo" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Avisos" })).toHaveFocus());
  });

  it("keep the card, with the new count, when the server refuses", async () => {
    let negatives = 1;
    server.use(
      http.get("/stock-balances", ({ response }) => response(200).json(owing(negatives))),
      http.post("/stock-balances/dismiss-negative", ({ response }) => {
        negatives = 2;
        return response(409).json({ error: { code: "conflict", message: "Conflito.", field: null } });
      }),
    );
    renderBell();
    await openBell("Avisos: 1");

    await userEvent.click(screen.getByRole("button", { name: "Estou ciente: Saldo negativo" }));

    expect(await screen.findByText("Não foi possível esconder o aviso. Tente de novo.")).toBeInTheDocument();
    expect(await screen.findByText("Saldos negativos")).toBeInTheDocument();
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
