import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { Sale } from "../api/sales";
import type { Withdrawal } from "../api/withdrawals";
import { BUYER_ID, SALE_CONTRACT_ID, aSale, aSaleContract, aWithdrawal, someSettings, aBoardPrice } from "../test/factories";
import { renderPage, serveContract, serveContracts, servePartners, serveSale, serveWithdrawal, serveBoardPrices } from "../test/helpers";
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

  function show(onOpenChange = vi.fn()) {
    renderPage(
      <Reading<Sale> first={opened} next={changed}>
        {(sale) => <SalePriceDialog open onOpenChange={onOpenChange} sale={sale} />}
      </Reading>,
    );
    return onOpenChange;
  }

  it("sends only the price when the buyer was not changed", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serve(["ok"]);
    const onOpenChange = show();
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "5000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(bodies).toEqual([{ price_per_sack: 5_000 }]);
    expect(success).toHaveBeenLastCalledWith("Venda precificada.");
  });

  it("asks to confirm a price far from the lousa and then saves it", async () => {
    const bodies = serve(["ok"]);
    const boards = serveBoardPrices(() => [aBoardPrice({ product_id: opened.product_id, price_per_sack: 12_000 })]);
    const onOpenChange = show();
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "1200");
    expect((await within(dialog).findAllByText(/90% abaixo da lousa/))[0]).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    expect(bodies).toEqual([]);
    await userEvent.click(await within(dialog).findByRole("button", { name: "Salvar mesmo assim" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(bodies).toEqual([{ price_per_sack: 1_200 }]);
    expect(boards.queries.map((query) => query.get("in_effect_on"))).toContain(opened.sold_on);
  });

  it("names the buyer when the sale was priced for another one", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serve(["ok"], aSale({ buyer_id: OTHER_BUYER, buyer_name: "Empresa C" }));
    show();
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "5000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    await waitFor(() => expect(success).toHaveBeenLastCalledWith("Venda precificada para Empresa C."));
    expect(bodies).toEqual([{ price_per_sack: 5_000 }]);
  });

  it("takes the reread buyer after Atualizar, keeps the typed price and shows the current contract", async () => {
    const bodies = serve(["conflict", "ok"]);
    serveSale(() => changed);
    const onOpenChange = show();
    const dialog = await screen.findByRole("dialog");
    const price = within(dialog).getByRole("textbox", { name: "Preço por saca" });
    await userEvent.type(price, "5000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar" }));

    expect(await within(dialog).findByText("Hoje: contrato 003/2026")).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Comprador" })).toHaveTextContent("Empresa C"));
    expect(price).toHaveValue("50,00");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(bodies).toEqual([{ price_per_sack: 5_000 }, { price_per_sack: 5_000 }]);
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
