import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { todayInBrasilia } from "@/lib/period";
import { aProduct } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { BoardPrice } from "../api/board-prices";
import { SOY_ID, aBoardPrice } from "../test/factories";
import { lastQuery, renderPage, serveBoardPrices, serveProducts } from "../test/helpers";
import { BoardPriceSelect, boardPriceAt, boardPriceOptions } from "./board-price-select";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const carried = aBoardPrice({ id: "b1", price_per_sack: 11_800, effective_at: "2026-03-09T20:00:00Z" });
const morning = aBoardPrice({ id: "b2", price_per_sack: 12_000, effective_at: "2026-03-10T11:00:00Z" });
const afternoon = aBoardPrice({ id: "b3", price_per_sack: 12_150, effective_at: "2026-03-10T17:00:00Z" });

function plain(text: string | null | undefined): string {
  return (text ?? "").replace(/ /g, " ");
}

function Harness({ date = "2026-03-10", onChange }: { date?: string; onChange?: (entry: BoardPrice | null) => void }) {
  const [value, setValue] = useState<string | null>(null);
  return (
    <div>
      <label htmlFor="lousa">Lousa usada</label>
      <BoardPriceSelect
        id="lousa"
        productId={SOY_ID}
        productName="Soja"
        date={date}
        value={value}
        onChange={(next, entry) => {
          setValue(next);
          onChange?.(entry);
        }}
      />
      <output>{value ?? "nenhuma"}</output>
    </div>
  );
}

describe("BoardPriceSelect", () => {
  it("offers the day's entries oldest first and picks the last of the day", async () => {
    const prices = serveBoardPrices(() => [afternoon, morning, carried]);
    renderPage(<Harness />);

    await waitFor(() => expect(screen.getByRole("status", { name: "" })).toHaveTextContent("b3"));
    expect(lastQuery(prices).get("product_id")).toBe(SOY_ID);
    expect(lastQuery(prices).get("in_effect_on")).toBe("2026-03-10");
    const trigger = screen.getByRole("combobox", { name: "Lousa usada" });
    expect(plain(trigger.textContent)).toBe("R$ 121,50 · , desde 14:00 (a última do dia)");
    expect(trigger).toHaveAccessibleDescription(
      "Se o preço foi combinado em outro horário do dia, escolha a lousa daquele horário.",
    );
    await userEvent.click(trigger);
    const options = await screen.findAllByRole("option");
    expect(options.map((option) => plain(option.textContent))).toEqual([
      "R$ 118,00 · , até 08:00 (vinda do dia anterior)",
      "R$ 120,00 · , das 08:00 às 14:00",
      "R$ 121,50 · , desde 14:00 (a última do dia)",
    ]);
    await userEvent.click(options[1] as HTMLElement);
    await waitFor(() => expect(screen.getByRole("status", { name: "" })).toHaveTextContent("b2"));
  });

  it("finds the entry in effect at a moment, its exact start included", () => {
    const entries = [afternoon, carried, morning];
    expect(boardPriceAt(entries, Date.parse("2026-03-10T14:00:00Z"))).toBe(morning);
    expect(boardPriceAt(entries, Date.parse("2026-03-10T16:59:59Z"))).toBe(morning);
    expect(boardPriceAt(entries, Date.parse("2026-03-10T17:00:00Z"))).toBe(afternoon);
    expect(boardPriceAt(entries, Date.parse("2026-03-10T10:59:00Z"))).toBe(carried);
    expect(boardPriceAt([morning], Date.parse("2026-03-10T10:59:00Z"))).toBeNull();
    expect(boardPriceAt(entries, "latest")).toBe(afternoon);
    expect(boardPriceAt(entries, null)).toBeNull();
  });

  it("marks the entry in effect now on today's date", () => {
    const today = todayInBrasilia();
    const options = boardPriceOptions([aBoardPrice({ effective_at: `${today}T11:00:00Z` }), carried], today, today);
    expect(options.at(-1)?.note).toBe("(em vigor agora)");
  });

  it("writes a single entry as text and chooses it", async () => {
    const changed = vi.fn();
    serveBoardPrices(() => [carried]);
    renderPage(<Harness onChange={changed} />);
    expect(plain((await screen.findByText(/^Lousa usada:/)).textContent)).toBe(
      "Lousa usada: R$ 118,00 · desde 17:00 de 09/03/2026",
    );
    await waitFor(() => expect(changed).toHaveBeenCalledWith(carried));
  });

  it("offers to post a lousa when none is in effect and selects the new entry", async () => {
    serveProducts([aProduct({ id: SOY_ID })]);
    let posted = false;
    serveBoardPrices(() => (posted ? [morning] : []));
    server.use(
      http.post("/board-prices", ({ response }) => {
        posted = true;
        return response(201).json({ data: morning });
      }),
    );
    renderPage(<Harness />);
    expect(await screen.findByText("Não há lousa de Soja em vigor nesse momento.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Lançar lousa" }));
    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "12000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    await waitFor(() => expect(screen.getByRole("status", { name: "" })).toHaveTextContent("b2"));
  });

  it("asks someone who posts the lousa, and says when the member may not read it", async () => {
    serveBoardPrices(() => []);
    const { unmount } = renderPage(<Harness />, { membership: restrictedTo("board_price:read") });
    expect(await screen.findByText("Peça a quem lança a lousa.")).toBeInTheDocument();
    unmount();
    renderPage(<Harness />, { membership: restrictedTo("purchase:create") });
    expect(screen.getByText("Você não tem permissão para ver a lousa.")).toBeInTheDocument();
  });
});
