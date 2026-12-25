import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast, Toaster } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import type { Card, Formula } from "../api/types";
import { takeCardFocus } from "../lib/focus-card";
import {
  aCard,
  aCatalog,
  anUnsupportedCard,
  BALANCE,
  cardId,
  IDS,
  PAYABLE,
  RECEIVABLE,
  UNKNOWN_VALUES,
} from "../test/dashboard-factories";
import { CONFLICT_TEXT, fakeDashboard, HEAVY_TEXT } from "../test/dashboard-server";
import { CardEditor } from "./card-editor";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

type User = ReturnType<typeof userEvent.setup>;

const USER_ID = "01960000-0000-7000-8000-000000000001";
const STOCK: Formula = {
  metric: "inventory.stock",
  params: { product_id: IDS.soy, harvest: "current", owner: "company", unit: "sc" },
};

function open(id: string | null = null, options: Parameters<typeof renderInCompany>[1] = {}) {
  const user = userEvent.setup();
  const view = renderInCompany(
    <>
      <CardEditor cardId={id} />
      <Toaster />
    </>,
    { userId: USER_ID, ...options },
  );
  return { user, ...view };
}

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const row = (name: string) => screen.getByRole("listitem", { name });
const title = () => screen.getByRole("textbox", { name: "Título" });
const builder = () => within(screen.getByRole("group", { name: "O que mostrar" }));
const preview = () => screen.getByRole("region", { name: "Prévia do card" });
const measure = (scope: HTMLElement = document.body) =>
  within(scope).getByRole("combobox", { name: "Número" });

async function pick(user: User, control: HTMLElement, option: string | RegExp) {
  await user.click(control);
  await user.click(await screen.findByRole("option", { name: option }));
}

async function combine(user: User, item: string, scope: HTMLElement = document.body) {
  const buttons = within(scope).getAllByRole("button", { name: "Combinar com…" });
  await user.click(buttons[buttons.length - 1]);
  await user.click(await screen.findByRole("menuitem", { name: item }));
}

const savedCards = (fake: ReturnType<typeof fakeDashboard>, call = 0) =>
  (fake.callsTo("save")[call].body as { version: number; cards: Card[] }).cards;

beforeEach(() => {
  toast.dismiss();
  resetNavigation();
  takeCardFocus();
});

describe("a new card", () => {
  it("is made with one choice, previewed and saved at the end", async () => {
    const fake = fakeDashboard([aCard(1)]);
    const { user } = open();
    await waitFor(() => expect(measure()).toHaveFocus());
    expect(preview()).toHaveTextContent("Preencha o que falta para ver o resultado.");
    expect(screen.queryByText("Como a conta é lida")).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    await user.click(measure());
    const money = await screen.findByRole("group", { name: "Dinheiro" });
    expect(within(money).getAllByRole("option")).toHaveLength(4);
    expect(screen.getByRole("option", { name: "Estoque sc" })).toBeInTheDocument();
    await user.click(screen.getByRole("option", { name: /Saldo das contas/ }));

    expect(title()).toHaveValue("Saldo das contas");
    expect(await within(preview()).findByText("R$ 182.340,55")).toBeInTheDocument();
    expect(await screen.findByText("Prévia: R$ 182.340,55")).toHaveAttribute("role", "status");
    expect(screen.getByText("Há alterações não salvas")).toBeInTheDocument();
    expect(fake.callsTo("preview")).toHaveLength(1);

    await user.click(screen.getByRole("radio", { name: "Médio" }));
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
    const cards = savedCards(fake);
    expect(cards).toHaveLength(2);
    expect(cards[1]).toMatchObject({
      kind: "number",
      title: "Saldo das contas",
      width: 2,
      format: "auto",
      formula: BALANCE,
    });
    expect(takeCardFocus()).toBe(cards[1].id);
    expect(await screen.findByText("Card salvo.")).toBeInTheDocument();
    expect(window.sessionStorage).toHaveLength(0);
  });

  it("asks for the product and shows what the current harvest is today", async () => {
    const fake = fakeDashboard();
    const { user } = open();
    await pick(user, await screen.findByRole("combobox", { name: "Número" }), /^Estoque/);
    expect(screen.queryByRole("combobox", { name: "Safra" })).not.toBeInTheDocument();

    await user.click(button("Salvar card"));
    expect(await screen.findByText("Escolha o produto.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveFocus();
    expect(screen.getByText("Corrija os campos marcados.")).toHaveAttribute("role", "status");
    expect(fake.callsTo("save")).toHaveLength(0);

    await pick(user, screen.getByRole("combobox", { name: "Produto" }), "Milho");
    expect(title()).toHaveValue("Estoque · Milho");
    expect(screen.getByRole("combobox", { name: "Tipo da safra" })).toHaveTextContent(
      "Todas as safras em andamento",
    );
    expect(screen.getByText("Hoje: Milho 2026/27 e Milho safrinha 2027.")).toBeInTheDocument();

    await pick(user, screen.getByRole("combobox", { name: "Tipo da safra" }), "1ª safra (verão)");
    expect(screen.getByText("Hoje: nenhuma safra em andamento.")).toBeInTheDocument();
    await pick(user, screen.getByRole("combobox", { name: "Safra" }), /Milho 2026\/27/);
    expect(screen.queryByRole("combobox", { name: "Tipo da safra" })).not.toBeInTheDocument();
    expect(title()).toHaveValue("Estoque · Milho · Milho 2026/27");

    await pick(user, screen.getByRole("combobox", { name: "Produto" }), "Diesel");
    expect(screen.queryByRole("combobox", { name: "Safra" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Unidade" })).not.toBeInTheDocument();
    expect(screen.getByText("Em L.")).toBeInTheDocument();
  });

  it("offers only grains to a measure that reads only grains", async () => {
    fakeDashboard();
    const { user } = open();
    await pick(user, await screen.findByRole("combobox", { name: "Número" }), /a entregar/);
    await user.click(screen.getByRole("combobox", { name: "Produto" }));
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual(["Soja", "Milho"]);
  });

  it("does not choose a product for a member who may not read products", async () => {
    fakeDashboard().catalog = aCatalog({ products: [], harvests: [] });
    const { user } = open(null, { membership: restrictedTo("stock:read") });
    await pick(user, await screen.findByRole("combobox", { name: "Número" }), /^Estoque/);
    expect(screen.getByRole("combobox", { name: "Produto" })).toBeDisabled();
    expect(screen.getByText("Você não tem permissão para escolher produtos.")).toBeInTheDocument();
  });

  it("does not pass the limit of cards", async () => {
    const fake = fakeDashboard(Array.from({ length: 24 }, (_, index) => aCard(index + 1)));
    const { user } = open();
    await pick(user, await screen.findByRole("combobox", { name: "Número" }), /Saldo das contas/);
    await user.click(button("Salvar card"));
    expect(await screen.findByText(/O dashboard tem o máximo de 24 cards/)).toBeInTheDocument();
    expect(fake.callsTo("save")).toHaveLength(0);
  });
});

describe("a formula", () => {
  it("is built row by row and read back in words", async () => {
    const fake = fakeDashboard();
    const { user } = open();
    await pick(user, await screen.findByRole("combobox", { name: "Número" }), /Saldo das contas/);

    await combine(user, "Outro número do sistema");
    await waitFor(() => expect(measure(row("Número 2"))).toHaveFocus());
    expect(title()).toHaveValue("");
    expect(builder().getByText("Saldo das contas + …")).toBeInTheDocument();
    await pick(user, measure(row("Número 2")), /A receber em aberto/);

    await combine(user, "Valor fixo");
    const fixed = await screen.findByRole("textbox", { name: "Valor fixo" });
    await waitFor(() => expect(fixed).toHaveFocus());
    await user.type(fixed, "0,10");
    await pick(
      user,
      screen.getByRole("combobox", { name: "Operação antes do número 3" }),
      "× vezes",
    );
    expect(builder().getByText("Saldo das contas + (A receber em aberto × 0,10)")).toBeInTheDocument();
    expect(screen.getByText("3 de 12 números")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    await user.click(button("Salvar card"));
    expect(await screen.findByText("Dê um título ao card.")).toBeInTheDocument();
    expect(title()).toHaveFocus();
    await user.type(title(), "Caixa projetado");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
    expect(savedCards(fake)[0]).toMatchObject({
      title: "Caixa projetado",
      formula: { op: "add", args: [BALANCE, { op: "mul", args: [RECEIVABLE, { const: "0.10" }] }] },
    });
  });

  it("asks for the type of harvest as soon as the second number arrives", async () => {
    fakeDashboard([aCard(1, { formula: STOCK, title: "Estoque · Soja" })]);
    const { user } = open(cardId(1));
    await screen.findByRole("combobox", { name: "Tipo da safra" });

    await combine(user, "Valor fixo");
    expect(await screen.findByText("Escolha o tipo de safra para Soja.")).toBeInTheDocument();
    const season = screen.getByRole("combobox", { name: "Tipo da safra" });
    expect(season).toBeInvalid();
    await user.click(season);
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual([
      "1ª safra (verão)",
      "2ª safra (safrinha)",
      "3ª safra",
      "Sem tipo",
    ]);
    await user.click(screen.getByRole("option", { name: "Sem tipo" }));
    expect(screen.queryByText("Escolha o tipo de safra para Soja.")).not.toBeInTheDocument();
    expect(screen.getByText(/Para a safra cadastrada sem tipo\./)).toBeInTheDocument();

    await user.click(button("Remover o número 2"));
    expect(screen.getByRole("combobox", { name: "Tipo da safra" })).toHaveTextContent("Sem tipo");
  });

  it("moves and removes rows, keeping the focus near", async () => {
    const formula: Formula = { op: "add", args: [BALANCE, RECEIVABLE, PAYABLE] };
    fakeDashboard([aCard(1, { formula })]);
    const { user } = open(cardId(1));
    await screen.findByRole("group", { name: "O que mostrar" });

    await user.click(button("Subir o número 3"));
    expect(builder().getByText("Saldo das contas + A pagar em aberto + A receber em aberto")).toBeInTheDocument();
    expect(screen.getByText("Número 3 movido para a posição 2 de 3.")).toHaveAttribute("role", "status");
    expect(button("Subir o número 2")).toHaveFocus();
    await user.keyboard("{Enter}");
    expect(button("Descer o número 1")).toHaveFocus();

    await user.click(button("Remover o número 1"));
    expect(measure(row("Número 1"))).toHaveFocus();
    await user.click(button("Remover o número 2"));
    expect(button("Combinar com…")).toHaveFocus();
    expect(measure()).toHaveTextContent("Saldo das contas");
  });

  it("puts rows inside a group", async () => {
    const fake = fakeDashboard([aCard(1)]);
    const { user } = open(cardId(1));
    await screen.findByRole("combobox", { name: "Número" });
    await combine(user, "Grupo entre parênteses");
    const inside = await screen.findByRole("listitem", { name: "Grupo 2, número 1" });
    await waitFor(() => expect(measure(inside)).toHaveFocus());
    await pick(user, measure(inside), /A receber em aberto/);
    await combine(user, "Outro número do sistema", row("Número 2"));
    await pick(user, measure(await screen.findByRole("listitem", { name: "Grupo 2, número 2" })), /A pagar em aberto/);
    expect(
      builder().getByText("Saldo das contas + (A receber em aberto + A pagar em aberto)"),
    ).toBeInTheDocument();
    await user.click(button("Salvar card"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(savedCards(fake)[0].formula).toEqual({
      op: "add",
      args: [BALANCE, { op: "add", args: [RECEIVABLE, PAYABLE] }],
    });
  });

  it.each(["0.10", "1.000", "1.234,56"])("refuses the fixed number %s, typed or pasted", async (text) => {
    const fake = fakeDashboard([aCard(1, { formula: { op: "mul", args: [BALANCE, { const: "2" }] } })]);
    const { user } = open(cardId(1));
    const fixed = await screen.findByRole("textbox", { name: "Valor fixo" });
    for (const enter of [() => user.type(fixed, text), () => user.paste(text)]) {
      await user.clear(fixed);
      await enter();
      expect(fixed).toHaveValue(text);
      await user.tab();
      expect(await screen.findByText("Use vírgula para as casas decimais.")).toBeInTheDocument();
      expect(fixed).toBeInvalid();
    }
    await user.click(button("Salvar card"));
    await waitFor(() => expect(fixed).toHaveFocus());
    expect(fake.callsTo("save")).toHaveLength(0);
  });

  it("opens a stored fixed number without grouping it, and saves the same number", async () => {
    const formula: Formula = { op: "mul", args: [BALANCE, { const: "-1234567.50" }] };
    const fake = fakeDashboard([aCard(1, { formula })]);
    const { user } = open(cardId(1));
    expect(await screen.findByRole("textbox", { name: "Valor fixo" })).toHaveValue("-1234567,50");
    expect(builder().getByText("Saldo das contas × −1.234.567,50")).toBeInTheDocument();
    await user.type(title(), " novo");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(savedCards(fake)[0].formula).toEqual(formula);
  });

  it("stops at twelve numbers", async () => {
    const formula: Formula = {
      op: "add",
      args: [
        { op: "mul", args: Array.from({ length: 6 }, () => ({ const: "1" })) },
        { op: "mul", args: Array.from({ length: 6 }, () => ({ const: "2" })) },
      ],
    };
    fakeDashboard([aCard(1, { formula })]);
    open(cardId(1));
    expect(await screen.findByText("A conta chegou ao máximo de 12 números.")).toBeInTheDocument();
    expect(button("Combinar com…")).toBeDisabled();
  });

  it("warns about mixed units in the form too", async () => {
    const fake = fakeDashboard([aCard(1, { formula: { op: "add", args: [BALANCE, { const: "1" }] } })]);
    fake.preview = () => ({ unit: "none", warnings: [{ code: "mixed_units", units: ["brl", "sc"] }] });
    open(cardId(1));
    expect(
      await screen.findAllByText("Atenção: este card combina unidades diferentes (R$ e sc)."),
    ).toHaveLength(2);
  });
});

describe("the preview", () => {
  it("ignores an answer that arrives after a newer question", async () => {
    const fake = fakeDashboard();
    fake.preview = (card) => ({ value: JSON.stringify(card?.formula) === JSON.stringify(BALANCE) ? "1.00" : "2.00" });
    const { user } = open();
    const releaseFirst = fake.hold("preview");
    await pick(user, await screen.findByRole("combobox", { name: "Número" }), /Saldo das contas/);
    await waitFor(() => expect(fake.callsTo("preview")).toHaveLength(1));
    const releaseSecond = fake.hold("preview");
    await pick(user, measure(), /A pagar em aberto/);
    await waitFor(() => expect(fake.callsTo("preview")).toHaveLength(2));
    releaseSecond();
    expect(await within(preview()).findByText("R$ 2,00")).toBeInTheDocument();
    releaseFirst();
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(within(preview()).getByText("R$ 2,00")).toBeInTheDocument();
    expect(within(preview()).queryByText("R$ 1,00")).not.toBeInTheDocument();
  });
});

describe("the title", () => {
  it("stops following the card once it is typed, and can follow again", async () => {
    fakeDashboard();
    const { user } = open();
    await pick(user, await screen.findByRole("combobox", { name: "Número" }), /Saldo das contas/);
    await user.clear(title());
    await user.type(title(), "Meu caixa");
    expect(screen.getByText("9/60")).toBeInTheDocument();
    await pick(user, measure(), /A pagar em aberto/);
    expect(title()).toHaveValue("Meu caixa");
    await user.click(button("Usar o título sugerido"));
    expect(title()).toHaveValue("A pagar em aberto");
    await pick(user, measure(), /Saldo das contas/);
    expect(title()).toHaveValue("Saldo das contas");
  });

  it("loses its error when the suggestion fills it", async () => {
    fakeDashboard();
    const { user } = open();
    await screen.findByRole("combobox", { name: "Número" });
    await user.click(button("Salvar card"));
    expect(await screen.findByText("Dê um título ao card.")).toBeInTheDocument();
    await pick(user, measure(), /Saldo das contas/);
    expect(title()).toHaveValue("Saldo das contas");
    await waitFor(() => expect(screen.queryByText("Dê um título ao card.")).not.toBeInTheDocument());
    expect(title()).toBeValid();
  });

  it("refuses more than sixty characters", async () => {
    const fake = fakeDashboard([aCard(1)]);
    const { user } = open(cardId(1));
    await user.click(await screen.findByRole("textbox", { name: "Título" }));
    await user.paste("a".repeat(60));
    await user.click(button("Salvar card"));
    expect(await screen.findByText("O título pode ter até 60 caracteres.")).toBeInTheDocument();
    expect(fake.callsTo("save")).toHaveLength(0);
  });
});

describe("editing a card", () => {
  const cards = () => [aCard(1, { title: "Caixa" }), aCard(2, { title: "Outro", formula: PAYABLE })];

  it("opens filled, previews at once and keeps the place of the card", async () => {
    const fake = fakeDashboard(cards());
    const { user } = open(cardId(1));
    await waitFor(() => expect(title()).toHaveFocus());
    expect(title()).toHaveValue("Caixa");
    expect(await within(preview()).findByText("R$ 182.340,55")).toBeInTheDocument();
    await user.type(title(), " do mês");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(fake.callsTo("save")[0].body).toEqual({
      version: 3,
      cards: [{ ...cards()[0], title: "Caixa do mês" }, cards()[1]],
    });
  });

  it("says when the card does not exist", async () => {
    fakeDashboard(cards());
    open(cardId(9));
    expect(await screen.findByText("Card não encontrado")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao dashboard" })).toHaveAttribute("href", "/painel");
  });

  it("does not open a card of a newer version", async () => {
    fakeDashboard([...cards(), anUnsupportedCard(9)]);
    open(cardId(9));
    expect(await screen.findByText("Vendas por mês")).toBeInTheDocument();
    expect(screen.getByText(/Esta versão do sistema não mostra este card/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar card" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao dashboard" })).toHaveAttribute("href", "/painel");
  });

  it("saves beside a card of a newer version without changing it", async () => {
    const unsupported = anUnsupportedCard(9);
    const fake = fakeDashboard([unsupported, ...cards()]);
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(savedCards(fake)).toEqual([unsupported, { ...cards()[0], title: "Caixa novo" }, cards()[1]]);
  });

  it("never saves over a card that a newer version changed elsewhere", async () => {
    const fake = fakeDashboard(cards());
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    fake.dashboard = { version: 9, cards: [anUnsupportedCard(1), cards()[1]] };
    await user.click(button("Salvar card"));
    await user.click(await screen.findByRole("button", { name: "Recarregar dashboard" }));
    expect(await screen.findByText(/Esta versão do sistema não mostra este card/)).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar card" })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Vendas por mês" })).toHaveFocus());
    expect(fake.callsTo("save")).toHaveLength(1);
  });

  it.each(UNKNOWN_VALUES)("keeps the form when the preview answers with %s", async (_, change) => {
    fakeDashboard(cards()).preview = () => change;
    open(cardId(1));
    const text = /Esta versão do sistema não mostra este card/;
    const shown = await within(await screen.findByRole("region", { name: "Prévia do card" })).findAllByText(text);
    expect(shown).toHaveLength(2);
    expect(title()).toHaveValue("Caixa");
    expect(button("Salvar card")).toBeEnabled();
  });

  it("keeps a measure the member lost, and points at a product that is gone", async () => {
    const lost: Formula = { metric: "finance.position_bought", params: { product_id: IDS.soy, harvest: "current" } };
    const gone: Formula = { metric: "inventory.stock", params: { product_id: IDS.gone, harvest: "current" } };
    fakeDashboard([aCard(1, { formula: lost }), aCard(2, { formula: gone })]);
    const first = open(cardId(1));
    expect(await screen.findByRole("combobox", { name: "Número" })).toHaveTextContent("Comprado");
    expect(screen.getByText("Você não pode ver este dado agora.")).toBeInTheDocument();
    first.unmount();
    open(cardId(2));
    expect(await screen.findByText("Este produto não existe mais. Escolha outro.")).toBeInTheDocument();
  });

  it("asks before it throws away what was typed", async () => {
    fakeDashboard(cards());
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    await user.keyboard("{Escape}");
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await user.click(within(dialog).getByRole("button", { name: "Continuar editando" }));
    expect(router.push).not.toHaveBeenCalled();
    expect(title()).toHaveValue("Caixa novo");
    await user.click(button("Cancelar"));
    await user.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
    expect(window.sessionStorage).toHaveLength(0);
  });

  it("gives back what was typed after a reload", async () => {
    fakeDashboard(cards());
    const first = open(cardId(1));
    await first.user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    first.unmount();
    open(cardId(1));
    expect(await screen.findByText("Recuperamos o que você digitou.")).toBeInTheDocument();
    expect(title()).toHaveValue("Caixa novo");
    expect(screen.getByText("Há alterações não salvas")).toBeInTheDocument();
  });

  it("keeps what was typed over a change made elsewhere", async () => {
    const fake = fakeDashboard(cards());
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    const elsewhere = [aCard(5), ...cards()];
    fake.dashboard = { version: 9, cards: elsewhere };
    await user.click(button("Salvar card"));
    const dialog = await screen.findByRole("alertdialog", { name: "O dashboard foi alterado em outra tela" });
    expect(dialog).toHaveTextContent(CONFLICT_TEXT);
    await user.click(within(dialog).getByRole("button", { name: "Recarregar dashboard" }));
    const notice = await screen.findByText(/O que você digitou foi mantido/);
    await waitFor(() => expect(notice.closest("[role='status']")).toHaveFocus());
    expect(title()).toHaveValue("Caixa novo");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
    expect(fake.callsTo("save")[1].body).toEqual({
      version: 9,
      cards: [elsewhere[0], { ...elsewhere[1], title: "Caixa novo" }, elsewhere[2]],
    });
  });

  it("keeps the form when the reload after a conflict fails", async () => {
    const fake = fakeDashboard(cards());
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    fake.dashboard = { version: 9, cards: cards() };
    await user.click(button("Salvar card"));
    fake.fail("layout", { status: 500, code: "internal", message: "Erro interno.", times: 1 });
    await user.click(await screen.findByRole("button", { name: "Recarregar dashboard" }));
    expect(await screen.findByText("Não foi possível carregar o seu dashboard.")).toBeInTheDocument();
    expect(screen.getByDisplayValue("Caixa novo")).toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: "Recarregar dashboard" }));
    expect(await screen.findByText(/O que você digitou foi mantido/)).toBeInTheDocument();
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
  });

  it("puts back at the end a card that was removed elsewhere", async () => {
    const fake = fakeDashboard(cards());
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    fake.dashboard = { version: 9, cards: [cards()[1]] };
    await user.click(button("Salvar card"));
    await user.click(await screen.findByRole("button", { name: "Recarregar dashboard" }));
    expect(await screen.findByText(/Este card foi removido em outra tela/)).toBeInTheDocument();
    await user.click(button("Salvar card"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(2));
    expect(savedCards(fake, 1).map((card) => card.id)).toEqual([cardId(2), cardId(1)]);
  });
});

describe("what the API refuses", () => {
  async function saveWith(failure: { status: number; code: string; message: string; field?: string }) {
    const fake = fakeDashboard([aCard(7), aCard(1, { title: "Caixa" })]);
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    fake.fail("save", failure);
    await user.click(button("Salvar card"));
    return user;
  }

  it("shows a refused title at the title", async () => {
    await saveWith({ status: 422, code: "invalid", message: "Título recusado.", field: "cards/1/title" });
    expect(await screen.findByText("Título recusado.")).toBeInTheDocument();
    expect(title()).toBeInvalid();
    expect(screen.getByText("Há alterações não salvas")).toBeInTheDocument();
  });

  it("shows a refused formula in the builder", async () => {
    await saveWith({ status: 422, code: "invalid", message: "Este produto não tem safra.", field: "cards/1/formula" });
    expect(await screen.findByText("Este produto não tem safra.")).toBeInTheDocument();
    const account = screen.getByRole("group", { name: "O que mostrar" });
    await waitFor(() => expect(account).toHaveFocus());
    expect(account).toHaveAccessibleDescription("Este produto não tem safra.");
  });

  it("sends the member back to the panel when it is too heavy", async () => {
    await saveWith({ status: 422, code: "invalid", message: HEAVY_TEXT, field: "cards" });
    expect(await screen.findByText(HEAVY_TEXT)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao dashboard" })).toHaveAttribute("href", "/painel");
  });

  it("keeps the form when the server fails", async () => {
    await saveWith({ status: 500, code: "internal", message: "Erro interno." });
    expect(await screen.findByText("Não foi possível salvar o card. Tente de novo.")).toBeInTheDocument();
    expect(title()).toHaveValue("Caixa novo");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows the page without permission", async () => {
    await saveWith({ status: 403, code: "forbidden", message: "Sem permissão." });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("shows a format the preview refused beside the format", async () => {
    const fake = fakeDashboard([aCard(1)]);
    const { user } = open(cardId(1));
    await within(await screen.findByRole("region", { name: "Prévia do card" })).findByText("R$ 182.340,55");
    fake.fail("preview", { status: 422, code: "invalid", message: "Use porcentagem só em divisão.", field: "cards/0/format" });
    await pick(user, screen.getByRole("combobox", { name: "Formato" }), "Porcentagem");
    expect(await screen.findByText("Use porcentagem só em divisão.")).toBeInTheDocument();
  });

  it("saves even when the preview is busy", async () => {
    const fake = fakeDashboard([aCard(1)]);
    fake.fail("preview", { status: 503, code: "busy", message: "Ocupado." });
    const { user } = open(cardId(1));
    expect(
      await screen.findByText("O dashboard está ocupado. Tente de novo em instantes.", {}, { timeout: 5_000 }),
    ).toBeInTheDocument();
    await user.type(title(), " novo");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
  });
});

describe("before the form", () => {
  it("offers a retry when the catalog fails", async () => {
    fakeDashboard().fail("catalog", { status: 500, code: "internal", message: "Erro.", times: 1 });
    const { user } = open();
    expect(await screen.findByText("Não foi possível carregar os dados do dashboard.")).toBeInTheDocument();
    await user.click(button("Tentar de novo"));
    expect(await screen.findByRole("combobox", { name: "Número" })).toBeInTheDocument();
  });

  it("sends back a member who may read nothing", async () => {
    fakeDashboard().catalog = aCatalog({ metrics: [] });
    open();
    expect(await screen.findByText("Você ainda não pode ver dados no dashboard.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao dashboard" })).toBeInTheDocument();
  });

  it("opens the measures in a sheet on a phone", async () => {
    setViewportWidth(360);
    fakeDashboard();
    const { user } = open();
    await user.click(await screen.findByRole("combobox", { name: "Número" }));
    const sheet = await screen.findByRole("dialog", { name: "Número" });
    expect(sheet).toHaveAccessibleDescription("Digite para buscar e escolha uma opção.");
    await user.click(within(sheet).getByRole("option", { name: /Saldo das contas/ }));
    expect(measure()).toHaveTextContent("Saldo das contas");
  });
});
