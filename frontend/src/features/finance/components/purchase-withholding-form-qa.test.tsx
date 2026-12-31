import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { PURCHASE_ID, TITLE_ID, aPurchase, aTitle, anInstallment } from "../test/factories";
import { TAX_REASON, giveTaxReason, renderPage, servePurchase, serveTitle } from "../test/helpers";
import {
  FUNRURAL_ID,
  PIS_ID,
  aProducerTax,
  aPurchaseWithholding,
  producerWithholdings,
  serveProducerWithholdings,
} from "../test/withholdings";
import { PurchaseWithholdingPage } from "./purchase-withholding-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 6_000 });

const NETWORK = "Sem conexão com o servidor. Confira a internet e tente de novo.";

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

const priced = aPurchase({
  producer_name: "Pedro",
  purchased_on: "2026-03-10",
  value: 3_000_000,
  gross_value: 3_000_000,
  withheld_value: 48_900,
  net_value: 2_951_100,
  withholdings: [aPurchaseWithholding()],
  title_id: TITLE_ID,
  title_description: "Compra de Soja em 10/03/2026",
  title_amount: 2_951_100,
  title_status: "open",
  title_overdue: false,
  title_next_due_on: "2026-03-10",
  title_installments_count: 1,
  title_has_settlements: false,
});

const taxes = producerWithholdings([
  aProducerTax(),
  aProducerTax({ tax_id: PIS_ID, name: "PIS", rate: "0.2", withheld_by_default: false, withheld: false }),
]);

function setup(purchase = priced, producer = taxes) {
  const purchaseRequests = servePurchase(() => purchase);
  const taxRequests = serveProducerWithholdings(() => producer);
  return { purchaseRequests, taxRequests };
}

function patchWith(reply: () => Response | Promise<Response>) {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/purchases/{id}", async ({ request }) => {
      bodies.push(await request.clone().json());
      return reply();
    }),
  );
  return bodies;
}

describe("PurchaseWithholdingPage: money and what is sent", () => {
  beforeEach(() => resetNavigation());

  it("works the Funrural out as R$ 357,95 on R$ 21.960,00 and the net as R$ 21.602,05 (AC-6)", async () => {
    const plainPurchase = {
      ...priced,
      value: 2_196_000,
      gross_value: 2_196_000,
      withheld_value: 0,
      net_value: 2_196_000,
      withholdings: [],
      title_amount: 2_196_000,
    };
    const bodies = patchWith(() => HttpResponse.json({ data: plainPurchase }));
    setup(plainPurchase);
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" }));
    const lines = screen.getAllByText("Valor retido").map((label) => plain(label.closest("div") as HTMLElement));
    expect(lines.some((line) => line.includes("R$ 357,95"))).toBe(true);
    expect(
      plain(screen.getByText(/^A parcela de/)),
    ).toBe("A parcela de R$ 21.960,00, que vence em 10/03/2026, passa a ser de R$ 21.602,05 e mantém o vencimento.");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ withholding_tax_ids: [FUNRURAL_ID] }]));
  });

  it("keeps the inactive tax the purchase has when another is added, and sends both (AC-11a)", async () => {
    const bodies = patchWith(() => HttpResponse.json({ data: priced }));
    setup(priced, producerWithholdings([aProducerTax({ active: false, withheld: false }), taxes.taxes[1]]));
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "PIS · 0,20%" }));
    expect(screen.getByRole("checkbox", { name: "Funrural · 1,63%" })).toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(
      [...((bodies[0] as { withholding_tax_ids: string[] }).withholding_tax_ids)].sort(),
    ).toEqual([FUNRURAL_ID, PIS_ID].sort());
  });

  it("drops the inactive tax for good when it is unchecked, and sends the others", async () => {
    const bodies = patchWith(() => HttpResponse.json({ data: priced }));
    setup(priced, producerWithholdings([aProducerTax({ active: false, withheld: false }), taxes.taxes[1]]));
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" }));
    await giveTaxReason();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(bodies).toEqual([{ withholding_tax_ids: [], withholding_reason: TAX_REASON }]),
    );
  });

  it("does not offer an inactive tax the purchase does not have", async () => {
    setup(
      { ...priced, withholdings: [], withheld_value: 0, net_value: 3_000_000, title_amount: 3_000_000 },
      producerWithholdings([aProducerTax({ active: false, withheld: false }), taxes.taxes[1]]),
    );
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(await screen.findByRole("checkbox", { name: "PIS · 0,20%" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: "Funrural · 1,63%" })).not.toBeInTheDocument();
  });

  it("refuses rates that reach 100% together on the screen and puts the focus on the first tax", async () => {
    const bodies = patchWith(() => HttpResponse.json({ data: priced }));
    setup(
      { ...priced, withholdings: [], withheld_value: 0, net_value: 3_000_000, title_amount: 3_000_000 },
      producerWithholdings([aProducerTax({ rate: "60" }), aProducerTax({ tax_id: PIS_ID, name: "PIS", rate: "40" })]),
    );
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Funrural · 60,00%" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "PIS · 40,00%" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const group = screen.getByRole("group", { name: "Impostos retidos nesta compra" });
    expect(await within(group).findByText("Os impostos retidos somam 100% ou mais do valor da compra.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
    expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled();
    await waitFor(() => expect(screen.getByRole("checkbox", { name: "Funrural · 60,00%" })).toHaveFocus());
  });

  it("chooses the taxes of a purchase without price and sends only the ids (AC-9)", async () => {
    const bodies = patchWith(() => HttpResponse.json({ data: priced }));
    setup({
      ...priced,
      status: "pending",
      gross_value: null,
      withheld_value: null,
      net_value: null,
      value: null,
      withholdings: [],
      title_id: null,
      title_amount: null,
      title_next_due_on: null,
      title_installments_count: null,
      title_has_settlements: null,
    });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ withholding_tax_ids: [FUNRURAL_ID] }]));
  });

  it("starts the page with a breadcrumb back to the purchase and the purchases", async () => {
    setup();
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Nota do produtor e impostos da compra de Soja" });
    expect(screen.getAllByRole("link", { name: "Compras de grão" })[0]).toHaveAttribute("href", "/comercial/compras");
    expect(screen.getAllByRole("link", { name: "Compra de Soja" })[0]).toHaveAttribute(
      "href",
      `/comercial/compras/${PURCHASE_ID}`,
    );
  });
});

describe("PurchaseWithholdingPage: failures keep what was typed", () => {
  beforeEach(() => resetNavigation());

  it("keeps the unchecked tax and shows a toast when the server cannot be reached", async () => {
    setup();
    patchWith(() => HttpResponse.error());
    const error = vi.spyOn(notify, "error");
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" }));
    await giveTaxReason();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(screen.getByRole("checkbox", { name: "Funrural · 1,63%" })).not.toBeChecked();
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled();
  });

  it("shows the API's message in a toast for a server error and keeps the choice", async () => {
    setup();
    patchWith(() => HttpResponse.json(errorBody("internal", "Erro interno. Tente novamente."), { status: 500 }));
    const error = vi.spyOn(notify, "error");
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "PIS · 0,20%" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(screen.getByRole("checkbox", { name: "PIS · 0,20%" })).toBeChecked();
  });

  it("puts the inactive tax's refusal under the group and reads the taxes again (AC-11)", async () => {
    const message = "O imposto PIS está inativo e não é retido em novas compras.";
    const { taxRequests } = setup();
    patchWith(() => HttpResponse.json(errorBody("withholding_tax_inactive", message), { status: 422 }));
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "PIS · 0,20%" }));
    const before = taxRequests.queries.length;
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const group = screen.getByRole("group", { name: "Impostos retidos nesta compra" });
    expect(await within(group).findByText(message)).toBeInTheDocument();
    await waitFor(() => expect(taxRequests.queries.length).toBeGreaterThan(before));
  });

  it("shows a removed tax's refusal in an alert and reads the page again", async () => {
    const { purchaseRequests } = setup();
    patchWith(() => HttpResponse.json(errorBody("not_found", "Registro não encontrado."), { status: 404 }));
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "PIS · 0,20%" }));
    const before = purchaseRequests.queries.length;
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Registro não encontrado.");
    await waitFor(() => expect(purchaseRequests.queries.length).toBeGreaterThan(before));
  });

  it("puts the API's total refusal under the sum line when the parcelas close but the server disagrees", async () => {
    const message =
      "O total das parcelas deve ser igual ao valor a pagar ao produtor (o valor da compra menos os impostos retidos).";
    setup({ ...priced, title_installments_count: 2 });
    serveTitle(() =>
      aTitle({
        id: TITLE_ID,
        amount: 2_951_100,
        installments: [
          anInstallment({ number: 1, due_on: "2026-04-10", amount: 1_475_550, open: 1_475_550 }),
          anInstallment({ number: 2, due_on: "2026-05-10", amount: 1_475_550, open: 1_475_550 }),
        ],
      }),
    );
    patchWith(() => HttpResponse.json(errorBody("installments_total_mismatch", message), { status: 422 }));
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "PIS · 0,20%" }));
    const second = screen.getByRole("textbox", { name: "Valor da parcela 2" });
    await userEvent.clear(second);
    await userEvent.type(second, "1469550");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("asks before discarding a changed tax and goes back at once when nothing changed", async () => {
    setup();
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`);

    router.push.mockReset();
    await userEvent.click(screen.getByRole("checkbox", { name: "PIS · 0,20%" }));
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Descartar" }));
    expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`);
  });

  it("shows the API's message with a retry when the producer's taxes cannot be loaded", async () => {
    servePurchase(() => priced);
    server.use(
      http.get("/producer-withholdings/{producer_id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });
});

describe("PurchaseWithholdingPage: accessibility", () => {
  beforeEach(() => resetNavigation());

  it("has no serious or critical axe violation with one parcela, with several, and with an error", async () => {
    setup();
    const single = renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    expect(await seriousAxeViolations()).toEqual([]);
    single.unmount();

    server.resetHandlers();
    setup({ ...priced, title_installments_count: 2 });
    serveTitle(() =>
      aTitle({
        id: TITLE_ID,
        amount: 2_951_100,
        installments: [
          anInstallment({ number: 1, due_on: "2026-04-10", amount: 1_475_550, open: 1_475_550 }),
          anInstallment({ number: 2, due_on: "2026-05-10", amount: 1_475_550, open: 1_475_550 }),
        ],
      }),
    );
    const several = renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await screen.findByText(/^A soma das parcelas deve ser igual a/);
    expect(await seriousAxeViolations()).toEqual([]);
    several.unmount();
  });

  it("has no serious or critical axe violation locked, unpriced, and loading", async () => {
    setup({ ...priced, title_has_settlements: true });
    const locked = renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await screen.findByText(/^A conta a pagar desta compra já tem baixa/);
    expect(await seriousAxeViolations()).toEqual([]);
    locked.unmount();

    server.resetHandlers();
    setup({
      ...priced,
      status: "pending",
      gross_value: null,
      withheld_value: null,
      net_value: null,
      value: null,
      withholdings: [aPurchaseWithholding({ amount: null })],
      title_id: null,
      title_amount: null,
      title_next_due_on: null,
      title_installments_count: null,
      title_has_settlements: null,
    });
    const unpriced = renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await screen.findByText("O valor retido é calculado quando o preço for definido.");
    expect(await seriousAxeViolations()).toEqual([]);
    unpriced.unmount();

    server.resetHandlers();
    server.use(http.get("/purchases/{id}", () => new Promise(() => undefined)));
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("announces the new withheld and net values politely", async () => {
    setup();
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" }));
    await waitFor(() =>
      expect(
        screen.getAllByRole("status").some((status) => plain(status) === "Valor retido R$ 0,00. A pagar ao produtor R$ 30.000,00."),
      ).toBe(true),
    );
  });
});
