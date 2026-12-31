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
import { CORN_2023, CORN_2024, CORN_2025, CORN_2026, aKeptExit, anOldExit } from "../test/old-exits";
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
    {
      ...CORN,
      ...OURS,
      ...CORN_2025,
      before: 60_000_000,
      after: 24_000_000,
      sold_before: 0,
      sold_after: 36_000_000,
      gross_result_before: null,
      gross_result_after: 600_000,
    },
    {
      ...CORN,
      ...OURS,
      ...CORN_2026,
      before: 12_000_000,
      after: 48_000_000,
      sold_before: 90_000_000,
      sold_after: 54_000_000,
      gross_result_before: 1_500_000,
      gross_result_after: 900_000,
    },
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
const HELD: Pick<OldExits, "closings" | "kept_count" | "kept"> = {
  closings: [
    { ...CORN, ...CORN_2023, before: 9_000_000, after: 9_000_000 },
    { ...CORN, ...CORN_2024, before: 15_000_000, after: 0 },
  ],
  kept_count: 2,
  kept: [
    aKeptExit({
      exit: anOldExit({
        ticket_id: "t48050",
        ticket_code: "48050",
        movement_id: "m48050",
        ...OURS,
        quantity: 15_000_000,
        would_leave: [{ ...CORN_2024, quantity: 15_000_000 }],
      }),
      reason: "closed_harvest",
      closed_harvest_id: CORN_2024.harvest_id,
      closed_harvest_name: CORN_2024.harvest_name,
    }),
    aKeptExit({
      exit: anOldExit({
        ticket_id: "t48060",
        ticket_code: "48060",
        movement_id: "m48060",
        would_leave: [{ ...CORN_2023, quantity: 30_000_000 }],
      }),
      reason: "closed_harvest",
      closed_harvest_id: CORN_2023.harvest_id,
      closed_harvest_name: CORN_2023.harvest_name,
    }),
  ],
};

const CHANGES = "2 saídas mudariam de safra";
const BALANCES = "O que muda em cada safra";
const KEPT = "Ficam como estão (2)";
const CLOSINGS = "Fechamentos de safra";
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

const cardsIn = (name: string) =>
  within(screen.getByRole("list", { name })).getAllByRole("listitem").map(text);

const sections = () => screen.getAllByRole("region").map((region) => region.querySelector("h2")?.textContent);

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
    expect(rowsIn(BALANCES)).toEqual([
      ["Safra", "Dono · Produto", "Saldo", "Vendido", "Resultado bruto"],
      [
        "Milho 2025",
        "Estoque da companhia · Milho",
        "de 1.000,00 sc → para 400,00 sc",
        "de 0,00 sc → para 600,00 sc",
        "de —sem resultado → para R$ 6.000,00",
      ],
      [
        "Milho 2026",
        "Estoque da companhia · Milho",
        "de 200,00 sc → para 800,00 sc",
        "de 1.500,00 sc → para 900,00 sc",
        "de R$ 15.000,00 → para R$ 9.000,00",
      ],
      ["Milho 2025", "João · Milho", "de 300,00 sc → para 0,00 sc", "—não informado", "—sem resultado"],
      ["Milho 2026", "João · Milho", "de 100,00 sc → para 400,00 sc", "—não informado", "—sem resultado"],
    ]);
    for (const arrow of screen.getAllByText("→")) expect(arrow).toHaveAttribute("aria-hidden", "true");
    expect(
      screen.getByText(
        "Os números abaixo supõem que todas as saídas acima mudaram. O total de cada dono não muda. Depois de mudar, confira a lista de novo.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "“Vendido” e “Resultado bruto” são só do grão da companhia com safra. O resultado fica “—” enquanto a safra não tem compra e venda com preço.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(CLOSINGS)).toBeNull();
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

  it("says what has no result, what stays the same, and a loss", async () => {
    const load = { ...OURS, quantity: 3_000_000 };
    serve({
      ...NOTHING,
      change_count: 2,
      changes: [
        anOldExit({ ...load, would_leave: [{ harvest_id: null, harvest_name: null, quantity: 3_000_000 }] }),
        anOldExit({ ...load, movement_id: "m48116", would_leave: [{ ...CORN_2025, quantity: 3_000_000 }] }),
      ],
      balances: [
        { ...CORN, ...OURS, harvest_id: null, harvest_name: null, ...NO_SALES, before: 3_000_000, after: 0 },
        {
          ...CORN,
          ...OURS,
          ...CORN_2025,
          before: 6_000_000,
          after: 3_000_000,
          sold_before: 0,
          sold_after: 0,
          gross_result_before: null,
          gross_result_after: null,
        },
        {
          ...CORN,
          ...OURS,
          ...CORN_2026,
          before: 0,
          after: 6_000_000,
          sold_before: 3_000_000,
          sold_after: 0,
          gross_result_before: -12_000,
          gross_result_after: null,
        },
      ],
    });
    renderPage(<OldExitsPage />);

    await screen.findByRole("region", { name: BALANCES });
    expect(rowsIn(BALANCES).slice(1)).toEqual([
      ["Sem safra", "Estoque da companhia · Milho", "de 50,00 sc → para 0,00 sc", "—não informado", "—sem resultado"],
      [
        "Milho 2025",
        "Estoque da companhia · Milho",
        "de 100,00 sc → para 50,00 sc",
        "0,00 sc, sem mudança",
        "—sem resultado",
      ],
      [
        "Milho 2026",
        "Estoque da companhia · Milho",
        "de 0,00 sc → para 100,00 sc",
        "de 50,00 sc → para 0,00 sc",
        "de −R$ 120,00 → para —sem resultado",
      ],
    ]);
  });

  it("shows what each closing keeps and would show, the ones that change first, also with nothing to change", async () => {
    serve({ ...NOTHING, ...HELD });
    renderPage(<OldExitsPage />);

    expect(await screen.findByText(NONE)).toBeInTheDocument();
    expect(sections()).toEqual([KEPT, CLOSINGS]);
    expect(rowsIn(KEPT).map((row) => row[3])).toEqual([
      "Motivo",
      "A safra Milho 2024 está fechada.",
      "A safra Milho 2023 está fechada.",
    ]);
    expect(rowsIn(CLOSINGS)).toEqual([
      ["Safra", "Produto", "Estoque da companhia"],
      ["Milho 2024", "Milho", "de 250,00 sc → para 0,00 sc"],
      ["Milho 2023", "Milho", "150,00 sc, sem mudança"],
    ]);
    expect(
      screen.getByText(
        "O fechamento guarda o primeiro número e não muda. O segundo é o que ele mostraria se a safra fosse fechada de novo hoje, com as saídas mudadas.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button")).toBeNull();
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
    expect(sections()).toEqual([KEPT]);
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
    expect(cardsIn("Saídas que mudariam de safra")).toEqual([
      "02/10/2026 · Ticket 48101João · MilhoHoje: Milho 2026Passaria a ser: 300,00 sc de Milho 2025 e 200,00 sc de Milho 2026",
      "05/11/2026 · Ticket 48115Estoque da companhia · MilhoHoje: Milho 2026Passaria a ser: 600,00 sc de Milho 2025",
    ]);
    expect(cardsIn(BALANCES)[2]).toBe("Milho 2025João · MilhoSaldo: de 300,00 sc → para 0,00 sc");
    expect(cardsIn("Ficam como estão")[0]).toBe(
      "10/11/2026 · Ticket 48120Estoque da companhia · MilhoHoje: Milho 2026Só cabem 400,00 sc das 500,00 sc desta carga.",
    );
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("keeps the order at 360 px: the balance, what was sold, the result, and the closings at the end", async () => {
    setViewportWidth(360);
    serve({ ...REPORT, ...HELD });
    renderPage(<OldExitsPage />);

    await screen.findByRole("region", { name: CHANGES });
    expect(sections()).toEqual([CHANGES, BALANCES, KEPT, CLOSINGS]);
    expect(cardsIn(BALANCES)).toEqual([
      "Milho 2025Estoque da companhia · MilhoSaldo: de 1.000,00 sc → para 400,00 scVendido: de 0,00 sc → para 600,00 scResultado bruto: de —sem resultado → para R$ 6.000,00",
      "Milho 2026Estoque da companhia · MilhoSaldo: de 200,00 sc → para 800,00 scVendido: de 1.500,00 sc → para 900,00 scResultado bruto: de R$ 15.000,00 → para R$ 9.000,00",
      "Milho 2025João · MilhoSaldo: de 300,00 sc → para 0,00 sc",
      "Milho 2026João · MilhoSaldo: de 100,00 sc → para 400,00 sc",
    ]);
    expect(cardsIn(CLOSINGS)).toEqual([
      "Milho 2024MilhoEstoque da companhia: de 250,00 sc → para 0,00 sc",
      "Milho 2023MilhoEstoque da companhia: 150,00 sc, sem mudança",
    ]);
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
