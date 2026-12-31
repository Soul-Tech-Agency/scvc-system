import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { addDays, todayInBrasilia } from "@/lib/period";
import { aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { CORN_ID, SOY_ID, aBoardPrice } from "../test/factories";
import { renderPage, serveBoardPrices, serveProducts } from "../test/helpers";
import { BoardPriceDialog, currentPriceLine } from "./board-price-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const soy = aProduct({ id: SOY_ID, name: "Soja" });
const corn = aProduct({ id: CORN_ID, name: "Milho", subcategory: "corn" });

function plain(text: string | null | undefined): string {
  return (text ?? "").replace(/ /g, " ");
}

function Harness({ productId = null, onPosted }: { productId?: string | null; onPosted?: () => void }) {
  const [open, setOpen] = useState(true);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Abrir
      </button>
      <BoardPriceDialog open={open} onOpenChange={setOpen} productId={productId} onPosted={onPosted} />
    </>
  );
}

function setup(inEffect = [aBoardPrice({ effective_at: `${todayInBrasilia()}T00:00:00-03:00` })]) {
  serveProducts([soy, corn]);
  serveBoardPrices((query) => (query.has("in_effect_at") ? inEffect : []));
  const bodies: unknown[] = [];
  server.use(
    http.post("/board-prices", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ data: aBoardPrice() });
    }),
  );
  return bodies;
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

describe("BoardPriceDialog", () => {
  it("posts the price from the moment typed, in Brasília time", async () => {
    const success = vi.spyOn(notify, "success");
    const posted = vi.fn();
    const bodies = setup();
    renderPage(<Harness productId={SOY_ID} onPosted={posted} />);

    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    expect(dialog).toHaveAccessibleDescription("O preço novo vale a partir da hora abaixo.");
    const price = within(dialog).getByRole("textbox", { name: "Preço por saca" });
    await waitFor(() => expect(price).toHaveFocus());
    await userEvent.type(price, "12150");
    await waitFor(() =>
      expect(plain(within(dialog).getAllByText(/^Agora vale/)[0]?.textContent)).toMatch(
        /^Agora vale R\$ 120,00 desde as 00:00\. A mudança é de \+R\$ 1,50\.$/,
      ),
    );
    expect(
      within(dialog).getByText(
        "As vendas sem preço feitas a partir do momento desta lousa passam a ter preço: as feitas a produtores e as de contrato pela lousa do dia. As outras não mudam.",
      ),
    ).toBeInTheDocument();
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ product_id: SOY_ID, price_per_sack: 12_150 });
    expect(String((bodies[0] as { effective_at: string }).effective_at)).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:00-03:00$/);
    expect(success).toHaveBeenCalledWith("Lousa lançada.");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(posted).toHaveBeenCalled();
  });

  it("asks for the fields and refuses a moment that has not come", async () => {
    setup();
    renderPage(<Harness />);
    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Produto" })).toHaveFocus());
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    expect(await within(dialog).findByText("Escolha o produto.")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe o preço por saca.")).toBeInTheDocument();

    const date = within(dialog).getByRole("textbox", { name: "Data" });
    await userEvent.clear(date);
    await userEvent.type(date, formatCalendarDate(addDays(todayInBrasilia(), 1)).replace(/\//g, ""));
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    expect(
      await within(dialog).findByText("A lousa não pode valer a partir de um horário que ainda não chegou."),
    ).toBeInTheDocument();
  });

  it("warns when the moment already passed and says when there is no lousa yet", async () => {
    setup([]);
    renderPage(<Harness productId={CORN_ID} />);
    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    expect((await within(dialog).findAllByText("Ainda não há lousa deste produto."))[0]).toBeInTheDocument();
    const time = within(dialog).getByRole("textbox", { name: "Hora" });
    const date = within(dialog).getByRole("textbox", { name: "Data" });
    await userEvent.clear(date);
    await userEvent.type(date, formatCalendarDate(addDays(todayInBrasilia(), -1)).replace(/\//g, ""));
    await userEvent.clear(time);
    await userEvent.type(time, "0800");
    expect(
      await within(dialog).findByText(
        "Este preço vale a partir de um horário que já passou. As compras e vendas já feitas continuam com o preço que usaram.",
      ),
    ).toBeInTheDocument();
  });

  it("puts a duplicate moment under the time and keeps what was typed", async () => {
    setup();
    server.use(
      http.post("/board-prices", ({ response }) =>
        response(409).json(
          errorBody("board_price_exists", "Já existe uma lousa deste produto valendo a partir desse momento."),
        ),
      ),
    );
    renderPage(<Harness productId={SOY_ID} />);
    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "12150");
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));

    const time = within(dialog).getByRole("textbox", { name: "Hora" });
    await waitFor(() => expect(time).toHaveAttribute("aria-invalid", "true"));
    expect(time).toHaveAccessibleDescription(
      expect.stringContaining("Já existe uma lousa deste produto valendo a partir desse momento."),
    );
    expect(within(dialog).getByText("Mude a hora.")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Preço por saca" })).toHaveValue("121,50");
  });

  it("puts a product that is not grain under the product and shows a lost connection", async () => {
    setup();
    let calls = 0;
    server.use(
      http.post("/board-prices", ({ response }) => {
        calls += 1;
        if (calls === 1) {
          return response(422).json(
            errorBody("product_not_grain", "A lousa e os contratos são só para produtos da categoria Grão."),
          );
        }
        return HttpResponse.error();
      }),
    );
    renderPage(<Harness productId={SOY_ID} />);
    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "12150");
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    expect(await within(dialog).findByText("A lousa e os contratos são só para produtos da categoria Grão.")).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Produto" })).toHaveFocus());

    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    expect(
      await within(dialog).findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("posts and clears the form to post another one", async () => {
    const bodies = setup();
    renderPage(<Harness productId={SOY_ID} />);
    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "12150");
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar e adicionar outra" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    const product = within(dialog).getByRole("combobox", { name: "Produto" });
    await waitFor(() => expect(product).toHaveFocus());
    expect(product).toHaveTextContent("Escolha o produto");
    expect(within(dialog).getByRole("textbox", { name: "Preço por saca" })).toHaveValue("");
    expect(within(dialog).getByText("Lousa lançada. Formulário limpo.")).toBeInTheDocument();

    await choose("Produto", "Milho");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "5800");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toMatchObject({ product_id: CORN_ID, price_per_sack: 5_800 });
  });

  it("writes the change with the minus sign for a fall", () => {
    const today = todayInBrasilia();
    const entry = aBoardPrice({ effective_at: `${today}T11:00:00Z` });
    expect(plain(currentPriceLine(entry, 11_800, today))).toBe(
      "Agora vale R$ 120,00 desde as 08:00. A mudança é de −R$ 2,00.",
    );
    expect(plain(currentPriceLine(entry, null, today))).toBe("Agora vale R$ 120,00 desde as 08:00.");
    expect(currentPriceLine(null, 100, today)).toBe("Ainda não há lousa deste produto.");
  });
});
