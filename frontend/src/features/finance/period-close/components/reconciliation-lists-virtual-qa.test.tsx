import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { StatementLine } from "../api/types";
import { EMPTY_SELECTION, toggle, type Selection } from "../lib/reconciliation";
import { aSampleLine } from "../test/factories";
import { LinesPane } from "./reconciliation-lists";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const ROW_HEIGHT = 64;

function linesOf(count: number, withSuggestions = false): StatementLine[] {
  return Array.from({ length: count }, (_, index) =>
    aSampleLine({
      id: `line-${index}`,
      memo: `LINHA ${index}`,
      memo_display: `LINHA ${index}`,
      amount_cents: -(index + 1) * 100,
      ...(withSuggestions ? { suggestions: ["tx-1"] } : {}),
    }),
  );
}

function Harness({ lines, onSelect }: { lines: StatementLine[]; onSelect?: (selection: Selection) => void }) {
  const [selection, setSelection] = useState<Selection>(EMPTY_SELECTION);
  return (
    <LinesPane
      lines={lines}
      total={{ count: lines.length, total_cents: 0 }}
      selection={selection}
      editable
      onToggle={(id) => {
        const next = { ...selection, lines: toggle(selection.lines, id) };
        setSelection(next);
        onSelect?.(next);
      }}
      onSuggestions={() => undefined}
    />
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

describe("reconciliation virtualization, QA (#129)", () => {
  it("virtualizes at 201 lines and not at 200", () => {
    const { unmount } = render(<Harness lines={linesOf(200)} />);
    expect(screen.getByRole("table")).not.toHaveAttribute("aria-rowcount");
    unmount();

    render(<Harness lines={linesOf(201)} />);
    const table = screen.getByRole("table");
    expect(table).toHaveAttribute("aria-rowcount", "202");
    expect(bodyRows(table).length).toBeLessThan(201);
  });

  it("keeps a checked row checked after it scrolls out of the drawn range and back", async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    render(<Harness lines={linesOf(600)} onSelect={onSelect} />);
    const table = screen.getByRole("table");

    await user.click(within(bodyRows(table)[0]!).getByRole("checkbox"));
    expect(within(table.querySelector("tr[data-index='0']")!).getByRole("checkbox")).toBeChecked();
    act(() => within(table.querySelector<HTMLElement>("tr[data-index='0']")!).getByRole("checkbox").blur());

    act(() => window.scrollTo({ top: 400 * ROW_HEIGHT }));
    await waitFor(() => expect(table.querySelector("tr[data-index='0']")).toBeNull());

    act(() => window.scrollTo({ top: 0 }));
    await waitFor(() => expect(table.querySelector("tr[data-index='0']")).not.toBeNull());
    const back = table.querySelector<HTMLElement>("tr[data-index='0']")!;
    expect(within(back).getByRole("checkbox")).toBeChecked();
    expect(back).toHaveAttribute("data-state", "selected");
    expect(onSelect).toHaveBeenCalledTimes(1);
  });

  it("selects a row drawn after scrolling, with the row's own index in the selection", async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    render(<Harness lines={linesOf(600)} onSelect={onSelect} />);
    const table = screen.getByRole("table");

    act(() => window.scrollTo({ top: 300 * ROW_HEIGHT }));
    await waitFor(() => expect(table.querySelector("tr[data-index='300']")).not.toBeNull());
    await user.click(within(table.querySelector<HTMLElement>("tr[data-index='300']")!).getByRole("checkbox"));

    expect([...onSelect.mock.calls[0]![0].lines]).toEqual(["line-300"]);
  });

  it("keeps the spacers aria-hidden and the total height constant while scrolling", async () => {
    render(<Harness lines={linesOf(600)} />);
    const table = screen.getByRole("table");
    const heightOf = () =>
      [...table.querySelectorAll<HTMLElement>("tbody [data-spacer] td")].reduce((sum, td) => sum + parseFloat(td.style.height), 0) +
      bodyRows(table).length * ROW_HEIGHT;

    const before = heightOf();
    act(() => window.scrollTo({ top: 250 * ROW_HEIGHT }));
    await waitFor(() => expect(table.querySelector("tr[data-index='250']")).not.toBeNull());

    expect(heightOf()).toBe(before);
    for (const spacer of table.querySelectorAll("tbody [data-spacer]")) expect(spacer).toHaveAttribute("aria-hidden", "true");
    expect(bodyRows(table).every((row) => Number(row.getAttribute("aria-rowindex")) === Number(row.dataset.index) + 2)).toBe(true);
  });

  it("does not hijack Tab between controls inside the same row", async () => {
    const user = userEvent.setup();
    render(<Harness lines={linesOf(300, true)} />);
    const table = screen.getByRole("table");
    const row = bodyRows(table)[0]!;
    const index = Number(row.dataset.index);
    act(() => within(row).getByRole("checkbox").focus());

    await user.tab();

    expect(within(row).getByRole("button", { name: /ver/i })).toHaveFocus();
    expect(table.querySelector(`tr[data-index='${index + 1}']`)).not.toBeNull();
  });

  it("leaves Tab alone at the very last row so focus can leave the table", async () => {
    const user = userEvent.setup();
    render(<Harness lines={linesOf(250)} />);
    const table = screen.getByRole("table");
    act(() => window.scrollTo({ top: 250 * ROW_HEIGHT }));
    await waitFor(() => expect(table.querySelector("tr[data-index='249']")).not.toBeNull());
    const last = table.querySelector<HTMLElement>("tr[data-index='249']")!;
    act(() => within(last).getByRole("checkbox").focus());

    await user.tab();

    expect(last).not.toContainElement(document.activeElement as HTMLElement | null);
    expect(table.querySelector("tr[data-index='250']")).toBeNull();
  });
});
