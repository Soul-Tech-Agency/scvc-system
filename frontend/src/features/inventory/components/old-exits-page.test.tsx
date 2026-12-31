import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { oldExitKeys, type OldExits } from "../api/old-exits";
import { apiError } from "../test/grain-debts";
import { renderPage } from "../test/helpers";
import { CORN_2025, CORN_2026, aKeptExit, anOldExit } from "../test/old-exits";
import { OldExitsPage } from "./old-exits-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const OURS = { owner_id: null, owner_name: null };
const JOAO = { owner_id: "joao", owner_name: "João" };
const CORN = { product_id: "milho", product_name: "Milho" };
const NO_SALES = { sold_before: null, sold_after: null, gross_result_before: null, gross_result_after: null };

const REPORT: OldExits = {
  change_count: 2,
  changes: [
    anOldExit(),
    anOldExit({
      ticket_id: "t48115",
      ticket_code: "48115",
      movement_id: "m48115",
      day: "2026-11-05",
      ...OURS,
      quantity: 36_000_000,
      would_leave: [{ ...CORN_2025, quantity: 36_000_000 }],
    }),
  ],
  balances: [
    { ...CORN, ...OURS, ...CORN_2025, ...NO_SALES, before: 60_000_000, after: 24_000_000 },
    { ...CORN, ...OURS, ...CORN_2026, ...NO_SALES, before: 12_000_000, after: 48_000_000 },
    { ...CORN, ...JOAO, ...CORN_2025, ...NO_SALES, before: 18_000_000, after: 0 },
    { ...CORN, ...JOAO, ...CORN_2026, ...NO_SALES, before: 6_000_000, after: 24_000_000 },
  ],
  closings: [],
  kept_count: 2,
  kept: [
    aKeptExit({
      exit: anOldExit({
        ticket_id: "t48120",
        ticket_code: "48120",
        movement_id: "m48120",
        day: "2026-11-10",
        ...OURS,
        would_leave: [],
      }),
      reason: "partial",
      fits: 24_000_000,
    }),
    aKeptExit({
      exit: anOldExit({
        ticket_id: "t48130",
        ticket_code: "48130",
        movement_id: "m48130",
        day: "2026-11-12",
        ...OURS,
        quantity: 24_000_000,
        would_leave: [{ ...CORN_2025, quantity: 24_000_000 }],
      }),
      contracts: [{ ...CORN_2026, number: "901/2026" }],
    }),
  ],
};
const NOTHING: OldExits = { change_count: 0, changes: [], balances: [], closings: [], kept_count: 0, kept: [] };

const CHANGES = "2 saídas mudariam de safra";
const KEPT = "Ficam como estão (2)";
const NONE = "Nenhuma saída antiga mudaria de safra.";

function serve(report: OldExits) {
  const asked: string[] = [];
  server.use(
    http.get("/movements/old-exits", ({ request, response }) => {
      asked.push(new URL(request.url).search);
      return response(200).json({ data: report });
    }),
  );
  return asked;
}

const text = (element: Element) => (element.textContent ?? "").replace(/\u00a0/g, " ");

function rowsIn(name: string) {
  return within(screen.getByRole("region", { name }))
    .getAllByRole("row")
    .map((row) => [...row.children].map(text));
}

describe("OldExitsPage", () => {
  beforeEach(resetNavigation);
  afterEach(() => setViewportWidth(1280));

  it("shows which exits would change harvest, each balance before and after, and which stay", async () => {
    const asked = serve(REPORT);
    renderPage(<OldExitsPage />);

    await screen.findByRole("region", { name: CHANGES });
    expect(rowsIn(CHANGES)).toEqual([
      ["Dia · Ticket", "Dono · Produto", "Hoje", "Passaria a ser"],
      [
        "02/10/2026 · Ticket 48101",
        "João · Milho",
        "Milho 2026",
        "300,00 sc de Milho 2025 e 200,00 sc de Milho 2026",
      ],
      ["05/11/2026 · Ticket 48115", "Estoque da companhia · Milho", "Milho 2026", "600,00 sc de Milho 2025"],
    ]);
    expect(rowsIn("O que muda em cada safra")).toEqual([
      ["Safra", "Dono · Produto", "Saldo"],
      ["Milho 2025", "Estoque da companhia · Milho", "1.000,00 sc → 400,00 scde 1.000,00 sc para 400,00 sc"],
      ["Milho 2026", "Estoque da companhia · Milho", "200,00 sc → 800,00 scde 200,00 sc para 800,00 sc"],
      ["Milho 2025", "João · Milho", "300,00 sc → 0,00 scde 300,00 sc para 0,00 sc"],
      ["Milho 2026", "João · Milho", "100,00 sc → 400,00 scde 100,00 sc para 400,00 sc"],
    ]);
    expect(screen.getByText("1.000,00 sc → 400,00 sc")).toHaveAttribute("aria-hidden", "true");
    expect(
      screen.getByText(
        "Com todas mudadas. O total de cada dono não muda. Depois de mudar, confira a lista de novo.",
      ),
    ).toBeInTheDocument();
    expect(rowsIn(KEPT)).toEqual([
      ["Dia · Ticket", "Dono · Produto", "Hoje", "Motivo"],
      [
        "10/11/2026 · Ticket 48120",
        "Estoque da companhia · Milho",
        "Milho 2026",
        "Só cabem 400,00 sc das 500,00 sc desta carga.",
      ],
      [
        "12/11/2026 · Ticket 48130",
        "Estoque da companhia · Milho",
        "Milho 2026",
        "A venda está no contrato 901/2026, da safra Milho 2026.",
      ],
    ]);
    expect(screen.getByRole("link", { name: "Ticket 48101" })).toHaveAttribute("href", "/balanca/tickets/t48101");
    expect(screen.getByRole("link", { name: "Ticket 48130" })).toHaveAttribute("href", "/balanca/tickets/t48130");
    expect(screen.queryByText(/^Mostrando as/)).toBeNull();
    expect(asked).toEqual([""]);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("only shows: says that nothing was changed, and has nothing to press", async () => {
    serve(REPORT);
    renderPage(<OldExitsPage />);

    await screen.findByRole("region", { name: CHANGES });
    expect(
      screen.getByText("Esta lista só mostra. Nenhuma saída foi mudada. Ainda não dá para mudar por aqui."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button")).toBeNull();
    expect(screen.queryByRole("checkbox")).toBeNull();
  });

  it.each([
    ["how many would change", REPORT, CHANGES],
    ["that none would", NOTHING, NONE],
  ])("tells who listens to the screen, when the count arrives, %s", async (_what, report, said) => {
    serve(report);
    renderPage(<OldExitsPage />);

    const status = screen.getByText("Contando as saídas…");
    expect(status).toHaveAttribute("role", "status");
    await waitFor(() => expect(status).toHaveTextContent(said));
  });

  it("speaks of one exit alone", async () => {
    serve({ ...REPORT, change_count: 1, changes: [anOldExit()] });
    renderPage(<OldExitsPage />);

    expect(await screen.findByRole("region", { name: "1 saída mudaria de safra" })).toBeInTheDocument();
  });

  it("says that nothing would change, and still shows what stays", async () => {
    serve({ ...NOTHING, kept_count: 2, kept: REPORT.kept });
    const page = renderPage(<OldExitsPage />);
    expect(await screen.findByText(NONE)).toBeInTheDocument();
    expect(screen.getAllByRole("region").map((region) => region.querySelector("h2")?.textContent)).toEqual([KEPT]);
    page.unmount();

    serve(NOTHING);
    renderPage(<OldExitsPage />);
    expect(await screen.findByText(NONE)).toBeInTheDocument();
    expect(screen.queryByRole("region")).toBeNull();
  });

  it("pages each list by itself, in the address, and says when the answer has only the oldest", async () => {
    serve({
      ...REPORT,
      change_count: 730,
      changes: Array.from({ length: 45 }, (_, index) =>
        anOldExit({ movement_id: `m${index}`, ticket_code: String(50_001 + index) }),
      ),
    });
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    renderPage(<OldExitsPage />, { onUrlUpdate });

    const changes = await screen.findByRole("region", { name: "730 saídas mudariam de safra" });
    expect(within(changes).getAllByRole("link")).toHaveLength(20);
    expect(within(changes).getByText("Mostrando as 45 mais antigas.")).toBeInTheDocument();
    expect(screen.getAllByText(/^Mostrando as/)).toHaveLength(1);

    await userEvent.click(within(changes).getByRole("button", { name: "Ir para a próxima página" }));

    expect(await within(changes).findByRole("link", { name: "Ticket 50021" })).toBeInTheDocument();
    expect(within(changes).queryByRole("link", { name: "Ticket 50001" })).toBeNull();
    expect(rowsIn(KEPT)).toHaveLength(3);
    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?pagina=2"));
  });

  it("counts again each time it opens, and never shows the last count meanwhile", async () => {
    const asked = serve(REPORT);
    const first = renderPage(<OldExitsPage />);
    expect(screen.getByText("Contando as saídas…")).toBeInTheDocument();
    await screen.findByRole("region", { name: CHANGES });
    expect(screen.queryByText("Contando as saídas…")).toBeNull();
    first.unmount();
    await waitFor(() => expect(first.queryClient.getQueryData(oldExitKeys.all)).toBeUndefined());

    renderPage(<OldExitsPage />, { queryClient: first.queryClient });
    expect(screen.getByText("Contando as saídas…")).toBeInTheDocument();
    expect(screen.queryByRole("region")).toBeNull();
    await screen.findByRole("region", { name: CHANGES });
    expect(asked).toHaveLength(2);
  });

  it("never shows a failed count as empty, and tries again", async () => {
    let failing = true;
    server.use(
      http.get("/movements/old-exits", ({ response }) =>
        failing
          ? response.untyped(apiError(500, "internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: REPORT }),
      ),
    );
    renderPage(<OldExitsPage />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.queryByText(NONE)).toBeNull();
    failing = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("region", { name: CHANGES })).toBeInTheDocument();
  });

  it("asks nothing for a member, whatever they may do", () => {
    const asked = serve(REPORT);
    const { queryClient } = renderPage(<OldExitsPage />, {
      membership: restrictedTo("harvest:read", "movement:read", "stock_balance:read", "finance_report:read"),
    });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(queryClient.isFetching()).toBe(0);
    expect(asked).toEqual([]);
  });

  it("says the page isn't allowed when the API refuses it", async () => {
    server.use(
      http.get("/movements/old-exits", ({ response }) => response.untyped(apiError(403, "forbidden", "Recusado."))),
    );
    renderPage(<OldExitsPage />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows each line as a card on a phone, with the same words", async () => {
    setViewportWidth(320);
    serve(REPORT);
    renderPage(<OldExitsPage />);

    await screen.findByRole("region", { name: CHANGES });
    const cardsIn = (name: string) =>
      within(screen.getByRole("list", { name })).getAllByRole("listitem").map(text);
    expect(cardsIn("Saídas que mudariam de safra")).toEqual([
      "02/10/2026 · Ticket 48101João · MilhoHoje: Milho 2026Passaria a ser: 300,00 sc de Milho 2025 e 200,00 sc de Milho 2026",
      "05/11/2026 · Ticket 48115Estoque da companhia · MilhoHoje: Milho 2026Passaria a ser: 600,00 sc de Milho 2025",
    ]);
    expect(cardsIn("O que muda em cada safra")[2]).toBe(
      "Milho 2025João · Milho300,00 sc → 0,00 scde 300,00 sc para 0,00 sc",
    );
    expect(cardsIn("Ficam como estão")[0]).toBe(
      "10/11/2026 · Ticket 48120Estoque da companhia · MilhoHoje: Milho 2026Só cabem 400,00 sc das 500,00 sc desta carga.",
    );
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
