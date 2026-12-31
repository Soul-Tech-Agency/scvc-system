import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { ResidueReportData, ResidueReportProduct } from "../api/residue-report";
import type { ResidueSetting } from "../api/residue-settings";
import { apiError } from "../test/grain-debts";
import { renderPage } from "../test/helpers";
import { ResidueReport } from "./residue-report";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const DECEMBER = "de 01/12/2026 a 31/12/2026";
const NOTHING_YET = "Nenhum movimento de resíduo neste período. Escolha outro período. O resíduo da limpeza aparece aqui quando for lançado no estoque.";
const NEVER_PRODUCED = "Nenhum resíduo da limpeza foi lançado ainda.";
const NOTHING_MOVED = "Nenhum movimento de resíduo neste período. Escolha outro período.";
const PRODUCT_STILL = "Sem movimento neste período.";
const CLOSING_HINT = "Não desconta o resíduo que um parceiro levou e ainda deve.";

const corn: ResidueSetting = {
  grain_product_id: "milho",
  grain_product_name: "Milho",
  residue_product_id: "quirera",
  residue_product_name: "Quirera",
};
const soybean: ResidueSetting = {
  grain_product_id: "soja",
  grain_product_name: "Soja",
  residue_product_id: null,
  residue_product_name: null,
};

function figures(overrides: Partial<ResidueReportProduct> = {}): ResidueReportProduct {
  return {
    product_id: "quirera",
    product_name: "Quirera",
    removed: false,
    opening: 0,
    produced: 0,
    bought: 0,
    sold: 0,
    donated: 0,
    without_buyer: 0,
    used: 0,
    corrections: 0,
    other: 0,
    closing: 0,
    ...overrides,
  };
}

const moved = figures({
  opening: 7_200_000,
  produced: 900_000,
  sold: 3_000_000,
  donated: 600_000,
  without_buyer: 1_200_000,
  used: 120_000,
  corrections: -60_000,
  other: 120_000,
  closing: 3_240_000,
});

function serve(answer: (query: URLSearchParams) => Partial<ResidueReportData>): string[] {
  const asked: string[] = [];
  server.use(
    http.get("/residue-report", ({ request, response }) => {
      const url = new URL(request.url);
      asked.push(url.search);
      return response(200).json({ data: { ever_produced: true, products: [], ...answer(url.searchParams) } });
    }),
  );
  return asked;
}

const text = (element: Element) => (element.textContent ?? "").replace(/\u00a0/g, " ");

function lines(table: HTMLElement): string[][] {
  return within(table)
    .getAllByRole("row")
    .map((row) => [...row.children].map(text));
}

async function choosePeriod(from: string, to: string) {
  await userEvent.click(screen.getByRole("button", { name: from }));
  await userEvent.click(await screen.findByRole("radio", { name: to }));
}

describe("ResidueReport", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-12-15T15:00:00Z"));
  });

  afterEach(() => vi.useRealTimers());

  it("shows this month's lines, each with its sign, down to the balance they add up to", async () => {
    const asked = serve(() => ({ products: [moved] }));
    renderPage(<ResidueReport settings={[corn, soybean]} />);

    const table = await screen.findByRole("table", { name: `Movimento de Quirera ${DECEMBER}` });
    expect(lines(table)).toEqual([
      ["Saldo no início", "120,00 sc7.200 kg"],
      ["Produzido na limpeza", "+15,00 sc+900 kg"],
      ["Comprado ou lançado à mão", "0,00 sc0 kg"],
      [
        "VendidoA carga vendida não gera conta a receber: lance o valor em Contas a receber.",
        "−50,00 sc−3.000 kg",
      ],
      ["Doado", "−10,00 sc−600 kg"],
      [
        "Saiu pela balança sem compradorO ticket saiu sem cliente vinculado. Pode ser uma venda.",
        "−20,00 sc−1.200 kg",
      ],
      ["Usado ou perdido", "−2,00 sc−120 kg"],
      ["Correções", "−1,00 sc−60 kg"],
      ["Outros movimentosPor exemplo, a transferência para outra companhia.", "+2,00 sc+120 kg"],
      [`Saldo no fim${CLOSING_HINT}`, "54,00 sc3.240 kg"],
    ]);
    expect(within(table).getAllByRole("rowheader")).toHaveLength(10);
    expect(asked).toEqual(["?from=2026-12-01&to=2026-12-31"]);

    expect(screen.getByRole("heading", { level: 2, name: "Movimento do resíduo" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 3, name: "Quirera" })).toBeInTheDocument();
    expect(screen.getByText("Recebe o resíduo de: Milho")).toBeInTheDocument();
    expect(screen.getByText(/^Só o estoque da companhia\./)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver Dívidas de grão" })).toHaveAttribute(
      "href",
      "/estoque/dividas-de-grao",
    );
    for (const missing of [NOTHING_YET, NEVER_PRODUCED, NOTHING_MOVED, PRODUCT_STILL]) {
      expect(screen.queryByText(missing)).toBeNull();
    }
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("explains a line only when it has a figure, and always what the last balance leaves out", async () => {
    serve(() => ({ products: [figures({ opening: 60_000, used: 120_000, closing: -60_000 })] }));
    renderPage(<ResidueReport settings={[corn]} />);

    const rows = lines(await screen.findByRole("table"));
    expect(rows[3]).toEqual(["Vendido", "0,00 sc0 kg"]);
    expect(rows[5]).toEqual(["Saiu pela balança sem comprador", "0,00 sc0 kg"]);
    expect(rows[8]).toEqual(["Outros movimentos", "0,00 sc0 kg"]);
    expect(rows[9]).toEqual([`Saldo no fim${CLOSING_HINT}`, "−1,00 sc−60 kg"]);
  });

  it("names every grain that goes into a product now, and marks the removed one", async () => {
    const removed = figures({ product_id: "antiga", product_name: "Quirera antiga", removed: true, opening: 60_000, closing: 60_000 });
    serve(() => ({ products: [moved, removed] }));
    renderPage(<ResidueReport settings={[corn, { ...soybean, residue_product_id: "quirera" }]} />);

    expect(await screen.findByText("Recebe o resíduo de: Milho e Soja")).toBeInTheDocument();
    expect(screen.getAllByText(/^Recebe o resíduo de/)).toHaveLength(1);
    expect(screen.getByRole("heading", { level: 3, name: "Quirera antiga (removido)" })).toBeInTheDocument();
    expect(screen.getAllByText(PRODUCT_STILL)).toHaveLength(1);
    expect(screen.getAllByRole("table")).toHaveLength(2);
  });

  it("says nothing was recorded yet, and tells the owner without a product to choose one", async () => {
    serve(() => ({ ever_produced: false, products: [figures()] }));
    const { unmount } = renderPage(<ResidueReport settings={[corn]} />);
    expect(await screen.findByText(NOTHING_YET)).toBeInTheDocument();
    expect(screen.queryByRole("table")).toBeNull();
    unmount();

    const owner = renderPage(<ResidueReport settings={[soybean]} />);
    expect(
      await screen.findByText(`${NOTHING_YET} Escolha acima o produto que recebe o resíduo.`),
    ).toBeInTheDocument();
    owner.unmount();

    renderPage(<ResidueReport settings={[soybean]} />, {
      membership: restrictedTo("product:read", "movement:read", "stock_balance:read"),
    });
    expect(await screen.findByText(NOTHING_YET)).toBeInTheDocument();
  });

  it("says no cleaning was recorded above the figures typed by hand", async () => {
    serve(() => ({ ever_produced: false, products: [figures({ bought: 600_000, closing: 600_000 })] }));
    renderPage(<ResidueReport settings={[corn]} />);

    expect(await screen.findByText(NEVER_PRODUCED)).toBeInTheDocument();
    expect(lines(screen.getByRole("table"))[2]).toEqual(["Comprado ou lançado à mão", "+10,00 sc+600 kg"]);
  });

  it("says a period had no movement, with the balances only when there are any", async () => {
    let products = [figures({ opening: 600_000, closing: 600_000 })];
    serve(() => ({ products }));
    const { unmount } = renderPage(<ResidueReport settings={[corn]} />);
    expect(await screen.findByText(NOTHING_MOVED)).toBeInTheDocument();
    expect(lines(screen.getByRole("table"))[0]).toEqual(["Saldo no início", "10,00 sc600 kg"]);
    expect(screen.queryByText(PRODUCT_STILL)).toBeNull();
    unmount();

    products = [figures()];
    renderPage(<ResidueReport settings={[corn]} />);
    expect(await screen.findByText(NOTHING_MOVED)).toBeInTheDocument();
    expect(screen.queryByRole("table")).toBeNull();
  });

  it("reads another period, dims the last figures meanwhile, and announces the new ones", async () => {
    let release: () => void = () => {};
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const asked: string[] = [];
    server.use(
      http.get("/residue-report", async ({ request, response }) => {
        asked.push(new URL(request.url).search);
        if (asked.length > 1) await gate;
        return response(200).json({ data: { ever_produced: true, products: [moved] } });
      }),
    );
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    renderPage(<ResidueReport settings={[corn]} />, { onUrlUpdate });
    const busy = () => screen.getByRole("table").closest("[aria-busy='true']");
    await screen.findByRole("table");
    expect(busy()).toBeNull();
    expect(screen.queryByText(/atualizado$/)).toBeNull();

    await choosePeriod("Período: Este mês", "Mês passado");
    await waitFor(() => expect(asked).toEqual(["?from=2026-12-01&to=2026-12-31", "?from=2026-11-01&to=2026-11-30"]));
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?periodo=mes-passado");
    expect(busy()).not.toBeNull();
    expect(screen.queryByText(/atualizado$/)).toBeNull();
    release();

    expect(await screen.findByText("Relatório de 01/11/2026 a 30/11/2026 atualizado")).toHaveAttribute("role", "status");
    expect(busy()).toBeNull();
  });

  it("puts a refused period under the filter and hides the last figures", async () => {
    const refusal = "Escolha um período de até um ano.";
    server.use(
      http.get("/residue-report", ({ request, response }) =>
        new URL(request.url).searchParams.get("from") === "2026-12-01"
          ? response(200).json({ data: { ever_produced: true, products: [moved] } })
          : response.untyped(apiError(422, "invalid", refusal, { field: "to" })),
      ),
    );
    renderPage(<ResidueReport settings={[corn]} />);
    await screen.findByRole("table");

    await choosePeriod("Período: Este mês", "Personalizado");
    await userEvent.type(screen.getByRole("textbox", { name: "De" }), "01012025");
    await userEvent.type(screen.getByRole("textbox", { name: "Até" }), "31122026{Enter}");

    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Período: 01/01/2025 a 31/12/2026" })).toHaveAccessibleDescription(
        refusal,
      ),
    );
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.queryByRole("button", { name: "Tentar de novo" })).toBeNull();
  });

  it("shows the API's message when the reading fails, and tries again", async () => {
    let failing = true;
    server.use(
      http.get("/residue-report", ({ response }) =>
        failing
          ? response.untyped(apiError(500, "internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: { ever_produced: true, products: [moved] } }),
      ),
    );
    renderPage(<ResidueReport settings={[corn]} />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    failing = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("table")).toBeInTheDocument();
    expect(screen.queryByText("Erro interno. Tente novamente.")).toBeNull();
  });

  it("says the report isn't allowed when the API refuses it", async () => {
    server.use(
      http.get("/residue-report", ({ response }) => response.untyped(apiError(403, "forbidden", "Recusado."))),
    );
    renderPage(<ResidueReport settings={[corn]} />);

    expect(await screen.findByText("Você não tem permissão para ver o relatório.")).toBeInTheDocument();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it.each([["movement:read"], ["stock_balance:read"]])(
    "draws and asks nothing for who only has %s",
    async (permission) => {
      const asked = serve(() => ({ products: [moved] }));
      const { container } = renderPage(<ResidueReport settings={[corn]} />, {
        membership: restrictedTo("product:read", permission),
      });

      expect(container).toBeEmptyDOMElement();
      expect(asked).toEqual([]);
    },
  );
});
