import { act, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { anInputPurchase } from "@/features/finance/test/factories";
import { notify } from "@/lib/notify";
import { invoiceKeys } from "@/lib/records/invoices";
import { seriousAxeViolations } from "@/test/axe";
import { anInvoice, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import type { FutureDelivery } from "../api/future-delivery";
import { aPurchase } from "../test/factories";
import { renderPage } from "../test/helpers";
import { InvoicePage } from "./invoice-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Note = ReturnType<typeof anInvoice>;

const ID = "01960000-0000-7000-8000-0000000000e1";
const SALE_NOTE_ID = "01960000-0000-7000-8000-0000000000e2";
const PURCHASE_ID = "01960000-0000-7000-8000-0000000000f1";

const SAME_PURCHASE = "A nota 1234, desta mesma venda, já está em uma compra. Vincule esta nota à mesma compra.";
const BY_VALUE = /mesmo parceiro e mesmo valor\./;
const byValue = {
  kind: "input_purchase",
  id: "01960000-0000-7000-8000-0000000000f9",
  label: "Compra de insumos",
  date: "2027-01-10",
};

const ordinary: FutureDelivery = {
  company_role: "recipient",
  kind: null,
  invoice_note: null,
  link_suggestion: null,
  another_input_purchase: false,
};
const delivery: FutureDelivery = { ...ordinary, kind: "trip", invoice_note: { id: SALE_NOTE_ID, number: "1234" } };
const bought: FutureDelivery = { ...delivery, link_suggestion: { kind: "input_purchase", id: PURCHASE_ID } };

function received(overrides: Partial<Note> = {}): Note {
  return anInvoice({
    id: ID,
    direction: "received",
    number: "1301",
    issuer_name: "Fornecedor Exemplo",
    issuer_document: "98765432000110",
    recipient_name: null,
    recipient_document: null,
    company_role: "recipient",
    operation: null,
    operation_id: null,
    issue: null,
    files: [{ kind: "received_xml", content_type: "application/xml", size: 12_000 }],
    ...overrides,
  });
}

function serve(note: Note, sale: FutureDelivery) {
  server.use(
    http.get("/invoices/{id}", ({ response }) => response(200).json({ data: note })),
    http.get("/invoices/{id}/future-delivery", ({ response }) => response(200).json({ data: sale })),
    http.get("/purchases/{id}", ({ params, response }) => response(200).json({ data: aPurchase({ id: params.id }) })),
    http.get("/input-purchases/{id}", ({ params, response }) =>
      response(200).json({ data: anInputPurchase({ id: params.id }) }),
    ),
  );
}

beforeEach(() => resetNavigation());

describe("the sale for future delivery on the note's page (#109, AC-9)", () => {
  it.each<[string, string | null, string]>([
    ["bought", "recipient", "Venda para entrega futura: a mercadoria vem em outras notas."],
    ["sold by the company itself", "issuer", "Venda para entrega futura: a mercadoria sai em outras notas."],
    ["of a sale between others", null, "Venda para entrega futura: a mercadoria é entregue em outras notas."],
  ])("says that the goods %s move in other notes, on a note attached by hand too", async (_case, company_role, text) => {
    serve(received({ company_role: null }), { ...ordinary, kind: "invoice", company_role });
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it("leads from the note of a delivery to the note of its sale", async () => {
    serve(received(), delivery);
    renderPage(<InvoicePage id={ID} />);

    const link = await screen.findByRole("link", { name: "nota 1234" });
    expect(link).toHaveAttribute("href", `/fiscal/notas/${SALE_NOTE_ID}`);
    expect(link.parentElement).toHaveTextContent(/^Entrega da nota 1234$/);
    expect(screen.queryByText("Sugestão de vínculo")).toBeNull();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it.each<[string, FutureDelivery["invoice_note"], string]>([
    ["isn't in the system", { id: null, number: "1234" }, "Entrega da nota 1234, que não está no sistema."],
    ["isn't named in the file", null, "Entrega de uma venda para entrega futura."],
  ])("says so when the note of the sale %s", async (_case, invoice_note, text) => {
    serve(received(), { ...delivery, invoice_note });
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it("opens the page as always when the sale can't be read", async () => {
    serve(received({ link_suggestion: byValue }), ordinary);
    server.use(
      http.get("/invoices/{id}/future-delivery", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText(BY_VALUE)).toBeInTheDocument();
    expect(screen.queryByText(/entrega/i)).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("asks nothing about a note issued by the system", async () => {
    serve(anInvoice({ id: ID }), delivery);
    const { queryClient } = renderPage(<InvoicePage id={ID} />);

    await screen.findByRole("heading", { level: 1, name: "Nota 12" });
    expect(queryClient.getQueryState([...invoiceKeys.detail(ID), "future-delivery"])).toMatchObject({
      fetchStatus: "idle",
      dataUpdateCount: 0,
    });
  });
});

describe("the purchase of the sale (#109, AC-11 and AC-12)", () => {
  it.each([
    ["inputs", "input_purchase", "Compra de insumos"],
    ["grain", "purchase", "Compra de grão"],
  ])("links a delivery to the purchase of %s of its sale, only when asked", async (_case, kind, label) => {
    const success = vi.spyOn(notify, "success");
    const bodies: unknown[] = [];
    serve(received(), { ...delivery, link_suggestion: { kind, id: PURCHASE_ID } });
    server.use(
      http.patch("/invoices/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: received({ operation: kind, operation_id: PURCHASE_ID }) });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText(SAME_PURCHASE)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Escolher outro" })).toHaveAttribute("href", `/fiscal/notas/${ID}/editar`);
    expect(bodies).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Vincular" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota vinculada."));
    expect(bodies).toEqual([{ operation: kind, operation_id: PURCHASE_ID, expected_operation_id: null }]);
    await waitFor(() => expect(screen.getByRole("link", { name: label })).toHaveFocus());
    expect(screen.queryByText("Sugestão de vínculo")).toBeNull();
    expect(screen.getByRole("link", { name: "nota 1234" })).toBeInTheDocument();
  });

  it("keeps on the page why the note of a ticket can't be linked (#184, AC-12)", async () => {
    const message = "Esta nota está ligada ao ticket 48250, que já dá entrada da carga no estoque.";
    serve(received(), bought);
    server.use(
      http.patch("/invoices/{id}", ({ response }) => response(422).json(errorBody("invoice_has_ticket", message))),
    );
    renderPage(<InvoicePage id={ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Vincular" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
  });

  it("waits for the sale before suggesting by value, so that one never takes the place of the other", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    serve(received({ link_suggestion: byValue }), bought);
    server.use(
      http.get("/invoices/{id}/future-delivery", async ({ response }) => {
        await held;
        return response(200).json({ data: bought });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    await screen.findByText("Nota recebida: a companhia guarda os arquivos e os dados.");
    expect(screen.queryByText("Sugestão de vínculo")).toBeNull();
    release();

    expect(await screen.findByText(SAME_PURCHASE)).toBeInTheDocument();
    expect(screen.queryByText(BY_VALUE)).toBeNull();
  });

  it("shows the line of the sale while the purchase is still being read", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    serve(received({ link_suggestion: byValue }), bought);
    server.use(
      http.get("/input-purchases/{id}", async ({ params, response }) => {
        await held;
        return response(200).json({ data: anInputPurchase({ id: params.id }) });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByRole("link", { name: "nota 1234" })).toBeInTheDocument();
    expect(screen.queryByText("Sugestão de vínculo")).toBeNull();
    release();

    expect(await screen.findByText(SAME_PURCHASE)).toBeInTheDocument();
  });

  it("leaves the error of a suggestion behind when another takes its place", async () => {
    const message = "Esta nota já foi ligada. Atualize para ver.";
    let status = "registered";
    serve(received({ link_suggestion: byValue }), bought);
    server.use(
      http.get("/input-purchases/{id}", ({ params, response }) =>
        response(200).json({ data: anInputPurchase({ id: params.id, status }) }),
      ),
      http.patch("/invoices/{id}", ({ response }) => response(409).json(errorBody("conflict", message))),
    );
    const { queryClient } = renderPage(<InvoicePage id={ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Vincular" }));
    expect(await screen.findByText(message)).toBeInTheDocument();

    status = "reverted";
    await act(() => queryClient.invalidateQueries({ queryKey: invoiceKeys.detail(ID) }));

    expect(await screen.findByText(BY_VALUE)).toBeInTheDocument();
    expect(screen.queryByText(message)).toBeNull();
  });

  it.each<[string, string, object | null]>([
    ["of inputs undone since", "input_purchase", anInputPurchase({ id: PURCHASE_ID, status: "reverted" })],
    ["of inputs canceled since", "input_purchase", anInputPurchase({ id: PURCHASE_ID, status: "canceled" })],
    ["of grain undone since", "purchase", aPurchase({ id: PURCHASE_ID, status: "reverted" })],
    ["that can't be read", "input_purchase", null],
  ])("doesn't offer a purchase %s", async (_case, kind, purchase) => {
    const answer = () =>
      purchase
        ? Response.json({ data: purchase })
        : Response.json(errorBody("not_found", "Registro não encontrado."), { status: 404 });
    serve(received({ link_suggestion: byValue }), { ...delivery, link_suggestion: { kind, id: PURCHASE_ID } });
    server.use(
      http.get("/purchases/{id}", ({ response }) => response.untyped(answer())),
      http.get("/input-purchases/{id}", ({ response }) => response.untyped(answer())),
    );
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText(BY_VALUE)).toBeInTheDocument();
    expect(screen.queryByText(SAME_PURCHASE)).toBeNull();
    expect(screen.getByRole("link", { name: "nota 1234" })).toBeInTheDocument();
  });

  it("keeps the suggestion and shows the API's message when the month is closed", async () => {
    const message = "O mês 01/2027 está fechado no financeiro.";
    const failure = vi.spyOn(notify, "error");
    serve(received(), bought);
    server.use(
      http.patch("/invoices/{id}", ({ response }) => response(422).json(errorBody("period_closed", message))),
    );
    renderPage(<InvoicePage id={ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Vincular" }));

    await waitFor(() => expect(failure).toHaveBeenCalledWith(message));
    expect(screen.getByText(SAME_PURCHASE)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Vincular" })).toBeEnabled();
  });

  it("warns when the two notes are in different purchases of inputs", async () => {
    const linked = received({ operation: "input_purchase", operation_id: PURCHASE_ID });
    serve(linked, { ...delivery, another_input_purchase: true });
    renderPage(<InvoicePage id={ID} />);

    const warning = await screen.findByText(
      "A nota 1234, desta mesma venda, está em outra compra de insumos. Confira se a compra não foi registrada duas vezes.",
    );
    expect(warning.closest("[role=status]")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
