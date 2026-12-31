import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createRef } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { StatementLine, SystemRow } from "../api/types";
import { EMPTY_SELECTION } from "../lib/reconciliation";
import { aSampleLine, aSystemRow } from "../test/factories";
import { LinesPane, RowsPane, type PaneFocus, type PaneScroll } from "./reconciliation-lists";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const ROW_HEIGHT = 64;

function linesOf(count: number): StatementLine[] {
  return Array.from({ length: count }, (_, index) =>
    aSampleLine({ id: `line-${index}`, memo: `LINHA ${index}`, memo_display: `LINHA ${index}`, amount_cents: -(index + 1) * 100 }),
  );
}

function rowsOf(count: number): SystemRow[] {
  return Array.from({ length: count }, (_, index) =>
    aSystemRow({ transaction_id: `tx-${index}`, description: `Lançamento ${index}`, amount_cents: (index + 1) * 100 }),
  );
}

function renderLines(lines: StatementLine[]) {
  return render(
    <LinesPane
      lines={lines}
      total={{ count: lines.length, total_cents: 0 }}
      selection={EMPTY_SELECTION}
      editable
      onToggle={() => undefined}
      onSuggestions={() => undefined}
    />,
  );
}

function bodyRows(table: HTMLElement): HTMLElement[] {
  return within(table)
    .getAllByRole("row")
    .filter((row) => row.closest("tbody") && row.hasAttribute("data-index"));
}

let scrollY = 0;

beforeEach(() => {
  scrollY = 0;
  Object.defineProperty(window, "scrollY", { configurable: true, get: () => scrollY });
  vi.spyOn(window, "scrollTo").mockImplementation((options?: ScrollToOptions | number) => {
    if (typeof options === "object" && typeof options.top === "number") scrollY = options.top;
    window.dispatchEvent(new Event("scroll"));
  });
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (this: HTMLElement) {
    return this instanceof HTMLTableRowElement ? ROW_HEIGHT : 0;
  });
  vi.spyOn(document.documentElement, "scrollHeight", "get").mockReturnValue(1_000_000);
  vi.spyOn(HTMLTableSectionElement.prototype, "getBoundingClientRect").mockImplementation(
    () => ({ x: 0, y: -scrollY, top: -scrollY, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON: () => ({}) }) as DOMRect,
  );
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("reconciliation panes virtualization (m7)", () => {
  it("draws every row up to 200 lines, without row counts", () => {
    renderLines(linesOf(200));

    const table = screen.getByRole("table");
    expect(bodyRows(table)).toHaveLength(200);
    expect(table).not.toHaveAttribute("aria-rowcount");
    expect(table.querySelector("[data-spacer]")).toBeNull();
  });

  it("draws only the visible statement lines above 200, keeping the table's row count and indexes", () => {
    renderLines(linesOf(1200));

    const table = screen.getByRole("table");
    const rows = bodyRows(table);
    expect(rows.length).toBeGreaterThan(0);
    expect(rows.length).toBeLessThan(100);
    expect(table).toHaveAttribute("aria-rowcount", "1201");
    expect(rows[0]).toHaveAttribute("aria-rowindex", "2");
    expect(within(rows[0]!).getByRole("checkbox")).toBeInTheDocument();
    const spacer = table.querySelector("tbody [data-spacer]");
    expect(spacer).toHaveAttribute("aria-hidden", "true");
  });

  it("draws only the visible transactions above 200", () => {
    const rows = rowsOf(500);
    render(
      <RowsPane rows={rows} total={{ count: 500, total_cents: 0 }} selection={EMPTY_SELECTION} editable onToggle={() => undefined} />,
    );

    const table = screen.getByRole("table");
    expect(bodyRows(table).length).toBeLessThan(100);
    expect(table).toHaveAttribute("aria-rowcount", "501");
    expect(screen.queryByText("Lançamento 499")).not.toBeInTheDocument();
  });

  it("moves Tab from the last drawn row to the next row's checkbox", async () => {
    const user = userEvent.setup();
    renderLines(linesOf(300));

    const table = screen.getByRole("table");
    const drawn = bodyRows(table);
    const lastRow = drawn[drawn.length - 1]!;
    const lastIndex = Number(lastRow.dataset.index);
    act(() => within(lastRow).getByRole("checkbox").focus());

    await user.tab();

    await waitFor(() => {
      const next = table.querySelector<HTMLElement>(`tr[data-index='${lastIndex + 1}']`);
      expect(next).not.toBeNull();
      expect(within(next!).getByRole("checkbox")).toHaveFocus();
    });
  });

  it("moves Shift+Tab from the first drawn row back to the previous row's checkbox", async () => {
    const user = userEvent.setup();
    renderLines(linesOf(300));
    act(() => {
      window.scrollTo({ top: 150 * ROW_HEIGHT });
    });

    const table = screen.getByRole("table");
    const firstRow = bodyRows(table)[0]!;
    const firstIndex = Number(firstRow.dataset.index);
    expect(firstIndex).toBeGreaterThan(0);
    act(() => within(firstRow).getByRole("checkbox").focus());

    await user.tab({ shift: true });

    await waitFor(() => {
      const previous = table.querySelector<HTMLElement>(`tr[data-index='${firstIndex - 1}']`);
      expect(previous).not.toBeNull();
      expect(within(previous!).getByRole("checkbox")).toHaveFocus();
    });
  });

  it("scrolls the transactions pane to a row that is not drawn yet (Ver sugestões)", async () => {
    const rows = rowsOf(500);
    const scroll = createRef<PaneScroll>();
    render(
      <RowsPane
        rows={rows}
        total={{ count: 500, total_cents: 0 }}
        selection={EMPTY_SELECTION}
        editable
        onToggle={() => undefined}
        scrollRef={scroll}
      />,
    );
    expect(screen.queryByText("Lançamento 420")).not.toBeInTheDocument();

    act(() => scroll.current?.scrollToRow("tx-420"));

    expect(await screen.findByText("Lançamento 420")).toBeInTheDocument();
  });

  it("scrolls a short list with the row's own scrollIntoView", () => {
    const spy = vi.spyOn(Element.prototype, "scrollIntoView");
    const scroll = createRef<PaneScroll>();
    render(
      <RowsPane
        rows={rowsOf(3)}
        total={{ count: 3, total_cents: 0 }}
        selection={EMPTY_SELECTION}
        editable
        onToggle={() => undefined}
        scrollRef={scroll}
      />,
    );

    act(() => scroll.current?.scrollToRow("tx-2"));

    expect(spy).toHaveBeenCalledWith({ block: "center" });
    expect(spy.mock.contexts[0]).toHaveAttribute("data-row-id", "tx-2");
  });

  it("keeps measured heights with their line after a middle line leaves the list (L1)", () => {
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (this: HTMLElement) {
      if (!(this instanceof HTMLTableRowElement)) return 0;
      return this.textContent?.includes("ALTA") ? ROW_HEIGHT * 3 : ROW_HEIGHT;
    });
    const lines = linesOf(300).map((line, index) =>
      index === 1 ? { ...line, memo: "ALTA", memo_display: "ALTA" } : line,
    );
    const drawnHeight = (table: HTMLElement) =>
      bodyRows(table).reduce((sum, row) => sum + (row.textContent?.includes("ALTA") ? ROW_HEIGHT * 3 : ROW_HEIGHT), 0);
    const spacerHeight = (table: HTMLElement) =>
      [...table.querySelectorAll<HTMLElement>("tbody [data-spacer] td")].reduce(
        (sum, cell) => sum + Number.parseFloat(cell.style.height || "0"),
        0,
      );
    const { rerender } = renderLines(lines);
    const table = screen.getByRole("table");
    expect(drawnHeight(table) + spacerHeight(table)).toBe(ROW_HEIGHT * 302);

    const remaining = lines.filter((_, index) => index !== 1);
    rerender(
      <LinesPane
        lines={remaining}
        total={{ count: remaining.length, total_cents: 0 }}
        selection={EMPTY_SELECTION}
        editable
        onToggle={() => undefined}
        onSuggestions={() => undefined}
      />,
    );

    expect(screen.queryByText("ALTA")).not.toBeInTheDocument();
    expect(drawnHeight(table) + spacerHeight(table)).toBe(ROW_HEIGHT * 299);
  });

  it("keeps the focused row drawn while the page scrolls away from it, and lets it go once focus leaves (L2)", async () => {
    renderLines(linesOf(300));
    const table = screen.getByRole("table");
    const checkbox = within(table.querySelector<HTMLElement>("tr[data-index='0']")!).getByRole("checkbox");
    act(() => checkbox.focus());

    act(() => {
      window.scrollTo({ top: 200 * ROW_HEIGHT });
    });

    await waitFor(() => expect(table.querySelector("tr[data-index='200']")).not.toBeNull());
    expect(table.querySelector("tr[data-index='0']")).not.toBeNull();
    expect(checkbox).toHaveFocus();
    expect(table).toHaveAttribute("aria-rowcount", "301");

    act(() => checkbox.blur());

    await waitFor(() => expect(table.querySelector("tr[data-index='0']")).toBeNull());
  });

  it("focuses the first line's checkbox from far down the list (L3, focusFirst)", async () => {
    const pane = createRef<PaneFocus>();
    render(
      <LinesPane
        lines={linesOf(300)}
        total={{ count: 300, total_cents: 0 }}
        selection={EMPTY_SELECTION}
        editable
        onToggle={() => undefined}
        onSuggestions={() => undefined}
        paneRef={pane}
      />,
    );
    act(() => {
      window.scrollTo({ top: 200 * ROW_HEIGHT });
    });
    const table = screen.getByRole("table");
    await waitFor(() => expect(table.querySelector("tr[data-index='0']")).toBeNull());

    let focused = false;
    act(() => {
      focused = pane.current?.focusFirst() ?? false;
    });

    expect(focused).toBe(true);
    await waitFor(() => {
      const first = table.querySelector<HTMLElement>("tr[data-index='0']");
      expect(first).not.toBeNull();
      expect(within(first!).getByRole("checkbox", { name: /R\$\s1,00/ })).toHaveFocus();
    });
  });

  it("focuses the Lançar of a line that isn't drawn yet, and says when lines have none (focusPost)", async () => {
    const pane = createRef<PaneFocus>();
    const paneOf = (onPost?: () => void) => (
      <LinesPane
        lines={linesOf(300)}
        total={{ count: 300, total_cents: 0 }}
        selection={EMPTY_SELECTION}
        editable
        onToggle={() => undefined}
        onSuggestions={() => undefined}
        onPost={onPost}
        paneRef={pane}
      />
    );
    const { rerender } = render(paneOf(() => undefined));
    const table = screen.getByRole("table");
    expect(table.querySelector("tr[data-index='250']")).toBeNull();

    let focused = false;
    act(() => {
      focused = pane.current?.focusPost(250) ?? false;
    });

    expect(focused).toBe(true);
    await waitFor(() => {
      const row = table.querySelector<HTMLElement>("tr[data-index='250']");
      expect(row).not.toBeNull();
      expect(within(row!).getByRole("button", { name: /^Lançar 27\/07\/2026/ })).toHaveFocus();
    });

    rerender(paneOf());
    expect(pane.current?.focusPost(250)).toBe(false);
  });

  it("reports no row to focus when the list is empty (L3)", () => {
    const pane = createRef<PaneFocus>();
    render(
      <LinesPane
        lines={[]}
        total={{ count: 0, total_cents: 0 }}
        selection={EMPTY_SELECTION}
        editable
        onToggle={() => undefined}
        onSuggestions={() => undefined}
        paneRef={pane}
      />,
    );

    expect(pane.current?.focusFirst()).toBe(false);
  });
});
