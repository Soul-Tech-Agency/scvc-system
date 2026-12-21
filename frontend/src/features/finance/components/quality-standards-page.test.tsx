import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { CORN_ID, SOY_ID, aQualityItem, aQualityStandard } from "../test/factories";
import { lastQuery, renderPage, serveProducts, serveQualityStandards } from "../test/helpers";
import { QualityStandardEditPage, QualityStandardNewPage } from "./quality-standard-form";
import { QualityStandardsPage } from "./quality-standards-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const soy = aQualityStandard({
  product_id: SOY_ID,
  items: [
    aQualityItem(),
    aQualityItem({ position: 2, name: "Matérias estranhas e impurezas", limit: { kind: "maximum", value: "0", unit: "percent", allowed: null, text: null } }),
    aQualityItem({ position: 3, name: "Ardidos e avariados (total)", limit: { kind: "maximum", value: "8", unit: "percent", allowed: null, text: null } }),
    aQualityItem({ position: 4, name: "Insetos vivos", limit: { kind: "yes_no", value: null, unit: null, allowed: false, text: null } }),
    aQualityItem({ position: 5, name: "Tipo de produto", limit: { kind: "text", value: null, unit: null, allowed: null, text: "Declarado Intacta" } }),
  ],
});

function servePatch() {
  const bodies: { productId: string; body: unknown }[] = [];
  server.use(
    http.patch("/quality-standards/{product_id}", async ({ params, request, response }) => {
      bodies.push({ productId: String(params.product_id), body: await request.json() });
      return response(200).json({ data: soy });
    }),
  );
  return bodies;
}

beforeEach(() => resetNavigation());

describe("QualityStandardsPage", () => {
  it("lists each product's standard with a summary of its items", async () => {
    const served = serveQualityStandards([soy]);
    renderPage(<QualityStandardsPage />);
    const table = await screen.findByRole("table", { name: "Lista de padrões de classificação" });
    expect(lastQuery(served).get("per_page")).toBe("100");
    expect(screen.getByText("1 padrão")).toBeInTheDocument();
    expect(within(table).getByRole("link", { name: "Soja" })).toHaveAttribute(
      "href",
      `/comercial/padroes-de-classificacao/${SOY_ID}`,
    );
    expect(within(table).getByText("5 itens")).toBeInTheDocument();
    const summary = within(table).getByText(/^Umidade: até 14,00 %;/);
    expect(summary.textContent).toBe(
      "Umidade: até 14,00 %; Matérias estranhas e impurezas: até 0,00 %; Ardidos e avariados (total): até 8,00 %; +2",
    );
    expect(summary).toHaveAttribute("title", expect.stringContaining("Tipo de produto: Declarado Intacta"));
    expect(screen.getByRole("link", { name: "Novo padrão" })).toHaveAttribute("href", "/comercial/padroes-de-classificacao/novo");
  });

  it("removes a standard with an empty list, after confirming", async () => {
    const success = vi.spyOn(notify, "success");
    serveQualityStandards([soy]);
    const bodies = servePatch();
    renderPage(<QualityStandardsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do padrão de Soja" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover o padrão" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o padrão de classificação de Soja?" });
    expect(dialog).toHaveAccessibleDescription(
      "Os contratos de venda novos de Soja passam a começar sem padrão. Os contratos que já existem mantêm os itens deles. Esta ação não pode ser desfeita.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover padrão" }));
    await waitFor(() => expect(bodies).toEqual([{ productId: SOY_ID, body: { items: [] } }]));
    expect(success).toHaveBeenCalledWith("Padrão removido.");
  });

  it("shows the empty state and only reads for a member without update", async () => {
    serveQualityStandards([]);
    const first = renderPage(<QualityStandardsPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum padrão de classificação" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Definir padrão" })).toBeInTheDocument();
    first.unmount();

    serveQualityStandards([soy]);
    renderPage(<QualityStandardsPage />, { membership: restrictedTo("quality_standard:read") });
    await userEvent.click(await screen.findByRole("button", { name: "Ações do padrão de Soja" }));
    expect(await screen.findByRole("menuitem", { name: "Ver" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Remover o padrão" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Novo padrão" })).not.toBeInTheDocument();
  });

  it("is forbidden without quality_standard:read", () => {
    renderPage(<QualityStandardsPage />, { membership: restrictedTo("contract:read") });
    expect(screen.getByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});

describe("QualityStandardNewPage", () => {
  it.each([
    ["the popover", 1024],
    ["the bottom sheet", 500],
  ])("keeps the focus on the first item's limit after adding from the laudo in %s", async (_name, width) => {
    const original = window.innerWidth;
    Object.defineProperty(window, "innerWidth", { configurable: true, value: width });
    try {
      serveQualityStandards([]);
      serveProducts([aProduct({ id: CORN_ID, name: "Milho", subcategory: "corn" })]);
      renderPage(<QualityStandardNewPage />);
      await screen.findByText("Nenhum item. Adicione os itens do laudo que os contratos de venda exigem.");
      await userEvent.click(screen.getByRole("button", { name: "Adicionar do laudo" }));
      await userEvent.click(await screen.findByRole("option", { name: "Umidade" }));
      await userEvent.click(screen.getByRole("button", { name: "Adicionar 1 item" }));
      const limit = await screen.findByRole("textbox", { name: "Limite do item 1" });
      await waitFor(() => expect(limit).toHaveFocus());
      await waitFor(() => expect(screen.queryByRole("dialog", { name: "Adicionar do laudo" })).not.toBeInTheDocument());
      await new Promise((resolve) => setTimeout(resolve, 300));
      expect(limit).toHaveFocus();
      expect(screen.getByRole("button", { name: "Adicionar do laudo" })).not.toHaveFocus();
    } finally {
      Object.defineProperty(window, "innerWidth", { configurable: true, value: original });
    }
  });

  it("defines the standard of a product from the laudo's suggestions, in order", async () => {
    const success = vi.spyOn(notify, "success");
    serveQualityStandards([]);
    serveProducts([aProduct({ id: CORN_ID, name: "Milho", subcategory: "corn" })]);
    const bodies = servePatch();
    renderPage(<QualityStandardNewPage />);
    expect(await screen.findByRole("heading", { level: 1, name: "Novo padrão" })).toBeInTheDocument();
    expect(
      await screen.findByText("Nenhum item. Adicione os itens do laudo que os contratos de venda exigem."),
    ).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    expect(await screen.findByText("Escolha o produto.")).toBeInTheDocument();
    expect(screen.getByText("Adicione pelo menos um item.")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Milho/ }));
    await userEvent.click(screen.getByRole("button", { name: "Adicionar do laudo" }));
    const add = await screen.findByRole("button", { name: "Adicionar 0 itens" });
    expect(add).toBeDisabled();
    expect(screen.getByRole("dialog", { name: "Adicionar do laudo" })).toHaveClass(
      "max-h-(--radix-popover-content-available-height)",
    );
    await userEvent.click(screen.getByRole("option", { name: "Umidade" }));
    await userEvent.click(screen.getByRole("option", { name: "Insetos (sim/não)" }));
    await userEvent.click(screen.getByRole("button", { name: "Adicionar 2 itens" }));
    expect(await screen.findByText("2 itens adicionados.")).toBeInTheDocument();
    const limit = screen.getByRole("textbox", { name: "Limite do item 1" });
    await waitFor(() => expect(limit).toHaveFocus());
    await userEvent.type(limit, "14,5");
    await userEvent.click(screen.getByRole("combobox", { name: "Permitido no item 2" }));
    await userEvent.click(await screen.findByRole("option", { name: "Não" }));

    await userEvent.click(screen.getByRole("button", { name: "Descer o item 1" }));
    expect(screen.getByText("Item 1 movido para a posição 2 de 2.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Nome do item 2" })).toHaveValue("Umidade");

    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    await waitFor(() =>
      expect(bodies).toEqual([
        {
          productId: CORN_ID,
          body: {
            items: [
              { name: "Insetos (sim/não)", limit: { kind: "yes_no", allowed: false } },
              { name: "Umidade", limit: { kind: "maximum", value: "14.50", unit: "percent" } },
            ],
          },
        },
      ]),
    );
    expect(success).toHaveBeenCalledWith("Padrão salvo.");
    expect(router.push).toHaveBeenCalledWith("/comercial/padroes-de-classificacao");
  });

  it("refuses a product that already has a standard and leads to it", async () => {
    serveQualityStandards([soy]);
    serveProducts([aProduct({ id: SOY_ID })]);
    renderPage(<QualityStandardNewPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Soja/ }));
    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Nome do item 1" }), "Umidade");
    await userEvent.type(screen.getByRole("textbox", { name: "Limite do item 1" }), "14");
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    expect(await screen.findByText("Este produto já tem padrão.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir o padrão" })).toHaveAttribute(
      "href",
      `/comercial/padroes-de-classificacao/${SOY_ID}`,
    );
  });

  it("puts the API's refusal of an item under its row", async () => {
    serveQualityStandards([]);
    serveProducts([aProduct({ id: CORN_ID, name: "Milho", subcategory: "corn" })]);
    server.use(
      http.patch("/quality-standards/{product_id}", ({ response }) =>
        response(422).json(errorBody("invalid", "O valor máximo deve ser menor que 100.000.", "items[0].limit.value")),
      ),
    );
    renderPage(<QualityStandardNewPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Milho/ }));
    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Nome do item 1" }), "Temperatura");
    await userEvent.click(screen.getByRole("combobox", { name: "Unidade do item 1" }));
    await userEvent.click(await screen.findByRole("option", { name: "°C" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Limite do item 1" }), "100000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    expect(await screen.findByText("O valor máximo deve ser menor que 100.000.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Limite do item 1" })).toHaveAttribute("aria-invalid", "true");
  });
});

describe("QualityStandardEditPage", () => {
  it("edits a product's items, says what a change does, and removes the standard", async () => {
    serveQualityStandards([soy]);
    const bodies = servePatch();
    renderPage(<QualityStandardEditPage productId={SOY_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Padrão de classificação de Soja" })).toBeInTheDocument();
    expect(
      screen.getByText("Mudar o padrão vale para os contratos de venda novos. Os contratos que já existem mantêm os itens deles."),
    ).toBeInTheDocument();
    expect(screen.getByText("O produto não muda.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Texto do item 5" })).toHaveValue("Declarado Intacta");

    await userEvent.click(screen.getByRole("combobox", { name: "Tipo de limite do item 5" }));
    await userEvent.click(await screen.findByRole("option", { name: "Máximo" }));
    expect(screen.getByText("Limite limpo: o tipo mudou.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover o item 5" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Adicionar item" })).toHaveFocus());
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect((bodies[0]?.body as { items: unknown[] }).items).toHaveLength(4);

    await userEvent.click(screen.getByRole("button", { name: "Remover o padrão" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover padrão" }));
    await waitFor(() => expect(bodies[1]).toEqual({ productId: SOY_ID, body: { items: [] } }));
  });

  it("is read only with quality_standard:read, and not found for a product without a standard", async () => {
    serveQualityStandards([soy]);
    const first = renderPage(<QualityStandardEditPage productId={SOY_ID} />, {
      membership: restrictedTo("quality_standard:read"),
    });
    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.getByText("Tipo de produto: Declarado Intacta")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar padrão" })).not.toBeInTheDocument();
    first.unmount();

    renderPage(<QualityStandardEditPage productId="other" />);
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para padrões" })).toBeInTheDocument();
  });
});
