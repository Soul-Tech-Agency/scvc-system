import { act, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { aHarvest, aPartner, aProduct, aStockBalance } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import {
  ALREADY_SAVED,
  REMOVED,
  choose,
  describeConfirmedRetries,
  describeRegisterRetries,
  finished,
  formAlert,
  lose,
  open,
  press,
  serveRegister,
  type,
  type RegisterCase,
} from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import type { Contract } from "../api/contracts";
import {
  contractKeys,
  employeePaymentKeys,
  financeAccountKeys,
  fixationKeys,
  freightKeys,
  inputPurchaseKeys,
  purchaseKeys,
  titleKeys,
} from "../api/keys";
import { EMPLOYEE_ID, EMPLOYEE_PAYMENT_ID, anEmployeePayment, serveEmployeePayments, serveEmploymentKind } from "../test/employee-payments";
import {
  CARRIER_ID,
  DIESEL_ID,
  HARVEST_ID,
  INPUT_PURCHASE_ID,
  PARTNER_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  SALE_CONTRACT_ID,
  SOY_ID,
  aBoardPrice,
  aCategory,
  aFixation,
  aFreight,
  aPurchase,
  aSaleContract,
  aTicket,
  anAccount,
  anInputPurchase,
  sacks,
} from "../test/factories";
import {
  serveAccounts,
  serveBoardPrices,
  serveCategories,
  serveContracts,
  serveHarvests,
  servePartners,
  serveProducts,
  serveTickets,
} from "../test/helpers";
import { EmployeePaymentFormPage } from "./employee-payment-form";
import { FixationDialog } from "./fixation-dialog";
import { FreightCreatePage } from "./freight-form";
import { InputPurchaseFormPage } from "./input-purchase-form";
import { PurchaseFormPage } from "./purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const OTHER_HARVEST = "01960000-0000-7000-8000-0000000000f9";

function FixationPage({ contract = aSaleContract() }: { contract?: Contract }) {
  const [open, setOpen] = useState(true);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Abrir
      </button>
      <FixationDialog open={open} onOpenChange={setOpen} contract={contract} />
    </>
  );
}

let stock = [{ harvest: HARVEST_ID, name: "Soja 2025/26", quantity: sacks(600) }];

const purchase: RegisterCase = {
  path: "/purchases",
  data: { negative_balances: [], data: aPurchase({ stock_movement_id: null }) },
  page: <PurchaseFormPage />,
  submit: "Registrar compra",
  done: "Compra registrada.",
  link: { name: "Ver compras de grão (abre em outra aba)", href: "/comercial/compras" },
  withoutList: ["purchase:create", "partner:read", "product:read", "harvest:read", "board_price:read", "stock_balance:read"],
  detail: `/comercial/compras/${PURCHASE_ID}`,
  cached: purchaseKeys.detail(PURCHASE_ID),
  list: "/comercial/compras",
  another: "Registrar e adicionar outra",
  confirmation: { flag: "confirm_negative_balance", code: "negative_balance_unconfirmed", button: "Lançar assim" },
  refreshed: [purchaseKeys.all, titleKeys.all, contractKeys.all, stockBalanceKeys.all],
  serve: () => {
    servePartners([aPartner({ id: PRODUCER_ID, name: "João da Silva", types: ["producer"] })]);
    serveProducts([aProduct({ id: SOY_ID })]);
    serveHarvests([aHarvest({ id: HARVEST_ID }), aHarvest({ id: OTHER_HARVEST, name: "Soja 2024/25" })]);
    serveBoardPrices(() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z`, price_per_sack: 12_000 })]);
    serveContracts(() => []);
    server.use(
      http.get("/stock-balances", ({ response }) =>
        response(200).json({
          data: stock.map((each) =>
            aStockBalance({ owner_id: PRODUCER_ID, harvest_id: each.harvest, harvest_name: each.name, quantity: each.quantity }),
          ),
          meta: { page: 1, per_page: 100, total: stock.length },
        }),
      ),
    );
  },
  fill: async () => {
    await choose("Produtor", "João da Silva");
    if (!screen.getByRole("combobox", { name: "Produto" }).textContent?.includes("Soja")) await choose("Produto", "Soja");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await type("Quantidade", "200");
    await screen.findByText(/^Lousa usada: R\$/);
  },
  edit: () => type("Quantidade", "201"),
};

const inputPurchase: RegisterCase = {
  path: "/input-purchases",
  data: { data: anInputPurchase() },
  page: <InputPurchaseFormPage />,
  submit: "Registrar compra de insumos",
  done: "Compra de insumos registrada.",
  link: { name: "Ver compras de insumos (abre em outra aba)", href: "/financeiro/compras-de-insumos" },
  withoutList: ["input_purchase:create", "partner:read", "product:read", "category:read", "account:read"],
  detail: `/financeiro/compras-de-insumos/${INPUT_PURCHASE_ID}`,
  cached: inputPurchaseKeys.detail(INPUT_PURCHASE_ID),
  list: "/financeiro/compras-de-insumos",
  another: "Registrar e adicionar outra",
  refreshed: [inputPurchaseKeys.lists(), titleKeys.all, financeAccountKeys.all],
  serve: () => {
    servePartners([aPartner({ id: PARTNER_ID, name: "Posto Boa Estrada", types: ["customer"] })]);
    serveProducts([aProduct({ id: DIESEL_ID, name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" })]);
    serveCategories([aCategory({ name: "Combustível" })]);
    serveAccounts([anAccount()]);
  },
  fill: async () => {
    await choose("Fornecedor", "Posto Boa Estrada");
    await choose("Categoria", "Combustível");
    await choose("Produto do item 1", "Diesel S10");
    await type("Quantidade do item 1", "2000");
    await type("Custo total do item 1", "1200000");
  },
  edit: () => type("Quantidade do item 1", "2001"),
};

const freight: RegisterCase = {
  path: "/freights",
  data: { data: aFreight() },
  page: <FreightCreatePage />,
  submit: "Registrar frete",
  done: "Frete registrado.",
  link: { name: "Ver fretes (abre em outra aba)", href: "/financeiro/fretes" },
  withoutList: ["freight:create", "partner:read", "ticket:read"],
  detail: "/financeiro/fretes",
  list: "/financeiro/fretes",
  another: null,
  refreshed: [freightKeys.lists(), titleKeys.all],
  serve: () => {
    servePartners([aPartner({ id: CARRIER_ID, name: "Transp. Alfa", types: ["carrier"] })]);
    serveTickets([aTicket()]);
  },
  fill: async () => {
    await choose("Transportadora", "Transp\\. Alfa");
    await userEvent.click(screen.getByRole("radio", { name: /^FOB/ }));
    await userEvent.click(screen.getByRole("radio", { name: "O outro lado paga" }));
    await type("Valor informado pela transportadora (opcional)", "320000");
  },
  edit: () => type("Valor informado pela transportadora (opcional)", "330000"),
};

const employeePayment: RegisterCase = {
  path: "/employee-payments",
  data: { data: anEmployeePayment(), salary_duplicate: null },
  page: <EmployeePaymentFormPage />,
  submit: "Registrar pagamento",
  done: "Pagamento registrado.",
  link: { name: "Ver pagamentos a funcionários (abre em outra aba)", href: "/financeiro/pagamentos-a-funcionarios" },
  withoutList: ["employee_payment:create", "partner:read", "category:read", "account:read", "employee:read"],
  detail: `/financeiro/pagamentos-a-funcionarios/${EMPLOYEE_PAYMENT_ID}`,
  repeated: "/financeiro/pagamentos-a-funcionarios",
  cached: employeePaymentKeys.detail(EMPLOYEE_PAYMENT_ID),
  list: "/financeiro/pagamentos-a-funcionarios",
  another: "Registrar e adicionar outro",
  steps: true,
  refreshed: [employeePaymentKeys.all, titleKeys.all, financeAccountKeys.all],
  serve: () => {
    servePartners([aPartner({ id: EMPLOYEE_ID, name: "José da Silva", types: ["employee"] })]);
    serveCategories([aCategory({ name: "Salários" })]);
    serveAccounts([anAccount()]);
    serveEmployeePayments(() => []);
    serveEmploymentKind(() => "registered");
  },
  fill: async () => {
    await choose("Funcionário", "José da Silva");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Tipo" })).toHaveTextContent("Salário"));
    await type("Valor", "250000");
    await press("Continuar");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Salários"));
  },
  edit: () => userEvent.type(screen.getByRole("textbox", { name: "Observações (opcional)" }), "Vale"),
};

const fixation: RegisterCase = {
  path: "/fixations",
  data: { data: aFixation() },
  page: <FixationPage />,
  submit: "Registrar fixação",
  done: "Fixação registrada.",
  link: { name: "Ver o contrato (abre em outra aba)", href: `/comercial/contratos/${SALE_CONTRACT_ID}` },
  detail: null,
  list: null,
  another: null,
  refreshed: [fixationKeys.all, contractKeys.all, titleKeys.all],
  serve: () => undefined,
  fill: async () => {
    await screen.findByRole("dialog", { name: "Registrar fixação" });
    await type("Quantidade fixada", "1000");
    await type("Preço por saca (do comprador)", "13000");
  },
  edit: () => type("Quantidade fixada", "999"),
};

const CASES = [purchase, inputPurchase, freight, employeePayment, fixation];
beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
  stock = [{ harvest: HARVEST_ID, name: "Soja 2025/26", quantity: sacks(600) }];
});

afterEach(() => vi.restoreAllMocks());

describeRegisterRetries(CASES);
describeConfirmedRetries(purchase);

describe.each([purchase, inputPurchase, freight, employeePayment].map((form) => [form.path, form] as const))(
  "%s for who can't read the list",
  (_path, form) => {
    it.each([
      ["after a success", false],
      ["after a success when another tab changed the company", true],
    ])("goes to the start page %s", async (_, changed) => {
      form.serve();
      const world = serveRegister(form.path, form.data);
      const success = vi.spyOn(notify, "success");
      open(form.page, restrictedTo(...(form.withoutList ?? [])));
      await form.fill();
      if (changed) act(() => setActiveCompanyId("c2"));
      await press(form.submit);
      await waitFor(() => expect(router.push).toHaveBeenCalledWith("/"));
      expect(router.push).toHaveBeenCalledTimes(1);
      expect(success).toHaveBeenCalledWith(form.done);
      expect(world.saved.size).toBe(1);
    });
  },
);

describe("values read again after a lost answer", () => {
  it("keeps the suggested harvest of the purchase when the balances change", async () => {
    stock = [
      { harvest: HARVEST_ID, name: "Soja 2025/26", quantity: sacks(600) },
      { harvest: OTHER_HARVEST, name: "Soja 2024/25", quantity: sacks(500) },
    ];
    purchase.serve();
    const world = serveRegister(purchase.path, purchase.data);
    open(purchase.page);
    await purchase.fill();
    stock = [
      { harvest: HARVEST_ID, name: "Soja 2025/26", quantity: sacks(400) },
      { harvest: OTHER_HARVEST, name: "Soja 2024/25", quantity: sacks(500) },
    ];
    await lose(world, purchase.submit);
    await screen.findByText(/^Disponível: 400/);
    await press(purchase.submit);
    await finished(purchase);
    expect(world.sent[1]).toEqual(world.sent[0]);
  });

  it("sends the same fixation again when nothing is left to fix, and then follows the contract", async () => {
    const world = serveRegister(fixation.path, fixation.data);
    const contract = aSaleContract({ quantity: sacks(1_000), fixed: 0 });
    const full = { ...contract, fixed: sacks(1_000) };
    const page = (value: Contract) => (
      <NuqsTestingAdapter>
        <FixationPage contract={value} />
      </NuqsTestingAdapter>
    );
    const { rerender } = open(<FixationPage contract={contract} />);
    await fixation.fill();
    await lose(world, fixation.submit);
    rerender(page(full));
    world.removed = true;
    await press(fixation.submit);
    await waitFor(() => expect(formAlert()).toHaveTextContent(REMOVED));
    expect(world.sent[1]).toEqual(world.sent[0]);

    await press("Registrar outro");
    expect(await screen.findByText(/^Passa do que falta fixar/)).toBeInTheDocument();
    expect(world.sent).toHaveLength(2);
  });

  it("has a key per contract", async () => {
    const world = serveRegister(fixation.path, fixation.data);
    const first = open(fixation.page);
    await fixation.fill();
    await lose(world, fixation.submit);
    first.unmount();
    open(<FixationPage contract={aSaleContract({ id: "other-contract" })} />);
    await fixation.fill();
    await press(fixation.submit);
    await finished(fixation);
    expect(world.sent[1].key).not.toBe(world.sent[0].key);
  });
});

describe("a payment to an employee sent again", () => {
  const duplicate = { outcome: "warning", reference_month: "2026-11" };

  const warning =
    "Pagamento registrado. Já existe um salário lançado para 11/2026. Ele já tem baixa e não foi cancelado. Confira se o pagamento não ficou repetido.";

  it.each([
    ["says nothing about the automatic salary", null, []],
    ["shows the warning of an automatic salary that still stands", duplicate, [[warning, { duration: 10_000 }]]],
  ])("goes to the list and %s", async (_, answered, warnings) => {
    employeePayment.serve();
    const world = serveRegister(employeePayment.path, employeePayment.data);
    world.replay = { salary_duplicate: answered };
    const info = vi.spyOn(notify, "info");
    const success = vi.spyOn(notify, "success");
    open(employeePayment.page);
    await employeePayment.fill();
    await lose(world, employeePayment.submit);
    await press(employeePayment.submit);
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/pagamentos-a-funcionarios"));
    expect(router.push).toHaveBeenCalledTimes(1);
    expect(info.mock.calls).toEqual([[ALREADY_SAVED], ...warnings]);
    expect(success).not.toHaveBeenCalled();
  });

  it.each([
    ["nothing", null, `${ALREADY_SAVED} Formulário limpo.`],
    ["the warning", duplicate, `${ALREADY_SAVED} ${warning} Formulário limpo.`],
  ])("clears the form for another and announces %s of the automatic salary", async (_, answered, announced) => {
    employeePayment.serve();
    const world = serveRegister(employeePayment.path, employeePayment.data);
    world.replay = { salary_duplicate: answered };
    open(employeePayment.page);
    await employeePayment.fill();
    await lose(world, "Registrar e adicionar outro");
    await press("Registrar e adicionar outro");
    expect(await screen.findByText((text) => text.startsWith(announced))).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows nothing of the payment to who can't read payroll", async () => {
    employeePayment.serve();
    const world = serveRegister(employeePayment.path, employeePayment.data);
    world.resent = true;
    world.replay = { salary_duplicate: duplicate };
    const info = vi.spyOn(notify, "info");
    open(
      employeePayment.page,
      restrictedTo("employee_payment:create", "partner:read", "category:read", "employee:read"),
    );
    await employeePayment.fill();
    await press(employeePayment.submit);
    await waitFor(() => expect(formAlert()).toHaveTextContent(ALREADY_SAVED));
    expect(formAlert().textContent).toBe(ALREADY_SAVED);
    expect(info).not.toHaveBeenCalled();
  });
});
