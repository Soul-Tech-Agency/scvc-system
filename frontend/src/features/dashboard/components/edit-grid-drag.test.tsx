import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import type { LayoutCard, LayoutInput } from "../api/types";
import { catalogWithCharts } from "../test/chart-factories";
import { aCard } from "../test/dashboard-factories";
import { fakeDashboard } from "../test/dashboard-server";
import { fakeView } from "../test/view";
import { DashboardPage } from "./dashboard-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const COLUMN = 100;
const ROW = 96;
const GAP = 16;
const CARDS = (): LayoutCard[] => [
  aCard(1, { title: "Saldo" }),
  aCard(2, { title: "A receber" }),
  aCard(3, { title: "A pagar", width: 3 }),
];

const button = (name: string) => screen.getByRole("button", { name });
const card = (title: string) => screen.getByRole("region", { name: title });
const grid = () => card("Saldo").parentElement!;
const cells = (element: HTMLElement) => [element.style.gridColumn, element.style.gridRow];
const status = (text: string) => screen.queryByText(text);
const landing = () => document.querySelector<HTMLElement>("[data-landing]");
const resizer = (title: string, side: string) =>
  document.querySelector<HTMLElement>(`div[data-card-id="${card(title).dataset.cardId}"] [data-resize="${side}"]`)!;

type Pointer = { pointerType?: string; isPrimary?: boolean; buttons?: number };
const at = (x: number, y: number, change: Pointer = {}) => ({
  pointerId: 1,
  pointerType: "mouse",
  isPrimary: true,
  button: 0,
  buttons: 1,
  clientX: x,
  clientY: y,
  ...change,
});

let hasColumns = true;
let scrolled = 0;

async function edit(cards = CARDS()) {
  const fake = fakeDashboard(cards);
  renderInCompany(<DashboardPage />);
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "Editar" }));
  await screen.findByRole("button", { name: "Salvar" });
  return { fake, user };
}

beforeEach(() => {
  resetNavigation();
  hasColumns = true;
  scrolled = 0;
  const styleOf = window.getComputedStyle.bind(window);
  vi.spyOn(window, "getComputedStyle").mockImplementation((element, pseudo) => {
    const style = styleOf(element, pseudo);
    if (!element.className?.includes?.("lg:grid-cols-12")) return style;
    return Object.defineProperties(style, {
      gridAutoRows: { value: hasColumns ? "80px" : "auto", configurable: true },
      rowGap: { value: `${GAP}px`, configurable: true },
    });
  });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    if (this.tagName === "ASIDE") return new DOMRect(COLUMN * 12, 0, 300, 800);
    const [col, row] = this instanceof HTMLElement ? cells(this) : [];
    if (!col || !row) return new DOMRect(0, -scrolled, COLUMN * 12 - GAP, 1000);
    const [[x, w], [y, h]] = [col, row].map((part) => part.split(" / span ").map(Number));
    return new DOMRect((x - 1) * COLUMN, (y - 1) * ROW - scrolled, w * COLUMN - GAP, h * ROW - GAP);
  });
});

afterEach(() => vi.restoreAllMocks());

describe("dragging on the grid", () => {
  it("moves a card by its body, marks where it lands, and drops it as one change", async () => {
    const { fake, user } = await edit();
    const title = screen.getByRole("heading", { name: "Saldo" });
    fireEvent.pointerDown(title, at(20, 20));
    fireEvent.pointerMove(grid(), at(230, 30));
    expect(cells(landing()!)).toEqual(["3 / span 4", "1 / span 2"]);
    expect(status("Saldo, coluna 3, linha 1, 4 por 2")).toBeInTheDocument();
    expect(cells(card("A receber"))[1]).toBe("3 / span 2");
    expect(card("Saldo").style.translate).toBe("10px 10px");
    fireEvent.pointerMove(grid(), at(420, 20));
    fireEvent.pointerUp(grid(), at(420, 20, { buttons: 0 }));
    expect(landing()).toBeNull();
    expect(card("Saldo").style.translate).toBe("");
    expect(cells(card("Saldo"))).toEqual(["5 / span 4", "1 / span 2"]);
    expect(fake.callsTo("save")).toHaveLength(0);

    await user.click(button("Desfazer"));
    expect(cells(card("Saldo"))).toEqual(["1 / span 4", "1 / span 2"]);
    expect(button("Salvar")).toBeDisabled();
  });

  it("never leaves the 12 columns", async () => {
    await edit();
    fireEvent.pointerDown(screen.getByRole("heading", { name: "Saldo" }), at(20, 20));
    fireEvent.pointerMove(grid(), at(3000, -500));
    expect(cells(landing()!)).toEqual(["9 / span 4", "1 / span 2"]);
  });

  it("returns everybody when the card comes back before the drop", async () => {
    await edit();
    fireEvent.pointerDown(screen.getByRole("heading", { name: "Saldo" }), at(20, 20));
    fireEvent.pointerMove(grid(), at(330, 20));
    expect(cells(card("A receber"))).toEqual(["5 / span 4", "3 / span 2"]);
    fireEvent.pointerMove(grid(), at(22, 20));
    fireEvent.pointerUp(grid(), at(22, 20, { buttons: 0 }));
    expect(cells(card("A receber"))).toEqual(["5 / span 4", "1 / span 2"]);
    expect(button("Salvar")).toBeDisabled();
  });

  it.each<[string, () => void]>([
    ["Esc", () => void fireEvent.keyDown(document.body, { key: "Escape" })],
    ["a cancelled pointer", () => void fireEvent.pointerCancel(grid(), at(420, 20))],
    ["a lost pointer", () => void fireEvent.lostPointerCapture(grid().parentElement!.parentElement!, at(420, 20))],
    [
      "another tab in front",
      () => {
        vi.spyOn(document, "hidden", "get").mockReturnValue(true);
        fireEvent(document, new Event("visibilitychange"));
      },
    ],
    ["a button released out of sight", () => void fireEvent.pointerMove(grid(), at(500, 20, { buttons: 0 }))],
  ])("puts the card back with %s", async (_, lose) => {
    await edit();
    fireEvent.pointerDown(screen.getByRole("heading", { name: "Saldo" }), at(20, 20));
    fireEvent.pointerMove(grid(), at(420, 20));
    expect(landing()).not.toBeNull();
    lose();
    expect(landing()).toBeNull();
    fireEvent.pointerMove(grid(), at(620, 20));
    fireEvent.pointerUp(grid(), at(620, 20, { buttons: 0 }));
    expect(cells(card("Saldo"))).toEqual(["1 / span 4", "1 / span 2"]);
    expect(card("Saldo").style.translate).toBe("");
    expect(button("Salvar")).toBeDisabled();
  });

  it.each([
    ["right", ["1 / span 6", "1 / span 2"]],
    ["bottom", ["1 / span 4", "1 / span 4"]],
    ["corner", ["1 / span 6", "1 / span 4"]],
  ])("resizes by the %s, cell by cell and inside the limits", async (side, expected) => {
    await edit();
    fireEvent.pointerDown(resizer("Saldo", side), at(384, 176));
    fireEvent.pointerMove(grid(), at(590, 380));
    expect(cells(card("Saldo"))).toEqual(expected);
    expect(landing()).toBeNull();
    fireEvent.pointerMove(grid(), at(10, 10));
    fireEvent.pointerUp(grid(), at(10, 10, { buttons: 0 }));
    expect(cells(card("Saldo"))).toEqual([`1 / span ${side === "bottom" ? 4 : 3}`, "1 / span 2"]);
  });

  it("starts by touch only on the handle and on the corner", async () => {
    await edit();
    const touch = { pointerType: "touch" };
    for (const target of [screen.getByRole("heading", { name: "Saldo" }), resizer("Saldo", "right"), resizer("Saldo", "bottom")]) {
      fireEvent.pointerDown(target, at(20, 20, touch));
      fireEvent.pointerMove(grid(), at(420, 20, touch));
      fireEvent.pointerUp(grid(), at(420, 20, { ...touch, buttons: 0 }));
    }
    expect(button("Salvar")).toBeDisabled();
    fireEvent.pointerDown(button("Mover: Saldo"), at(20, 20, touch));
    fireEvent.pointerMove(grid(), at(220, 20, touch));
    fireEvent.lostPointerCapture(button("Mover: Saldo"), at(220, 20, touch));
    fireEvent.pointerMove(grid(), at(420, 20, touch));
    expect(cells(landing()!)).toEqual(["5 / span 4", "1 / span 2"]);
    fireEvent.pointerUp(grid(), at(420, 20, { ...touch, buttons: 0 }));

    fireEvent.pointerDown(resizer("A pagar", "corner"), at(1184, ROW * 4 - GAP, touch));
    fireEvent.pointerMove(grid(), at(984, ROW * 5 - GAP, touch));
    expect(cells(card("A pagar"))[0]).toBe("1 / span 10");
    expect(cells(card("A pagar"))[1]).toMatch(/span 3$/);
  });

  it("starts nothing while the edit is being saved", async () => {
    const { fake, user } = await edit();
    button("Mover: Saldo").focus();
    await user.keyboard("{Enter}{ArrowDown}{Enter}");
    fake.hold("save");
    await user.click(button("Salvar"));
    const before = cells(card("Saldo"));
    fireEvent.pointerDown(screen.getByRole("heading", { name: "Saldo" }), at(20, 116));
    fireEvent.pointerMove(grid(), at(420, 116));
    expect(landing()).toBeNull();
    expect(cells(card("Saldo"))).toEqual(before);
  });

  it("follows the page that scrolls under a still pointer", async () => {
    await edit();
    fireEvent.pointerDown(screen.getByRole("heading", { name: "Saldo" }), at(20, 20));
    fireEvent.pointerMove(grid(), at(30, 20));
    expect(cells(landing()!)[1]).toBe("1 / span 2");
    scrolled = 192;
    fireEvent.scroll(window);
    expect(cells(landing()!)[1]).toBe("3 / span 2");
    expect(card("Saldo").style.translate).toBe("10px 0px");
  });

  it("puts the card back when the window gets too narrow for the columns", async () => {
    await edit();
    fireEvent.pointerDown(screen.getByRole("heading", { name: "Saldo" }), at(20, 20));
    fireEvent.pointerMove(grid(), at(420, 20));
    hasColumns = false;
    fireEvent(window, new Event("resize"));
    expect(landing()).toBeNull();
    expect(card("Saldo").style.translate).toBe("");
    expect(button("Salvar")).toBeDisabled();
  });

  it("starts nothing with a small move, another button, a second finger, or where there are no columns", async () => {
    await edit();
    const title = screen.getByRole("heading", { name: "Saldo" });
    fireEvent.pointerDown(title, at(20, 20));
    fireEvent.pointerMove(grid(), at(22, 21));
    expect(landing()).toBeNull();
    fireEvent.pointerUp(grid(), at(22, 21, { buttons: 0 }));
    const tries: [HTMLElement, object][] = [
      [title, { button: 2 }],
      [title, { isPrimary: false }],
      [button("Ações do card Saldo"), {}],
    ];
    for (const [target, change] of tries) {
      fireEvent.pointerDown(target, { ...at(20, 20), ...change });
      fireEvent.pointerMove(grid(), at(420, 20));
      expect(landing()).toBeNull();
    }
    hasColumns = false;
    fireEvent.pointerDown(title, at(20, 20));
    fireEvent.pointerMove(grid(), at(420, 20));
    expect(landing()).toBeNull();
  });

  it("keeps the reading order still while dragging, and saves the new one", async () => {
    const { fake, user } = await edit();
    const titles = () => screen.getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent);
    fireEvent.pointerDown(button("Mover: A pagar"), at(20, ROW * 2 + 20));
    fireEvent.pointerMove(grid(), at(20, 20));
    expect(titles()).toEqual(["Saldo", "A receber", "A pagar"]);
    fireEvent.pointerUp(grid(), at(20, 20, { buttons: 0 }));
    expect(titles()).toEqual(["A pagar", "Saldo", "A receber"]);
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    const { cards } = fake.callsTo("save")[0].body as LayoutInput;
    expect(cards.map(({ title, grid: place }) => [title, place?.y])).toEqual([["A pagar", 0], ["Saldo", 2], ["A receber", 2]]);
    expect(fake.callsTo("values")).toHaveLength(1);
  });

  describe("from the gallery", () => {
    const OUTSIDE = COLUMN * 12 + 100;

    async function openGallery(cards = CARDS()) {
      const { fake, user } = await edit(cards);
      await user.click(button("Adicionar"));
      return { fake, user, item: await screen.findByRole("button", { name: /^A pagar em aberto/ }) };
    }

    it("lands on the marked cells with its first size and its value, as one change", async () => {
      const { fake, user, item } = await openGallery();
      fireEvent.pointerDown(item, at(OUTSIDE, 20));
      fireEvent.pointerMove(item, at(OUTSIDE - 20, 20));
      expect(landing()).toBeNull();
      expect(screen.queryByRole("region", { name: "A pagar em aberto" })).not.toBeInTheDocument();
      fireEvent.pointerMove(grid(), at(430, 30));
      expect(cells(landing()!)).toEqual(["5 / span 4", "1 / span 2"]);
      expect(cells(card("A receber"))[1]).toBe("3 / span 2");
      fireEvent.pointerUp(grid(), at(430, 30, { buttons: 0 }));
      expect(landing()).toBeNull();
      expect(cells(card("A pagar em aberto"))).toEqual(["5 / span 4", "1 / span 2"]);
      expect(await within(card("A pagar em aberto")).findByText("R$ 182.340,55")).toBeInTheDocument();
      expect(fake.callsTo("preview")).toHaveLength(1);
      expect(fake.callsTo("save")).toHaveLength(0);
      await user.click(button("Desfazer"));
      expect(screen.queryByRole("region", { name: "A pagar em aberto" })).not.toBeInTheDocument();
      expect(cells(card("A receber"))).toEqual(["5 / span 4", "1 / span 2"]);
      expect(button("Salvar")).toBeDisabled();
    });

    it.each([
      ["Sobra do mês", "1 / span 4", "em andamento"],
      ["Despesas por categoria", "1 / span 5", "Seguros"],
    ])("drops %s straight on the grid, without its preview", async (name, rows, drawn) => {
      fakeView();
      const fake = fakeDashboard(CARDS());
      fake.catalog = catalogWithCharts();
      renderInCompany(<DashboardPage />);
      const user = userEvent.setup();
      await user.click(await screen.findByRole("button", { name: "Editar" }));
      await user.click(await screen.findByRole("button", { name: "Adicionar" }));
      const item = await screen.findByRole("button", { name: new RegExp(`^${name}`) });
      fireEvent.pointerDown(item, at(OUTSIDE, 20));
      fireEvent.pointerMove(grid(), at(430, 30));
      fireEvent.pointerUp(grid(), at(430, 30, { buttons: 0 }));
      fireEvent.click(item);
      expect(cells(card(name))).toEqual(["5 / span 6", rows]);
      expect(screen.queryByRole("button", { name: "Voltar" })).not.toBeInTheDocument();
      await waitFor(() => expect(card(name)).toHaveTextContent(drawn));
      expect(fake.callsTo("chart")).toHaveLength(1);
    });

    it.each<[string, () => void]>([
      ["dropped outside the grid", () => {
        fireEvent.pointerMove(grid(), at(OUTSIDE, 30));
        fireEvent.pointerUp(grid(), at(OUTSIDE, 30, { buttons: 0 }));
      }],
      ["left with Esc", () => void fireEvent.keyDown(document.body, { key: "Escape" })],
    ])("adds nothing when it is %s", async (_, end) => {
      const { item } = await openGallery();
      fireEvent.pointerDown(item, at(OUTSIDE, 20));
      fireEvent.pointerMove(grid(), at(430, 30));
      expect(landing()).not.toBeNull();
      end();
      expect(screen.queryByRole("region", { name: "A pagar em aberto" })).not.toBeInTheDocument();
      expect(cells(card("A receber"))).toEqual(["5 / span 4", "1 / span 2"]);
      expect(button("Salvar")).toBeDisabled();
      expect(button("Desfazer")).toBeDisabled();
    });

    it("starts by touch only on the grip, so a finger scrolls the list", async () => {
      const { item } = await openGallery();
      const touch = { pointerType: "touch" };
      fireEvent.pointerDown(item, at(OUTSIDE, 20, touch));
      fireEvent.pointerMove(grid(), at(430, 30, touch));
      expect(landing()).toBeNull();
      fireEvent.pointerUp(grid(), at(430, 30, { ...touch, buttons: 0 }));
      fireEvent.pointerDown(item.querySelector("[data-card-handle]")!, at(OUTSIDE, 20, touch));
      fireEvent.pointerMove(grid(), at(430, 30, touch));
      expect(landing()).not.toBeNull();
    });

    it("counts as a click when the pointer slips and ends over the list", async () => {
      const { user, item } = await openGallery();
      fireEvent.pointerDown(item, at(OUTSIDE, 20));
      fireEvent.pointerMove(item, at(OUTSIDE + 9, 26));
      fireEvent.pointerUp(item, at(OUTSIDE + 9, 26, { buttons: 0 }));
      fireEvent.click(item);
      expect(screen.getByRole("region", { name: "A pagar em aberto" })).toBeInTheDocument();
      await user.click(button("Desfazer"));
      expect(button("Salvar")).toBeDisabled();
    });

    it("carries nothing when the dashboard is full", async () => {
      const { item } = await openGallery([
        aCard(1, { title: "Saldo" }),
        ...Array.from({ length: 23 }, (_, index) => aCard(index + 2)),
      ]);
      fireEvent.pointerDown(item, at(OUTSIDE, 20));
      fireEvent.pointerMove(grid(), at(430, 30));
      expect(landing()).toBeNull();
      expect(screen.queryByRole("region", { name: "A pagar em aberto" })).not.toBeInTheDocument();
    });

    it("opens the panel at the product when the element needs one", async () => {
      await openGallery();
      fireEvent.pointerDown(button("Estoque sc"), at(OUTSIDE, 20));
      fireEvent.pointerMove(grid(), at(430, 30));
      fireEvent.pointerUp(grid(), at(430, 30, { buttons: 0 }));
      await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto" })).toHaveFocus());
    });
  });

  it("scrolls the page near its edges, only while dragging towards them", async () => {
    await edit();
    const scroll = vi.spyOn(window, "scrollBy").mockImplementation(() => undefined);
    const frames = () => act(() => new Promise((resolve) => setTimeout(resolve, 60)));
    const title = screen.getByRole("heading", { name: "Saldo" });
    fireEvent.pointerDown(title, at(20, 20));
    fireEvent.pointerMove(grid(), at(40, 30));
    await frames();
    expect(scroll).not.toHaveBeenCalled();
    fireEvent.pointerMove(grid(), at(40, window.innerHeight - 5));
    await frames();
    expect(scroll).toHaveBeenCalledWith({ top: 12, behavior: "instant" });
    scrolled = 1000 - window.innerHeight;
    await frames();
    scroll.mockClear();
    await frames();
    expect(scroll, "the end of the grid is on the screen").not.toHaveBeenCalled();
    scrolled = 0;
    await frames();
    expect(scroll).toHaveBeenCalled();
    fireEvent.pointerUp(grid(), at(40, window.innerHeight - 5, { buttons: 0 }));
    scroll.mockClear();
    await frames();
    expect(scroll).not.toHaveBeenCalled();
  });
});
