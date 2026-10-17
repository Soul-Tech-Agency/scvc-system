import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { addDays, todayInBrasilia } from "@/lib/period";

import { aCategory, aReportLine } from "../test/factories";
import { lastQuery, renderPage, serveCategories, serveReport } from "../test/helpers";
import { CategoriesPage } from "./categories-page";
import { CategoryReportPage } from "./category-report-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const withheld = aCategory({ id: "c-withheld", name: "Impostos retidos", system_key: "withheld_tax" });
const taxes = aCategory({ id: "c-taxes", name: "Impostos", system_key: null });

describe("the system category Impostos retidos", () => {
  it("is a system category that can be renamed but not removed, apart from the company's own Impostos", async () => {
    serveCategories([taxes, withheld]);
    renderPage(<CategoriesPage />);
    const table = await screen.findByRole("table", { name: "Lista de categorias" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).queryByText("Do sistema")).not.toBeInTheDocument();
    expect(within(rows[2]).getByText("Do sistema")).toBeInTheDocument();
    await userEvent.click(within(rows[2]).getByRole("button", { name: "Ações da categoria Impostos retidos" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Renomear" })).toBeInTheDocument();
    expect(within(menu).getByText("Usada pelo sistema.")).toBeInTheDocument();
  });

  it("shows in the report by category, which offers last month (AC-24)", async () => {
    const served = serveReport([aReportLine({ category_id: "c-withheld", category_name: "Impostos retidos", due: 93_900, done: 48_900 })]);
    renderPage(<CategoryReportPage />);
    expect(await screen.findByText("Impostos retidos")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Período: Este mês" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Mês passado" }));
    const lastDay = addDays(`${todayInBrasilia().slice(0, 8)}01`, -1);
    await waitFor(() => expect(lastQuery(served).get("to")).toBe(lastDay));
    expect(lastQuery(served).get("from")).toBe(`${lastDay.slice(0, 8)}01`);
  });
});
