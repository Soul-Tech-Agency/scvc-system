import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aPartner, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { PRODUCER_ID } from "../test/factories";
import { lastQuery, renderPage, servePartners } from "../test/helpers";
import {
  FUNRURAL_ID,
  aTotal,
  aWithheldAmount,
  aWithholdingGuide,
  aWithholdingTax,
  servePurchaseWithholdings,
  serveWithholdingGuides,
  serveWithholdingTaxes,
} from "../test/withholdings";
import { WithholdingsPage } from "./withholdings-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const TITLE = "Guias do período";
const LIST = "Impostos retidos no período";
const WHOLE = "As guias somam todas as compras do mês, mesmo com a lista filtrada.";
const SECOND_ID = "01960000-0000-7000-8000-0000000004b2";
const THIRD_ID = "01960000-0000-7000-8000-0000000004b3";

const paid = aWithholdingGuide({ paid: 48_900, open: 0, difference: 16_300, status: "settled" });
const emptied = aWithholdingGuide({
  title_id: SECOND_ID,
  description: "Funrural retido em 11/2026 (guia 2)",
  number: 2,
  original: 16_300,
  reversed: 16_300,
  open: 0,
  status: "reversed",
});
const reduced = aWithholdingGuide({
  title_id: THIRD_ID,
  description: "Funrural retido em 11/2026 (guia 3)",
  number: 3,
  original: 29_340,
  reversed: 9_780,
  open: 19_560,
});

function plain(element: Element): string {
  return (element.textContent ?? "").replace(/\u00a0/g, " ");
}

function nothingLoading() {
  return waitFor(() => expect(document.querySelector("[aria-busy='true']")).toBeNull());
}

describe("WithholdingsPage: the guides of the period (#155)", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/financeiro/impostos-retidos");
    serveWithholdingTaxes([aWithholdingTax()]);
    servePartners([aPartner({ id: PRODUCER_ID, name: "Pedro" })]);
    servePurchaseWithholdings(() => [aWithheldAmount()], [aTotal()]);
  });

  it("shows each guide with its four figures, and counts only what is in force (AC-34)", async () => {
    const guides = serveWithholdingGuides(() => [paid, emptied, reduced]);
    renderPage(<WithholdingsPage />);

    const table = await screen.findByRole("table", { name: TITLE });
    expect(within(table).getAllByRole("row").map((row) => [...row.querySelectorAll("th, td")].map(plain))).toEqual([
      ["Guia", "Valor original", "Estornado", "Pago", "A pagar", "Situação"],
      ["Funrural retido em 11/2026", "R$ 489,00", "R$ 0,00", "R$ 489,00", "R$ 0,00", "PagaR$ 163,00 a mais"],
      ["Funrural retido em 11/2026 (guia 2)", "R$ 163,00", "R$ 163,00", "R$ 0,00", "R$ 0,00", "Estornada"],
      ["Funrural retido em 11/2026 (guia 3)", "R$ 293,40", "R$ 97,80", "R$ 0,00", "R$ 195,60", "Em aberto"],
      ["Em vigor no mês: R$ 684,60", "R$ 489,00", "R$ 195,60", "3 guias, 1 estornada"],
    ]);
    expect(within(table).getByRole("link", { name: "Funrural retido em 11/2026 (guia 3)" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${THIRD_ID}`,
    );
    expect(within(table).getByRole("rowheader", { name: "Funrural retido em 11/2026" })).toBeInTheDocument();
    expect([...lastQuery(guides).keys()]).toEqual(["from", "to"]);
    expect(screen.queryByText(WHOLE)).not.toBeInTheDocument();
  });

  it("follows the period and the tax, and says when the total is of more than one month", async () => {
    const guides = serveWithholdingGuides(() => [aWithholdingGuide({ overdue: true })]);
    renderPage(<WithholdingsPage />, {
      searchParams: `?periodo=personalizado&de=2026-10-01&ate=2026-11-30&imposto=${FUNRURAL_ID}`,
    });

    const table = await screen.findByRole("table", { name: TITLE });
    expect(Object.fromEntries(lastQuery(guides))).toEqual({
      from: "2026-10-01",
      to: "2026-11-30",
      tax_id: FUNRURAL_ID,
    });
    expect(plain(within(table).getAllByRole("row")[2])).toBe("Em vigor no período: R$ 489,00R$ 0,00R$ 489,001 guia");
    expect(within(table).getByText("Vencida")).toBeInTheDocument();
    expect(screen.queryByText(WHOLE)).not.toBeInTheDocument();
  });

  it.each([
    ["producer", `?produtor=${PRODUCER_ID}`],
    ["situation", "?situacao=withheld"],
  ])("never cuts a guide by the %s of the list, and says so (AC-38)", async (_filter, searchParams) => {
    const guides = serveWithholdingGuides(() => [paid]);
    renderPage(<WithholdingsPage />, { searchParams });

    expect(await screen.findByText(WHOLE)).toBeInTheDocument();
    expect([...lastQuery(guides).keys()]).toEqual(["from", "to"]);
  });

  it("isn't drawn by the date of the purchase, nor asked for", async () => {
    const guides = serveWithholdingGuides(() => [paid]);
    renderPage(<WithholdingsPage />, { searchParams: "?por=compra" });

    await screen.findByRole("table", { name: LIST });
    expect(screen.queryByRole("heading", { name: TITLE })).not.toBeInTheDocument();
    expect(guides.queries).toHaveLength(0);
  });

  it("isn't drawn nor asked for without the permission to read the contas", async () => {
    const guides = serveWithholdingGuides(() => [paid]);
    renderPage(<WithholdingsPage />, { membership: restrictedTo("purchase:read") });

    await screen.findByRole("table", { name: LIST });
    expect(screen.queryByRole("heading", { name: TITLE })).not.toBeInTheDocument();
    expect(guides.queries).toHaveLength(0);
  });

  it("isn't drawn when the period has no guide", async () => {
    const guides = serveWithholdingGuides(() => []);
    renderPage(<WithholdingsPage />);

    await screen.findByRole("table", { name: LIST });
    await waitFor(() => expect(guides.queries).toHaveLength(1));
    await nothingLoading();
    expect(screen.queryByRole("heading", { name: TITLE })).not.toBeInTheDocument();
  });

  it.each([403, 404])("isn't drawn when the API answers %i", async (status) => {
    let asked = 0;
    server.use(
      http.get("/purchase-withholdings/guides", ({ response }) => {
        asked += 1;
        return response.untyped(Response.json(errorBody("refused", "Registro não encontrado."), { status }));
      }),
    );
    renderPage(<WithholdingsPage />);

    await screen.findByRole("table", { name: LIST });
    await waitFor(() => expect(asked).toBe(1));
    await nothingLoading();
    expect(screen.queryByRole("heading", { name: TITLE })).not.toBeInTheDocument();
    expect(screen.queryByText("Registro não encontrado.")).not.toBeInTheDocument();
  });

  it("keeps the list working while the guides load and when they fail, and tries again", async () => {
    serveWithholdingGuides(() => [paid]);
    let fail = () => {};
    const held = new Promise<void>((resolve) => (fail = resolve));
    server.use(
      http.get(
        "/purchase-withholdings/guides",
        async ({ response }) => {
          await held;
          return response(500).json(errorBody("internal", "Algo deu errado."));
        },
        { once: true },
      ),
    );
    renderPage(<WithholdingsPage />);

    expect(await screen.findByRole("table", { name: LIST })).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: TITLE })).not.toBeInTheDocument();
    fail();
    const block = await screen.findByRole("region", { name: TITLE });
    expect(within(block).getByText("Algo deu errado.")).toBeInTheDocument();
    expect(screen.getByRole("table", { name: LIST })).toBeInTheDocument();
    await userEvent.click(within(block).getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("table", { name: TITLE })).toBeInTheDocument();
    expect(screen.queryByText("Algo deu errado.")).not.toBeInTheDocument();
  });

  it("shows a card per guide and the total as the last one on a phone", async () => {
    setViewportWidth(360);
    serveWithholdingGuides(() => [paid, emptied, reduced]);
    renderPage(<WithholdingsPage />);

    const list = await screen.findByRole("list", { name: TITLE });
    const cards = within(list).getAllByRole("listitem");
    expect(cards.map(plain)).toEqual([
      "Funrural retido em 11/2026PagaR$ 163,00 a maisValor originalR$ 489,00EstornadoR$ 0,00PagoR$ 489,00A pagarR$ 0,00",
      "Funrural retido em 11/2026 (guia 2)EstornadaValor originalR$ 163,00EstornadoR$ 163,00PagoR$ 0,00A pagarR$ 0,00",
      "Funrural retido em 11/2026 (guia 3)Em abertoValor originalR$ 293,40EstornadoR$ 97,80PagoR$ 0,00A pagarR$ 195,60",
      "Em vigor no mês: R$ 684,60PagoR$ 489,00A pagarR$ 195,603 guias, 1 estornada",
    ]);
    expect(within(cards[1]).getByRole("link", { name: "Funrural retido em 11/2026 (guia 2)" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${SECOND_ID}`,
    );
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation as a table or failing", async () => {
    serveWithholdingGuides(() => [paid, emptied, reduced]);
    const loaded = renderPage(<WithholdingsPage />, { searchParams: "?situacao=withheld" });
    await screen.findByRole("table", { name: TITLE });
    expect(await seriousAxeViolations()).toEqual([]);
    loaded.unmount();

    server.use(
      http.get("/purchase-withholdings/guides", ({ response }) =>
        response(500).json(errorBody("internal", "Algo deu errado.")),
      ),
    );
    renderPage(<WithholdingsPage />);
    await screen.findByText("Algo deu errado.");
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
