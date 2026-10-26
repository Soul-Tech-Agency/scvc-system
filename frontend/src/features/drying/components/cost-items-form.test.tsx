import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aCategory } from "../test/factories";
import { errorJson, renderPage } from "../test/helpers";
import { CostItemsPage } from "./cost-items-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type CostItem = components["schemas"]["CostItemData"];
type CostItemInput = components["schemas"]["CostItemInput"];

const LENHA: CostItem = { category_id: "cat-lenha", category_name: "Lenha", share: 100 };
const ENERGIA: CostItem = { category_id: "cat-energia", category_name: "Energia", share: 80 };
const CATEGORIES = [
  aCategory({ id: "cat-lenha", name: "Lenha" }),
  aCategory({ id: "cat-energia", name: "Energia" }),
  aCategory({ id: "cat-agua", name: "Água" }),
  aCategory({ id: "cat-salarios", name: "Salários da secagem" }),
];

function serveItems(items: CostItem[]) {
  server.use(http.get("/drying/cost-items", ({ response }) => response(200).json({ data: { items } })));
}

function serveCategories() {
  server.use(
    http.get("/categories", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      return response(200).json({ data: CATEGORIES, meta: { page: 1, per_page: Number(query.get("per_page")), total: CATEGORIES.length } });
    }),
  );
}

function capturePut(reply?: (body: CostItemInput[]) => Response | undefined) {
  const sent: CostItemInput[][] = [];
  server.use(
    http.put("/drying/cost-items", async ({ request, response }) => {
      const body = await request.json();
      sent.push(body.items);
      const custom = reply?.(body.items);
      if (custom) return custom;
      return response(200).json({
        data: { items: body.items.map((item) => ({ ...item, category_name: CATEGORIES.find((category) => category.id === item.category_id)?.name ?? null })) },
      });
    }),
  );
  return sent;
}

describe("CostItemsPage", () => {
  beforeEach(() => {
    resetNavigation();
    serveCategories();
  });

  it("adds categories at 100%, reorders them, and saves the list in order", async () => {
    serveItems([LENHA, ENERGIA]);
    const sent = capturePut();
    const user = userEvent.setup();
    renderPage(<CostItemsPage />);

    expect(await screen.findByRole("textbox", { name: "Percentual de Energia" })).toHaveValue("80");
    await user.click(screen.getByRole("button", { name: "Adicionar categorias" }));
    const lenha = await screen.findByRole("option", { name: /Lenha/ });
    expect(lenha).toHaveAttribute("aria-disabled", "true");
    expect(lenha).toHaveTextContent("Já está no custo");
    expect(screen.getByRole("button", { name: "Adicionar 0 categorias" })).toBeDisabled();
    await user.click(screen.getByRole("option", { name: "Água" }));
    await user.click(screen.getByRole("option", { name: "Salários da secagem" }));
    await user.click(screen.getByRole("button", { name: "Adicionar 2 categorias" }));

    expect(await screen.findByText("2 categorias adicionadas.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Percentual de Água" })).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Percentual de Salários da secagem" })).toHaveValue("100");
    expect(screen.getByRole("button", { name: "Subir a categoria Lenha" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Descer a categoria Salários da secagem" })).toBeDisabled();

    await user.click(screen.getByRole("button", { name: "Subir a categoria Energia" }));
    expect(screen.getByText("Energia movida para a posição 1 de 4.")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/secagem/custo"));
    expect(sent[0]).toEqual([
      { category_id: "cat-energia", share: 80 },
      { category_id: "cat-lenha", share: 100 },
      { category_id: "cat-agua", share: 100 },
      { category_id: "cat-salarios", share: 100 },
    ]);
  });

  it("names the order buttons in a tooltip on desktop", async () => {
    serveItems([LENHA, ENERGIA]);
    const user = userEvent.setup();
    renderPage(<CostItemsPage />);

    await user.hover(await screen.findByRole("button", { name: "Subir a categoria Energia" }));
    expect(await screen.findByRole("tooltip")).toHaveTextContent("Subir a categoria Energia");
  });

  it("names the remove button in a tooltip on desktop", async () => {
    serveItems([LENHA, ENERGIA]);
    const user = userEvent.setup();
    renderPage(<CostItemsPage />);

    await user.hover(await screen.findByRole("button", { name: "Remover a categoria Energia" }));
    expect(await screen.findByRole("tooltip")).toHaveTextContent("Remover a categoria Energia");
  });

  it("refuses a percentage outside 1 to 100", async () => {
    serveItems([ENERGIA]);
    const sent = capturePut();
    const user = userEvent.setup();
    renderPage(<CostItemsPage />);

    const share = await screen.findByRole("textbox", { name: "Percentual de Energia" });
    await user.clear(share);
    await user.type(share, "0");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Informe um percentual entre 1 e 100.")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("puts the API's row errors under their rows, counting only the rows it received", async () => {
    serveItems([{ category_id: "gone", category_name: null, share: 50 }, LENHA, ENERGIA]);
    const sent = capturePut(() =>
      Response.json(errorJson("invalid", "Só categorias de despesa entram no custo da secagem.", "items.1.category_id"), { status: 422 }),
    );
    const user = userEvent.setup();
    renderPage(<CostItemsPage />);

    expect(await screen.findByText("Ela foi removida no financeiro e não conta mais. Ao salvar, ela sai da lista.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Percentual de Categoria removida" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Só categorias de despesa entram no custo da secagem.")).toBeInTheDocument();
    expect(sent[0]).toEqual([
      { category_id: "cat-lenha", share: 100 },
      { category_id: "cat-energia", share: 80 },
    ]);
    await waitFor(() => expect(screen.getByRole("button", { name: "Remover a categoria Energia" })).toHaveFocus());
    expect(screen.getByRole("button", { name: "Remover a categoria Energia" })).toHaveAccessibleDescription(
      expect.stringContaining("Só categorias de despesa entram no custo da secagem."),
    );
  });

  it("removes a row, moving the focus to the next one", async () => {
    serveItems([LENHA, ENERGIA]);
    const user = userEvent.setup();
    renderPage(<CostItemsPage />);

    await user.click(await screen.findByRole("button", { name: "Remover a categoria Lenha" }));
    expect(screen.queryByText("Lenha")).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Percentual de Energia" })).toHaveFocus());
    await user.click(screen.getByRole("button", { name: "Remover a categoria Energia" }));
    expect(screen.getByText("Nenhuma categoria. Adicione as que entram no custo.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Adicionar categorias" })).toHaveFocus());
  });

  it("confirms before saving an empty list", async () => {
    serveItems([LENHA]);
    const sent = capturePut();
    const user = userEvent.setup();
    renderPage(<CostItemsPage />);

    await user.click(await screen.findByRole("button", { name: "Remover a categoria Lenha" }));
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Tirar tudo do custo da secagem?" });
    expect(sent).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Salvar sem categorias" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/secagem/custo"));
    expect(sent).toEqual([[]]);
  });

  it("shows a missing category's error at the top with a way to read the lists again", async () => {
    serveItems([LENHA]);
    capturePut(() => Response.json(errorJson("not_found", "Uma das categorias não existe mais."), { status: 404 }));
    const user = userEvent.setup();
    renderPage(<CostItemsPage />);

    await user.click(await screen.findByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Uma das categorias não existe mais.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Atualizar categorias" })).toBeInTheDocument();
  });

  it("shows the list read-only without drying_cost:update", async () => {
    serveItems([LENHA, ENERGIA]);
    renderPage(<CostItemsPage />, { membership: restrictedTo("drying_cost:read") });

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.getByText("80%")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("explains the picker is closed without category:read", async () => {
    serveItems([LENHA]);
    renderPage(<CostItemsPage />, { membership: restrictedTo("drying_cost:read", "drying_cost:update") });

    expect(await screen.findByText("Você não tem permissão para ver as categorias.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Adicionar categorias" })).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Percentual de Lenha" })).toBeEnabled();
  });

  it("is forbidden without drying_cost:read", () => {
    renderPage(<CostItemsPage />, { membership: restrictedTo("category:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});
