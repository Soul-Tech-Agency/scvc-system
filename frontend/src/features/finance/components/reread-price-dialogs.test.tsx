import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { boardPriceKeys } from "../api/keys";
import type { Sale } from "../api/sales";
import type { Withdrawal } from "../api/withdrawals";
import { BUYER_ID, SALE_CONTRACT_ID, aSale, aSaleContract, aWithdrawal, someSettings, aBoardPrice } from "../test/factories";
import { renderPage, serveContract, serveContracts, servePartners, serveSale, serveSettings, serveWithdrawal, serveBoardPrices } from "../test/helpers";
import { SalePriceDialog } from "./sale-price-dialog";
import { WithdrawalFeeDialog } from "./withdrawal-fee-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const OTHER_BUYER = "01960000-0000-7000-8000-0000000000b9";
const CONFLICT = "O registro mudou ao mesmo tempo. Atualize e tente de novo.";

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/\s/g, " ");
}

function Reading<T>({ first, next, children }: { first: T; next: T; children: (record: T) => React.ReactNode }) {
  const [record, setRecord] = useState(first);
  return (
    <div onDoubleClick={() => setRecord(next)}>
      <span>releitura</span>
      {children(record)}
    </div>
  );
}

async function rereadBehind() {
  const outside = screen.getByText("releitura");
  outside.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
}

describe("the fee of a withdrawal changed by someone else", () => {
  const withFee = (fee: number) => aWithdrawal({ charge: { fee_per_sack: fee, value: fee * 300 }, title_amount: fee * 300 });

  function serve(answers: ("conflict" | "ok")[]) {
    const bodies: unknown[] = [];
    server.use(
      http.get("/finance/settings", ({ response }) => response(200).json({ data: someSettings() })),
      http.patch("/withdrawals/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return answers.shift() === "conflict"
          ? response(409).json(errorBody("conflict", CONFLICT))
          : response(200).json({ data: withFee(250) });
      }),
    );
    return bodies;
  }

  function show(onOpenChange = vi.fn()) {
    renderPage(
      <Reading<Withdrawal> first={withFee(200)} next={withFee(300)}>
        {(withdrawal) => <WithdrawalFeeDialog open onOpenChange={onOpenChange} withdrawal={withdrawal} />}
      </Reading>,
    );
    return onOpenChange;
  }

  it("shows the reread fee and sends it when the person did not type", async () => {
    const bodies = serve([]);
    const onOpenChange = show();
    const dialog = await screen.findByRole("dialog");
    const fee = within(dialog).getByRole("textbox", { name: "Taxa de secagem e limpeza" });
    expect(fee).toHaveValue("2,00");
    await rereadBehind();
    await waitFor(() => expect(fee).toHaveValue("3,00"));
    expect(within(dialog).queryByText(/^Hoje:/)).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir taxa" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(bodies).toEqual([{ fee_per_sack: 300 }]);
  });

  it("keeps the typed fee after Atualizar and shows the current one beside it", async () => {
    const bodies = serve(["conflict", "ok"]);
    serveWithdrawal(() => withFee(300));
    const onOpenChange = show();
    const dialog = await screen.findByRole("dialog");
    const fee = within(dialog).getByRole("textbox", { name: "Taxa de secagem e limpeza" });
    const bill = () => plain(within(dialog).getByText(/^A conta a receber muda/, { ignore: "[role=status]" }));
    await userEvent.click(fee);
    await userEvent.keyboard("250");
    expect(bill()).toBe("A conta a receber muda de R$ 600,00 para R$ 750,00.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir taxa" }));
    await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar" }));

    const today = await within(dialog).findByText(/^Hoje:/);
    expect(plain(today)).toBe("Hoje: R$ 3,00 por saca");
    expect(bill()).toBe("A conta a receber muda de R$ 900,00 para R$ 750,00.");
    expect(fee).toHaveValue("2,50");
    expect(fee).toHaveAccessibleDescription(expect.stringContaining("Hoje:"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir taxa" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(bodies).toEqual([{ fee_per_sack: 250 }, { fee_per_sack: 250 }]);
  });

  it("keeps the warning when Atualizar cannot read the withdrawal", async () => {
    serve(["conflict"]);
    server.use(http.get("/withdrawals/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))));
    show();
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("textbox", { name: "Taxa de secagem e limpeza" }));
    await userEvent.keyboard("250");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir taxa" }));
    await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar" }));
    expect(await within(dialog).findByText(CONFLICT)).toBeInTheDocument();
  });
});

describe("a pending sale changed by someone else", () => {
  const opened = aSale({
    status: "pending",
    buyer_id: BUYER_ID,
    buyer_name: "Empresa B",
    contract_id: null,
    contract_number: null,
    price_per_sack: null,
  });
  const changed = aSale({
    ...opened,
    buyer_id: OTHER_BUYER,
    buyer_name: "Empresa C",
    contract_id: SALE_CONTRACT_ID,
    contract_number: "003/2026",
  });

  function serve(answers: ("conflict" | "ok")[], answered = aSale()) {
    servePartners([aPartner({ id: BUYER_ID, name: "Empresa B" }), aPartner({ id: OTHER_BUYER, name: "Empresa C" })]);
    serveContracts(() => [aSaleContract()]);
    serveContract(() => aSaleContract());
    const bodies: unknown[] = [];
    server.use(
      http.patch("/sales/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return answers.shift() === "conflict"
          ? response(409).json(errorBody("conflict", CONFLICT))
          : response(200).json({ data: answered });
      }),
    );
    return bodies;
  }

  function show(onOpenChange = vi.fn(), next = changed, options?: Parameters<typeof renderPage>[1]) {
    renderPage(
      <Reading<Sale> first={opened} next={next}>
        {(sale) => <SalePriceDialog open onOpenChange={onOpenChange} sale={sale} />}
      </Reading>,
      options,
    );
    return onOpenChange;
  }

  async function priceField() {
    return within(await screen.findByRole("dialog")).getByRole("textbox", { name: "Preço por saca" });
  }

  const dueShown = () =>
    waitFor(() => expect(screen.getByRole("textbox", { name: "Vencimento" })).toHaveValue("12/03/2026"));

  it("sends the price with its due date, and not the buyer, when the buyer was not changed", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serve(["ok"]);
    const onOpenChange = show();
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "5000");
    await dueShown();
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(bodies).toEqual([{ price_per_sack: 5_000, due_on: "2026-03-12" }]);
    expect(success).toHaveBeenLastCalledWith("Venda precificada.");
  });

  it("comes with the last lousa posted, whatever the sale's day, and saves it when the person leaves it", async () => {
    const bodies = serve(["ok"]);
    const boards = serveBoardPrices(() => [aBoardPrice({ effective_at: "2026-03-20T11:00:00Z" })]);
    const onOpenChange = show();
    const price = await priceField();
    await waitFor(() => expect(price).toHaveValue("120,00"));
    expect(price).toHaveAccessibleDescription(/^Lousa de 20\/03\/2026: R\$\s120,00 por saca\.$/);
    expect(boards.queries.map((query) => Object.fromEntries(query))).toEqual([
      { product_id: opened.product_id, per_page: "1" },
    ]);
    await dueShown();
    await userEvent.click(screen.getByRole("button", { name: "Definir comprador e preço" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(bodies).toEqual([{ price_per_sack: 12_000, due_on: "2026-03-12" }]);
  });

  it("lets the person type over the lousa, and leaves empty what was emptied", async () => {
    serve([]);
    serveBoardPrices(() => [aBoardPrice()]);
    show();
    const price = await priceField();
    await waitFor(() => expect(price).toHaveValue("120,00"));
    await userEvent.type(price, "11800");
    expect(price).toHaveValue("118,00");
    await userEvent.clear(price);
    await userEvent.click(screen.getByRole("radio", { name: "Contrato de venda" }));
    await userEvent.click(screen.getByRole("radio", { name: "Preço digitado" }));
    expect(await priceField()).toHaveValue("");
  });

  it("does not write over what was typed before the lousa arrived", async () => {
    serve([]);
    let arrive: () => void = () => undefined;
    const onTheWay = new Promise<void>((resolve) => {
      arrive = resolve;
    });
    server.use(
      http.get("/board-prices", async ({ response }) => {
        await onTheWay;
        return response(200).json(pageOf([aBoardPrice()]));
      }),
    );
    show();
    const price = await priceField();
    await userEvent.type(price, "11800");
    arrive();
    expect(await screen.findByText(/^Lousa de 10\/03\/2026/)).toBeInTheDocument();
    expect(price).toHaveValue("118,00");
  });

  it.each([
    ["when the product never had a lousa", { product_id: "another" }, {}, 1],
    ["without the permission to read the lousa", {}, { membership: restrictedTo("sale:read", "sale:update") }, 0],
  ])("comes empty %s", async (_when, board, options, asked) => {
    serve([]);
    const boards = serveBoardPrices(() => [aBoardPrice(board)]);
    show(vi.fn(), changed, options);
    const price = await priceField();
    await act(() => new Promise((resolve) => setTimeout(resolve, 300)));
    expect(boards.queries).toHaveLength(asked);
    expect(price).toHaveValue("");
    expect(screen.queryByText(/^Lousa de/)).not.toBeInTheDocument();
  });

  it.each<[string, Partial<Sale>, string]>([
    ["the price someone else set", { price_per_sack: 11_800 }, "118,00"],
    ["the lousa, when only the buyer changed", { buyer_id: OTHER_BUYER, buyer_name: "Empresa C" }, "120,00"],
  ])("shows, after a reread, %s in the price the person did not touch", async (_what, change, shown) => {
    serve([]);
    serveBoardPrices(() => [aBoardPrice()]);
    show(vi.fn(), aSale({ ...opened, ...change }));
    const price = await priceField();
    await waitFor(() => expect(price).toHaveValue("120,00"));
    await rereadBehind();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Comprador" })).toHaveTextContent(change.buyer_name ?? "Empresa B"),
    );
    await waitFor(() => expect(price).toHaveValue(shown));
  });

  it("asks to confirm a price far from the lousa and then saves it", async () => {
    const bodies = serve(["ok"]);
    serveBoardPrices(() => [aBoardPrice({ product_id: opened.product_id, price_per_sack: 12_000 })]);
    const onOpenChange = show();
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "1200");
    expect((await within(dialog).findAllByText(/90% abaixo da lousa/))[0]).toBeInTheDocument();
    await dueShown();
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    expect(bodies).toEqual([]);
    await userEvent.click(await within(dialog).findByRole("button", { name: "Salvar mesmo assim" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(bodies).toEqual([{ price_per_sack: 1_200, due_on: "2026-03-12" }]);
  });

  describe("in a sale to a producer, by transfer", () => {
    const toProducer = aSale({ ...opened, movement_kind: "transfer" });

    function showTransfer() {
      const bodies = serve(["ok"]);
      serveBoardPrices(() => [aBoardPrice({ price_per_sack: 6_000 })]);
      const onOpenChange = vi.fn();
      renderPage(<SalePriceDialog open onOpenChange={onOpenChange} sale={toProducer} />);
      return { bodies, onOpenChange };
    }

    it("suggests the lousa of R$ 60,00 plus the markup of R$ 10,00, says both, and does not warn", async () => {
      serveSettings(someSettings({ withdrawal_markup_per_sack: 1_000 }));
      const { bodies, onOpenChange } = showTransfer();
      const price = await priceField();
      await waitFor(() => expect(price).toHaveValue("70,00"));
      expect(price).toHaveAccessibleDescription(
        /^Lousa de 10\/03\/2026 \(R\$\s60,00\) mais o acréscimo da retirada \(R\$\s10,00\): R\$\s70,00 por saca\.$/,
      );
      expect(screen.queryByText(/Confira antes de salvar/)).not.toBeInTheDocument();
      await dueShown();
      await userEvent.click(screen.getByRole("button", { name: "Definir comprador e preço" }));
      await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
      expect(bodies).toEqual([{ price_per_sack: 7_000, due_on: "2026-03-12" }]);
    });

    it("warns about the lousa without the markup", async () => {
      serveSettings(someSettings({ withdrawal_markup_per_sack: 1_000 }));
      const { bodies } = showTransfer();
      const price = await priceField();
      await waitFor(() => expect(price).toHaveValue("70,00"));
      await userEvent.type(price, "6000");
      expect(
        (await screen.findAllByText(/Preço 14% abaixo da lousa mais o acréscimo \(R\$\s70,00 por saca\)\./))[0],
      ).toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Definir comprador e preço" }));
      expect(await screen.findByRole("button", { name: "Salvar mesmo assim" })).toBeInTheDocument();
      expect(bodies).toEqual([]);
    });

    it("stays empty when the markup cannot be read, and never suggests the lousa alone", async () => {
      const asked = vi.fn();
      server.use(
        http.get("/finance/settings", ({ response }) => {
          asked();
          return response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação."));
        }),
      );
      showTransfer();
      const price = await priceField();
      await waitFor(() => expect(asked).toHaveBeenCalled());
      await act(() => new Promise((resolve) => setTimeout(resolve, 300)));
      expect(price).toHaveValue("");
      expect(screen.queryByText(/^Lousa de/)).not.toBeInTheDocument();
    });
  });

  it("follows a newer lousa until the person changes the price, even to the same one", async () => {
    serve([]);
    let last = 12_000;
    serveBoardPrices(() => [aBoardPrice({ price_per_sack: last })]);
    const { queryClient } = renderPage(<SalePriceDialog open onOpenChange={vi.fn()} sale={opened} />);
    const post = async (next: number, line: RegExp) => {
      last = next;
      await act(() => queryClient.invalidateQueries({ queryKey: boardPriceKeys.all }));
      expect(await screen.findByText(line)).toBeInTheDocument();
    };
    const price = await priceField();
    await waitFor(() => expect(price).toHaveValue("120,00"));

    await post(12_500, /^Lousa de .*: R\$\s125,00 por saca\.$/);
    await waitFor(() => expect(price).toHaveValue("125,00"));

    await userEvent.click(price);
    await userEvent.paste("125,00");
    await post(13_000, /^Lousa de .*: R\$\s130,00 por saca\.$/);
    expect(price).toHaveValue("125,00");

    await userEvent.clear(price);
    await post(13_500, /^Lousa de .*: R\$\s135,00 por saca\.$/);
    expect(price).toHaveValue("");
  });

  it("names the buyer when the sale was priced for another one", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serve(["ok"], aSale({ buyer_id: OTHER_BUYER, buyer_name: "Empresa C" }));
    show();
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "5000");
    await dueShown();
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    await waitFor(() => expect(success).toHaveBeenLastCalledWith("Venda precificada para Empresa C."));
    expect(bodies).toEqual([{ price_per_sack: 5_000, due_on: "2026-03-12" }]);
  });

  it("takes the reread buyer after Atualizar, keeps the typed price and shows the current contract", async () => {
    const bodies = serve(["conflict", "ok"]);
    serveSale(() => changed);
    const onOpenChange = show();
    const dialog = await screen.findByRole("dialog");
    const price = within(dialog).getByRole("textbox", { name: "Preço por saca" });
    await userEvent.type(price, "5000");
    await dueShown();
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar" }));

    expect(await within(dialog).findByText("Hoje: contrato 003/2026")).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Comprador" })).toHaveTextContent("Empresa C"));
    expect(price).toHaveValue("50,00");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    const sent = { price_per_sack: 5_000, due_on: "2026-03-12" };
    expect(bodies).toEqual([sent, sent]);
  });

  it("takes everything from a reread behind when the person changed nothing", async () => {
    const bodies = serve([]);
    const onOpenChange = show();
    const dialog = await screen.findByRole("dialog");
    await rereadBehind();
    expect(await within(dialog).findByRole("radio", { name: "Contrato de venda" })).toBeChecked();
    expect(within(dialog).queryByText(/^Hoje:/)).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(bodies).toEqual([]);
  });
});
