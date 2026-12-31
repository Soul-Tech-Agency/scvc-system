import { configure, screen, waitFor } from "@testing-library/react";
import type { ReactElement } from "react";
import { describe, expect, it, vi } from "vitest";

import { aPurchase, aSale, aWithdrawal, aBoardPrice, aCompanyWithdrawal, aContract } from "../test/factories";
import {
  renderPage,
  serveBoardPrices,
  serveCompanyWithdrawals,
  serveContracts,
  servePurchases,
  serveSales,
  serveWithdrawals,
} from "../test/helpers";
import { BoardPricesPage } from "./board-prices-page";
import { CompanyWithdrawalsPage } from "./company-withdrawals-page";
import { ContractsPage } from "./contracts-page";
import { PurchasesPage } from "./purchases-page";
import { SalesPage } from "./sales-page";
import { WithdrawalsPage } from "./withdrawals-page";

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
  "?pagina=0",
  "?pagina=abc",
  "?pagina=99999999999999999999",
  "?por_pagina=7",
  "?por_pagina=999",
  "?situacao=zzz",
  "?situacao=",
  "?tipo=zzz",
  "?pagamento=zzz",
  "?produto=&safra=&parceiro=&produtor=&comprador=",
  "?contrato=&ticket=&movimento=",
  "?situacao=pending&situacao=priced",
];

const DATE = /^\d{4}-\d{2}-\d{2}$/;
const MOMENT = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}-03:00$/;
const COMMERCIAL_STATUSES = ["pending", "priced", "canceled", "reverted"];

type Page = {
  name: string;
  heading: string;
  element: () => ReactElement;
  serve: () => { queries: URLSearchParams[] };
  momentPeriod?: boolean;
};

const PAGES: Page[] = [
  {
    name: "Lousa",
    heading: "Lousa",
    element: () => <BoardPricesPage />,
    serve: () => serveBoardPrices(() => [aBoardPrice()]),
    momentPeriod: true,
  },
  {
    name: "Contratos",
    heading: "Contratos",
    element: () => <ContractsPage />,
    serve: () => serveContracts(() => [aContract()]),
  },
  {
    name: "Compras de grão",
    heading: "Compras de grão",
    element: () => <PurchasesPage />,
    serve: () => servePurchases(() => [aPurchase()]),
  },
  {
    name: "Vendas",
    heading: "Vendas",
    element: () => <SalesPage />,
    serve: () => serveSales(() => [aSale()]),
  },
  {
    name: "Retiradas",
    heading: "Retiradas",
    element: () => <WithdrawalsPage />,
    serve: () => serveWithdrawals(() => [aWithdrawal()]),
  },
  {
    name: "Retiradas da companhia",
    heading: "Retiradas da companhia",
    element: () => <CompanyWithdrawalsPage />,
    serve: () => serveCompanyWithdrawals(() => [aCompanyWithdrawal()]),
  },
];

describe("the lists of the comercial with strange addresses", () => {
  for (const page of PAGES) {
    for (const search of WEIRD) {
      it(`opens ${page.name} with ${search} on a view that sends valid values`, async () => {
        const served = page.serve();
        renderPage(page.element(), { searchParams: search });

        expect(await screen.findByRole("heading", { level: 1, name: page.heading })).toBeInTheDocument();
        await waitFor(() => expect(served.queries.length).toBeGreaterThan(0));
        for (const query of served.queries.filter((each) => each.get("per_page") !== "1" && !each.has("in_effect_at"))) {
          const from = query.get("from");
          const to = query.get("to");
          if (from) expect(from).toMatch(page.momentPeriod ? MOMENT : DATE);
          if (to) expect(to).toMatch(page.momentPeriod ? MOMENT : DATE);
          if (from && to) expect(from <= to).toBe(true);
          const perPage = query.get("per_page");
          if (perPage) expect([20, 50, 100]).toContain(Number(perPage));
          const pageNumber = query.get("page");
          if (pageNumber) expect(Number(pageNumber)).toBeGreaterThanOrEqual(1);
          const status = query.get("status");
          if (status) {
            expect([...COMMERCIAL_STATUSES, "open", "closed"]).toContain(status);
          }
          for (const key of ["kind", "payment_modality"]) {
            const value = query.get(key);
            if (value) expect(["purchase", "sale", "term", "on_fixation", "on_delivery"]).toContain(value);
          }
          for (const key of ["product_id", "harvest_id", "partner_id", "producer_id", "buyer_id", "contract_id", "ticket_id", "movement_id"]) {
            if (query.has(key)) expect(query.get(key)).not.toBe("");
          }
        }
      });
    }
  }
});
