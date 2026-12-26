import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import type { Card, LayoutCard, LayoutInput } from "../api/types";
import { aCard, aCatalog, BALANCE, cardId, IDS } from "../test/dashboard-factories";
import { fakeDashboard } from "../test/dashboard-server";
import { DashboardPage } from "./dashboard-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const card = (title: string) => screen.getByRole("region", { name: title });
const missing = "Falta escolher o produto em Estoque.";

async function openGallery(cards: LayoutCard[] = [aCard(1, { title: "Saldo" })], fake = fakeDashboard(cards)) {
  renderInCompany(<DashboardPage />);
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "Editar" }));
  await user.click(await screen.findByRole("button", { name: "Adicionar" }));
  return { fake, user };
}

async function choose(user: ReturnType<typeof userEvent.setup>, product: string) {
  await user.click(screen.getByRole("combobox", { name: "Produto" }));
  await user.click(await screen.findByRole("option", { name: product }));
}

const saved = (fake: ReturnType<typeof fakeDashboard>) => (fake.callsTo("save")[0].body as LayoutInput).cards as Card[];

beforeEach(() => resetNavigation());

describe("the gallery of Editar", () => {
  it("lists by group only what the catalog answers, with Fórmula on top, and finds by name", async () => {
    const { user } = await openGallery();
    const gallery = screen.getByRole("complementary", { name: "Adicionar" });
    const search = within(gallery).getByRole("textbox", { name: "Buscar número ou gráfico" });
    await waitFor(() => expect(search).toHaveFocus());
    expect(await within(gallery).findByRole("link", { name: "Fórmula" })).toHaveAttribute("href", "/painel/novo");
    const groups = within(gallery).getAllByRole("heading", { level: 4 }).map(({ textContent }) => textContent);
    expect(groups).toEqual(["Dinheiro", "Estoque", "Contratos", "Recebimento e lousa"]);
    expect(within(gallery).queryByRole("button", { name: /Vencidos a pagar/ })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    await user.type(search, "VENCIDOS{Enter}");
    expect(within(gallery).getAllByRole("listitem")).toHaveLength(1);
    expect(within(gallery).getByText("1 opção")).toHaveAttribute("role", "status");
    await user.clear(search);
    await user.type(search, "xyz{Enter}");
    expect(within(gallery).getByText("Nenhum número ou gráfico encontrado.")).toBeInTheDocument();
  });

  it("adds with Enter after the last element, asks only its value, and saves it once", async () => {
    const { fake, user } = await openGallery();
    fake.preview = () => ({ value: "10.00" });
    const item = await screen.findByRole("button", { name: /^A receber em aberto/ });
    item.focus();
    await user.keyboard("{Enter}");
    expect(await within(card("A receber em aberto")).findByText("R$ 10,00")).toBeInTheDocument();
    expect(screen.getByText("A receber em aberto, coluna 5, linha 1, 4 por 2")).toHaveAttribute("role", "status");
    expect(item).toHaveFocus();
    expect(fake.callsTo("preview")).toHaveLength(1);
    expect(fake.callsTo("save")).toHaveLength(0);

    await user.click(button("Salvar"));
    await waitFor(() => expect(button("Editar")).toHaveFocus());
    expect(saved(fake)).toEqual([
      expect.objectContaining({ id: cardId(1), grid: { x: 0, y: 0, w: 4, h: 2 } }),
      {
        id: expect.any(String),
        kind: "number",
        title: "A receber em aberto",
        width: 1,
        format: "auto",
        formula: { metric: "finance.receivable_open" },
        grid: { x: 4, y: 0, w: 4, h: 2 },
      },
    ]);
    expect(within(card("A receber em aberto")).getByText("R$ 10,00")).toBeInTheDocument();
    expect(fake.callsTo("values")).toHaveLength(1);
  });

  it("opens the product of Estoque, doesn't save without it, and grows the element for its harvests", async () => {
    const { fake, user } = await openGallery();
    await user.click(await screen.findByRole("button", { name: /^Estoque/ }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto" })).toHaveFocus());
    expect(within(card("Estoque")).getByText("Preencha o que falta para ver o resultado.")).toBeInTheDocument();
    expect(fake.callsTo("preview")).toHaveLength(0);

    await user.click(button("Salvar"));
    expect(await screen.findByText(missing)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto" })).toHaveFocus());
    expect(fake.callsTo("save")).toHaveLength(0);

    await choose(user, "Milho");
    expect(screen.queryByText(missing)).not.toBeInTheDocument();
    expect(card("Estoque · Milho").style.getPropertyValue("--row")).toBe("1 / span 3");
    await waitFor(() => expect(fake.callsTo("preview")).toHaveLength(1));
    expect(await seriousAxeViolations()).toEqual([]);
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(saved(fake)[1]).toMatchObject({
      title: "Estoque · Milho",
      formula: { metric: "inventory.stock", params: { product_id: IDS.corn, harvest: "current", owner: "company", unit: "sc" } },
    });
  });

  it("removes a new element from its panel, and undoes that", async () => {
    const { user } = await openGallery();
    await user.click(await screen.findByRole("button", { name: /^Estoque/ }));
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    expect(screen.queryByRole("region", { name: "Estoque" })).not.toBeInTheDocument();
    expect(screen.getByText("1 de 24 cards")).toHaveAttribute("role", "status");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Buscar número ou gráfico" })).toHaveFocus());
    await user.click(button("Desfazer"));
    expect(card("Estoque")).toBeInTheDocument();
  });

  it("asks in the panel too before nothing would be left", async () => {
    const { user } = await openGallery();
    await user.click(await screen.findByRole("button", { name: /^Estoque/ }));
    await user.click(button("Ações do card Saldo"));
    const menu = await screen.findByRole("dialog", { name: "Ações do card Saldo" });
    await user.click(within(menu).getByRole("button", { name: "Remover" }));
    expect(screen.queryByRole("region", { name: "Saldo" })).not.toBeInTheDocument();
    await user.click(button("Remover"));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o card Estoque?" });
    expect(dialog).toHaveTextContent("Este é o último card.");
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Título" })).toHaveFocus());
    expect(card("Estoque")).toBeInTheDocument();
    await user.click(button("Remover"));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(button("Adicionar")).toHaveFocus());
    expect(screen.queryByRole("region", { name: "Estoque" })).not.toBeInTheDocument();
  });

  it("gives the focus back to the button that asked to remove, with the panel of the same card open", async () => {
    const { user } = await openGallery();
    await user.click(button("Ações do card Saldo"));
    await user.click(await screen.findByRole("button", { name: "Detalhes do número" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Título" })).toHaveFocus());
    await user.click(button("Ações do card Saldo"));
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(button("Ações do card Saldo")).toHaveFocus());
  });

  it("changes the title and the filters of a saved card in the same panel, and asks again only what changed", async () => {
    const usesIt = aCard(2, { title: "Dobro", formula: { op: "mul", args: [{ card: cardId(1) }, { const: "2" }] } });
    const { fake, user } = await openGallery([aCard(1, { title: "Saldo" }), usesIt, aCard(3, { title: "Outro" })]);
    await user.click(button("Ações do card Saldo"));
    await user.click(await screen.findByRole("button", { name: "Detalhes do número" }));
    const title = await screen.findByRole("textbox", { name: "Título" });
    await waitFor(() => expect(title).toHaveFocus());
    expect(screen.queryByRole("button", { name: "Remover" })).not.toBeInTheDocument();
    await user.clear(title);
    await user.click(button("Salvar"));
    expect((await screen.findAllByRole("alert"))[0]).toHaveTextContent("Dê um título ao card.");
    await user.type(title, "Caixa");
    expect(card("Caixa")).toBeInTheDocument();
    expect(fake.callsTo("preview")).toHaveLength(0);

    await user.click(screen.getByRole("combobox", { name: "Conta" }));
    await user.click(await screen.findByRole("option", { name: "Banco Exemplo" }));
    await waitFor(() => expect(fake.callsTo("preview")).toHaveLength(2));
    const bodies = fake.callsTo("preview").map(({ body }) => body as { card: Card; uses?: Card[] });
    const changed = { metric: "finance.account_balance", params: { account_id: IDS.account } };
    expect(bodies.find((body) => body.card.id === cardId(1))?.card.formula).toEqual(changed);
    expect(bodies.find((body) => body.card.id === cardId(2))?.uses).toEqual([
      expect.objectContaining({ id: cardId(1), formula: changed }),
    ]);

    await user.click(button("Desfazer"));
    expect(card("Saldo")).toBeInTheDocument();
    expect(button("Salvar")).toBeDisabled();
  });

  it("says the place again only when it changes, never while the title is typed", async () => {
    const { user } = await openGallery();
    await user.click(await screen.findByRole("button", { name: /^Estoque/ }));
    const status = screen.getByText("Estoque, coluna 5, linha 1, 4 por 2");
    const said = vi.fn();
    const watch = new MutationObserver(said);
    watch.observe(status, { childList: true, characterData: true, subtree: true });
    await user.type(screen.getByRole("textbox", { name: "Título" }), " novo");
    expect(card("Estoque novo")).toBeInTheDocument();
    expect(said).not.toHaveBeenCalled();
    await choose(user, "Milho");
    expect(status).toHaveTextContent("Estoque, coluna 5, linha 1, 4 por 3");
    watch.disconnect();
  });

  it("counts nothing as changed when what was added is removed, or a title is typed back", async () => {
    const { user } = await openGallery();
    await user.click(await screen.findByRole("button", { name: /^Estoque/ }));
    expect(button("Salvar")).toBeEnabled();
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    expect(button("Salvar")).toBeDisabled();
    await user.click(button("Ações do card Saldo"));
    await user.click(await screen.findByRole("button", { name: "Detalhes do número" }));
    const title = await screen.findByRole("textbox", { name: "Título" });
    await user.type(title, "s");
    expect(button("Salvar")).toBeEnabled();
    await user.type(title, "{Backspace}");
    expect(button("Salvar")).toBeDisabled();
    await user.click(button("Cancelar"));
    expect(await screen.findByRole("button", { name: "Editar" })).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it.each(["Esc", "Fechar"])("closes the panel with %s, back to the list or to the card it came from", async (way) => {
    const { user } = await openGallery();
    const close = () => (way === "Esc" ? user.keyboard("{Escape}") : user.click(button("Fechar")));
    await user.click(await screen.findByRole("button", { name: /^Estoque/ }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto" })).toHaveFocus());
    await close();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Buscar número ou gráfico" })).toHaveFocus());
    await close();
    await waitFor(() => expect(button("Adicionar")).toHaveFocus());

    await user.click(button("Ações do card Saldo"));
    await user.click(await screen.findByRole("button", { name: "Detalhes do número" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Título" })).toHaveFocus());
    await close();
    expect(screen.queryByRole("complementary")).not.toBeInTheDocument();
    await waitFor(() => expect(button("Mover: Saldo")).toHaveFocus());
  });

  it("says under Formato what the server refuses", async () => {
    const { fake, user } = await openGallery();
    const refusal = "Este formato só serve para contas sem unidade.";
    fake.fail("preview", { status: 422, code: "invalid", message: refusal, field: "card/format" });
    await user.click(button("Ações do card Saldo"));
    await user.click(await screen.findByRole("button", { name: "Detalhes do número" }));
    await user.click(await screen.findByRole("combobox", { name: "Formato" }));
    await user.click(await screen.findByRole("option", { name: "Porcentagem" }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Formato" })).toHaveAccessibleDescription(expect.stringContaining(refusal)));
    expect(screen.queryByRole("button", { name: "Tentar de novo: Saldo" })).not.toBeInTheDocument();
  });

  it("offers no element while the edit is being saved", async () => {
    const { fake, user } = await openGallery();
    const item = await screen.findByRole("button", { name: /^A receber em aberto/ });
    await user.click(item);
    const release = fake.hold("save");
    await user.click(button("Salvar"));
    expect(item).toBeDisabled();
    release();
    await screen.findByRole("button", { name: "Editar" });
  });

  it("closes with Esc and gives the focus back", async () => {
    const { user } = await openGallery();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Buscar número ou gráfico" })).toHaveFocus());
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("complementary")).not.toBeInTheDocument();
    await waitFor(() => expect(button("Adicionar")).toHaveFocus());
    expect(button("Adicionar")).toHaveAttribute("aria-expanded", "false");
  });

  it("adds nothing over the limit, and says why", async () => {
    const { user } = await openGallery(Array.from({ length: 24 }, (_, index) => aCard(index + 1)));
    const item = await screen.findByRole("button", { name: /^A receber em aberto/ });
    expect(item).toHaveAttribute("aria-disabled", "true");
    await user.click(item);
    expect(button("Salvar")).toBeDisabled();
    expect(screen.getByText("O dashboard tem o máximo de 24 cards. Remova um para adicionar outro.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Fórmula" })).not.toBeInTheDocument();
  });

  it("says when the list can't be read, and tries again", async () => {
    const fake = fakeDashboard([aCard(1, { title: "Saldo", formula: BALANCE })]);
    fake.fail("catalog", { status: 500, code: "internal", message: "Erro interno." });
    const { user } = await openGallery(undefined, fake);
    const gallery = screen.getByRole("complementary", { name: "Adicionar" });
    const retry = await within(gallery).findByRole("button", { name: "Tentar de novo" }, { timeout: 5000 });
    fake.recover("catalog");
    await user.click(retry);
    expect(await within(gallery).findByRole("button", { name: /^Saldo das contas/ })).toBeInTheDocument();
  });

  it("tries again a value that couldn't be read", async () => {
    const { fake, user } = await openGallery();
    fake.fail("preview", { status: 500, code: "internal", message: "Erro interno.", times: 1 });
    await user.click(await screen.findByRole("button", { name: /^A receber em aberto/ }));
    await user.click(await screen.findByRole("button", { name: "Tentar de novo: A receber em aberto" }));
    expect(await within(card("A receber em aberto")).findByText("R$ 182.340,55")).toBeInTheDocument();
  });

  it("offers nothing to a member without figures", async () => {
    const fake = fakeDashboard([aCard(1, { title: "Saldo" })]);
    fake.catalog = aCatalog({ metrics: [] });
    await openGallery(undefined, fake);
    expect(await screen.findByText("Você ainda não pode ver dados no dashboard.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Fórmula" })).not.toBeInTheDocument();
  });
});
