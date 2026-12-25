import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast, Toaster } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import type { LayoutCard, LayoutInput } from "../api/types";
import { aCard, aCatalog, anUnsupportedCard, aValue, BALANCE, cardId, RECEIVABLE } from "../test/dashboard-factories";
import { fakeDashboard } from "../test/dashboard-server";
import { CardEditor } from "./card-editor";
import { DashboardCard } from "./dashboard-card";
import { DashboardPage } from "./dashboard-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const PLACED = (): LayoutCard[] => [
  aCard(1, { title: "Embaixo", width: 2, grid: { x: 2, y: 5, w: 6, h: 2 }, model: "number", phone: 1 }),
  aCard(2, { title: "Direita", grid: { x: 7, y: 0, w: 5, h: 2 } }),
  { ...anUnsupportedCard(3), grid: { x: 0, y: 0, w: 7, h: 4 }, phone: 0 },
];

const findCard = (title: string) => screen.findByRole("region", { name: title });
const titles = () => screen.getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent);

function open(page = <DashboardPage />) {
  renderInCompany(
    <>
      {page}
      <Toaster />
    </>,
  );
  return userEvent.setup();
}

beforeEach(() => {
  toast.dismiss();
  resetNavigation();
});

describe("the places on the panel", () => {
  it("puts the cards of release 1 on the grid without writing anything", async () => {
    const fake = fakeDashboard([aCard(1, { title: "Um" }), aCard(2, { title: "Dois", width: 2 }), aCard(3, { title: "Três" })]);
    open();
    await within(await findCard("Um")).findByText("R$ 182.340,55");
    expect((await findCard("Dois")).style.getPropertyValue("--col")).toBe("5 / span 8");
    expect((await findCard("Dois")).style.getPropertyValue("--row")).toBe("1 / span 2");
    expect((await findCard("Três")).style.getPropertyValue("--col")).toBe("1 / span 4");
    expect((await findCard("Três")).style.getPropertyValue("--row")).toBe("3 / span 2");
    expect(fake.callsTo("save")).toHaveLength(0);
    expect(fake.callsTo("suggest")).toHaveLength(0);
  });

  it("reads and tabs in the order that is seen", async () => {
    fakeDashboard(PLACED());
    const user = open();
    await findCard("Embaixo");
    expect(titles()).toEqual(["Vendas por mês", "Direita", "Embaixo"]);
    screen.getByRole("button", { name: "Ações do card Vendas por mês" }).focus();
    await user.tab();
    expect(screen.getByRole("button", { name: "Ações do card Direita" })).toHaveFocus();
    await user.tab();
    expect(screen.getByRole("button", { name: "Ações do card Embaixo" })).toHaveFocus();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("keeps every place when a card is removed, and goes to the next one that is seen", async () => {
    const fake = fakeDashboard(PLACED());
    const user = open();
    await user.click(await screen.findByRole("button", { name: "Ações do card Direita" }));
    await user.click(await screen.findByRole("menuitem", { name: "Remover" }));
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Ações do card Embaixo" })).toHaveFocus());
    const [below, , unknown] = PLACED();
    const [call] = fake.callsTo("save");
    expect((call.body as LayoutInput).cards).toStrictEqual([unknown, below]);
    expect(fake.dashboard.cards).toEqual([unknown, below]);
  });

  it("doesn't offer an order that would change nothing once a card has a place", async () => {
    fakeDashboard(PLACED());
    const user = open();
    await user.click(await screen.findByRole("button", { name: "Mais ações do painel" }));
    expect(await screen.findByRole("menuitem", { name: "Voltar ao dashboard pronto" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Organizar cards" })).not.toBeInTheDocument();
  });

  it("keeps every place when a card is edited, and doesn't offer the old size", async () => {
    const fake = fakeDashboard(PLACED());
    const user = open(<CardEditor cardId={cardId(1)} />);
    const title = await screen.findByRole("textbox", { name: "Título" });
    expect(screen.queryByRole("group", { name: /Tamanho/ })).not.toBeInTheDocument();
    await user.clear(title);
    await user.type(title, "Outro nome");
    await user.click(screen.getByRole("button", { name: /Salvar/ }));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    const [below, ...others] = PLACED();
    const { cards } = fake.callsTo("save")[0].body as LayoutInput;
    expect(cards.slice(1)).toStrictEqual(others);
    expect(cards[0]).toMatchObject({ id: cardId(1), title: "Outro nome" });
    for (const field of ["grid", "model", "phone"]) expect(cards[0]).not.toHaveProperty(field);
    await waitFor(() => expect(fake.dashboard.cards).toEqual([{ ...below, title: "Outro nome" }, ...others]));
  });

  it("still offers the size of a card without a place", async () => {
    fakeDashboard([aCard(1)]);
    open(<CardEditor cardId={cardId(1)} />);
    expect(await screen.findByRole("group", { name: /Tamanho/ })).toBeInTheDocument();
  });
});

describe("what doesn't fit", () => {
  const observers = new Set<() => void>();
  const RealObserver = globalThis.ResizeObserver;
  let height = 0;

  beforeEach(() => {
    observers.clear();
    height = 60;
    globalThis.ResizeObserver = class {
      private readonly notify: () => void;
      constructor(callback: ResizeObserverCallback) {
        this.notify = () => callback([], this as unknown as ResizeObserver);
      }
      observe() {
        observers.add(this.notify);
      }
      unobserve() {}
      disconnect() {
        observers.delete(this.notify);
      }
    };
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(20);
    vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(() => height);
  });

  afterEach(() => {
    vi.restoreAllMocks();
    globalThis.ResizeObserver = RealObserver;
  });

  const measure = () => act(() => [...observers].forEach((notify) => notify()));

  function show(place?: { x: number; y: number; w: number; h: number }) {
    render(
      <DashboardCard
        card={aCard(1, { title: "Conta", formula: { op: "div", args: [BALANCE, RECEIVABLE] } })}
        value={aValue({ unit: "none", warnings: [{ code: "mixed_units", units: ["brl", "sc"] }] })}
        catalog={aCatalog()}
        place={place}
      />,
    );
    measure();
    return screen.getByRole("region", { name: "Conta" });
  }

  it("offers everything in a dialog, and gives the focus back", async () => {
    height = 40;
    const user = userEvent.setup();
    const region = show({ x: 0, y: 0, w: 4, h: 2 });
    expect(region).toHaveTextContent("Saldo das contas ÷ A receber em aberto");
    const seeAll = within(region).getByRole("button", { name: "Ver tudo: Conta" });
    expect(seeAll).toHaveTextContent("Ver tudo");
    await user.click(seeAll);
    const dialog = await screen.findByRole("dialog", { name: "Conta" });
    expect(dialog).toHaveTextContent("182.340,55");
    expect(dialog).toHaveTextContent("Atenção: este card combina unidades diferentes (R$ e sc).");
    expect(dialog).toHaveTextContent("Saldo das contas ÷ A receber em aberto");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(seeAll).toHaveFocus());
  });

  it("disappears when everything fits again", () => {
    height = 40;
    show({ x: 0, y: 0, w: 4, h: 2 });
    expect(screen.getByRole("button", { name: "Ver tudo: Conta" })).toBeInTheDocument();
    height = 60;
    measure();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("gives the focus to the title when everything came to fit while it was open", async () => {
    height = 40;
    const user = userEvent.setup();
    const region = show({ x: 0, y: 0, w: 4, h: 2 });
    await user.click(within(region).getByRole("button", { name: "Ver tudo: Conta" }));
    await screen.findByRole("dialog", { name: "Conta" });
    height = 60;
    measure();
    expect(screen.getByRole("dialog", { name: "Conta" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(within(region).getByRole("heading", { name: "Conta" })).toHaveFocus());
    expect(within(region).queryByRole("button")).not.toBeInTheDocument();
  });

  it("announces a number wider than its card", () => {
    vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(100);
    show({ x: 0, y: 0, w: 4, h: 2 });
    expect(screen.getByRole("button", { name: "Ver tudo: Conta" })).toBeInTheDocument();
  });

  it("measures again when a number shrinks after the card was measured", async () => {
    let wide = 100;
    vi.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockImplementation(() => wide);
    const region = show({ x: 0, y: 0, w: 4, h: 2 });
    expect(within(region).getByRole("button", { name: "Ver tudo: Conta" })).toBeInTheDocument();
    wide = 0;
    region.querySelector<HTMLElement>("[data-card-needs]")!.style.fontSize = "14px";
    await waitFor(() => expect(within(region).queryByRole("button")).not.toBeInTheDocument());
  });

  it("announces a text that is cut by its lines", () => {
    vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockReturnValue(100);
    show({ x: 0, y: 0, w: 4, h: 2 });
    expect(screen.getByRole("button", { name: "Ver tudo: Conta" })).toBeInTheDocument();
  });

  it("shortens a number that would be too small to read, and keeps it whole for screen readers", () => {
    vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(90);
    render(<DashboardCard card={aCard(1, { title: "Caixa" })} value={aValue()} place={{ x: 0, y: 0, w: 3, h: 2 }} />);
    measure();
    measure();
    expect(screen.getByText("R$ 182,3 mil")).toHaveAttribute("aria-hidden", "true");
    expect(screen.getByText("R$ 182.340,55")).toHaveClass("sr-only");
    expect(screen.getByRole("button", { name: "Ver tudo: Caixa" })).toBeInTheDocument();
  });

  it("is never needed outside the grid", () => {
    height = 10;
    show();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
});
