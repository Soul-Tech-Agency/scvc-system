import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Toaster } from "@/components/ui/sonner";
import { aTicket } from "@/features/weighing/test/factories";
import type { CompanyKind } from "@/lib/navigation";
import { GATHER_MS, forgetNoticeSounds } from "@/lib/notice-sound";
import { forgetNoticeTones } from "@/lib/notice-tones";
import { SUMMARY_REFRESH_MS } from "@/lib/records/scale-review-summary";
import { SINGLE_DISCOUNTS_KEY } from "@/lib/records/single-discount-tickets";
import { NEGATIVE_NOTICE_PARAMS, stockBalanceKeys, type StockBalance } from "@/lib/records/stock-balances";
import { installAudio } from "@/test/audio";
import { aCompany, aStockBalance } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { COUNT_REFRESH_MS } from "./count-notices";
import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CLERK = restrictedTo("ticket:read", "stock_balance:read");

const FIRST_WEIGHED_AT = "2026-12-29T09:00:00-03:00";
const waiting = (total: number) => ({
  data: total > 0 ? [aTicket({ second_weighing_at: FIRST_WEIGHED_AT })] : [],
  meta: { page: 1, per_page: 1, total },
});
const seen = (index: number) => ({
  product_id: "01960000-0000-7000-8000-0000000000d1",
  owner_id: `01960000-0000-7000-8000-0000000000a${index}`,
  harvest_id: null,
  quantity: -700 - index,
});
const producer = (index: number) => aStockBalance({ ...seen(index), negative: true });
const ownStock = aStockBalance({ owner_id: null, quantity: -900, negative: true });
const balancesOf = (data: StockBalance[], total = data.length) => ({ data, meta: { page: 1, per_page: 100, total } });
const owing = (total: number) => balancesOf(Array.from({ length: total }, (_, index) => producer(index)));

function serveCounts(singleDiscounts: number, negatives: number) {
  const asked = { tickets: [] as string[], balances: [] as string[] };
  server.use(
    http.get("/tickets", ({ request, response }) => {
      asked.tickets.push(new URL(request.url).search);
      return response(200).json(waiting(singleDiscounts));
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

async function settle(): Promise<void> {
  await act(() => new Promise((resolve) => setTimeout(resolve, GATHER_MS + 200)));
}

async function closeToasts(): Promise<void> {
  act(() => void toast.dismiss());
  await waitFor(() => expect(screen.queryByRole("button", { name: "Ver avisos" })).not.toBeInTheDocument());
}

async function openWith(balances: StockBalance[], total = balances.length) {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-29T12:00:00Z") });
  serveCounts(2, 0);
  server.use(http.get("/stock-balances", ({ response }) => response(200).json(balancesOf(balances, total))));
  const { queryClient } = renderBell();
  const balancesKey = stockBalanceKeys.list(NEGATIVE_NOTICE_PARAMS);
  await waitFor(() => {
    expect(queryClient.getQueryData(balancesKey)).toBeDefined();
    expect(queryClient.getQueryData(SINGLE_DISCOUNTS_KEY)).toBeDefined();
  });
  const read = (key: readonly unknown[], data: unknown) => {
    vi.setSystemTime(Date.now() + 60_000);
    act(() => void queryClient.setQueryData(key, data));
  };
  return {
    balances: (next: StockBalance[], nextTotal?: number) => read(balancesKey, balancesOf(next, nextTotal)),
    tickets: (next: number, newest: string) =>
      read(SINGLE_DISCOUNTS_KEY, { total: next, newestAt: Date.parse(newest) }),
  };
}

describe("the notices that count a list", () => {
  beforeEach(() => resetNavigation());

  afterEach(() => {
    act(() => void toast.dismiss());
    forgetNoticeSounds();
    forgetNoticeTones();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("lead to the lists they counted, each in its category", async () => {
    const asked = serveCounts(3, 2);
    renderBell();

    await openBell("Avisos: 2");

    expect(
      screen.getByRole("link", { name: /^Tickets: ?Tickets com desconto para conferir, 3\. ?Confira se não faltou algum$/ }),
    ).toHaveAttribute("href", "/balanca/tickets?desconto=conferir&periodo=todos");
    expect(
      screen.getByRole("link", { name: /^Estoque: ?Saldos negativos, 2\. ?Há saldo abaixo de zero$/ }),
    ).toHaveAttribute("href", "/estoque/saldos?negativo=sim&safra=todas");
    expect(screen.getByRole("button", { name: "Estoque 1" })).toBeInTheDocument();
    expect(asked.tickets.map((search) => Object.fromEntries(new URLSearchParams(search)))).toEqual([
      { single_discount_waiting: "true", per_page: "1" },
    ]);
    expect(Object.fromEntries(new URLSearchParams(asked.balances[0]))).toEqual({
      negative: "true",
      exclude_closed_harvests: "true",
      exclude_dismissed: "true",
      per_page: "100",
    });
  });

  it("say one in the singular", async () => {
    serveCounts(1, 1);
    renderBell();

    await openBell("Avisos: 2");

    expect(screen.getByText("Ticket com desconto para conferir")).toBeInTheDocument();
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

  it("tell of the company's own stock when a producer is already below zero, and say so in the card", async () => {
    const read = await openWith([producer(0)]);
    await settle();
    expect(screen.queryByRole("button", { name: "Ver avisos" })).not.toBeInTheDocument();

    read.balances([producer(0), ownStock]);

    expect(await screen.findByText("Estoque da companhia abaixo de zero.")).toBeInTheDocument();
    await openBell("Avisos: 2");
    expect(screen.getByRole("link", { name: /Saldos negativos, 2\. ?O estoque da companhia está abaixo de zero$/ })).toBeInTheDocument();
  });

  it("tell of a new balance also when another leaves at the same time, and never again of the one that stays", async () => {
    const read = await openWith([producer(0), producer(1)]);

    read.balances([producer(1), producer(2)]);
    expect(await screen.findByText("Saldos negativos.")).toBeInTheDocument();
    await closeToasts();

    read.balances([producer(1), { ...producer(2), quantity: -9_000 }]);
    await settle();
    read.balances([producer(2)]);
    await settle();
    expect(screen.queryByRole("button", { name: "Ver avisos" })).not.toBeInTheDocument();
  });

  it("do not take for new what only came into the first hundred", async () => {
    const all = Array.from({ length: 102 }, (_, index) => aStockBalance({ ...producer(0), owner_id: `owner-${index}` }));
    const read = await openWith(all.slice(0, 100), 101);

    read.balances(all.slice(1, 101), 101);
    await settle();
    read.balances(all.slice(1, 101));
    await settle();
    expect(screen.queryByRole("button", { name: "Ver avisos" })).not.toBeInTheDocument();

    read.balances(all.slice(1, 101), 101);
    expect(await screen.findByText("Saldos negativos.")).toBeInTheDocument();
  });

  it("do not repeat the balance that another tab showed", async () => {
    const read = await openWith([producer(0)]);
    const otherTab = new BroadcastChannel("avisos-na-tela");
    const { product_id, harvest_id } = ownStock;
    const key = `${aCompany().id}:stock-negative-own:${product_id}::${harvest_id}`;
    otherTab.postMessage([{ key, count: 1, at: Date.now() }]);
    await settle();

    read.balances([producer(0), ownStock]);
    await settle();
    expect(screen.queryByRole("button", { name: "Ver avisos" })).not.toBeInTheDocument();

    read.balances([producer(0), ownStock, { ...ownStock, product_id: "01960000-0000-7000-8000-0000000000d2" }]);
    expect(await screen.findByText("Estoque da companhia abaixo de zero.")).toBeInTheDocument();
    otherTab.close();
  });

  it("tell, with the sound, of a newer ticket with one discount or none, also when another is approved meanwhile", async () => {
    const { tones } = installAudio();
    const read = await openWith([]);
    fireEvent.click(document.body);

    read.tickets(2, "2026-12-29T09:20:00-03:00");
    expect(await screen.findByText("Tickets com desconto para conferir.")).toBeInTheDocument();
    await waitFor(() => expect(tones).toEqual(["notice"]));
    await closeToasts();

    read.tickets(1, FIRST_WEIGHED_AT);
    await settle();
    expect(screen.queryByRole("button", { name: "Ver avisos" })).not.toBeInTheDocument();
    expect(tones).toEqual(["notice"]);

    read.tickets(2, FIRST_WEIGHED_AT);
    expect(await screen.findByText("Tickets com desconto para conferir.")).toBeInTheDocument();
    await waitFor(() => expect(tones).toEqual(["notice", "notice"]));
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
    expect(screen.queryByRole("button", { name: /^Estou ciente: Ticket/ })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Estou ciente: Saldos negativos" }));

    expect(await screen.findByText("Aviso escondido para você.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Saldos negativos")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("link", { name: /Ticket com desconto para conferir/ })).toHaveFocus());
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

  it("read the tickets every 30 seconds, like the other lists of the scale, and the balances every 5 minutes", async () => {
    expect(COUNT_REFRESH_MS).toBe(300_000);
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    const asked = serveCounts(1, 1);
    renderBell();
    await screen.findByRole("button", { name: "Avisos: 2" });

    await act(async () => void vi.advanceTimersByTime(SUMMARY_REFRESH_MS + 100));
    await vi.waitFor(() => expect(asked.tickets).toHaveLength(2));
    expect(asked.balances).toHaveLength(1);

    await act(async () => void vi.advanceTimersByTime(COUNT_REFRESH_MS));
    await vi.waitFor(() => expect(asked.balances).toHaveLength(2));
  });
});
