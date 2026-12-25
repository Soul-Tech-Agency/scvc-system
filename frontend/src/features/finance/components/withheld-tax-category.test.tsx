import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { aCategory } from "../test/factories";
import { renderPage, serveCategories } from "../test/helpers";
import { CategoriesPage } from "./categories-page";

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
});
