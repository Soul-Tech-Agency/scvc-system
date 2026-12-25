import { onlineManager } from "@tanstack/react-query";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { StrictMode } from "react";
import { toast, Toaster } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aCompany } from "@/test/factories";
import { resetNavigation } from "@/test/navigation";
import { createTestQueryClient, renderInCompany, restrictedTo } from "@/test/render";

import { dashboardKeys } from "../api/keys";
import type { LayoutCard } from "../api/types";
import { requestCardFocus } from "../lib/focus-card";
import { aChartCard } from "../test/chart-factories";
import {
  aCard,
  anUnsupportedCard,
  cardId,
  BALANCE,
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

describe("removing and starting over", () => {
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

  it("shows a card with a function and one that uses another card, with their menu", async () => {
    fakeDashboard([
      aCard(1, { title: "Caixa" }),
      aCard(2, { title: "Maior", formula: { fn: "max", args: [BALANCE, RECEIVABLE] } }),
      aCard(3, { title: "Metade", formula: { op: "div", args: [{ card: cardId(1) }, { const: "2" }] } }),
    ]);
    const user = open();
    expect(await within(await findCard("Maior")).findByText("R$ 182.340,55")).toBeInTheDocument();
    expect(card("Maior")).toHaveTextContent("=MÁXIMO([Saldo das contas];[A receber em aberto])");
    expect(card("Metade")).toHaveTextContent("=[Card: Caixa]/2");
    await user.click(button("Ações do card Metade"));
    expect((await screen.findAllByRole("menuitem")).map((item) => item.textContent)).toEqual(["Editar", "Remover"]);
  });

  it.each([
    ["a card", aCard(1, { title: "Caixa" })],
    ["a card of a newer version", { ...anUnsupportedCard(1), title: "Caixa" }],
  ])("names who uses %s before removing it, and calculates them again", async (_, used) => {
    const half = aCard(2, { title: "Metade", formula: { op: "div", args: [{ card: cardId(1) }, { const: "2" }] } });
    const fake = fakeDashboard([used, half, aCard(3, { title: "Outro" })]);
    const user = open();
    expect(await within(await findCard("Metade")).findByText("R$ 182.340,55")).toBeInTheDocument();
    await choose(user, "Ações do card Caixa", "Remover");
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o card Caixa?" });
    expect(dialog).toHaveAccessibleDescription(/1 conta usa este card e vai parar de mostrar o valor: Metade\./);
    fake.values = { [cardId(2)]: { state: "unavailable", value: null, unit: null, reason: { code: "card_removed" } } };
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(await findCard("Metade")).findByText("O card usado nesta conta foi removido.")).toBeInTheDocument();
    expect(fake.dashboard.cards.map(({ id }) => id)).toEqual([cardId(2), cardId(3)]);
    expect(fake.callsTo("values")).toHaveLength(2);
  });

  it("goes to the button that adds when the last card in order is removed", async () => {
    fakeDashboard(THREE());
    const user = open();
    await choose(user, "Ações do card A pagar", "Remover");
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    await waitFor(() => expect(screen.getByRole("link", { name: "Adicionar card" })).toHaveFocus());
  });

  it("says that the ready-made dashboard comes back when the last card is removed", async () => {
    const fake = fakeDashboard([THREE()[0]]);
    fake.suggested = { cards: THREE(), truncated: false };
    const user = userEvent.setup();
    const { queryClient, unmount } = renderInCompany(<DashboardPage />);
    await choose(user, "Ações do card Saldo", "Remover");
    expect(await screen.findByRole("alertdialog")).toHaveTextContent(
      "Este é o último card. Na próxima vez que você abrir, o dashboard pronto volta.",
    );
    await user.click(await screen.findByRole("button", { name: "Remover" }));

    const heading = await screen.findByRole("heading", {
      name: "Na próxima vez que você abrir, o dashboard pronto volta.",
    });
    await waitFor(() => expect(heading).toHaveFocus());
    expect(screen.getByRole("link", { name: "Adicionar card" })).toBeInTheDocument();
    expect(button("Voltar ao dashboard pronto")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    expect(fake.callsTo("suggest")).toHaveLength(0);
    unmount();

    renderInCompany(<DashboardPage />, { queryClient });
    expect(await findCard("A receber")).toBeInTheDocument();
    expect(fake.callsTo("suggest").map((call) => call.body)).toEqual([{ version: 4 }]);
  });

  it("brings the ready-made dashboard back at once after the last card is removed", async () => {
    const fake = fakeDashboard([THREE()[0]]);
    fake.suggested = { cards: THREE(), truncated: false };
    const user = open();
    await choose(user, "Ações do card Saldo", "Remover");
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    await user.click(await screen.findByRole("button", { name: "Voltar ao dashboard pronto" }));
    expect(await findCard("A pagar")).toBeInTheDocument();
  });

  it("does not replace a dashboard that changed elsewhere", async () => {
    const fake = fakeDashboard(THREE());
    const user = open();
    await within(await findCard("Saldo")).findByText("R$ 182.340,55");
    fake.dashboard = { version: 9, cards: [...THREE(), aCard(4, { title: "De outra aba" })] };
    await choose(user, "Mais ações do painel", "Voltar ao dashboard pronto");
    await user.click(await screen.findByRole("button", { name: "Voltar ao dashboard pronto" }));
    const dialog = await screen.findByRole("alertdialog", { name: "O painel foi alterado em outra tela" });
    expect(dialog).not.toHaveTextContent("A nova ordem não foi salva.");
    await user.click(within(dialog).getByRole("button", { name: "Recarregar painel" }));
    await waitFor(() => expect(titles()).toEqual(["Saldo", "A receber", "A pagar", "De outra aba"]));
    expect(fake.callsTo("suggest")).toHaveLength(1);
  });

  it("replaces every card with the ready-made dashboard", async () => {
    const fake = fakeDashboard([aCard(7, { title: "Meu card" })]);
    fake.suggested = { cards: THREE(), truncated: false };
    const user = open();
    await choose(user, "Mais ações do painel", "Voltar ao dashboard pronto");
    const dialog = await screen.findByRole("alertdialog", { name: "Voltar ao dashboard pronto?" });
    expect(dialog).toHaveTextContent(
      "Todos os seus cards saem e o dashboard pronto entra no lugar. Esta ação não pode ser desfeita.",
    );
    expect(fake.callsTo("suggest")).toHaveLength(0);
    await user.click(within(dialog).getByRole("button", { name: "Voltar ao dashboard pronto" }));

    expect(await within(await findCard("Saldo")).findByText("R$ 182.340,55")).toBeInTheDocument();
    expect(titles()).toEqual(["Saldo", "A receber", "A pagar"]);
    expect(fake.callsTo("suggest").map((call) => call.body)).toEqual([{ version: 3, replace: true }]);
    expect(fake.dashboard).toEqual({ version: 4, cards: THREE() });
    await waitFor(() => expect(screen.getByRole("heading", { name: "Cards" })).toHaveFocus());
  });

  it.each([
    ["nothing is suggested", false, "Ainda não há números para o dashboard pronto. Seus cards continuam aqui."],
    ["the call fails", true, "Não foi possível voltar ao dashboard pronto. Seus cards continuam aqui."],
  ])("keeps every card and says so when %s", async (_, fails, text) => {
    const fake = fakeDashboard(THREE());
    if (fails) fake.fail("suggest", { status: 500, code: "internal", message: "Erro interno." });
    const user = open();
    await choose(user, "Mais ações do painel", "Voltar ao dashboard pronto");
    onlineManager.setOnline(!fails);
    try {
      await user.click(await screen.findByRole("button", { name: "Voltar ao dashboard pronto" }));
      expect(await screen.findByText(text)).toBeInTheDocument();
    } finally {
      onlineManager.setOnline(true);
    }
    await waitFor(() => expect(button("Mais ações do painel")).toHaveFocus());
    expect(titles()).toEqual(["Saldo", "A receber", "A pagar"]);
    expect(fake.dashboard).toEqual({ version: 3, cards: THREE() });
    expect(fake.callsTo("suggest")).toHaveLength(1);
  });

  describe("when going back to the ready-made dashboard fails", () => {
    const KEPT = "Não foi possível voltar ao dashboard pronto. Seus cards continuam aqui.";
    const UNKNOWN = "Não foi possível voltar ao dashboard pronto. Recarregue a página para conferir seus cards.";
    const LOST = { status: 504, code: "timeout", message: "Tempo esgotado." };

    async function restore() {
      const fake = fakeDashboard([aCard(7, { title: "Meu card" })]);
      const user = open();
      await within(await findCard("Meu card")).findByText("R$ 182.340,55");
      const release = fake.hold("suggest");
      await choose(user, "Mais ações do painel", "Voltar ao dashboard pronto");
      await user.click(await screen.findByRole("button", { name: "Voltar ao dashboard pronto" }));
      await waitFor(() => expect(fake.callsTo("suggest")).toHaveLength(1));
      return { fake, release };
    }

    it("shows the new cards when only the answer was lost", async () => {
      const { fake, release } = await restore();
      fake.dashboard = { version: 4, cards: THREE() };
      fake.fail("suggest", LOST);
      release();
      expect(await within(await findCard("Saldo")).findByText("R$ 182.340,55")).toBeInTheDocument();
      expect(titles()).toEqual(["Saldo", "A receber", "A pagar"]);
      await waitFor(() => expect(screen.getByRole("heading", { name: "Cards" })).toHaveFocus());
      expect(screen.queryByText(KEPT)).not.toBeInTheDocument();
      expect(fake.callsTo("suggest")).toHaveLength(1);
    });

    it("says that the cards are still there after reading them again", async () => {
      const { fake, release } = await restore();
      fake.fail("suggest", LOST);
      release();
      expect(await screen.findByText(KEPT)).toBeInTheDocument();
      expect(titles()).toEqual(["Meu card"]);
      expect(fake.callsTo("layout")).toHaveLength(2);
    });

    it("claims nothing about the cards when they cannot be read again", async () => {
      const { fake, release } = await restore();
      fake.fail("suggest", LOST);
      fake.fail("layout", LOST);
      release();
      expect(await screen.findByText(UNKNOWN)).toBeInTheDocument();
      expect(screen.queryByText(KEPT)).not.toBeInTheDocument();
      expect(titles()).toEqual(["Meu card"]);
    });

    it("reads the cards again after a refusal too, before saying that they are there", async () => {
      const { fake, release } = await restore();
      fake.fail("suggest", { status: 422, code: "invalid", message: "Inválido." });
      release();
      expect(await screen.findByText(KEPT)).toBeInTheDocument();
      expect(fake.callsTo("layout")).toHaveLength(2);
    });
  });

  it("does not show the notice of an earlier restore over a fill where everything fit", async () => {
    const fake = fakeDashboard(THREE());
    fake.suggested = { cards: [THREE()[0]], truncated: true };
    const user = open();
    await choose(user, "Mais ações do painel", "Voltar ao dashboard pronto");
    await user.click(await screen.findByRole("button", { name: "Voltar ao dashboard pronto" }));
    expect(await screen.findByText(/Nem todas as sugestões couberam/)).toBeInTheDocument();
    await choose(user, "Ações do card Saldo", "Remover");
    await user.click(await screen.findByRole("button", { name: "Remover" }));

    fake.suggested = { cards: THREE(), truncated: false };
    await user.click(await screen.findByRole("button", { name: "Voltar ao dashboard pronto" }));
    expect(await findCard("A pagar")).toBeInTheDocument();
    expect(screen.queryByText(/Nem todas as sugestões couberam/)).not.toBeInTheDocument();
  });

  it("does not fill when the reload after a conflict finds no card", async () => {
    const fake = fakeDashboard(THREE());
    fake.suggested = { cards: THREE(), truncated: false };
    const user = open();
    await within(await findCard("Saldo")).findByText("R$ 182.340,55");
    fake.dashboard = { version: 9, cards: [] };
    await choose(user, "Ações do card Saldo", "Remover");
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    await user.click(await screen.findByRole("button", { name: "Recarregar painel" }));

    expect(
      await screen.findByRole("heading", { name: "Na próxima vez que você abrir, o dashboard pronto volta." }),
    ).toBeInTheDocument();
    expect(button("Voltar ao dashboard pronto")).toBeInTheDocument();
    expect(fake.callsTo("suggest")).toHaveLength(0);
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
    await waitFor(() => expect(screen.getByRole("heading", { name: "Cards" })).toHaveFocus());
    expect(fake.callsTo("save")).toHaveLength(1);
  });
});

describe("organizing", () => {
  async function organize() {
    const fake = fakeDashboard(THREE());
    const user = open();
    await within(await findCard("Saldo")).findByText("R$ 182.340,55");
    await choose(user, "Mais ações do painel", "Organizar cards");
    await screen.findByRole("heading", { name: "Cards · Organizando" });
    return { fake, user };
  }
  const order = () =>
    within(screen.getByRole("region", { name: "Cards · Organizando" }))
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
    expect(await screen.findByRole("heading", { name: "Cards" })).toBeInTheDocument();
    expect(titles()).toEqual(["Saldo", "A receber", "A pagar"]);
  });

  it("never drops a card that another tab added while the values were on the way", async () => {
    const fake = fakeDashboard(THREE());
    const release = fake.hold("values");
    const user = open();
    await findCard("Saldo");
    await choose(user, "Mais ações do painel", "Organizar cards");
    await screen.findByRole("heading", { name: "Cards · Organizando" });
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
    await waitFor(() => expect(screen.getByRole("heading", { name: "Cards · Organizando" })).toHaveFocus());
    await user.keyboard("{Escape}");
    expect(await screen.findByRole("heading", { name: "Cards" })).toBeInTheDocument();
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

describe("the ready-made dashboard", () => {
  const PREPARING = "Montando seu dashboard…";
  const FAILED = "Não foi possível montar o seu dashboard.";
  const NO_VALUES = "Ainda não há números para mostrar.";
  const addCard = () => screen.getByRole("link", { name: "Adicionar card" });
  const ready = (cards = THREE(), truncated = false) => {
    const fake = fakeDashboard();
    fake.suggested = { cards, truncated };
    return fake;
  };

  it("fills the empty dashboard with no click, and only once", async () => {
    const fake = ready();
    const release = fake.hold("suggest");
    const { queryClient, unmount } = renderInCompany(<DashboardPage />);
    expect(await screen.findByText(PREPARING, { selector: "[role=status]" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    release();

    expect(await within(await findCard("Saldo")).findByText("R$ 182.340,55")).toBeInTheDocument();
    expect(titles()).toEqual(["Saldo", "A receber", "A pagar"]);
    expect(screen.queryByText(PREPARING)).not.toBeInTheDocument();
    unmount();
    renderInCompany(<DashboardPage />, { queryClient });
    await within(await findCard("Saldo")).findByText("R$ 182.340,55");
    expect(fake.callsTo("suggest").map((call) => call.body)).toEqual([{ version: 0 }]);
    expect(fake.callsTo("save")).toHaveLength(0);
  });

  it("asks once when React runs the effects twice", async () => {
    const fake = ready();
    renderInCompany(
      <StrictMode>
        <DashboardPage />
      </StrictMode>,
    );
    expect(await findCard("Saldo")).toBeInTheDocument();
    expect(fake.callsTo("suggest")).toHaveLength(1);
  });

  it.each([
    ["one card", [aCard(1, { title: "Saldo" })]],
    ["only a card this version does not know", [anUnsupportedCard(2)]],
  ])("writes nothing for a member with %s", async (_, cards) => {
    const fake = fakeDashboard(cards);
    open();
    expect(await screen.findByText("Atualizado às 14:32")).toBeInTheDocument();
    expect(fake.calls.map((call) => call.route)).toEqual(["layout", "values"]);
    expect(fake.dashboard).toEqual({ version: 3, cards });
  });

  it("is filled by one of two tabs, and both show the same cards", async () => {
    const fake = ready();
    open();
    open();
    await waitFor(() => expect(screen.getAllByRole("region", { name: "Saldo" })).toHaveLength(2));
    expect(titles()).toEqual(["Saldo", "A receber", "A pagar", "Saldo", "A receber", "A pagar"]);
    expect(fake.callsTo("suggest")).toHaveLength(2);
    expect(fake.dashboard).toEqual({ version: 1, cards: THREE() });
  });

  it.each(["dashboard_not_empty", "conflict"])("shows the cards of the other tab on a 409 %s", async (code) => {
    const fake = ready();
    const release = fake.hold("suggest");
    open();
    await waitFor(() => expect(fake.callsTo("suggest")).toHaveLength(1));
    fake.dashboard = { version: 1, cards: [THREE()[1]] };
    fake.fail("suggest", { status: 409, code, message: "O painel já tem cards." });
    release();
    expect(await findCard("A receber")).toBeInTheDocument();
    expect(titles()).toEqual(["A receber"]);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(fake.callsTo("suggest")).toHaveLength(1);
  });

  it("starts from the current version when another tab left it empty", async () => {
    const fake = ready();
    const release = fake.hold("suggest");
    const user = open();
    await waitFor(() => expect(fake.callsTo("suggest")).toHaveLength(1));
    fake.dashboard = { version: 2, cards: [] };
    release();
    expect(await screen.findByText(FAILED)).toBeInTheDocument();
    await user.click(button("Tentar de novo"));
    expect(await findCard("Saldo")).toBeInTheDocument();
    expect(fake.callsTo("suggest").map((call) => call.body)).toEqual([{ version: 0 }, { version: 2 }]);
  });

  it("offers a retry when it fails, and never repeats by itself", async () => {
    const fake = ready();
    fake.fail("suggest", { status: 500, code: "internal", message: "Erro interno.", times: 1 });
    const user = open();
    expect(await screen.findByText(FAILED)).toBeInTheDocument();
    expect(addCard()).toHaveAttribute("href", "/painel/novo");
    expect(await seriousAxeViolations()).toEqual([]);
    expect(fake.callsTo("suggest")).toHaveLength(1);
    expect(fake.dashboard).toEqual({ version: 0, cards: [] });

    await user.click(button("Tentar de novo"));
    expect(await findCard("Saldo")).toBeInTheDocument();
    expect(fake.callsTo("suggest")).toHaveLength(2);
    expect(screen.getByRole("heading", { name: "Cards" })).toHaveFocus();
  });

  it("fails into the retry, and is not kept for later, when the connection drops", async () => {
    const fake = ready();
    fake.fail("suggest", { status: 500, code: "internal", message: "Erro interno.", times: 1 });
    const release = fake.hold("layout");
    open();
    await waitFor(() => expect(fake.callsTo("layout")).toHaveLength(1));
    onlineManager.setOnline(false);
    try {
      release();
      expect(await screen.findByText(FAILED)).toBeInTheDocument();
    } finally {
      onlineManager.setOnline(true);
    }
    expect(button("Tentar de novo")).toBeInTheDocument();
    expect(fake.callsTo("suggest")).toHaveLength(1);
  });

  it("waits for the server when the layout it remembers is empty", async () => {
    const fake = fakeDashboard(THREE());
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(dashboardKeys.layout(aCompany().id), { version: 0, cards: [] });
    const release = fake.hold("layout");
    renderInCompany(<DashboardPage />, { queryClient });
    await waitFor(() => expect(fake.callsTo("layout")).not.toHaveLength(0));
    release();
    expect(await findCard("Saldo")).toBeInTheDocument();
    expect(fake.callsTo("suggest")).toHaveLength(0);
  });

  it("does not fill over a dashboard that could not be read", async () => {
    const fake = ready();
    fake.fail("layout", { status: 500, code: "internal", message: "Erro interno." });
    open();
    expect(await screen.findByText("Não foi possível carregar o seu painel.")).toBeInTheDocument();
    expect(fake.callsTo("suggest")).toHaveLength(0);
  });

  it("finishes when the member leaves the page halfway", async () => {
    const fake = ready();
    const release = fake.hold("suggest");
    const { queryClient, unmount } = renderInCompany(<DashboardPage />);
    await waitFor(() => expect(fake.callsTo("suggest")).toHaveLength(1));
    unmount();
    release();
    await waitFor(() => expect(fake.dashboard.version).toBe(1));

    renderInCompany(<DashboardPage />, { queryClient });
    expect(await findCard("Saldo")).toBeInTheDocument();
    expect(fake.callsTo("suggest")).toHaveLength(1);
  });

  it("says when nothing has a value yet, and tries again at the next opening", async () => {
    const fake = fakeDashboard();
    const { queryClient, unmount } = renderInCompany(<DashboardPage />);
    expect(await screen.findByRole("heading", { name: NO_VALUES })).toBeInTheDocument();
    expect(screen.getByText(NO_VALUES, { selector: "[role=status]" })).toBeInTheDocument();
    expect(screen.getByText("Eles aparecem quando a companhia tiver registros.")).toBeInTheDocument();
    expect(addCard()).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    expect(fake.callsTo("suggest")).toHaveLength(1);
    unmount();

    fake.suggested = { cards: THREE(), truncated: false };
    renderInCompany(<DashboardPage />, { queryClient });
    expect(await findCard("Saldo")).toBeInTheDocument();
    expect(fake.callsTo("suggest")).toHaveLength(2);
  });

  it("says when some cards did not fit", async () => {
    ready(THREE(), true);
    const user = open();
    expect(await screen.findByText(/Nem todas as sugestões couberam/)).toBeInTheDocument();
    await user.click(button("Entendi"));
    expect(screen.queryByText(/Nem todas as sugestões couberam/)).not.toBeInTheDocument();
  });

  it("asks nothing for a member who may read nothing", async () => {
    const fake = ready();
    renderInCompany(<DashboardPage />, { membership: restrictedTo("partner:read") });
    expect(
      await screen.findByRole("heading", { name: "Você ainda não pode ver dados no dashboard." }),
    ).toBeInTheDocument();
    expect(screen.getByText("Peça a um dono da companhia para liberar o acesso.")).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
    expect(fake.calls.map((call) => call.route)).toEqual(["layout"]);
  });

  it("keeps the cards of a member who lost every permission, with no way to replace them", async () => {
    fakeDashboard([THREE()[0]], { [cardId(1)]: { state: "no_permission", value: null, unit: null } });
    const user = userEvent.setup();
    renderInCompany(<DashboardPage />, { membership: restrictedTo() });
    expect(await screen.findByText("Sem permissão para ver este dado.")).toBeInTheDocument();
    await user.click(button("Mais ações do painel"));
    expect((await screen.findAllByRole("menuitem")).map((item) => item.textContent)).toEqual(["Organizar cards"]);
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
    ["with a chart", { ...aChartCard("money_in_and_out"), id: cardId(2), title: "Novo", formula: undefined, format: undefined }],
    ["with a function it does not know", { formula: { fn: "median", args: [BALANCE, RECEIVABLE] } }],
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
