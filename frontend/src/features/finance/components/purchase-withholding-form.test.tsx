import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { PURCHASE_ID, TITLE_ID, aPurchase, aTitle, anInstallment } from "../test/factories";
import { TAX_REASON, answerNote, giveTaxReason, renderPage, serveNoInvoices, servePurchase, serveTitle } from "../test/helpers";
import {
  FUNRURAL_ID,
  PIS_ID,
  aProducerTax,
  aPurchaseWithholding,
  producerWithholdings,
  serveProducerWithholdings,
} from "../test/withholdings";
import { PurchasePage } from "./purchase-page";
import { PurchaseWithholdingPage } from "./purchase-withholding-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const CONFIRM = "Confirmar que não haverá retenção de Funrural";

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

const lateNote = aPurchase({
  ...priced,
  producer_note: "without_note",
  withholdings: [],
  withheld_value: 0,
  net_value: 3_000_000,
  title_amount: 3_000_000,
  late_note: {
    case: "offer",
    taxes: [{ name: "Funrural", rate: "1.63" }],
    withheld_total: 48_900,
    current_net_value: 3_000_000,
    new_net_value: 2_951_100,
    closed_month: null,
  },
});

const taxes = producerWithholdings([
  aProducerTax(),
  aProducerTax({ tax_id: PIS_ID, name: "PIS", rate: "0.2", withheld_by_default: false, withheld: false }),
]);

type Reply = { status: 409 | 422; code: string; message: string; field?: string };

function setup(purchase = priced, { reply, producer = taxes }: { reply?: Reply; producer?: typeof taxes } = {}) {
  const purchaseRequests = servePurchase(() => purchase);
  const taxRequests = serveProducerWithholdings(() => producer);
  const bodies: unknown[] = [];
  server.use(
    http.patch("/purchases/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      if (reply) return response(reply.status).json(errorBody(reply.code, reply.message, reply.field));
      return response(200).json({ data: purchase });
    }),
  );
  return { bodies, purchaseRequests, taxRequests };
}

describe("PurchaseWithholdingPage", () => {
  beforeEach(() => resetNavigation());

  it("moves focus to the purchase's heading after saving, and only then", async () => {
    setup();
    serveNoInvoices();
    const first = renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" }));
    await giveTaxReason();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));
    first.unmount();

    const second = renderPage(<PurchasePage id={PURCHASE_ID} />);
    const heading = await screen.findByRole("heading", { level: 1, name: "Compra de Soja" });
    await waitFor(() => expect(heading).toHaveFocus());
    second.unmount();

    renderPage(<PurchasePage id={PURCHASE_ID} />);
    const again = await screen.findByRole("heading", { level: 1, name: "Compra de Soja" });
    expect(again).not.toHaveFocus();
  });

  it("turns the Funrural off and keeps the single parcela's due date (AC-12)", async () => {
    const { bodies } = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Nota do produtor e impostos da compra de Soja" })).toBeInTheDocument();
    expect(screen.getByText("Pedro · 10/03/2026")).toBeInTheDocument();
    const funrural = await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    expect(plain(screen.getByText(/^Funrural · 1,63% · R\$/))).toBe("Funrural · 1,63% · R$ 489,00");
    expect(funrural).toBeChecked();
    expect(funrural).toHaveAccessibleDescription("Padrão do imposto: retido.");
    expect(screen.getByRole("checkbox", { name: "PIS · 0,20%" })).not.toBeChecked();
    expect(screen.getByRole("group", { name: "Impostos retidos nesta compra" })).toBeInTheDocument();

    await userEvent.click(funrural);
    await giveTaxReason();
    const line = await screen.findByText(/^A parcela de/);
    expect(plain(line)).toBe(
      "A parcela de R$ 29.511,00, que vence em 10/03/2026, passa a ser de R$ 30.000,00 e mantém o vencimento.",
    );
    expect(plain(screen.getByText("Valor retido").closest("div") as HTMLElement)).toContain("R$ 0,00");
    expect(
      screen.getByText("O imposto do mês, que a companhia paga ao governo, sobe ou desce junto com esta mudança."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));
    expect(success).toHaveBeenCalledWith("Nota e impostos da compra atualizados.");
    expect(bodies).toEqual([{ withholding_tax_ids: [], withholding_reason: TAX_REASON }]);
  });

  it("asks why the tax leaves before saving", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    const funrural = await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    expect(screen.queryByRole("textbox", { name: "Por que esta compra fica sem o imposto?" })).not.toBeInTheDocument();
    await userEvent.click(funrural);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Diga por que esta compra fica sem o imposto.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("adds a tax, each worked out on the gross (AC-5)", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "PIS · 0,20%" }));
    expect(plain(screen.getByText("Valor retido").closest("div") as HTMLElement)).toContain("R$ 549,00");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ withholding_tax_ids: [FUNRURAL_ID, PIS_ID] }]));
  });

  it("sends nothing when nothing changed and still goes back", async () => {
    const { bodies } = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota e impostos da compra atualizados."));
    expect(bodies).toEqual([]);
  });

  it("asks new parcelas adding up to the new net when the conta has several (AC-12)", async () => {
    const several = { ...priced, title_installments_count: 2 };
    const { bodies } = setup(several);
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
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" }));
    await giveTaxReason();
    expect(
      plain(await screen.findByText(/^A conta a pagar a Pedro tem 2 parcelas/)),
    ).toBe("A conta a pagar a Pedro tem 2 parcelas. Com estes impostos ela passa a ser de R$ 30.000,00: ajuste as parcelas para fechar.");
    expect(plain(screen.getByText(/^Faltam/, { ignore: "[role=status]" }))).toBe("Faltam R$ 489,00 para fechar o valor.");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText(/^A soma das parcelas deve ser igual a/)).toBeInTheDocument();
    expect(bodies).toEqual([]);

    const second = screen.getByRole("textbox", { name: "Valor da parcela 2" });
    await userEvent.clear(second);
    await userEvent.type(second, "1524450");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(bodies).toEqual([
        {
          withholding_tax_ids: [],
          withholding_reason: TAX_REASON,
          installments: [
            { due_on: "2026-04-10", amount: 1_475_550 },
            { due_on: "2026-05-10", amount: 1_524_450 },
          ],
        },
      ]),
    );
  });

  it("keeps an inactive tax the purchase already withholds, checked, with its line", async () => {
    setup(priced, {
      producer: producerWithholdings([aProducerTax({ active: false, withheld: false })]),
    });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    const funrural = await screen.findByRole("checkbox", { name: "Funrural · 1,63%" });
    expect(funrural).toBeChecked();
    expect(funrural).toHaveAccessibleDescription(
      "Inativo: não é retido em compras novas. Esta compra já o retém e pode continuar com ele.",
    );
  });

  it("keeps the rate the purchase copied for a tax it already has", async () => {
    setup(priced, { producer: producerWithholdings([aProducerTax({ rate: "1.5" })]) });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" })).toBeChecked();
  });

  it("sends who can't reverse a baixa to who can", async () => {
    setup({ ...priced, title_has_settlements: true });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />, {
      membership: restrictedTo("purchase:read", "purchase:update", "withholding_tax:read"),
    });
    expect(
      await screen.findByText(/não podem mudar\. Peça a quem pode estornar as baixas da conta para mudá-los\.$/),
    ).toBeInTheDocument();
  });

  it("locks the page when the conta already has a baixa", async () => {
    setup({ ...priced, title_has_settlements: true });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(
      await screen.findByText(
        "A conta a pagar desta compra já tem baixa, então a nota e os impostos não podem mudar. Estorne as baixas da conta para mudá-los.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Voltar" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
  });

  it("does not take changes on an undone purchase", async () => {
    setup({ ...priced, status: "canceled" });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(await screen.findByText("Esta compra não aceita mais a mudança da nota e dos impostos.")).toBeInTheDocument();
  });

  it("still takes the note when there is no active tax to choose", async () => {
    const { bodies } = setup({ ...priced, withholdings: [] }, { producer: producerWithholdings([]) });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(await screen.findByText("Nenhum imposto ativo para escolher.")).toBeInTheDocument();
    await answerNote("Sim, tem nota");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ producer_note: "with_note", withholding_tax_ids: [] }]));
  });

  it("turns a purchase into one without a note only after the confirmation, paying the gross", async () => {
    const { bodies } = setup({ ...priced, producer_note: "with_note" });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(await screen.findByRole("radio", { name: "Sim, tem nota" })).toBeChecked();
    await answerNote("Não tem nota");
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(plain(screen.getByText(/^O produtor recebe/))).toBe(
      "O produtor recebe o valor cheio da compra: R$ 30.000,00. Nada vai para a guia do governo.",
    );
    expect(plain(screen.getByText(/^A parcela de/))).toContain("passa a ser de R$ 30.000,00");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Confirme que não haverá retenção de Funrural.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: CONFIRM }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ producer_note: "without_note", withholding_tax_ids: [] }]));
  });

  it("brings the producer's defaults back when the note appears", async () => {
    const { bodies } = setup({
      ...priced,
      producer_note: "without_note",
      withholdings: [],
      withheld_value: 0,
      net_value: 3_000_000,
      title_amount: 3_000_000,
    });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(await screen.findByRole("button", { name: CONFIRM })).toHaveAttribute("aria-pressed", "true");
    await answerNote("Sim, tem nota");
    expect(screen.getByRole("checkbox", { name: "Funrural · 1,63%" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "PIS · 0,20%" })).not.toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ producer_note: "with_note", withholding_tax_ids: [FUNRURAL_ID] }]));
  });

  it("opens from the late note with the answer and the taxes chosen, and saves only on Salvar (AC-7)", async () => {
    const { bodies } = setup(lateNote);
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />, { searchParams: "?nota=sim" });
    expect(await screen.findByRole("radio", { name: "Sim, tem nota" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Funrural · 1,63%" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "PIS · 0,20%" })).not.toBeChecked();
    expect(plain(screen.getByText(/^A parcela de/))).toBe(
      "A parcela de R$ 30.000,00, que vence em 10/03/2026, passa a ser de R$ 29.511,00 e mantém o vencimento.",
    );
    expect(bodies).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ producer_note: "with_note", withholding_tax_ids: [FUNRURAL_ID] }]));
  });

  it.each([
    ["the address doesn't ask for it", "", lateNote],
    ["the purchase has no offer", "?nota=sim", { ...lateNote, late_note: undefined }],
  ])("keeps the saved answer when %s", async (_name, searchParams, purchase) => {
    setup(purchase);
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />, { searchParams });
    expect(await screen.findByRole("radio", { name: "Não tem nota" })).toBeChecked();
    expect(screen.getByRole("button", { name: CONFIRM })).toHaveAttribute("aria-pressed", "true");
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("takes a note yet to come like one already here", async () => {
    const { bodies } = setup({
      ...priced,
      producer_note: "without_note",
      withholdings: [],
      withheld_value: 0,
      net_value: 3_000_000,
      title_amount: 3_000_000,
    });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(await screen.findByRole("button", { name: CONFIRM })).toHaveAttribute("aria-pressed", "true");
    await answerNote("Sim, a nota ainda vai chegar");
    expect(screen.getByRole("checkbox", { name: "Funrural · 1,63%" })).toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(bodies).toEqual([{ producer_note: "note_to_come", withholding_tax_ids: [FUNRURAL_ID] }]),
    );
  });

  it("chooses no answer for an old purchase", async () => {
    setup();
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(await screen.findByRole("radio", { name: "Sim, tem nota" })).not.toBeChecked();
    expect(screen.getByRole("radio", { name: "Não tem nota" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Funrural · 1,63%" })).toBeChecked();
  });

  it("explains why a member who cannot see the parcelas cannot change them", async () => {
    setup({ ...priced, title_installments_count: 3 });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />, {
      membership: restrictedTo("purchase:read", "purchase:update", "withholding_tax:read"),
    });
    expect(
      await screen.findByText(
        "Esta conta tem 3 parcelas e você não pode vê-las, então não dá para mudar a nota e os impostos por aqui. Peça a quem pode ver as contas.",
      ),
    ).toBeInTheDocument();
  });

  it("tells a member who cannot read the taxes that he cannot change them", async () => {
    setup();
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />, {
      membership: restrictedTo("purchase:read", "purchase:update"),
    });
    expect(await screen.findByText("Você não tem permissão para ver os impostos.")).toBeInTheDocument();
  });

  it("shows an unpriced purchase's taxes without amounts (AC-9)", async () => {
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
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(await screen.findAllByText("Sem preço ainda")).toHaveLength(2);
    expect(screen.getAllByText("Funrural · 1,63%")).toHaveLength(2);
    expect(screen.getByRole("checkbox", { name: "Funrural · 1,63%" })).toBeChecked();
    expect(screen.getByText("O valor retido é calculado quando o preço for definido.")).toBeInTheDocument();
    expect(screen.queryByText(/^A parcela de/)).not.toBeInTheDocument();
  });

  it("refuses to lower a month already paid (AC-23)", async () => {
    const message =
      "O Funrural de 03/2026 já foi pago ao governo com esta retenção. Acerte com o contador antes de mudar os impostos desta compra.";
    setup(priced, { reply: { status: 422, code: "withholding_month_settled", message } });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" }));
    await giveTaxReason();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(screen.getByRole("checkbox", { name: "Funrural · 1,63%" })).not.toBeChecked();
  });

  it("puts the 100% refusal under the group", async () => {
    const message = "Os impostos retidos não podem somar o valor total da compra.";
    setup(priced, { reply: { status: 422, code: "invalid", message, field: "withholding_tax_ids" } });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "PIS · 0,20%" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const group = screen.getByRole("group", { name: "Impostos retidos nesta compra" });
    expect(await within(group).findByText(message)).toBeInTheDocument();
  });

  it("locks the page when a baixa appeared meanwhile", async () => {
    const { purchaseRequests } = setup(priced, {
      reply: { status: 422, code: "title_has_settlements", message: "A conta já tem baixa." },
    });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" }));
    await giveTaxReason();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(
      await screen.findByText(/^A conta a pagar desta compra já tem baixa, então a nota e os impostos não podem mudar/),
    ).toBeInTheDocument();
    expect(purchaseRequests.queries.length).toBeGreaterThan(1);
  });

  it("offers to read the page again after a conflict", async () => {
    setup(priced, { reply: { status: 409, code: "conflict", message: "O registro mudou ao mesmo tempo." } });
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("checkbox", { name: "Funrural · 1,63%" }));
    await giveTaxReason();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O registro mudou ao mesmo tempo. Ao atualizar, o que você digitou se perde.");
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.getByRole("checkbox", { name: "Funrural · 1,63%" })).toBeChecked());
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows the not-found state for a purchase that does not exist", async () => {
    serveProducerWithholdings(() => taxes);
    server.use(
      http.get("/purchases/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />);
    expect(await screen.findByRole("link", { name: "Voltar para compras" })).toHaveAttribute(
      "href",
      "/comercial/compras",
    );
  });

  it("refuses a member who cannot change purchases", () => {
    setup();
    renderPage(<PurchaseWithholdingPage id={PURCHASE_ID} />, { membership: restrictedTo("purchase:read") });
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });
});
