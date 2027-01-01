import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { aCategory } from "../test/factories";
import { lastQuery, renderPage, serveCategories } from "../test/helpers";
import { CategoriesPage } from "./categories-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const energy = aCategory();
const grain = aCategory({
  id: "c-grain",
  name: "Compra de grão",
  system_key: "grain_purchase",
});
const fee = aCategory({
  id: "c-fee",
  name: "Taxa de secagem e limpeza",
  kind: "income",
  system_key: "drying_cleaning_fee",
});

async function openMenu(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações da categoria ${name}` }));
  return screen.findByRole("menu");
}

describe("CategoriesPage", () => {
  it("lists the categories with their kind and the system mark", async () => {
    const served = serveCategories([grain, energy, fee]);
    renderPage(<CategoriesPage />);
    const table = await screen.findByRole("table", { name: "Lista de categorias" });
    expect(lastQuery(served).get("per_page")).toBe("100");
    expect(screen.getByText("3 categorias")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Para que serve cada conta e cada lançamento.",
      ),
    ).toBeInTheDocument();
    const rows = within(table).getAllByRole("row");
    expect(within(rows[0]).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Nome",
      "Tipo",
      "Origem",
      "Ações",
    ]);
    expect(within(rows[1]).getByText("Compra de grão")).toBeInTheDocument();
    expect(within(rows[1]).getByText("Despesa")).toBeInTheDocument();
    expect(within(rows[1]).getByText("Do sistema")).toBeInTheDocument();
    expect(within(rows[2]).queryByText("Do sistema")).not.toBeInTheDocument();
    expect(within(rows[3]).getByText("Receita")).toBeInTheDocument();
  });

  it("leaves the payroll categories out, and out of the count, for who may not see the pay (#158)", async () => {
    serveCategories([energy, aCategory({ id: "c-pay", name: "Salários", is_payroll: true })]);
    renderPage(<CategoriesPage />, {
      membership: restrictedTo("category:read", "employee_payment:create", "title:read", "title_without_salary:read"),
    });
    const table = await screen.findByRole("table", { name: "Lista de categorias" });
    expect(within(table).getByText("Energia")).toBeInTheDocument();
    expect(within(table).queryByText("Salários")).not.toBeInTheDocument();
    expect(screen.getByText("1 categoria")).toBeInTheDocument();
  });

  it("shows six skeleton rows on the first load", () => {
    server.use(http.get("/categories", () => new Promise(() => undefined)));
    renderPage(<CategoriesPage />);
    expect(screen.getAllByTestId("loading-row")).toHaveLength(6);
  });

  it("filters by kind and offers to clear when nothing matches", async () => {
    const served = serveCategories([energy]);
    renderPage(<CategoriesPage />);
    await screen.findByRole("table");
    await userEvent.click(screen.getByRole("combobox", { name: "Tipo: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "Receitas" }));
    await waitFor(() => expect(lastQuery(served).get("kind")).toBe("income"));
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(screen.getByText("Nenhuma categoria corresponde ao tipo escolhido.")).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);
    await waitFor(() => expect(lastQuery(served).has("kind")).toBe(false));
  });

  it("registers a category in a dialog, with the filtered kind chosen", async () => {
    serveCategories([energy]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/categories", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aCategory({ id: "new", name: "Arrendamento", kind: "income" }) });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<CategoriesPage />, { searchParams: "?tipo=income" });
    const open = await screen.findByRole("button", { name: "Nova categoria" });
    await userEvent.click(open);

    const dialog = await screen.findByRole("dialog", { name: "Nova categoria" });
    expect(dialog).toHaveAccessibleDescription("Diga para que serve e se é uma despesa ou uma receita.");
    const name = within(dialog).getByRole("textbox", { name: "Nome" });
    await waitFor(() => expect(name).toHaveFocus());
    expect(within(dialog).getByRole("radio", { name: "Receita" })).toBeChecked();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cadastrar categoria" }));
    expect(await within(dialog).findByText("Informe o nome da categoria.")).toBeInTheDocument();
    await userEvent.type(name, "Arrendamento");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cadastrar categoria" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([{ name: "Arrendamento", kind: "income" }]);
    expect(success).toHaveBeenCalledWith("Categoria cadastrada.");
    await waitFor(() => expect(open).toHaveFocus());
  });

  it("asks for the kind of a new category when the list is not filtered", async () => {
    serveCategories([energy]);
    renderPage(<CategoriesPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Nova categoria" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Nome" }), "Luz");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cadastrar categoria" }));
    expect(await within(dialog).findByText("Escolha se é despesa ou receita.")).toBeInTheDocument();
  });

  it("puts a name in use under Nome and keeps the dialog open", async () => {
    serveCategories([energy]);
    server.use(
      http.post("/categories", ({ response }) =>
        response(409).json(
          errorBody("category_name_in_use", "Já existe uma categoria com este nome nesta companhia."),
        ),
      ),
    );
    renderPage(<CategoriesPage />, { searchParams: "?tipo=expense" });
    await userEvent.click(await screen.findByRole("button", { name: "Nova categoria" }));
    const dialog = await screen.findByRole("dialog");
    const name = within(dialog).getByRole("textbox", { name: "Nome" });
    await userEvent.type(name, "Energia");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cadastrar categoria" }));
    await waitFor(() =>
      expect(name).toHaveAccessibleDescription("Já existe uma categoria com este nome nesta companhia."),
    );
    expect(name).toHaveFocus();
  });

  it("renames a system category, explaining what it is", async () => {
    serveCategories([grain]);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/categories/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...aCategory({ ...grain, name: "Compras de grão" }), warnings: [] } });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<CategoriesPage />);
    const menu = await openMenu("Compra de grão");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Renomear" }));

    const dialog = await screen.findByRole("dialog", { name: "Renomear a categoria Compra de grão" });
    expect(dialog).toHaveAccessibleDescription("Só o nome muda. O tipo não pode ser alterado.");
    expect(
      within(dialog).getByText(
        "Esta categoria é usada pelo sistema nas contas que ele gera. Você pode mudar o nome, mas não removê-la.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByText("Despesa")).toBeInTheDocument();
    expect(within(dialog).queryByRole("radio")).not.toBeInTheDocument();
    const name = within(dialog).getByRole("textbox", { name: "Nome" });
    await userEvent.clear(name);
    await userEvent.type(name, "Compras de grão");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([{ name: "Compras de grão" }]);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Ações da categoria Compra de grão" })).toHaveFocus(),
    );
  });

  it("offers the row actions by permission and blocks the removal of a system category", async () => {
    serveCategories([grain, fee]);
    renderPage(<CategoriesPage />);
    const menu = await openMenu("Compra de grão");
    const items = within(menu).getAllByRole("menuitem");
    expect(items.map((item) => item.textContent)).toEqual([
      "Renomear",
      "Ver contas desta categoria",
      "Ver histórico",
      "RemoverUsada pelo sistema.",
    ]);
    expect(items[1]).toHaveAttribute("href", "/financeiro/contas-a-pagar?categoria=c-grain&situacao=todas");
    expect(items[3]).toHaveAttribute("aria-disabled", "true");
    await userEvent.keyboard("{Escape}");
    const incomeMenu = await openMenu("Taxa de secagem e limpeza");
    expect(within(incomeMenu).getByRole("menuitem", { name: "Ver contas desta categoria" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-receber?categoria=c-fee&situacao=todas",
    );
  });

  it("hides what a reader may not do", async () => {
    serveCategories([energy]);
    renderPage(<CategoriesPage />, { membership: restrictedTo("category:read") });
    await screen.findByRole("table");
    expect(screen.queryByRole("button", { name: "Nova categoria" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ações da categoria Energia" })).not.toBeInTheDocument();
  });

  it("removes a category and explains a refusal for use", async () => {
    let removed = false;
    let attempt = 0;
    server.use(
      http.get("/categories", ({ response }) =>
        response(200).json({
          data: removed ? [] : [energy],
          meta: { page: 1, per_page: 100, total: removed ? 0 : 1 },
        }),
      ),
      http.delete("/categories/{id}", ({ response }) => {
        attempt += 1;
        if (attempt === 1) {
          return response(422).json(
            errorBody("category_in_use", "A categoria está em uso em contas ou lançamentos e não pode ser removida."),
          );
        }
        removed = true;
        return response(200).json({ data: energy });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<CategoriesPage />);
    const menu = await openMenu("Energia");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a categoria Energia?" });
    expect(
      within(dialog).getByText(
        "Ela sai da lista de categorias. Só é possível se nenhuma conta nem lançamento a usa. Esta ação não pode ser desfeita.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A categoria está em uso em contas ou lançamentos e não pode ser removida.");
    expect(alert).toHaveTextContent("Mude a categoria das contas e dos lançamentos que a usam e tente de novo.");
    expect(within(alert).getByRole("link", { name: "Ver contas desta categoria" })).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Categoria removida."));
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });

  it("closes the page without category:read", () => {
    renderPage(<CategoriesPage />, { membership: restrictedTo("transaction:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("lists rows with the badges below the name on a phone", async () => {
    setViewportWidth(360);
    serveCategories([grain]);
    renderPage(<CategoriesPage />);
    const list = await screen.findByRole("list", { name: "Lista de categorias" });
    const item = within(list).getByRole("listitem");
    expect(within(item).getByText("Compra de grão")).toBeInTheDocument();
    expect(within(item).getByText("Do sistema")).toBeInTheDocument();
    expect(within(item).getByRole("button", { name: "Ações da categoria Compra de grão" })).toBeInTheDocument();
  });
});
