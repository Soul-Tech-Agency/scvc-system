import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast, Toaster } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import type { LayoutCard } from "../api/types";
import { requestCardFocus } from "../lib/focus-card";
import {
  aCard,
  aCatalog,
  anUnsupportedCard,
  cardId,
  IDS,
  PAYABLE,
  RECEIVABLE,
  UNKNOWN_VALUES,
} from "../test/dashboard-factories";
import { CONFLICT_TEXT, fakeDashboard } from "../test/dashboard-server";
import { DashboardPage } from "./dashboard-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const THREE = () => [
  aCard(1, { title: "Saldo" }),
  aCard(2, { title: "A receber", formula: RECEIVABLE }),
  aCard(3, { title: "A pagar", formula: PAYABLE }),
];

function open() {
  const user = userEvent.setup();
  renderInCompany(
    <>
      <DashboardPage />
      <Toaster />
    </>,
  );
  return user;
}

const card = (title: string) => screen.getByRole("region", { name: title });
const findCard = (title: string) => screen.findByRole("region", { name: title });
const titles = () => screen.getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent);
const button = (name: string | RegExp) => screen.getByRole("button", { name });

async function choose(user: ReturnType<typeof userEvent.setup>, menu: string, item: string) {
  await user.click(await screen.findByRole("button", { name: menu }));
  await user.click(await screen.findByRole("menuitem", { name: item }));
}

beforeEach(() => {
  toast.dismiss();
  resetNavigation();
});

describe("the panel with cards", () => {
  it("shows the titles first and then the values", async () => {
    const fake = fakeDashboard(THREE(), { [cardId(2)]: { value: "96210.00" } });
    const release = fake.hold("values");
    open();

    expect(await findCard("Saldo")).toHaveTextContent("Calculando…");
    expect(screen.queryByText(/Atualizado às/)).not.toBeInTheDocument();
    release();

    expect(await within(card("A receber")).findByText("R$ 96.210,00")).toBeInTheDocument();
    expect(screen.getByText("Atualizado às 14:32")).toBeInTheDocument();
    expect(screen.getByText("3 de 24 cards")).toBeInTheDocument();
    expect(screen.getByText("Painel atualizado às 14:32.")).toHaveAttribute("role", "status");
    expect(titles()).toEqual(["Saldo", "A receber", "A pagar"]);
    expect(fake.callsTo("catalog")).toHaveLength(0);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("keeps the old values while it refreshes, and when the refresh fails", async () => {
    const fake = fakeDashboard(THREE());
    const user = open();
    await within(await findCard("Saldo")).findByText("R$ 182.340,55");
    const release = fake.hold("values");
    fake.fail("values", { status: 500, code: "internal", message: "Erro interno." });

    await user.click(button("Atualizar"));
    expect(await screen.findByRole("button", { name: "Atualizando…" })).toBeDisabled();
    expect(within(card("Saldo")).getByText("R$ 182.340,55")).toBeInTheDocument();
    release();

    expect(await screen.findByText("Não foi possível atualizar o painel.")).toBeInTheDocument();
    expect(within(card("Saldo")).getByText("R$ 182.340,55")).toBeInTheDocument();
    expect(screen.queryByText("Não foi possível calcular os números do painel.")).not.toBeInTheDocument();
  });

  it("offers one retry for the whole panel when no value could be read", async () => {
    const fake = fakeDashboard(THREE());
    fake.fail("values", { status: 500, code: "internal", message: "Erro interno.", times: 1 });
    const user = open();

    expect(await screen.findByText("Não foi possível calcular os números do painel.")).toBeInTheDocument();
    expect(card("Saldo")).toHaveTextContent("Não foi possível calcular.");
    expect(screen.queryByRole("button", { name: /Tentar de novo: / })).not.toBeInTheDocument();
    await user.click(button("Tentar de novo"));
    expect(await within(card("Saldo")).findByText("R$ 182.340,55")).toBeInTheDocument();
  });

  it("waits and asks once more when the panel is busy", async () => {
    const fake = fakeDashboard(THREE());
    fake.fail("values", { status: 503, code: "busy", message: "Ocupado." });
    open();

    expect(
      await screen.findByText("O painel está ocupado. Tente de novo em instantes.", {}, { timeout: 5_000 }),
    ).toBeInTheDocument();
    expect(fake.callsTo("values")).toHaveLength(2);
  });

  it("calculates again only the card that failed", async () => {
    const fake = fakeDashboard(THREE(), { [cardId(2)]: { state: "failed", value: null, unit: null } });
    fake.preview = () => ({ value: "10.00" });
    const user = open();
    await findCard("A receber");

    await user.click(await screen.findByRole("button", { name: "Tentar de novo: A receber" }));
    expect(await within(card("A receber")).findByText("R$ 10,00")).toBeInTheDocument();
    expect(fake.callsTo("preview").map((call) => call.body)).toEqual([{ card_id: cardId(2) }]);
    expect(fake.callsTo("values")).toHaveLength(1);
  });

  it("shows the current panel when the card it retries is gone", async () => {
    const fake = fakeDashboard(THREE(), { [cardId(2)]: { state: "failed", value: null, unit: null } });
    const user = open();
    const retry = await screen.findByRole("button", { name: "Tentar de novo: A receber" });
    fake.fail("preview", { status: 404, code: "not_found", message: "Registro não encontrado." });
    fake.dashboard = { version: 4, cards: [THREE()[0]] };

    await user.click(retry);
    await waitFor(() => expect(titles()).toEqual(["Saldo"]));
  });

  it("says when the panel itself could not be read", async () => {
    const fake = fakeDashboard(THREE());
    fake.fail("layout", { status: 500, code: "internal", message: "Erro interno.", times: 1 });
    const user = open();
    expect(await screen.findByText("Não foi possível carregar o seu painel.")).toBeInTheDocument();
    await user.click(button("Tentar de novo"));
    expect(await findCard("Saldo")).toBeInTheDocument();
  });

  it("shows the page without permission when the API refuses it", async () => {
    fakeDashboard().fail("layout", { status: 403, code: "forbidden", message: "Sem permissão." });
    open();
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("stops offering a new card at the limit", async () => {
    fakeDashboard(Array.from({ length: 24 }, (_, index) => aCard(index + 1)));
    open();
    expect(await screen.findByText("24 de 24 cards")).toBeInTheDocument();
    expect(button("Adicionar card")).toBeDisabled();
    expect(button("Adicionar card")).toHaveAccessibleDescription(
      "O painel tem o máximo de 24 cards. Remova um para adicionar outro.",
    );
  });

  it("reads the names only when a card needs one", async () => {
    const formula = { metric: "finance.account_balance", params: { account_id: IDS.account } };
    const fake = fakeDashboard([aCard(1, { title: "Banco", formula })]);
    open();
    expect(await screen.findByText("Conta: Banco Exemplo")).toBeInTheDocument();
    expect(fake.callsTo("catalog")).toHaveLength(1);
  });

  it("moves the focus to the card that was just saved", async () => {
    fakeDashboard(THREE());
    requestCardFocus(cardId(3));
    open();
    await findCard("A pagar");
    await waitFor(() => expect(screen.getByRole("heading", { name: "A pagar" })).toHaveFocus());
  });
});

describe("removing and clearing", () => {
  it("removes a card, keeps the values and moves to the next one", async () => {
    const fake = fakeDashboard(THREE());
    const user = open();
    await within(await findCard("Saldo")).findByText("R$ 182.340,55");

    await choose(user, "Ações do card A receber", "Remover");
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o card A receber?" });
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await screen.findByText("Card removido.")).toBeInTheDocument();
    expect(titles()).toEqual(["Saldo", "A pagar"]);
    expect(fake.callsTo("save")[0].body).toEqual({ version: 3, cards: [THREE()[0], THREE()[2]] });
    expect(fake.callsTo("values")).toHaveLength(1);
    await waitFor(() => expect(button("Ações do card A pagar")).toHaveFocus());
  });

  it("goes to the button that adds when the last card in order is removed", async () => {
    fakeDashboard(THREE());
    const user = open();
    await choose(user, "Ações do card A pagar", "Remover");
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    await waitFor(() => expect(screen.getByRole("link", { name: "Adicionar card" })).toHaveFocus());
  });

  it("goes to the start when the only card is removed", async () => {
    fakeDashboard([THREE()[0]]);
    const user = open();
    await choose(user, "Ações do card Saldo", "Remover");
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Seu painel está vazio" })).toHaveFocus());
  });

  it("does not clear a panel that changed elsewhere", async () => {
    const fake = fakeDashboard(THREE());
    const user = open();
    await within(await findCard("Saldo")).findByText("R$ 182.340,55");
    fake.dashboard = { version: 9, cards: [...THREE(), aCard(4, { title: "De outra aba" })] };
    await choose(user, "Mais ações do painel", "Limpar painel");
    await user.click(await screen.findByRole("button", { name: "Limpar painel" }));
    const dialog = await screen.findByRole("alertdialog", { name: "O painel foi alterado em outra tela" });
    expect(dialog).not.toHaveTextContent("A nova ordem não foi salva.");
    await user.click(within(dialog).getByRole("button", { name: "Recarregar painel" }));
    await waitFor(() => expect(titles()).toEqual(["Saldo", "A receber", "A pagar", "De outra aba"]));
    expect(fake.callsTo("reset")).toHaveLength(1);
  });

  it("clears the panel and offers the start again", async () => {
    const fake = fakeDashboard(THREE());
    const user = open();
    await choose(user, "Mais ações do painel", "Limpar painel");
    const dialog = await screen.findByRole("alertdialog", { name: "Limpar o painel?" });
    expect(dialog).toHaveTextContent("Todos os 3 cards saem do seu painel.");
    await user.click(within(dialog).getByRole("button", { name: "Limpar painel" }));

    expect(await screen.findByText("Painel limpo.")).toBeInTheDocument();
    expect(fake.callsTo("reset")[0].body).toEqual({ version: 3 });
    await waitFor(() => expect(screen.getByRole("heading", { name: "Seu painel está vazio" })).toHaveFocus());
  });

  it("does not repeat a removal over a change made elsewhere", async () => {
    const fake = fakeDashboard(THREE());
    const user = open();
    await within(await findCard("Saldo")).findByText("R$ 182.340,55");
    fake.dashboard = { version: 9, cards: [aCard(5, { title: "De outra tela" }), ...THREE()] };

    await choose(user, "Ações do card Saldo", "Remover");
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "O painel foi alterado em outra tela" });
    expect(dialog).toHaveTextContent(CONFLICT_TEXT);
    expect(dialog).not.toHaveTextContent("A nova ordem não foi salva.");
    await waitFor(() => expect(within(dialog).getByRole("button")).toHaveFocus());
    await user.keyboard("{Escape}");
    expect(dialog).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Recarregar painel" }));

    await waitFor(() => expect(titles()).toEqual(["De outra tela", "Saldo", "A receber", "A pagar"]));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Meu painel" })).toHaveFocus());
    expect(fake.callsTo("save")).toHaveLength(1);
  });
});

describe("organizing", () => {
  async function organize() {
    const fake = fakeDashboard(THREE());
    const user = open();
    await within(await findCard("Saldo")).findByText("R$ 182.340,55");
    await choose(user, "Mais ações do painel", "Organizar cards");
    await screen.findByRole("heading", { name: "Meu painel · Organizando" });
    return { fake, user };
  }
  const order = () =>
    within(screen.getByRole("region", { name: "Meu painel · Organizando" }))
      .getAllByRole("listitem")
      .map((item) => item.textContent);

  it("saves the new order once, at the end", async () => {
    const { fake, user } = await organize();
    expect(screen.queryByText("R$ 182.340,55")).not.toBeInTheDocument();
    expect(button("Salvar ordem")).toBeDisabled();
    expect(button("Subir o card Saldo")).toBeDisabled();
    expect(button("Descer o card A pagar")).toBeDisabled();

    await user.click(button("Subir o card A pagar"));
    expect(button("Subir o card A pagar")).toHaveFocus();
    expect(screen.getByText("A pagar movido para a posição 2 de 3.")).toHaveAttribute("role", "status");
    await user.keyboard("{Enter}");
    expect(order()).toEqual(["1 de 3A pagar", "2 de 3Saldo", "3 de 3A receber"]);
    expect(button("Descer o card A pagar")).toHaveFocus();
    expect(await seriousAxeViolations()).toEqual([]);
    expect(fake.callsTo("save")).toHaveLength(0);

    await user.click(button("Salvar ordem"));
    expect(await screen.findByText("Ordem salva.")).toBeInTheDocument();
    expect(titles()).toEqual(["A pagar", "Saldo", "A receber"]);
    expect(within(card("Saldo")).getByText("R$ 182.340,55")).toBeInTheDocument();
    expect(fake.callsTo("values")).toHaveLength(1);
    await waitFor(() => expect(button("Mais ações do painel")).toHaveFocus());
  });

  it("leaves with Esc, asking only when the order changed", async () => {
    const { fake, user } = await organize();
    await user.click(button("Descer o card Saldo"));
    await user.keyboard("{Escape}");
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar a nova ordem?" });
    await user.click(within(dialog).getByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(titles()).toEqual(["Saldo", "A receber", "A pagar"]));
    expect(fake.callsTo("save")).toHaveLength(0);

    await choose(user, "Mais ações do painel", "Organizar cards");
    await user.click(await screen.findByRole("button", { name: "Cancelar" }));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await waitFor(() => expect(button("Mais ações do painel")).toHaveFocus());
  });

  it("says that the order was not saved when the panel changed elsewhere", async () => {
    const { fake, user } = await organize();
    fake.dashboard = { ...fake.dashboard, version: 8 };
    await user.click(button("Descer o card Saldo"));
    await user.click(button("Salvar ordem"));
    const dialog = await screen.findByRole("alertdialog", { name: "O painel foi alterado em outra tela" });
    expect(dialog).toHaveTextContent("A nova ordem não foi salva.");
    await user.click(within(dialog).getByRole("button", { name: "Recarregar painel" }));
    expect(await screen.findByRole("heading", { name: "Meu painel" })).toBeInTheDocument();
    expect(titles()).toEqual(["Saldo", "A receber", "A pagar"]);
  });

  it("never drops a card that another tab added while the values were on the way", async () => {
    const fake = fakeDashboard(THREE());
    const release = fake.hold("values");
    const user = open();
    await findCard("Saldo");
    await choose(user, "Mais ações do painel", "Organizar cards");
    await screen.findByRole("heading", { name: "Meu painel · Organizando" });
    const added = [...THREE(), aCard(4, { title: "De outra aba" })];
    fake.dashboard = { version: 4, cards: added };
    release();
    await waitFor(() => expect(fake.callsTo("layout")).toHaveLength(2));

    await user.click(button("Descer o card Saldo"));
    await user.click(button("Salvar ordem"));
    const dialog = await screen.findByRole("alertdialog", { name: "O painel foi alterado em outra tela" });
    expect(fake.dashboard.cards).toEqual(added);
    expect(fake.callsTo("save")[0].body).toMatchObject({ version: 3 });
    await user.click(within(dialog).getByRole("button", { name: "Recarregar painel" }));
    await waitFor(() => expect(titles()).toEqual(["Saldo", "A receber", "A pagar", "De outra aba"]));
  });

  it("leaves with Esc before anything inside was used", async () => {
    const { user } = await organize();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Meu painel · Organizando" })).toHaveFocus());
    await user.keyboard("{Escape}");
    expect(await screen.findByRole("heading", { name: "Meu painel" })).toBeInTheDocument();
    await waitFor(() => expect(button("Mais ações do painel")).toHaveFocus());
  });

  it("shows what the API refused beside the action", async () => {
    const { fake, user } = await organize();
    fake.fail("save", { status: 422, code: "invalid", message: "Dados demais.", field: "cards" });
    await user.click(button("Descer o card Saldo"));
    await user.click(button("Salvar ordem"));
    expect(await screen.findByRole("alert")).toHaveTextContent("Dados demais.");
    expect(button("Salvar ordem")).toBeEnabled();
  });
});

describe("the empty panel", () => {
  const start = () => screen.findByRole("button", { name: "Começar com sugestões" });

  async function suggest(user: ReturnType<typeof userEvent.setup>) {
    await waitFor(async () => expect(await start()).toBeEnabled());
    await user.click(await start());
  }

  it("fills itself with the suggestions", async () => {
    const fake = fakeDashboard();
    fake.suggested = { cards: THREE(), truncated: true };
    const user = open();
    expect(await screen.findByRole("heading", { name: "Seu painel está vazio" })).toBeInTheDocument();
    await waitFor(async () => expect(await start()).toBeEnabled());
    expect(await seriousAxeViolations()).toEqual([]);
    expect(fake.callsTo("values")).toHaveLength(0);
    await suggest(user);

    expect(await screen.findByText("3 cards adicionados.")).toBeInTheDocument();
    expect(await within(card("Saldo")).findByText("R$ 182.340,55")).toBeInTheDocument();
    expect(fake.callsTo("suggest")[0].body).toEqual({ version: 0 });
    expect(screen.getByRole("heading", { name: "Saldo" })).toHaveFocus();
    expect(screen.getByText(/Nem todas as sugestões couberam/)).toBeInTheDocument();
    await user.click(button("Entendi"));
    expect(screen.queryByText(/Nem todas as sugestões couberam/)).not.toBeInTheDocument();
  });

  it("says when there is nothing to suggest", async () => {
    fakeDashboard();
    const user = open();
    await suggest(user);
    expect(await screen.findByText(/Não há sugestões para o que você pode ver agora/)).toBeInTheDocument();
    expect(await start()).toBeEnabled();
  });

  it("shows the cards that another tab already added", async () => {
    const fake = fakeDashboard();
    const user = open();
    await screen.findByRole("heading", { name: "Seu painel está vazio" });
    fake.dashboard = { version: 1, cards: THREE() };
    fake.fail("suggest", { status: 409, code: "dashboard_not_empty", message: "O painel já tem cards." });
    await suggest(user);
    expect(await screen.findByText("Seu painel já tem cards.")).toBeInTheDocument();
    expect(await findCard("Saldo")).toBeInTheDocument();
  });

  it("asks to reload when the panel changed before the suggestions", async () => {
    const fake = fakeDashboard();
    const user = open();
    await screen.findByRole("heading", { name: "Seu painel está vazio" });
    fake.dashboard = { version: 2, cards: [] };
    await suggest(user);
    const dialog = await screen.findByRole("alertdialog", { name: "O painel foi alterado em outra tela" });
    await user.click(within(dialog).getByRole("button", { name: "Recarregar painel" }));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Meu painel" })).toHaveFocus());
    fake.suggested = { cards: THREE(), truncated: false };
    await suggest(user);
    expect(await findCard("Saldo")).toBeInTheDocument();
    expect(fake.callsTo("suggest").map((call) => call.body)).toEqual([{ version: 0 }, { version: 2 }]);
  });

  it("stays when the suggestions fail", async () => {
    fakeDashboard().fail("suggest", { status: 500, code: "internal", message: "Erro interno." });
    const user = open();
    await suggest(user);
    expect(await screen.findByText("Não foi possível montar o painel. Tente de novo.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Seu painel está vazio" })).toBeInTheDocument();
  });

  it("offers nothing to a member who may read nothing", async () => {
    fakeDashboard().catalog = aCatalog({ metrics: [] });
    open();
    expect(await screen.findByText("Você ainda não pode ver dados no painel")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Começar com sugestões" })).not.toBeInTheDocument();
    expect(screen.queryByText("Adicionar card")).not.toBeInTheDocument();
  });

  it("blocks both ways while the catalog is missing", async () => {
    fakeDashboard().fail("catalog", { status: 500, code: "internal", message: "Erro.", times: 1 });
    const user = open();
    expect(await screen.findByText("Não foi possível carregar os dados do painel.")).toBeInTheDocument();
    expect(await start()).toBeDisabled();
    expect(button("Adicionar card")).toBeDisabled();
    await user.click(button("Tentar de novo"));
    expect(await screen.findByRole("link", { name: "Adicionar card" })).toHaveAttribute("href", "/painel/novo");
  });
});

describe("a card of a newer version", () => {
  const TEXT = "Esta versão do sistema não mostra este card. Recarregue a página. O card continua salvo.";
  const MIXED = () => [aCard(1, { title: "Saldo" }), anUnsupportedCard(2), aCard(3, { title: "A pagar" })];

  it("says so in its place, with the other cards working", async () => {
    fakeDashboard(MIXED());
    const user = open();

    expect(await findCard("Vendas por mês")).toHaveTextContent(TEXT);
    expect(await within(card("Saldo")).findByText("R$ 182.340,55")).toBeInTheDocument();
    expect(within(card("A pagar")).getByText("R$ 182.340,55")).toBeInTheDocument();
    expect(screen.getByText("3 de 24 cards")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    await user.click(button("Ações do card Vendas por mês"));
    expect((await screen.findAllByRole("menuitem")).map((item) => item.textContent)).toEqual(["Remover"]);
  });

  it.each<[string, object]>([
    ["of an unknown kind", { kind: "chart", series: [{ label: "Soja" }] }],
    ["without a formula", { formula: undefined }],
    ["with an unknown form", { formula: { op: "add" } }],
    ["with an unknown field", { note: "x" }],
  ])("draws a card %s as one it does not know, and sends it back as received", async (_, change) => {
    const received = { ...aCard(2, { title: "Novo" }), ...change } as LayoutCard;
    const fake = fakeDashboard([aCard(1, { title: "Saldo" }), received]);
    const user = open();

    expect(await findCard("Novo")).toHaveTextContent(TEXT);
    expect(await within(card("Saldo")).findByText("R$ 182.340,55")).toBeInTheDocument();
    await choose(user, "Ações do card Saldo", "Remover");
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    await waitFor(() => expect(titles()).toEqual(["Novo"]));
    expect(fake.callsTo("save")[0].body).toEqual({ version: 3, cards: [JSON.parse(JSON.stringify(received))] });
  });

  it("moves among the others and goes back as it came", async () => {
    const [first, unsupported, last] = MIXED();
    const fake = fakeDashboard([first, unsupported, last]);
    const user = open();
    await choose(user, "Mais ações do painel", "Organizar cards");

    await user.click(button("Subir o card Vendas por mês"));
    await user.click(button("Salvar ordem"));

    expect(await screen.findByText("Ordem salva.")).toBeInTheDocument();
    expect(fake.callsTo("save")[0].body).toEqual({ version: 3, cards: [unsupported, first, last] });
    expect(titles()).toEqual(["Vendas por mês", "Saldo", "A pagar"]);
  });

  it("leaves the panel only when the member removes it", async () => {
    const [first, unsupported, last] = MIXED();
    const fake = fakeDashboard([first, unsupported, last]);
    const user = open();

    await choose(user, "Ações do card Vendas por mês", "Remover");
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o card Vendas por mês?" });
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(titles()).toEqual(["Saldo", "A pagar"]));
    expect(fake.callsTo("save")[0].body).toEqual({
      version: 3,
      cards: [first, last],
      remove_unsupported: [unsupported.id],
    });
    expect(button("Ações do card A pagar")).toHaveFocus();
  });

  it.each(UNKNOWN_VALUES)("keeps the panel when a card answers with %s", async (_, change) => {
    fakeDashboard(THREE(), { [cardId(2)]: change });
    const user = open();

    expect(await within(await findCard("A receber")).findByText(TEXT)).toBeInTheDocument();
    expect(card("A receber")).not.toHaveTextContent(/R\$|Não foi possível/);
    expect(within(card("Saldo")).getByText("R$ 182.340,55")).toBeInTheDocument();
    expect(within(card("A pagar")).getByText("R$ 182.340,55")).toBeInTheDocument();
    await user.click(button("Ações do card A receber"));
    expect((await screen.findAllByRole("menuitem")).map((item) => item.textContent)).toEqual(["Editar", "Remover"]);
  });

  it("asks to reload when the server reads again the card that it sends as unsupported", async () => {
    const [first, unsupported] = MIXED();
    const fake = fakeDashboard([first, unsupported]);
    const user = open();
    await choose(user, "Mais ações do painel", "Organizar cards");
    await user.click(button("Subir o card Vendas por mês"));
    fake.dashboard = { version: 3, cards: [first, aCard(2, { title: "Vendas por mês" })] };
    await user.click(button("Salvar ordem"));

    const dialog = await screen.findByRole("alertdialog", { name: "O painel foi alterado em outra tela" });
    expect(dialog).toHaveTextContent(CONFLICT_TEXT);
    await user.click(within(dialog).getByRole("button", { name: "Recarregar painel" }));
    expect(await within(await findCard("Vendas por mês")).findByText("R$ 182.340,55")).toBeInTheDocument();
    expect(titles()).toEqual(["Saldo", "Vendas por mês"]);
  });

  it("does not say that it removed a card that the server put back", async () => {
    const chart = { id: cardId(2), kind: "chart", title: "Vendas por mês", width: 2 } as unknown as LayoutCard;
    const [first, unsupported] = MIXED();
    const fake = fakeDashboard([first, chart]);
    const user = open();
    await findCard("Vendas por mês");
    fake.dashboard = { version: 3, cards: [first, unsupported] };
    await choose(user, "Ações do card Vendas por mês", "Remover");
    await user.click(await screen.findByRole("button", { name: "Remover" }));

    const dialog = await screen.findByRole("alertdialog", { name: "O painel foi alterado em outra tela" });
    expect(dialog).toHaveTextContent(CONFLICT_TEXT);
    expect(screen.queryByText("Card removido.")).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Recarregar painel" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(titles()).toEqual(["Saldo", "Vendas por mês"]);
  });

  it("names the cards without a title, with the position when there are two", async () => {
    const untitled = (position: number): LayoutCard => ({ id: cardId(position), kind: "unsupported" });
    fakeDashboard([untitled(1), aCard(2, { title: "Saldo" }), untitled(3)]);
    const user = open();
    await findCard("Card sem título (posição 1)");

    await choose(user, "Ações do card sem título (posição 3)", "Remover");
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o card sem título (posição 3)?" });
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await findCard("Card sem título")).toBeInTheDocument();
    expect(button("Ações do card sem título")).toBeInTheDocument();
  });
});
