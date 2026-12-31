import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { GrainMerchantExitLine, GrainMerchantExits } from "@/lib/records/farm-exits";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { apiError } from "../test/grain-debts";
import { renderPage } from "../test/helpers";
import { FarmExitsPage } from "./farm-exits-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const LAST_30_DAYS = { from: "2026-12-12T00:00:00.000-03:00", to: "2027-01-10T23:59:59.999-03:00" };
const LAST_7_DAYS = { ...LAST_30_DAYS, from: "2027-01-04T00:00:00.000-03:00" };
const FAILURE = "Não foi possível carregar as saídas na cerealista.";

function aLine(overrides: Partial<GrainMerchantExitLine> = {}): GrainMerchantExitLine {
  return {
    day: "2027-01-10",
    product_name: "Soja",
    quantity: 30_000_000,
    by_ticket: true,
    ticket_code: "4521",
    undone: false,
    ...overrides,
  };
}

function aMerchant(overrides: Partial<GrainMerchantExits> = {}): GrainMerchantExits {
  return {
    name: "Cerealista Exemplo",
    status: "ok",
    recent_count: 0,
    standing_count: 0,
    more: false,
    lines: [],
    totals: [],
    ...overrides,
  };
}

function serve(merchants: GrainMerchantExits[]) {
  const asked: Record<string, string>[] = [];
  server.use(
    http.get("/movements/at-grain-merchants", ({ request, response }) => {
      asked.push(Object.fromEntries(new URL(request.url).searchParams));
      return response(200).json({ data: merchants });
    }),
  );
  return asked;
}

function openPage(options: Parameters<typeof renderPage>[1] = {}) {
  return renderPage(<FarmExitsPage />, { company: aCompany({ kind: "farm" }), ...options });
}

const text = (element: Element) => (element.textContent ?? "").replace(/\u00a0/g, " ");

async function chooseLast7Days() {
  await userEvent.click(screen.getByRole("button", { name: "Período: Últimos 30 dias" }));
  await userEvent.click(await screen.findByRole("radio", { name: "Últimos 7 dias" }));
}

describe("FarmExitsPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2027-01-10T15:00:00Z"));
  });

  afterEach(() => {
    vi.useRealTimers();
    setViewportWidth(1280);
  });

  it("opens on the last 30 days, with one block per cerealista and how each load left", async () => {
    const asked = serve([
      aMerchant({
        lines: [
          aLine(),
          aLine({ day: "2027-01-09", quantity: 6_000_000, by_ticket: false, ticket_code: null }),
          aLine({ day: "2027-01-08", product_name: "Milho", quantity: 12_000_000, ticket_code: null, undone: true }),
        ],
      }),
      aMerchant({ name: "Armazém Modelo", lines: [aLine({ ticket_code: "77" })] }),
    ]);
    openPage();

    const table = await screen.findByRole("table", { name: "Saídas em Cerealista Exemplo" });
    expect(within(table).getAllByRole("row").map((row) => [...row.children].map(text))).toEqual([
      ["Dia", "Produto", "Ticket", "Peso"],
      ["10/01/2027", "Soja", "Ticket 4521", "30.000 kg (500,00 sc)"],
      ["09/01/2027", "Soja", "Retirada sem ticket", "6.000 kg (100,00 sc)"],
      ["08/01/2027", "Milho", "Por ticketDesfeita", "12.000 kg (200,00 sc)"],
    ]);
    expect(within(screen.getByRole("region", { name: "Armazém Modelo" })).getByText("Ticket 77")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Só para conferência: nada foi lançado na fazenda. O que a cerealista comprou não aparece aqui.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link")).toBeNull();
    expect(asked).toEqual([LAST_30_DAYS]);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows the API's total of each product, and none where nothing stands", async () => {
    serve([
      aMerchant({
        lines: [aLine()],
        totals: [
          { product_name: "Milho", quantity: 600_000 },
          { product_name: "Soja", quantity: 36_000_000 },
        ],
      }),
      aMerchant({ name: "Armazém Modelo", lines: [aLine({ undone: true })] }),
    ]);
    openPage();

    expect(text(await screen.findByText(/^Total do período:/))).toBe(
      "Total do período: Milho 600 kg (10,00 sc) · Soja 36.000 kg (600,00 sc)",
    );
  });

  it("shows the total of the whole period past 100 lines too", async () => {
    serve([aMerchant({ more: true, lines: [aLine()], totals: [{ product_name: "Soja", quantity: 3_030_000_000 }] })]);
    openPage();

    expect(
      await screen.findByText(
        "Mostrando as 100 saídas mais recentes; o total é do período inteiro. Escolha um período menor para ver as outras.",
      ),
    ).toBeInTheDocument();
    expect(text(screen.getByText(/^Total do período:/))).toBe("Total do período: Soja 3.030.000 kg (50.500,00 sc)");
  });

  it("says whom to ask, without a figure and without saying whether anything left", async () => {
    const asked = serve([
      aMerchant({ status: "forbidden", recent_count: null, standing_count: null }),
      aMerchant({ name: "Armazém Modelo", status: "partner_removed", recent_count: null }),
      aMerchant({ name: "Silo Exemplo", status: "document_mismatch", recent_count: null }),
    ]);
    const { queryClient } = openPage({ membership: restrictedTo("movement:read") });

    expect(text(await screen.findByRole("region", { name: "Cerealista Exemplo" }))).toBe(
      "Cerealista ExemploPara ver as saídas em Cerealista Exemplo, peça acesso ao dono.",
    );
    expect(text(screen.getByRole("region", { name: "Armazém Modelo" }))).toBe(
      "Armazém ModeloO cadastro da fazenda na cerealista foi removido.",
    );
    expect(text(screen.getByRole("region", { name: "Silo Exemplo" }))).toBe(
      "Silo ExemploO cadastro da fazenda nesta cerealista está com outro documento.",
    );

    await chooseLast7Days();
    await waitFor(() => expect(asked).toEqual([LAST_30_DAYS, LAST_7_DAYS]));
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("says no cerealista is linked, and to the owner who can link one", async () => {
    serve([]);
    const owner = openPage();
    expect(
      await screen.findByRole("heading", { level: 2, name: "Nenhuma cerealista vinculada." }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Quem cria o vínculo é o dono da cerealista, em "Dados da companhia"\.$/),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button")).toBeNull();
    owner.unmount();

    openPage({ membership: restrictedTo("movement:read") });
    expect(await screen.findByText("Nenhuma cerealista vinculada.")).toBeInTheDocument();
    expect(screen.queryByText(/Quem cria o vínculo/)).toBeNull();
  });

  it("says nothing left in the period, and to look further back", async () => {
    serve([aMerchant()]);
    openPage();

    expect(
      await screen.findByText("Nenhuma saída neste período. Escolha um período maior para ver as anteriores."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/^Total do período/)).toBeNull();
  });

  it("reads another period and dims the last lines meanwhile", async () => {
    let release: () => void = () => {};
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    let calls = 0;
    server.use(
      http.get("/movements/at-grain-merchants", async ({ response }) => {
        calls += 1;
        if (calls > 1) await gate;
        return response(200).json({ data: [aMerchant({ lines: [aLine()] })] });
      }),
    );
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    openPage({ onUrlUpdate });
    expect(await screen.findByRole("table")).not.toHaveAttribute("aria-busy");
    expect(screen.queryByText("1 saída no período.")).toBeNull();

    await chooseLast7Days();
    await waitFor(() => expect(screen.getByRole("table")).toHaveAttribute("aria-busy", "true"));
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?periodo=7d");
    expect(screen.queryByText("1 saída no período.")).toBeNull();
    release();

    expect(await screen.findByText("1 saída no período.")).toHaveAttribute("role", "status");
    expect(screen.getByRole("table")).not.toHaveAttribute("aria-busy");
  });

  it.each([
    [
      "the loads of every cerealista",
      [aMerchant({ lines: [aLine(), aLine()] }), aMerchant({ name: "Armazém Modelo", lines: [aLine()] })],
      "3 saídas no período.",
    ],
    [
      "that there are more than the 100 shown",
      [aMerchant({ more: true, lines: Array.from({ length: 100 }, () => aLine()) })],
      "Mais de 100 saídas no período.",
    ],
    ["that nothing left", [aMerchant()], "Nenhuma saída neste período."],
  ])("announces %s after the period changes", async (_what, merchants, said) => {
    serve(merchants);
    openPage();
    await screen.findByRole("region", { name: "Cerealista Exemplo" });
    expect(screen.queryByText(said)).toBeNull();

    await chooseLast7Days();

    expect(await screen.findByText(said)).toHaveAttribute("role", "status");
  });

  it("never shows a failed reading as empty, and tries again", async () => {
    let failing = true;
    server.use(
      http.get("/movements/at-grain-merchants", ({ response }) =>
        failing
          ? response.untyped(apiError(500, "internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: [aMerchant({ lines: [aLine()] })] }),
      ),
    );
    openPage();

    expect(await screen.findByText(FAILURE)).toBeInTheDocument();
    expect(screen.queryByText(/^Nenhuma/)).toBeNull();
    failing = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("table")).toBeInTheDocument();
    expect(screen.queryByText(FAILURE)).toBeNull();
  });

  it("says the page isn't allowed when the API refuses it", async () => {
    server.use(
      http.get("/movements/at-grain-merchants", ({ response }) =>
        response.untyped(apiError(403, "forbidden", "Recusado.")),
      ),
    );
    openPage();

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("asks nothing for who can't see the movements", () => {
    const asked = serve([aMerchant({ lines: [aLine()] })]);
    const { queryClient } = openPage({ membership: restrictedTo("stock_balance:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(queryClient.isFetching()).toBe(0);
    expect(asked).toEqual([]);
  });

  it("lists each load on a phone, with the day and the product first", async () => {
    setViewportWidth(320);
    serve([aMerchant({ lines: [aLine(), aLine({ undone: true, ticket_code: null })] })]);
    openPage();

    const list = await screen.findByRole("list", { name: "Saídas em Cerealista Exemplo" });
    expect(within(list).getAllByRole("listitem").map(text)).toEqual([
      "10/01/2027 · Soja30.000 kg (500,00 sc)Ticket 4521",
      "10/01/2027 · Soja30.000 kg (500,00 sc)Por ticketDesfeita",
    ]);
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
