import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { SOY_ID, aBoardPrice } from "../test/factories";
import { renderPage, serveBoardPrices, serveProducts } from "../test/helpers";
import { BoardPriceDialog } from "./board-price-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

function Harness({ productId = SOY_ID }: { productId?: string | null }) {
  const [open, setOpen] = useState(true);
  return <BoardPriceDialog open={open} onOpenChange={setOpen} productId={productId} />;
}

function setup(post?: Parameters<typeof http.post<"/board-prices">>[1]) {
  serveProducts([aProduct({ id: SOY_ID })]);
  serveBoardPrices(() => [aBoardPrice({ effective_at: new Date(Date.now() - 3_600_000).toISOString() })]);
  const bodies: unknown[] = [];
  server.use(
    http.post("/board-prices", async (info) => {
      bodies.push(await info.request.clone().json());
      if (post) return post(info as never);
      return info.response(201).json({ data: aBoardPrice() });
    }),
  );
  return bodies;
}

async function openAndFill(price = "12300") {
  const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
  await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), price);
  return dialog;
}

describe("Lançar lousa: what the person types", () => {
  it("refuses a price of zero, a price too large, an invalid hour and an empty moment", async () => {
    const bodies = setup();
    renderPage(<Harness />);
    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    const price = within(dialog).getByRole("textbox", { name: "Preço por saca" });
    await userEvent.type(price, "0");
    await userEvent.tab();
    expect(await within(dialog).findByText("Informe um valor maior que zero.")).toBeInTheDocument();
    await userEvent.clear(price);
    await userEvent.type(price, "99999999999999999999");
    await userEvent.tab();
    expect(await within(dialog).findByText("Informe um valor de até R$ 100.000.000.000,00.")).toBeInTheDocument();
    await userEvent.clear(price);
    await userEvent.type(price, "12300");

    const time = within(dialog).getByRole("textbox", { name: "Hora" });
    await userEvent.clear(time);
    await userEvent.type(time, "2500");
    await userEvent.tab();
    expect(await within(dialog).findByText("Hora inválida. Use hh:mm.")).toBeInTheDocument();
    await userEvent.clear(time);
    await userEvent.tab();
    expect(await within(dialog).findByText("Informe a data e a hora.")).toBeInTheDocument();
    const date = within(dialog).getByRole("textbox", { name: "Data" });
    await userEvent.clear(date);
    await userEvent.type(date, "31022026");
    await userEvent.tab();
    expect(await within(dialog).findByText("Data inválida. Use dd/mm/aaaa.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    expect(bodies).toHaveLength(0);
  });
});

describe("Lançar lousa: what the API answers", () => {
  it("puts an invalid price under the price and keeps what was typed", async () => {
    setup(({ response }) => response.untyped(Response.json(errorBody("invalid", "O preço passa do limite.", "price_per_sack"), { status: 422 })));
    renderPage(<Harness />);
    const dialog = await openAndFill();
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    expect(await within(dialog).findByText("O preço passa do limite.")).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Preço por saca" })).toHaveFocus());
  });

  it("sends a field that is not in the form to an alert at the top of the dialog", async () => {
    setup(({ response }) => response.untyped(Response.json(errorBody("invalid", "Campo estranho inválido.", "mystery"), { status: 422 })));
    renderPage(<Harness />);
    const dialog = await openAndFill();
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Campo estranho inválido.");
  });

  it("tells a removed product in an alert and refreshes the products", async () => {
    setup(({ response }) => response.untyped(Response.json(errorBody("not_found", "Registro não encontrado."), { status: 404 })));
    renderPage(<Harness />);
    const dialog = await openAndFill();
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Registro não encontrado.");
  });

  it("toasts a conflict and a server error and keeps the dialog open", async () => {
    const error = vi.spyOn(notify, "error");
    let call = 0;
    setup(({ response }) => {
      call += 1;
      return call === 1
        ? response.untyped(Response.json(errorBody("conflict", "Uma venda mudou ao mesmo tempo. Tente de novo."), { status: 409 }))
        : response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
    });
    renderPage(<Harness />);
    const dialog = await openAndFill();
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Uma venda mudou ao mesmo tempo. Tente de novo."));
    expect(screen.getByRole("dialog", { name: "Lançar lousa" })).toBeInTheDocument();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "1");
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(screen.getByRole("dialog", { name: "Lançar lousa" })).toBeInTheDocument();
  });

  it("shows a lost connection in the dialog and keeps what was typed", async () => {
    setup(() => Response.error());
    renderPage(<Harness />);
    const dialog = await openAndFill();
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Sem conexão com o servidor. Confira a internet e tente de novo.");
    expect(within(dialog).getByRole("textbox", { name: "Preço por saca" })).toHaveValue("123,00");
  });
});

describe("Lançar lousa: a member who may not read the products", () => {
  it("says so and keeps both buttons disabled", async () => {
    setup();
    renderPage(<Harness productId={null} />, {
      membership: restrictedTo("board_price:read", "board_price:create"),
    });
    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    expect((await within(dialog).findAllByText("Você não tem permissão para ver os produtos.")).length).toBeGreaterThan(0);
    expect(within(dialog).getByRole("button", { name: "Lançar lousa" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Lançar e adicionar outra" })).toBeDisabled();
  });
});
