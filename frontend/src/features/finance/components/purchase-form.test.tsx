import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { arrivalOffer } from "../lib/advance-offers";
import {
  BOARD_PRICE_ID,
  CONTRACT_ID,
  HARVEST_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  SOY_ID,
  WITHOUT_QUANTITY,
  aBoardPrice,
  aContract,
  aContractByValue,
  aPurchase,
  sacks,
} from "../test/factories";
import {
  answerNote,
  renderPage,
  serveBoardPrices,
  serveContract,
  serveContracts,
  serveHarvests,
  servePartners,
  serveProducts,
} from "../test/helpers";
import { PurchaseFormPage } from "./purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const producer = aPartner({ id: PRODUCER_ID, name: "João da Silva", types: ["producer"] });
const soy = aProduct({ id: SOY_ID });
const harvest = aHarvest({ id: HARVEST_ID });
const other = aHarvest({ id: "01960000-0000-7000-8000-0000000000f9", name: "Soja 2024/25" });
const fixation = aContract({
  partner_name: "Ana",
  pricing: "to_be_fixed",
  price_per_sack: null,
  premium: 100,
  payment_modality: "on_fixation",
  payment_term_days: 10,
});

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

function setup({ contracts = [] as ReturnType<typeof aContract>[] } = {}) {
  servePartners([producer]);
  serveProducts([soy]);
  serveHarvests([harvest, other]);
  serveBoardPrices(() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z`, price_per_sack: 12_000 })]);
  serveContracts(() => contracts);
  serveContract((id) => contracts.find((contract) => contract.id === id) ?? null);
  const bodies: unknown[] = [];
  server.use(
    http.get("/stock-balances", ({ response }) =>
      response(200).json({
        data: [
          aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, quantity: sacks(600) }),
          aStockBalance({ owner_id: PRODUCER_ID, harvest_id: other.id, harvest_name: other.name, quantity: sacks(10) }),
        ],
        meta: { page: 1, per_page: 100, total: 2 },
      }),
    ),
    http.post("/purchases", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ negative_balances: [], data: aPurchase({ stock_movement_id: null }) });
    }),
  );
  return bodies;
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function fillPurchase() {
  await choose("Produtor", "João da Silva");
  await choose("Produto", "Soja");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
  await answerNote();
}

describe("PurchaseFormPage", () => {
  beforeEach(() => resetNavigation());

  it("asks for what the purchase must have", async () => {
    setup();
    renderPage(<PurchaseFormPage />);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produtor" })).toHaveFocus());
    expect(screen.getByRole("combobox", { name: "Safra" })).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    expect(await screen.findByText("Corrija os campos marcados para continuar.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o produtor.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o produto.")).toBeInTheDocument();
    expect(screen.getByText("Escolha a safra ou marque Sem safra.")).toBeInTheDocument();
    expect(screen.getByText("Informe a quantidade.")).toBeInTheDocument();
    expect(screen.getByText("Diga se a compra tem nota do produtor.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Produtor" })).toHaveFocus();
  });

  it("keeps the suggested harvest once the person chooses it again, whatever the balances become", async () => {
    setup();
    let left = 10;
    server.use(
      http.get("/stock-balances", ({ response }) =>
        response(200).json({
          data: [
            aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, quantity: sacks(600) }),
            aStockBalance({ owner_id: PRODUCER_ID, harvest_id: other.id, harvest_name: other.name, quantity: sacks(left) }),
          ],
          meta: { page: 1, per_page: 100, total: 2 },
        }),
      ),
    );
    const { queryClient } = renderPage(<PurchaseFormPage />);
    await fillPurchase();
    const field = screen.getByRole("combobox", { name: "Safra" });
    await choose("Safra", "Soja 2025/26");
    expect(screen.queryByText("Sugerida")).not.toBeInTheDocument();

    left = 900;
    await act(() => queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all }));

    expect(field).toHaveTextContent("Soja 2025/26");
    await userEvent.click(field);
    expect(await screen.findByRole("option", { name: /^Soja 2024\/25/ })).toHaveTextContent("900,00 sc");
  });

  it("registers a purchase at the lousa of the day with the suggested harvest", async () => {
    const bodies = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    expect(screen.getByText("Sugerida")).toBeInTheDocument();
    expect(plain(await screen.findByText(/^Disponível: 600/))).toBe("Disponível: 600,00 sc");
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "700");
    expect(plain(await screen.findByText(/^O produtor tem/))).toBe("O produtor tem 600,00 sc nesta safra.");
    await userEvent.click(screen.getByRole("button", { name: "Usar tudo" }));
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("600,00");
    expect(await screen.findByText(/^Lousa usada: R\$/)).toBeInTheDocument();
    await userEvent.clear(screen.getByRole("textbox", { name: "Preço por saca" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "12100");
    await waitFor(() => expect(plain(screen.getByText(/^\(lousa R\$ 120,00\)$/))).toBe("(lousa R$ 120,00)"));
    expect(plain(screen.getByText(/^A conta a pagar vence em/, { selector: "span" }))).toMatch(
      /^A conta a pagar vence em \d{2}\/\d{2}\/\d{4}\.$/,
    );

    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));
    expect(arrivalOffer(PURCHASE_ID)).toEqual({ bills: [], waiting: true });
    expect(success).toHaveBeenCalledWith("Compra registrada.");
    expect(bodies).toEqual([
      {
        producer_id: PRODUCER_ID,
        product_id: SOY_ID,
        harvest_id: HARVEST_ID,
        quantity: sacks(600),
        purchased_on: todayInBrasilia(),
        purchased_at: expect.stringMatching(new RegExp(`^${todayInBrasilia()}T.*-03:00$`)),
        producer_note: "with_note",
        spot_price: { board_price_id: BOARD_PRICE_ID },
        price_per_sack: 12_100,
        due_on: todayInBrasilia(),
        withholding_tax_ids: [],
      },
    ]);
  });

  it("splits the payable in parcelas of the purchase's value", async () => {
    const bodies = setup();
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "200");
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(screen.getByRole("radio", { name: "Parcelar" }));
    expect(await screen.findByText("Campos das parcelas mostrados")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("24.000,00"));
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ installments: [{ due_on: todayInBrasilia(), amount: 2_400_000 }] });
  });

  it("registers a purchase without price and keeps contracts to a harvest", async () => {
    const bodies = setup();
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await userEvent.click(screen.getByRole("combobox", { name: "Safra" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Sem safra/ }));
    expect(screen.getByRole("radio", { name: "Por um contrato" })).toBeDisabled();
    expect(screen.getByText("Contratos são de uma safra. Escolha a safra da compra.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Definir depois" }));
    expect(screen.queryByRole("heading", { name: "O pagamento" })).not.toBeInTheDocument();
    expect(
      screen.getByText("A conta a pagar nasce quando o preço for definido.", { ignore: "[role=status]" }),
    ).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "100");
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      producer_id: PRODUCER_ID,
      product_id: SOY_ID,
      harvest_id: null,
      quantity: sacks(100),
      purchased_on: todayInBrasilia(),
      purchased_at: expect.stringMatching(new RegExp(`^${todayInBrasilia()}T.*-03:00$`)),
      producer_note: "with_note",
      withholding_tax_ids: [],
    });
  });

  it("keeps the person in the field when the contract is read again", async () => {
    const contracts = [fixation];
    setup({ contracts });
    const { queryClient } = renderPage(<PurchaseFormPage />, { searchParams: `?contrato=${CONTRACT_ID}` });
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveFocus());
    const date = screen.getByRole("textbox", { name: "Data da compra" });
    await userEvent.click(date);
    contracts[0] = { ...fixation, partner_name: "Ana Maria" };
    await act(() => queryClient.invalidateQueries());
    expect(await screen.findByText("Ana Maria")).toBeInTheDocument();
    expect(date).toHaveFocus();
  });

  it("does not warn about a contract without a quantity", async () => {
    const bodies = setup({ contracts: [{ ...fixation, ...WITHOUT_QUANTITY }] });
    renderPage(<PurchaseFormPage />, { searchParams: `?contrato=${CONTRACT_ID}` });
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveFocus());
    expect(plain(await screen.findByText(/^Falta entregar/))).toBe("Falta entregar —. Adicional do contrato: R$ 1,00 / sc.");
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "600");
    await screen.findByText(/^Lousa usada: R\$/);
    expect(screen.queryByText(/^Esta compra passa/)).not.toBeInTheDocument();
    await answerNote();
    await userEvent.click(screen.getByRole("button", { name: "Registrar fixação" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
  });

  it("tells what a load leaves of a contract by value, and takes the one that passes it (#149 AC-3c)", async () => {
    const bodies = setup({ contracts: [aContractByValue({ partner_name: "Ana", premium: 0, payment_modality: "on_delivery" })] });
    renderPage(<PurchaseFormPage />, { searchParams: `?contrato=${CONTRACT_ID}` });
    const quantity = await screen.findByRole("textbox", { name: "Quantidade" });
    await waitFor(() => expect(quantity).toHaveFocus());
    expect(plain(await screen.findByText(/^Falta entregar/))).toBe("Falta entregar R$ 64.000,00");
    expect(plain(screen.getByText(/^Preço do contrato/))).toBe("Preço do contrato: Lousa do dia.");
    await userEvent.type(quantity, "300");
    expect(plain(await screen.findByText(/^Esta carga: /))).toBe("Esta carga: R$ 36.000,00. Depois dela, falta R$ 28.000,00.");

    await userEvent.clear(quantity);
    await userEvent.type(quantity, "550");
    expect(plain(await screen.findByText(/^Esta carga passa/))).toBe("Esta carga passa R$ 2.000,00 do contrato. Ela entra inteira.");
    expect(screen.queryByRole("button", { name: "Registrar fixação" })).not.toBeInTheDocument();
    await answerNote();
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("registers a fixation of a purchase contract a fixar opened from the contract", async () => {
    const bodies = setup({ contracts: [fixation] });
    const success = vi.spyOn(notify, "success");
    renderPage(<PurchaseFormPage />, { searchParams: `?contrato=${CONTRACT_ID}` });
    expect(await screen.findByText("Ana")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Produtor" })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveFocus());
    expect(screen.getByRole("radio", { name: "Por um contrato" })).toBeChecked();
    expect(plain(await screen.findByText(/^Falta entregar/))).toBe("Falta entregar 500,00 sc. Adicional do contrato: R$ 1,00 / sc.");
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "600");
    expect(plain(await screen.findByText(/^Esta compra passa/))).toBe("Esta compra passa do que falta no contrato: 500,00 sc.");
    await screen.findByText(/^Lousa usada: R\$/);
    await answerNote();
    await userEvent.click(screen.getByRole("button", { name: "Registrar fixação" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Fixação registrada."));
    expect(bodies[0]).toMatchObject({
      producer_id: PRODUCER_ID,
      harvest_id: HARVEST_ID,
      contract: { contract_id: CONTRACT_ID, board_price_id: BOARD_PRICE_ID },
    });
  });

  it("lets the person drop the contract to register a common purchase", async () => {
    setup({ contracts: [fixation] });
    renderPage(<PurchaseFormPage />, { searchParams: `?contrato=${CONTRACT_ID}` });
    await userEvent.click(
      await screen.findByRole("button", { name: "Esta compra não é deste contrato? Registrar uma compra comum" }),
    );
    expect(await screen.findByRole("combobox", { name: "Produtor" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Pela lousa do dia" })).toBeChecked();
  });

  it("places the refusals of the API", async () => {
    setup();
    server.use(
      http.post("/purchases", ({ response }) =>
        response(422).json(
          errorBody("purchase_above_balance", "O produtor tem 100,00 sc (6.000 kg) nesta safra. A compra não pode passar disso."),
        ),
      ),
    );
    const first = renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "200");
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    expect(
      await screen.findByText("O produtor tem 100,00 sc (6.000 kg) nesta safra. A compra não pode passar disso."),
    ).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveFocus();
    first.unmount();

    server.use(
      http.post("/purchases", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "200");
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("Registro não encontrado.")).toBeInTheDocument();
  });

  it("registers one more keeping the product and the harvest", async () => {
    const bodies = setup();
    renderPage(<PurchaseFormPage />);
    await fillPurchase();
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "100");
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outra" })[0]!);
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(await screen.findByText("Compra registrada. Formulário limpo.")).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produtor" })).toHaveFocus());
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Soja");
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("");
  });

  it("blocks a member who cannot see the pickers and forbids one who cannot register", async () => {
    setup();
    const first = renderPage(<PurchaseFormPage />, {
      membership: restrictedTo("purchase:create", "product:read", "harvest:read", "board_price:read"),
    });
    expect((await screen.findAllByText("Você não tem permissão para ver os parceiros.")).length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Registrar compra" })).toBeDisabled();
    first.unmount();
    renderPage(<PurchaseFormPage />, { membership: restrictedTo("purchase:read") });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});
