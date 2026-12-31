import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  BUYER_ID,
  CONTRACT_ID,
  INPUT_PURCHASE_ID,
  SALE_CONTRACT_ID,
  SALE_ID,
  SETTLEMENT_ID,
  TITLE_ID,
  WITHOUT_QUANTITY,
  aSaleContract,
  aSettlement,
  aTitle,
  anInputPurchase,
  anInputPurchaseItem,
  sacks,
} from "../test/factories";
import { STEP_NAMES, continueTo, fillAbout, fillFixedPrice, setupContractForm } from "../test/contract-form";
import {
  giveReason,
  renderPage,
  serveContract,
  serveContractLinks,
  serveFixations,
  serveInputPurchase,
  serveInputPurchases,
  serveSales,
  serveTitle,
} from "../test/helpers";
import { ContractCreatePage } from "./contract-form";
import { ContractPage } from "./contract-page";
import { InputPurchasePage } from "./input-purchase-page";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => resetNavigation());

const fertilizer = anInputPurchase({
  id: "ip-1",
  supplier_id: BUYER_ID,
  supplier_name: "Empresa B",
  invoice_number: "1234",
  purchased_on: "2025-09-10",
  total: 12_000_000,
  items: [anInputPurchaseItem({ product_name: "Adubo 04-14-08" })],
});

const seed = anInputPurchase({
  id: "ip-2",
  supplier_id: BUYER_ID,
  supplier_name: "Empresa B",
  invoice_number: null,
  purchased_on: "2025-10-02",
  total: 3_500_000,
  items: [anInputPurchaseItem({ product_name: "Semente soja" }), anInputPurchaseItem({ product_name: "Inoculante" })],
});

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

async function reachBarter(quantity: string, options?: Parameters<typeof renderPage>[1]) {
  renderPage(<ContractCreatePage />, options);
  await fillAbout("Venda");
  await continueTo(STEP_NAMES.price);
  await fillFixedPrice(quantity, "12000");
  await continueTo(STEP_NAMES.payment);
  await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await screen.findByRole("heading", { level: 2, name: STEP_NAMES.barter });
}

describe("ContractCreatePage, troca por insumos", () => {
  it("lists the buyer's free input purchases, shows the figures, and sends the chosen ones", async () => {
    const { bodies } = setupContractForm();
    const purchases = serveInputPurchases(() => [fertilizer, seed]);
    await reachBarter("1500");

    expect(await screen.findByText("Compras de insumos de Empresa B")).toBeInTheDocument();
    const query = purchases.queries.at(-1);
    expect(query?.get("supplier_id")).toBe(BUYER_ID);
    expect(query?.get("in_barter")).toBe("false");
    expect(query?.get("status")).toBe("registered");
    expect(query?.get("per_page")).toBe("100");
    expect(screen.getByRole("group", { name: "Compras de insumos da troca" })).toBeInTheDocument();
    expect(screen.getByText("Semente soja +1")).toHaveAttribute("title", "Semente soja, Inoculante");

    await userEvent.click(
      await screen.findByRole("checkbox", { name: /^Usar na troca a compra de 10\/09\/2025, nota 1234, R\$\s120\.000,00$/ }),
    );
    const figures = screen.getAllByRole("status").find((element) => plain(element).includes("Troca"));
    if (!figures) throw new Error("No figures");
    expect(plain(figures)).toContain("1.000,00");
    expect(plain(figures)).toContain("R$ 120.000,00");
    expect(plain(figures)).toContain("500,00");
    expect(await seriousAxeViolations()).toEqual([]);

    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.barter).toEqual({ input_purchase_ids: ["ip-1"] });
  });

  it("prefixes the payment sentence with the troca", async () => {
    setupContractForm();
    serveInputPurchases(() => [fertilizer]);
    await reachBarter("1500");
    await userEvent.click(await screen.findByRole("checkbox", { name: /10\/09\/2025/ }));
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await waitFor(() =>
      expect(
        screen.getAllByText(
          "As primeiras 1.000,00 sc pagam a troca, sem movimentar conta. As outras 500,00 sc: cada venda é cobrada no dia dela.",
        )[0],
      ).toBeInTheDocument(),
    );
  });

  it("marks the troca above the contract's quantity but still sends it", async () => {
    const { bodies } = setupContractForm();
    serveInputPurchases(() => [fertilizer]);
    await reachBarter("500");
    await userEvent.click(await screen.findByRole("checkbox", { name: /10\/09\/2025/ }));
    const group = screen.getByRole("group", { name: "Compras de insumos da troca" });
    expect(group).toHaveAttribute("aria-invalid", "true");
    expect(group).toHaveAccessibleDescription("A troca passa da quantidade do contrato.");

    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
  });

  it("puts the API's barter error under the group", async () => {
    setupContractForm();
    serveInputPurchases(() => [fertilizer]);
    server.use(
      http.post("/contracts", ({ response }) =>
        response(422).json(
          errorBody("barter_purchase_linked", "Esta compra de insumos já está em outro contrato de troca."),
        ),
      ),
    );
    await reachBarter("1500");
    await userEvent.click(await screen.findByRole("checkbox", { name: /10\/09\/2025/ }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    expect(await screen.findByText("Esta compra de insumos já está em outro contrato de troca.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: STEP_NAMES.barter })).toBeInTheDocument();
  });

  it("shows the API's own message for a missing record that is not the input purchase", async () => {
    setupContractForm();
    serveInputPurchases(() => [fertilizer]);
    server.use(
      http.post("/contracts", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    await reachBarter("1500");
    await userEvent.click(await screen.findByRole("checkbox", { name: /10\/09\/2025/ }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    const alerts = await screen.findAllByRole("alert");
    expect(alerts.some((alert) => alert.textContent?.includes("Registro não encontrado."))).toBe(true);
    expect(screen.queryByText(/compras de insumos não existe mais/)).not.toBeInTheDocument();
  });

  it("asks for a fixed price, and says when there is nothing to choose", async () => {
    setupContractForm();
    serveInputPurchases(() => []);
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await continueTo(STEP_NAMES.price);
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "1500");
    await userEvent.click(screen.getByRole("radio", { name: "A fixar" }));
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("A troca precisa de preço fixo no contrato.")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("explains a member who can't read input purchases", async () => {
    setupContractForm();
    await reachBarter("1500", {
      membership: restrictedTo("contract:create", "partner:read", "product:read", "harvest:read"),
    });
    expect(
      screen.getByText("Você não vê as compras de insumos, por isso não pode montar a troca."),
    ).toBeInTheDocument();
  });
});

const barterContract = aSaleContract({
  id: SALE_CONTRACT_ID,
  pricing: "fixed",
  price_per_sack: 12_000,
  payment_modality: "on_delivery",
  payment_term_days: null,
  quantity: sacks(1_500),
  delivered: sacks(600),
  barter: {
    input_purchases: [
      {
        id: INPUT_PURCHASE_ID,
        purchased_on: "2025-09-10",
        invoice_number: "1234",
        total: 12_000_000,
        payable_open_amount: 4_800_000,
      },
      { id: "ip-2", purchased_on: "2025-10-02", invoice_number: null, total: 3_500_000, payable_open_amount: 0 },
    ],
    value: 12_000_000,
    quantity: sacks(1_000),
    offset_value: 7_200_000,
    remaining_value: 4_800_000,
    remaining_quantity: sacks(400),
  },
});

function serveBarterContract(contract = barterContract) {
  serveContract(() => contract);
  serveFixations(() => []);
  serveContractLinks(() => []);
  serveSales(() => []);
}

describe("ContractPage, troca por insumos", () => {
  it("shows what was offset and what is left", async () => {
    serveBarterContract();
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    const heading = await screen.findByRole("heading", { level: 2, name: "Troca por insumos" });
    const section = heading.closest("section");
    if (!section) throw new Error("No section");
    expect(await seriousAxeViolations()).toEqual([]);
    const text = plain(section);
    expect(text).toContain("Faltam 400,00 sc");
    expect(text).toContain("1.000,00 sc (R$ 120.000,00)");
    expect(text).toContain("500,00 sc");
    expect(text).toContain("600,00 de 1.000,00 sc (R$ 72.000,00)");
    expect(text).toContain("Falta compensar");
    expect(text).toContain("Sem nota");
    expect(within(section).getByText("Quitada")).toBeInTheDocument();
    expect(within(section).getByRole("link", { name: "10/09/2025" })).toHaveAttribute(
      "href",
      `/financeiro/compras-de-insumos/${INPUT_PURCHASE_ID}`,
    );
    expect(
      screen.getByText(
        "As primeiras 1.000,00 sc pagam a troca, sem movimentar conta. As outras 500,00 sc: cada venda é cobrada no dia dela.",
      ),
    ).toBeInTheDocument();
  });

  it.each([
    ["in the table", 1280],
    ["on a phone", 360],
  ])("tells a bill nobody owes any more apart from a settled one, %s", async (_, width) => {
    setViewportWidth(width);
    const { barter } = barterContract;
    if (!barter) throw new Error("No barter");
    const [first, settled] = barter.input_purchases;
    if (!first || !settled) throw new Error("No purchases");
    const undone = { ...first, payable_open_amount: 0, no_longer_owed_amount: 4_800_000 };
    serveBarterContract({ ...barterContract, barter: { ...barter, input_purchases: [undone, settled] } });
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    expect(await screen.findByText("Nada em aberto")).toBeInTheDocument();
    expect(
      screen.getByText("R$ 48.000,00 não são mais devidos. Estorne as baixas para fechar a conta."),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Quitada")).toHaveLength(1);
  });

  it("shows a dash for the part in money of a contract without a quantity", async () => {
    serveBarterContract({ ...barterContract, ...WITHOUT_QUANTITY });
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    const heading = await screen.findByRole("heading", { level: 2, name: "Troca por insumos" });
    const section = heading.closest("section");
    if (!section) throw new Error("No section");
    expect(plain(section)).toContain("Em dinheiro—");
    expect(screen.getByText("Cada venda é cobrada no dia dela.")).toBeInTheDocument();
    expect(screen.queryByText(/pagam a troca/)).not.toBeInTheDocument();
  });

  it("says the troca is paid and hides what is left", async () => {
    serveBarterContract(
      aSaleContract({
        ...barterContract,
        barter: barterContract.barter && {
          ...barterContract.barter,
          offset_value: 12_000_000,
          remaining_value: 0,
          remaining_quantity: 0,
        },
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    expect(await screen.findByText("Troca quitada")).toBeInTheDocument();
    expect(screen.queryByText("Falta compensar")).not.toBeInTheDocument();
  });
});

const offset = aSettlement({
  id: SETTLEMENT_ID,
  kind: "offset",
  account_id: null,
  account_name: null,
  amount: 7_200_000,
  net: 7_200_000,
  settled_on: "2026-03-12",
  offset: { id: "off-1", contract_id: CONTRACT_ID, sale_id: SALE_ID },
});

describe("TitlePage, Compensado na troca", () => {
  it("shows an offset baixa and reverses both sides", async () => {
    const success = vi.spyOn(notify, "success");
    serveTitle(() => aTitle({ id: TITLE_ID, has_settlements: true, settlements: [offset] }));
    const removed: string[] = [];
    server.use(
      http.delete("/settlements/{id}", ({ params, response }) => {
        removed.push(String(params.id));
        return response(200).json({ data: offset });
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    expect((await screen.findAllByText("Compensado na troca"))[0]).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    expect(screen.getAllByRole("link", { name: "Ver contrato" })[0]).toHaveAttribute(
      "href",
      `/comercial/contratos/${CONTRACT_ID}`,
    );
    expect(screen.getAllByRole("link", { name: "Ver venda" })[0]).toHaveAttribute("href", `/comercial/vendas/${SALE_ID}`);
    expect(screen.getAllByText("não movimenta conta")[0]).toBeInTheDocument();
    expect(
      screen.getByText(
        "Compensado na troca: a conta a receber da venda e a conta a pagar dos insumos se quitam uma com a outra, sem movimentar conta.",
      ),
    ).toBeInTheDocument();

    await userEvent.click(screen.getAllByRole("button", { name: "Estornar a compensação de 12/03/2026" })[0] as HTMLElement);
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a compensação de 12/03/2026?" });
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    expect(plain(dialog)).toContain(
      "A compensação é desfeita dos dois lados: a conta a receber da venda e a conta a pagar dos insumos voltam a ficar em aberto em R$ 72.000,00. Nenhuma conta bancária muda. A compensação continua no registro de alterações.",
    );
    await giveReason();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar compensação" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Compensação estornada."));
    expect(removed).toEqual([SETTLEMENT_ID]);
  });

  it("says when the offset is gone", async () => {
    const info = vi.spyOn(notify, "info");
    serveTitle(() => aTitle({ id: TITLE_ID, has_settlements: true, settlements: [offset] }));
    server.use(
      http.delete("/settlements/{id}", ({ response }) => response(404).json(errorBody("not_found", "Não encontrado."))),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(
      (await screen.findAllByRole("button", { name: "Estornar a compensação de 12/03/2026" }))[0] as HTMLElement,
    );
    const dialog = await screen.findByRole("alertdialog");
    await giveReason();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar compensação" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith("Essa compensação não existe mais."));
  });
});

describe("InputPurchasePage, troca", () => {
  it("names the contract that pays the purchase in sacas", async () => {
    server.use(
      http.get("/invoices", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } })),
      http.get("/movements", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } })),
    );
    serveInputPurchase(() => anInputPurchase({ barter_contract_id: SALE_CONTRACT_ID }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByText("Paga em sacas pelo contrato")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver contrato" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SALE_CONTRACT_ID}`,
    );
  });
});
