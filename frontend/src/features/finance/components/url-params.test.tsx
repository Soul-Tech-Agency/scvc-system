import { configure, screen, waitFor } from "@testing-library/react";
import type { ReactElement } from "react";
import { describe, expect, it, vi } from "vitest";

import { aCategory, aFreight, aReportLine, aTitle, aTransaction, anAccount, anInputPurchase } from "../test/factories";
import {
  lastQuery,
  renderPage,
  serveAccounts,
  serveCategories,
  serveFreights,
  serveInputPurchases,
  serveReport,
  serveTitles,
  serveTransactions,
} from "../test/helpers";
import { AccountsPage } from "./accounts-page";
import { CategoriesPage } from "./categories-page";
import { CategoryReportPage } from "./category-report-page";
import { FreightsPage } from "./freights-page";
import { InputPurchasesPage } from "./input-purchases-page";
import { TitlesPage } from "./titles-page";
import { TransactionsPage } from "./transactions-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const WEIRD = [
  "?periodo=zzz",
  "?periodo=personalizado",
  "?periodo=personalizado&de=2026-10-10&ate=2026-10-01",
  "?periodo=personalizado&de=abc&ate=2026-10-01",
  "?de=2026-13-45&ate=2026-10-01",
  "?pagina=-3",
  "?pagina=abc",
  "?por_pagina=7",
  "?por_pagina=999",
];

type Page = { name: string; heading: string; element: () => ReactElement; serve: () => { queries: URLSearchParams[] } };

const PAGES: Page[] = [
  {
    name: "Lançamentos",
    heading: "Lançamentos",
    element: () => <TransactionsPage />,
    serve: () => {
      serveAccounts([anAccount()]);
      serveCategories([aCategory()]);
      return serveTransactions(() => [aTransaction()]);
    },
  },
  {
    name: "Contas a pagar",
    heading: "Contas a pagar",
    element: () => <TitlesPage kind="payable" />,
    serve: () => {
      serveAccounts([anAccount()]);
      serveCategories([aCategory()]);
      return serveTitles(() => [aTitle()]);
    },
  },
  {
    name: "Fretes",
    heading: "Fretes",
    element: () => <FreightsPage />,
    serve: () => serveFreights(() => [aFreight()]),
  },
  {
    name: "Compras de insumos",
    heading: "Compras de insumos",
    element: () => <InputPurchasesPage />,
    serve: () => serveInputPurchases(() => [anInputPurchase()]),
  },
  {
    name: "Resumo por categoria",
    heading: "Resumo por categoria",
    element: () => <CategoryReportPage />,
    serve: () => serveReport([aReportLine({ due: 1_000 })]),
  },
  {
    name: "Categorias",
    heading: "Categorias",
    element: () => <CategoriesPage />,
    serve: () => serveCategories([aCategory()]),
  },
  {
    name: "Contas e caixa",
    heading: "Contas e caixa",
    element: () => <AccountsPage />,
    serve: () => serveAccounts([anAccount()]),
  },
];

describe("the lists with strange addresses", () => {
  for (const page of PAGES) {
    for (const search of WEIRD) {
      it(`opens ${page.name} with ${search} on its default view and sends valid values`, async () => {
        const served = page.serve();
        renderPage(page.element(), { searchParams: search });

        expect(await screen.findByRole("heading", { level: 1, name: page.heading })).toBeInTheDocument();
        await waitFor(() => expect(served.queries.length).toBeGreaterThan(0));
        const listQueries = served.queries.filter((each) => each.get("per_page") !== "1");
        const query = listQueries.at(-1) ?? lastQuery(served as never);
        const from = query.get("from");
        const to = query.get("to");
        if (from) expect(from).toMatch(/^\d{4}-\d{2}-\d{2}$/);
        if (to) expect(to).toMatch(/^\d{4}-\d{2}-\d{2}$/);
        if (from && to) expect(from <= to).toBe(true);
        const perPage = query.get("per_page");
        if (perPage) expect([20, 50, 100]).toContain(Number(perPage));
        const pageNumber = query.get("page");
        if (pageNumber) expect(Number(pageNumber)).toBeGreaterThanOrEqual(1);
      });
    }
  }
});
