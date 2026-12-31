import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ExpensePreset } from "@/lib/expense-preset";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aPartner, aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import type { InputPurchase } from "../api/input-purchases";
import {
  DIESEL_ID,
  INPUT_PURCHASE_ID,
  PARTNER_ID,
  aCategory,
  anAccount,
  anInputPurchase,
  someSettings,
} from "../test/factories";
import { renderPage, serveAccounts, serveCategories, servePartners, serveProducts } from "../test/helpers";
import { InputPurchaseFormPage } from "./input-purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const ENTERED =
  "Esta compra entrou no estoque agora. Se o insumo ainda não chegou, estorne a compra e registre de novo depois.";
const SUBMIT = "Registrar compra de insumos";
const ANOTHER = "Registrar e adicionar outra";
const PURCHASE_PATH = `/financeiro/compras-de-insumos/${INPUT_PURCHASE_ID}`;

const pedido: ExpensePreset = {
  requestId: "01960000-0000-7000-8000-0000000009a1",
  requestHref: "/compras/pedidos/1",
  version: 2,
  reread: async () => undefined,
  notice: null,
  description: "",
  storeName: null,
  amount: 1_200_000,
  boughtOn: "",
  productId: null,
  quantity: "2000",
  unit: "liter",
  quantityText: "2.000 L",
};

let active: boolean | undefined;
let bodies: Record<string, unknown>[];
let reads: number;

function serveAnswer(purchase: Partial<InputPurchase>) {
  server.use(
    http.post("/input-purchases", async ({ request, response }) => {
      bodies.push((await request.json()) as unknown as Record<string, unknown>);
      return response(201).json({ data: anInputPurchase(purchase) });
    }),
  );
}

beforeEach(() => {
  resetNavigation();
  active = true;
  bodies = [];
  reads = 0;
  servePartners([aPartner({ id: PARTNER_ID, name: "Posto Boa Estrada" })]);
  serveProducts([
    aProduct({ id: DIESEL_ID, name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" }),
  ]);
  serveCategories([aCategory({ name: "Combustível" })]);
  serveAccounts([anAccount()]);
  server.use(
    http.get("/finance/settings", ({ response }) => {
      reads += 1;
      return response.untyped(
        Response.json({ data: { ...someSettings(), ...(active === undefined ? {} : { input_receipts_active: active }) } }),
      );
    }),
  );
  serveAnswer({ awaits_delivery: true });
});

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function fill() {
  await choose("Fornecedor", "Posto Boa Estrada");
  await choose("Categoria", "Combustível");
  await choose("Produto do item 1", "Diesel S10");
  await userEvent.type(screen.getByRole("textbox", { name: "Quantidade do item 1" }), "2000");
  const cost = screen.getByRole("textbox", { name: "Custo total do item 1" });
  await userEvent.clear(cost);
  await userEvent.type(cost, "1200000");
}

const question = () => screen.findByRole("group", { name: "O insumo já chegou?" });
const answer = async (name: string) => userEvent.click(within(await question()).getByRole("radio", { name }));
const press = (name: string) => userEvent.click(screen.getAllByRole("button", { name })[0]);
const expectEmpty = async () => {
  for (const radio of within(await question()).getAllByRole("radio")) expect(radio).not.toBeChecked();
};

describe("O insumo já chegou?", () => {
  it.each([
    ["a new purchase", null],
    ["a purchase from a pedido", pedido],
  ])("comes empty on %s and must be answered", async (_, preset) => {
    renderPage(<InputPurchaseFormPage preset={preset} />);
    await expectEmpty();
    expect(await seriousAxeViolations(await question())).toEqual([]);
    await fill();
    await press(SUBMIT);
    expect(await screen.findByText("Informe se o insumo já chegou.")).toBeInTheDocument();
    expect(within(await question()).getByRole("radio", { name: "Já chegou" })).toHaveFocus();
    expect(bodies).toEqual([]);
  });

  it("sends that it hasn't come, opens the purchase, and says it was registered", async () => {
    const success = vi.spyOn(notify, "success");
    renderPage(<InputPurchaseFormPage />);
    await answer("Ainda não chegou");
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PURCHASE_PATH));
    expect(bodies[0]).toMatchObject({ awaits_delivery: true });
    expect(success).toHaveBeenCalledWith("Compra de insumos registrada.");
    expect(screen.queryByText(ENTERED)).not.toBeInTheDocument();
  });

  it("sends that it came, and an answer that doesn't wait is right", async () => {
    serveAnswer({ awaits_delivery: false });
    renderPage(<InputPurchaseFormPage />);
    await answer("Já chegou");
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(PURCHASE_PATH));
    expect(bodies[0]).toMatchObject({ awaits_delivery: false });
  });

  it("is empty again after registering another", async () => {
    renderPage(<InputPurchaseFormPage />);
    await answer("Ainda não chegou");
    await fill();
    await press(ANOTHER);
    expect(await screen.findByText("Compra de insumos registrada. Formulário limpo.")).toBeInTheDocument();
    await expectEmpty();
  });

  it.each<[string, Partial<InputPurchase>, ExpensePreset | null, string]>([
    ["with false", { awaits_delivery: false }, null, SUBMIT],
    ["without the field", {}, null, SUBMIT],
    ["from a pedido", {}, pedido, SUBMIT],
    ["with another to add", {}, null, ANOTHER],
  ])("warns that the goods entered the stock when the server answers %s", async (_, purchase, preset, button) => {
    const success = vi.spyOn(notify, "success");
    success.mockClear();
    serveAnswer(purchase);
    renderPage(<InputPurchaseFormPage preset={preset} />);
    await answer("Ainda não chegou");
    await fill();
    await press(button);
    const alert = (await screen.findByText(ENTERED)).closest<HTMLElement>("[role=alert]");
    await waitFor(() => expect(alert).toHaveFocus());
    expect(screen.getByRole("link", { name: "Ver compra" })).toHaveAttribute("href", PURCHASE_PATH);
    expect(success).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: "Quantidade do item 1" })).toHaveDisplayValue(/^2\.?000$/);
    for (const each of screen.getAllByRole("button", { name: /^Registrar (compra|e adicionar)/ })) {
      expect(each).toBeDisabled();
    }
    expect(bodies).toHaveLength(1);
  });

  it("says it in a notice to who already left", async () => {
    const info = vi.spyOn(notify, "info");
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/input-purchases", async ({ request, response }) => {
        bodies.push((await request.json()) as unknown as Record<string, unknown>);
        await held;
        return response(201).json({ data: anInputPurchase() });
      }),
    );
    const page = renderPage(<InputPurchaseFormPage />);
    await answer("Ainda não chegou");
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(bodies).toHaveLength(1));
    page.unmount();
    release();
    await waitFor(() => expect(info).toHaveBeenCalledWith(ENTERED, { duration: 10_000 }));
  });

  it("keeps what was typed when the switch was turned off meanwhile, and asks until “Já chegou”", async () => {
    const message = "Ainda não é possível registrar uma compra que não chegou.";
    server.use(
      http.post("/input-purchases", async ({ request, response }) => {
        const body = (await request.json()) as unknown as Record<string, unknown>;
        bodies.push(body);
        return body.awaits_delivery === true
          ? response(422).json(errorBody("input_receipt_unavailable", message))
          : response(201).json({ data: anInputPurchase() });
      }),
    );
    renderPage(<InputPurchaseFormPage />);
    await answer("Ainda não chegou");
    await fill();
    active = false;
    const before = reads;
    await press(SUBMIT);
    expect(await screen.findByText(message)).toBeInTheDocument();
    await waitFor(() => expect(reads).toBeGreaterThan(before));
    expect(screen.getByRole("textbox", { name: "Quantidade do item 1" })).toHaveDisplayValue(/^2\.?000$/);
    expect(within(await question()).getByRole("radio", { name: "Ainda não chegou" })).toBeChecked();
    await answer("Já chegou");
    expect(screen.queryByRole("group", { name: "O insumo já chegou?" })).not.toBeInTheDocument();
    await press(SUBMIT);
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).not.toHaveProperty("awaits_delivery");
  });

  describe("when the settings aren't read", () => {
    const UNREAD = "Não foi possível conferir se a compra pode ser registrada antes de o insumo chegar.";
    const failed = () => Response.json(errorBody("internal", "Erro interno."), { status: 500 });
    const read = () => Response.json({ data: { ...someSettings(), input_receipts_active: true } });

    it("says so, doesn't register, and asks after trying again", async () => {
      let fails = true;
      server.use(
        http.get("/finance/settings", ({ response }) => response.untyped(fails ? failed() : read())),
      );
      renderPage(<InputPurchaseFormPage />);
      expect(await screen.findByText(UNREAD)).toBeInTheDocument();
      await fill();
      for (const each of screen.getAllByRole("button", { name: /^Registrar (compra|e adicionar)/ })) {
        expect(each).toBeDisabled();
      }
      fails = false;
      await press("Tentar de novo");
      await expectEmpty();
      expect(screen.queryByText(UNREAD)).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: SUBMIT })).toBeEnabled();
      expect(bodies).toEqual([]);
    });

    const submitWhileReading = async (settle: () => Response) => {
      let release = () => {};
      const held = new Promise<void>((resolve) => {
        release = resolve;
      });
      server.use(
        http.get("/finance/settings", async ({ response }) => {
          await held;
          return response.untyped(settle());
        }),
      );
      renderPage(<InputPurchaseFormPage />);
      await fill();
      await press(SUBMIT);
      release();
    };

    it("waits for them on a submit, says so when they fail, and registers nothing", async () => {
      await submitWhileReading(failed);
      expect(await screen.findByText(UNREAD)).toBeInTheDocument();
      expect(bodies).toEqual([]);
    });

    it("waits for them on a submit, goes to the question, and registers once it is answered", async () => {
      await submitWhileReading(read);
      expect(await screen.findByText("Informe se o insumo já chegou.")).toBeInTheDocument();
      await waitFor(async () =>
        expect(within(await question()).getByRole("radio", { name: "Já chegou" })).toHaveFocus(),
      );
      const leaving = new Event("beforeunload", { cancelable: true });
      window.dispatchEvent(leaving);
      expect(leaving.defaultPrevented).toBe(true);

      await press(SUBMIT);
      expect(await screen.findByText("Informe se o insumo já chegou.")).toBeInTheDocument();
      expect(bodies).toEqual([]);
      await answer("Ainda não chegou");
      await press(SUBMIT);
      await waitFor(() => expect(bodies).toHaveLength(1));
      expect(bodies[0]).toMatchObject({ awaits_delivery: true });
    });
  });

  it.each([false, undefined])("isn't asked with the switch %s, and the body is today's", async (value) => {
    active = value;
    renderPage(<InputPurchaseFormPage />);
    await waitFor(() => expect(reads).toBeGreaterThan(0));
    await fill();
    expect(screen.queryByText("O insumo já chegou?")).not.toBeInTheDocument();
    await press(SUBMIT);
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(Object.keys(bodies[0]).sort()).toEqual([
      "category_id",
      "installments",
      "items",
      "purchased_on",
      "supplier_id",
    ]);
  });
});
