import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { CardBillPage } from "@/features/finance/components/card-bill-page";
import { CARD_BILL_ID, aCardBill, aCardBillLine, aCardBillPayment } from "@/features/finance/test/factories";
import { renderPage } from "@/features/finance/test/helpers";
import { URL_OF, aProof, servePaymentDocuments } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { FinanceDocument } from "../api/types";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const PAYMENT = aCardBillPayment();
const HEADING = /^Pagamento de 04\/11\/2026, R\$\s400,00$/;
const ATTACH = "Anexar comprovante ao pagamento de 04/11/2026";

const receipt = (overrides: Partial<FinanceDocument> = {}) =>
  aProof({
    links: [],
    card_bill_payments: [{ id: "link-1", card_bill_payment_id: PAYMENT.id, reversed: false }],
    ...overrides,
  });

function serveBill(read: () => ReturnType<typeof aCardBillPayment>) {
  server.use(
    http.get("/card-bills/{id}", ({ response }) =>
      response(200).json({
        data: {
          bill: aCardBill({ state: "partially_paid", paid: 40_000, open_amount: 60_000 }),
          lines: [aCardBillLine()],
          lines_restricted: false,
          payments: [read()],
          carries: [],
        },
      }),
    ),
  );
}

beforeEach(() => {
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
});

describe("receipts of a bill's payment", () => {
  it("attaches a receipt to the payment and shows it", async () => {
    let attached = false;
    let links = "";
    serveBill(() => aCardBillPayment({ missing_receipt: !attached }));
    servePaymentDocuments((id) => (attached && id === PAYMENT.id ? [receipt()] : []));
    server.use(
      rawHttp.get(URL_OF("/documents/duplicates"), () => HttpResponse.json({ duplicates: [], restricted_count: 0 })),
      rawHttp.post(URL_OF("/documents"), async ({ request }) => {
        links = await request.text();
        attached = true;
        return HttpResponse.json({ data: receipt() }, { status: 201 });
      }),
    );
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    expect(await screen.findByRole("heading", { level: 3, name: HEADING })).toBeInTheDocument();
    expect(await screen.findByText("Nenhum documento neste pagamento.")).toBeInTheDocument();
    expect(screen.getByText("Sem comprovante")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: ATTACH }));
    const dialog = await screen.findByRole("dialog", { name: ATTACH });
    await userEvent.upload(
      dialog.querySelector("input[type=file]") as HTMLInputElement,
      new File(["%PDF"], "pix.pdf", { type: "application/pdf" }),
    );
    await userEvent.click(within(dialog).getByRole("combobox", { name: /Tipo do documento/ }));
    expect(screen.queryByRole("option", { name: "Nota fiscal" })).not.toBeInTheDocument();
    await userEvent.click(await screen.findByRole("option", { name: "Comprovante de pagamento" }));
    expect(within(dialog).queryByRole("button", { name: /Vincular também a/ })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Anexar" }));

    expect(await screen.findByText("pix-13-11.pdf")).toBeInTheDocument();
    expect(links).toContain(JSON.stringify([{ target: "card_bill_payment", id: PAYMENT.id }]));
    await waitFor(() => expect(screen.queryByText("Sem comprovante")).not.toBeInTheDocument());
  });

  it("unlinks a receipt from the payment", async () => {
    let unlinked = "";
    serveBill(() => PAYMENT);
    servePaymentDocuments(() => (unlinked ? [] : [receipt()]));
    server.use(
      rawHttp.delete(URL_OF("/documents/:id/links/:link"), ({ params }) => {
        unlinked = String(params.link);
        return HttpResponse.json({ data: { last_link: true, outcome: "retained" } });
      }),
    );
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: /^Ações do documento Comprovante/ }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Desvincular do pagamento de 04/11/2026" }));
    const dialog = within(await screen.findByRole("alertdialog"));
    await userEvent.click(dialog.getByRole("button", { name: "Remover documento" }));
    expect(await screen.findByText("Nenhum documento neste pagamento.")).toBeInTheDocument();
    expect(unlinked).toBe("link-1");
  });

  it("keeps the receipt of an undone payment and takes no new one", async () => {
    serveBill(() => aCardBillPayment({ reversed: true, missing_receipt: false }));
    servePaymentDocuments(() => [receipt()]);
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    expect(await screen.findByText("O pagamento foi estornado. O comprovante continua guardado.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: ATTACH })).not.toBeInTheDocument();
  });

  it("says that the receipts can't be shown, without asking for them or taking a new one", async () => {
    let asked = 0;
    serveBill(() => aCardBillPayment({ documents_restricted: true }));
    servePaymentDocuments(() => {
      asked += 1;
      return [];
    });
    renderPage(<CardBillPage id={CARD_BILL_ID} />);
    expect(await screen.findByText("Os comprovantes deste pagamento não podem ser mostrados aqui.")).toBeInTheDocument();
    expect(screen.queryByText("Nenhum documento neste pagamento.")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: ATTACH })).not.toBeInTheDocument();
    expect(asked).toBe(0);
  });

  it("follows the member's permissions", async () => {
    serveBill(() => PAYMENT);
    servePaymentDocuments(() => [receipt()]);
    const { unmount } = renderPage(<CardBillPage id={CARD_BILL_ID} />, { membership: restrictedTo("title:read") });
    expect(await screen.findByRole("heading", { name: "Pagamentos" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Comprovantes" })).not.toBeInTheDocument();
    unmount();
    renderPage(<CardBillPage id={CARD_BILL_ID} />, { membership: restrictedTo("title:read", "settlement:read") });
    expect(await screen.findByText("pix-13-11.pdf")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: ATTACH })).not.toBeInTheDocument();
  });
});
