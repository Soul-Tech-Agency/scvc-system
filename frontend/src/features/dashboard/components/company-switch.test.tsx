import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { clearActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { resetNavigation } from "@/test/navigation";

import { aCard, cardId } from "../test/dashboard-factories";
import { cardTitles, COMPANY_A, COMPANY_B, renderInTheShell, twoDashboards } from "../test/two-companies";
import { CardEditor } from "./card-editor";
import { DashboardPage } from "./dashboard-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CARDS_OF_A = [aCard(1, { title: "Primeiro de A" }), aCard(2, { title: "Segundo de A" })];
const CARDS_OF_B = [aCard(3, { title: "Primeiro de B" }), aCard(4, { title: "Segundo de B" })];

const switchToB = () => act(() => setActiveCompanyId(COMPANY_B.id));
const findCard = (title: string) => screen.findByRole("region", { name: title });
const button = (name: string) => screen.getByRole("button", { name });

async function organize(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "Mais ações do painel" }));
  await user.click(await screen.findByRole("menuitem", { name: "Organizar cards" }));
}

beforeAll(() => {
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
});

beforeEach(() => {
  resetNavigation();
  setActiveCompanyId(COMPANY_A.id);
});

afterEach(() => clearActiveCompanyId());

describe("another tab changes the active company", () => {
  it("shows the cards of the new company, and a removal keeps its other cards", async () => {
    const api = twoDashboards(CARDS_OF_A, CARDS_OF_B);
    const user = userEvent.setup();
    renderInTheShell(<DashboardPage />);
    await findCard("Primeiro de A");

    switchToB();

    expect(screen.queryByText("Primeiro de A")).not.toBeInTheDocument();
    await findCard("Primeiro de B");
    expect(cardTitles()).toEqual(["Primeiro de B", "Segundo de B"]);

    await user.click(button("Ações do card Primeiro de B"));
    await user.click(await screen.findByRole("menuitem", { name: "Remover" }));
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    await waitFor(() => expect(api.titlesOf(COMPANY_B.id)).toEqual(["Segundo de B"]));
    expect(api.titlesOf(COMPANY_A.id)).toEqual(["Primeiro de A", "Segundo de A"]);
  });

  it("fills the empty dashboard of the company of the page, never the new one", async () => {
    const api = twoDashboards([], CARDS_OF_B);
    const release = api.holdFills();
    renderInTheShell(<DashboardPage />);
    await waitFor(() => expect(api.fills).toEqual([COMPANY_A.id]));

    switchToB();
    await findCard("Primeiro de B");
    release();

    await waitFor(() => expect(api.titlesOf(COMPANY_A.id)).toEqual(["Card pronto"]));
    expect(api.titlesOf(COMPANY_B.id)).toEqual(["Primeiro de B", "Segundo de B"]);
    expect(cardTitles()).toEqual(["Primeiro de B", "Segundo de B"]);
    expect(api.fills).toEqual([COMPANY_A.id]);
  });

  it("drops the order being changed, and orders only the cards of the new company", async () => {
    const api = twoDashboards(CARDS_OF_A, CARDS_OF_B);
    const user = userEvent.setup();
    renderInTheShell(<DashboardPage />);
    await organize(user);
    await user.click(button("Descer o card Primeiro de A"));

    switchToB();

    await findCard("Primeiro de B");
    expect(screen.queryByRole("button", { name: "Salvar ordem" })).not.toBeInTheDocument();
    await organize(user);
    await user.click(button("Descer o card Primeiro de B"));
    await user.click(button("Salvar ordem"));
    await waitFor(() => expect(api.titlesOf(COMPANY_B.id)).toEqual(["Segundo de B", "Primeiro de B"]));
    expect(api.saves).toHaveLength(1);
    expect(api.titlesOf(COMPANY_A.id)).toEqual(["Primeiro de A", "Segundo de A"]);
  });

  it("closes the card being edited, which the new company does not have", async () => {
    const api = twoDashboards(CARDS_OF_A, CARDS_OF_B);
    const user = userEvent.setup();
    renderInTheShell(<CardEditor cardId={cardId(1)} />);
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " mudado");

    switchToB();

    expect(await screen.findByText("Card não encontrado")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar card" })).not.toBeInTheDocument();
    expect(api.saves).toHaveLength(0);
  });

  it("starts a new card again, and adds it to the cards of the new company", async () => {
    const api = twoDashboards(CARDS_OF_A, CARDS_OF_B);
    const user = userEvent.setup();
    renderInTheShell(<CardEditor />);
    await user.type(await screen.findByRole("textbox", { name: "Título" }), "Digitado em A");

    switchToB();

    await waitFor(() => expect(screen.getByRole("textbox", { name: "Título" })).toHaveValue(""));
    await user.click(screen.getByRole("button", { name: "Número" }));
    await user.click(await screen.findByRole("option", { name: "Saldo das contas R$" }));
    await user.click(button("Salvar card"));
    await waitFor(() =>
      expect(api.titlesOf(COMPANY_B.id)).toEqual(["Primeiro de B", "Segundo de B", "Saldo das contas"]),
    );
    expect(api.titlesOf(COMPANY_A.id)).toEqual(["Primeiro de A", "Segundo de A"]);
  });

  it("keeps the answer of a save already sent out of the new company's panel", async () => {
    const api = twoDashboards(CARDS_OF_A, CARDS_OF_B);
    const release = api.holdSaves();
    const user = userEvent.setup();
    renderInTheShell(<DashboardPage />);
    await organize(user);
    await user.click(button("Descer o card Primeiro de A"));
    await user.click(button("Salvar ordem"));
    await waitFor(() => expect(api.saves).toHaveLength(1));

    switchToB();
    await findCard("Primeiro de B");
    await act(async () => release());

    await waitFor(() => expect(api.titlesOf(COMPANY_A.id)).toEqual(["Segundo de A", "Primeiro de A"]));
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(cardTitles()).toEqual(["Primeiro de B", "Segundo de B"]);
    expect(api.saves[0].companyId).toBe(COMPANY_A.id);
    expect(api.titlesOf(COMPANY_B.id)).toEqual(["Primeiro de B", "Segundo de B"]);
  });
});
