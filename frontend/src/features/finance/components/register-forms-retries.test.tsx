import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { useState, type ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider, type ActiveCompany } from "@/lib/account/active-company-context";
import { accountKeys } from "@/lib/account/keys";
import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { aCompany, aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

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

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "A tentativa anterior já foi salva. Confira na lista antes de registrar outro.";
const REMOVED = "Este registro já tinha sido salvo e depois foi removido.";
const NEGATIVE = "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";
const OTHER_HARVEST = "01960000-0000-7000-8000-0000000000f9";

type Body = Record<string, unknown>;
type Sent = { key: string | null; company: string | null; body: Body };
type RegisterPath = "/purchases" | "/employee-payments" | "/input-purchases" | "/freights" | "/fixations";

function serveRegister(path: RegisterPath, data: Body) {
  const world = {
    sent: [] as Sent[],
    saved: new Map<string, string>(),
    answers: true,
    resent: false,
    removed: false,
    needsConfirmation: false,
    replay: {} as Body,
    wait: Promise.resolve(),
  };
  server.use(
    http.post(path, async ({ request, response }) => {
      const key = String(request.headers.get("Idempotency-Key"));
      const body = (await request.json()) as Body;
      const text = JSON.stringify(body);
      world.sent.push({ key, company: request.headers.get("X-Company-Id"), body });
      await world.wait;
      if (world.resent) world.saved.set(key, text);
      const earlier = world.saved.get(key);
      const reply = (status: number, json: unknown) =>
        response.untyped(world.answers ? Response.json(json, { status }) : HttpResponse.error());
      if (earlier !== undefined) {
        if (world.removed) return reply(422, errorBody("idempotency_record_removed", REMOVED));
        if (earlier !== text) return reply(422, errorBody("idempotency_key_reused", REUSED));
        return reply(200, { ...data, ...world.replay });
      }
      if (world.needsConfirmation && body.confirm_negative_balance !== true) {
        return response.untyped(Response.json(errorBody("negative_balance_unconfirmed", NEGATIVE), { status: 422 }));
      }
      world.saved.set(key, text);
      return reply(201, data);
    }),
  );
  return world;
}

function formAlert(): HTMLElement {
  const alert = screen.getAllByRole("alert").find((each) => each.hasAttribute("data-form-alert"));
  if (!alert) throw new Error("No alert of the form");
  return alert;
}

type World = ReturnType<typeof serveRegister>;

async function choose(field: string, option: string) {
  await userEvent.click(await screen.findByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

const type = async (field: string, text: string) => {
  const box = screen.getByRole("textbox", { name: field });
  await userEvent.clear(box);
  await userEvent.type(box, text);
};

const press = async (name: string) => userEvent.click((await screen.findAllByRole("button", { name }))[0]);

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

type Case = {
  path: RegisterPath;
  data: Body;
  page: ReactElement;
  submit: string;
  done: string;
  link: { name: string; href: string };
  detail: string | null;
  repeated?: string;
  cached?: readonly unknown[];
  list: string | null;
  another: string | null;
  refreshed: readonly (readonly unknown[])[];
  serve: () => void;
  fill: () => Promise<void>;
  edit: () => Promise<void>;
};

let stock = [{ harvest: HARVEST_ID, name: "Soja 2025/26", quantity: sacks(600) }];

const purchase: Case = {
  path: "/purchases",
  data: { negative_balances: [], data: aPurchase({ stock_movement_id: null }) },
  page: <PurchaseFormPage />,
  submit: "Registrar compra",
  done: "Compra registrada.",
  link: { name: "Ver compras de grão (abre em outra aba)", href: "/comercial/compras" },
  detail: `/comercial/compras/${PURCHASE_ID}`,
  cached: purchaseKeys.detail(PURCHASE_ID),
  list: "/comercial/compras",
  another: "Registrar e adicionar outra",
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

const inputPurchase: Case = {
  path: "/input-purchases",
  data: { data: anInputPurchase() },
  page: <InputPurchaseFormPage />,
  submit: "Registrar compra de insumos",
  done: "Compra de insumos registrada.",
  link: { name: "Ver compras de insumos (abre em outra aba)", href: "/financeiro/compras-de-insumos" },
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

const freight: Case = {
  path: "/freights",
  data: { data: aFreight() },
  page: <FreightCreatePage />,
  submit: "Registrar frete",
  done: "Frete registrado.",
  link: { name: "Ver fretes (abre em outra aba)", href: "/financeiro/fretes" },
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

const employeePayment: Case = {
  path: "/employee-payments",
  data: { data: anEmployeePayment(), salary_duplicate: null },
  page: <EmployeePaymentFormPage />,
  submit: "Registrar pagamento",
  done: "Pagamento registrado.",
  link: { name: "Ver pagamentos a funcionários (abre em outra aba)", href: "/financeiro/pagamentos-a-funcionarios" },
  detail: `/financeiro/pagamentos-a-funcionarios/${EMPLOYEE_PAYMENT_ID}`,
  repeated: "/financeiro/pagamentos-a-funcionarios",
  cached: employeePaymentKeys.detail(EMPLOYEE_PAYMENT_ID),
  list: "/financeiro/pagamentos-a-funcionarios",
  another: "Registrar e adicionar outro",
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

const fixation: Case = {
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
const each = CASES.map((form) => [form.path, form] as const);
const withAnother = CASES.filter((form) => form.another).map((form) => [form.path, form] as const);
const withPage = CASES.filter((form) => form.list).map((form) => [form.path, form] as const);

function open(ui: ReactElement, membership?: ActiveCompany["membership"]) {
  return renderInCompany(<NuqsTestingAdapter hasMemory>{ui}</NuqsTestingAdapter>, {
    company: aCompany({ id: "c1", kind: "grain_merchant" }),
    userId: "u1",
    ...(membership ? { membership } : {}),
  });
}

async function lose(world: World, submit: string) {
  world.answers = false;
  await press(submit);
  await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
  world.answers = true;
}

async function finished(form: Case, path = form.detail) {
  if (path) await waitFor(() => expect(router.push).toHaveBeenCalledWith(path));
  else await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
}

function hold(world: World) {
  let release: () => void = () => undefined;
  world.wait = new Promise<void>((resolve) => (release = resolve));
  return () => release();
}

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
  stock = [{ harvest: HARVEST_ID, name: "Soja 2025/26", quantity: sacks(600) }];
});

afterEach(() => vi.restoreAllMocks());

describe.each(each)("sending %s again", (_path, form) => {
  function start() {
    form.serve();
    return serveRegister(form.path, form.data);
  }

  it("says the answer was lost, reads the lists again, and the same form saves one record", async () => {
    const world = start();
    const info = vi.spyOn(notify, "info");
    const { queryClient } = open(form.page);
    await form.fill();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    await lose(world, form.submit);

    await waitFor(() => expect(formAlert()).toHaveFocus());
    for (const queryKey of form.refreshed) expect(invalidate).toHaveBeenCalledWith({ queryKey });
    expect(screen.queryByRole("button", { name: "Registrar como novo" })).not.toBeInTheDocument();
    expect(world.sent[0].company).toBe("c1");

    await press(form.submit);
    await finished(form, form.repeated ?? form.detail);
    if (form.cached) expect(queryClient.getQueryData(form.cached)).toBeUndefined();
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(world.sent[1]).toEqual(world.sent[0]);
    expect(world.saved.size).toBe(1);
    expect(Object.keys(window.sessionStorage).filter((name) => name.startsWith("chave_envio:"))).toEqual([]);
  });

  it("asks in a form opened again, and registers another only when asked", async () => {
    const world = start();
    const success = vi.spyOn(notify, "success");
    const first = open(form.page);
    await form.fill();
    await lose(world, form.submit);
    first.unmount();

    const { queryClient } = open(form.page);
    await form.fill();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    await press(form.submit);
    await waitFor(() => expect(formAlert()).toHaveTextContent(ALREADY_SAVED));
    await waitFor(() => expect(formAlert()).toHaveFocus());
    for (const queryKey of form.refreshed) expect(invalidate).toHaveBeenCalledWith({ queryKey });
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("link", { name: form.link.name })).toHaveAttribute("href", form.link.href);
    await press(form.submit);
    await waitFor(() => expect(world.sent).toHaveLength(3));
    await waitFor(() => expect(formAlert()).toHaveTextContent(ALREADY_SAVED));
    expect(world.saved.size).toBe(1);

    await press("Registrar como novo");
    await finished(form);
    expect(success).toHaveBeenCalledWith(form.done);
    expect(world.saved.size).toBe(2);
  });

  it("asks when the earlier try was saved with other data, and doesn't take the new one for it", async () => {
    const world = start();
    open(form.page);
    await form.fill();
    await lose(world, form.submit);
    await form.edit();
    await press(form.submit);
    await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));
    expect(world.sent[1].key).toBe(world.sent[0].key);

    world.resent = true;
    await press("Registrar como novo");
    await waitFor(() => expect(formAlert()).toHaveTextContent(ALREADY_SAVED));
    expect(world.sent[2].key).not.toBe(world.sent[0].key);
    expect(router.push).not.toHaveBeenCalled();
  });

  it("tells when the earlier record was removed", async () => {
    const world = start();
    open(form.page);
    await form.fill();
    await lose(world, form.submit);
    world.removed = true;
    await press(form.submit);
    await waitFor(() => expect(formAlert()).toHaveTextContent(REMOVED));
    expect(screen.getByRole("button", { name: "Registrar como novo" })).toBeInTheDocument();
  });

  it("tells the outcome in a toast when the form was left", async () => {
    const world = start();
    const error = vi.spyOn(notify, "error");
    const success = vi.spyOn(notify, "success");
    let release = hold(world);
    world.answers = false;
    const first = open(form.page);
    await form.fill();
    await press(form.submit);
    await waitFor(() => expect(world.sent).toHaveLength(1));
    first.unmount();
    release();
    await waitFor(() => expect(error).toHaveBeenCalledWith(LOST));
    expect(error).toHaveBeenCalledTimes(1);

    window.sessionStorage.clear();
    world.answers = true;
    release = hold(world);
    const second = open(form.page);
    await form.fill();
    await press(form.submit);
    await waitFor(() => expect(world.sent).toHaveLength(2));
    second.unmount();
    release();
    await waitFor(() => expect(success).toHaveBeenCalledWith(form.done));
    expect(router.push).not.toHaveBeenCalled();
  });
});

describe.each(withAnother)("sending %s again and starting another", (_path, form) => {
  it("clears the form after the repeated one, and the next is a new record", async () => {
    form.serve();
    const world = serveRegister(form.path, form.data);
    open(form.page);
    await form.fill();
    await lose(world, form.another ?? "");
    await press(form.another ?? "");
    expect((await screen.findAllByText(new RegExp(`^${ALREADY_SAVED} Formulário limpo\\.`))).length).toBeGreaterThan(0);
    expect(world.saved.size).toBe(1);

    world.resent = true;
    await form.fill();
    await press(form.submit);
    await waitFor(() => expect(formAlert()).toHaveTextContent(ALREADY_SAVED));
    expect(world.sent[2].key).not.toBe(world.sent[0].key);
    expect(router.push).not.toHaveBeenCalled();
  });

  it("keeps the choice of another in Registrar como novo", async () => {
    form.serve();
    const world = serveRegister(form.path, form.data);
    open(form.page);
    await form.fill();
    await lose(world, form.submit);
    await form.edit();
    await press(form.another ?? "");
    await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));
    await press("Registrar como novo");
    expect((await screen.findAllByText(new RegExp(`^${form.done} Formulário limpo\\.`))).length).toBeGreaterThan(0);
    expect(router.push).not.toHaveBeenCalled();
    expect(world.saved.size).toBe(2);

    await form.fill();
    await press(form.submit);
    await finished(form);
    expect(world.saved.size).toBe(3);
  });
});

describe.each(withPage)("%s and another company", (_path, form) => {
  function inCompany(id: string) {
    return (
      <NuqsTestingAdapter>
        <ActiveCompanyProvider
          value={{
            company: aCompany({ id, kind: "grain_merchant" }),
            membership: { member_id: "m1", role: "owner", permissions: [] },
            userId: "u1",
          }}
        >
          {form.page}
        </ActiveCompanyProvider>
      </NuqsTestingAdapter>
    );
  }

  it("goes to the list when another tab changed the company", async () => {
    form.serve();
    const world = serveRegister(form.path, form.data);
    const release = hold(world);
    open(form.page);
    await form.fill();
    await press(form.submit);
    await waitFor(() => expect(world.sent).toHaveLength(1));
    act(() => setActiveCompanyId("c2"));
    release();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(form.list));
    expect(router.push).toHaveBeenCalledTimes(1);
    expect(world.sent[0].company).toBe("c1");
  });

  it("starts clean in the other company, with its own key", async () => {
    form.serve();
    const world = serveRegister(form.path, form.data);
    const { rerender } = open(inCompany("c1"));
    await form.fill();
    await lose(world, form.submit);
    act(() => setActiveCompanyId("c2"));
    rerender(<NuqsTestingAdapter hasMemory>{inCompany("c2")}</NuqsTestingAdapter>);
    await waitFor(() => expect(document.querySelector("[data-form-alert]")).not.toBeInTheDocument());
    await form.fill();
    await press(form.submit);
    await waitFor(() => expect(world.sent).toHaveLength(2));
    expect(world.sent[1].company).toBe("c2");
    expect(world.sent[1].key).not.toBe(world.sent[0].key);
  });
});

describe("a purchase that leaves the balance negative", () => {
  async function confirm() {
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar assim" }));
  }

  it("sends the confirmed purchase again, without asking twice, and asks for the next one", async () => {
    purchase.serve();
    const world = serveRegister(purchase.path, purchase.data);
    world.needsConfirmation = true;
    world.answers = false;
    open(purchase.page);
    await purchase.fill();
    await press(purchase.submit);
    await confirm();
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    await waitFor(() => expect(formAlert()).toHaveFocus());
    world.answers = true;

    await press(purchase.another ?? "");
    await waitFor(() => expect(world.sent).toHaveLength(3));
    expect(world.sent[2]).toEqual(world.sent[1]);
    expect((await screen.findAllByText(`${ALREADY_SAVED} Formulário limpo.`)).length).toBeGreaterThan(0);
    expect(world.saved.size).toBe(1);

    await purchase.fill();
    await press(purchase.submit);
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
    expect(world.sent[3].body).not.toHaveProperty("confirm_negative_balance");
  });

  async function loseConfirmed() {
    purchase.serve();
    const world = serveRegister(purchase.path, purchase.data);
    world.needsConfirmation = true;
    world.answers = false;
    const view = open(purchase.page);
    await purchase.fill();
    await press(purchase.submit);
    await confirm();
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    world.answers = true;
    return { world, view };
  }

  it("doesn't take the confirmation for a purchase that was changed", async () => {
    const { world } = await loseConfirmed();
    await purchase.edit();
    await press(purchase.submit);
    await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));
    expect(world.sent[2].body).not.toHaveProperty("confirm_negative_balance");
    expect(world.sent[2].key).toBe(world.sent[1].key);
    expect(world.saved.size).toBe(1);
  });

  it("finds the saved purchase in a form opened again, and asks before another", async () => {
    const { world, view } = await loseConfirmed();
    view.unmount();
    open(purchase.page);
    await purchase.fill();
    await press(purchase.submit);
    await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(world.sent[2].key).toBe(world.sent[1].key);
    expect(world.saved.size).toBe(1);

    await press("Registrar como novo");
    await confirm();
    await finished(purchase);
    expect(world.saved.size).toBe(2);
  });

  it("asks again in a form opened again when the confirmed purchase was not saved", async () => {
    const { world, view } = await loseConfirmed();
    world.saved.clear();
    view.unmount();
    open(purchase.page);
    await purchase.fill();
    await press(purchase.submit);
    await confirm();
    await finished(purchase);
    expect(world.sent[3].key).toBe(world.sent[1].key);
    expect(world.saved.size).toBe(1);
  });

  it("asks again when Registrar como novo sends it", async () => {
    purchase.serve();
    const world = serveRegister(purchase.path, purchase.data);
    world.needsConfirmation = true;
    world.answers = false;
    open(purchase.page);
    await purchase.fill();
    await press(purchase.submit);
    await confirm();
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    world.answers = true;
    world.removed = true;
    await press(purchase.submit);
    await waitFor(() => expect(formAlert()).toHaveTextContent(REMOVED));
    await press("Registrar como novo");
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
    expect(world.saved.size).toBe(1);
  });
});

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

    await press("Registrar como novo");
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

  it("keeps the draft when the form is left and the answer is lost", async () => {
    employeePayment.serve();
    const world = serveRegister(employeePayment.path, employeePayment.data);
    const error = vi.spyOn(notify, "error");
    const release = hold(world);
    const view = open(<button type="button">Início</button>);
    view.queryClient.setQueryData(accountKeys.me(), { id: "u1" });
    view.rerender(<NuqsTestingAdapter hasMemory>{employeePayment.page}</NuqsTestingAdapter>);
    await employeePayment.fill();
    const drafts = () => Object.keys(window.sessionStorage).filter((name) => !name.startsWith("chave_envio:") && name !== "active_company_id");
    await waitFor(() => expect(drafts()).toHaveLength(1));
    world.answers = false;
    await press(employeePayment.submit);
    await waitFor(() => expect(world.sent).toHaveLength(1));
    view.unmount();
    release();
    await waitFor(() => expect(error).toHaveBeenCalledWith(LOST));
    expect(drafts()).toHaveLength(1);
  });
});
