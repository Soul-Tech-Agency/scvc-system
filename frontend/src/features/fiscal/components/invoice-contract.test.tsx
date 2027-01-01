import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aCompany, anInvoice, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { FutureDelivery } from "../api/future-delivery";
import { renderPage } from "../test/helpers";
import { InvoicePage } from "./invoice-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Note = ReturnType<typeof anInvoice>;

const ID = "01960000-0000-7000-8000-0000000000e1";
const PURCHASE_ID = "01960000-0000-7000-8000-0000000000f1";
const REGISTER = "Registrar compra de grão a partir da nota";
const OPEN = "Abrir contrato com os dados da nota";
const IF_GRAIN =
  "Se for grão, confira se esta venda ainda não tem contrato e crie um novo agora. Registre a compra de cada carga quando ela chegar.";
const HREF = `/comercial/contratos/novo?nota=${ID}`;

const sold: FutureDelivery = {
  company_role: "recipient",
  kind: "invoice",
  invoice_note: null,
  link_suggestion: null,
  another_input_purchase: false,
};

function received(extra: Record<string, unknown> = {}): Note {
  return {
    ...anInvoice({
      id: ID,
      direction: "received",
      number: "880",
      issuer_name: "João Exemplo",
      issuer_document: "52998224725",
      recipient_name: null,
      recipient_document: null,
      operation: null,
      operation_id: null,
      issue: null,
      files: [{ kind: "received_xml", content_type: "application/xml", size: 12_000 }],
    }),
    purchase: null,
    ...extra,
  };
}

function serve(note: Note, sale: FutureDelivery | null) {
  const answers = { sale: 0 };
  server.use(
    http.get("/invoices/{id}", ({ response }) => response(200).json({ data: note })),
    http.get("/invoices/{id}/future-delivery", ({ response }) => {
      answers.sale += 1;
      return sale
        ? response(200).json({ data: sale })
        : response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
    }),
  );
  return answers;
}

beforeEach(() => resetNavigation());

describe("Abrir contrato com os dados da nota (#184, AC-21 and AC-24)", () => {
  it("is offered on a free note for future delivery, after the purchase", async () => {
    const answers = serve(received(), sold);
    renderPage(<InvoicePage id={ID} />);

    const button = await screen.findByRole("link", { name: OPEN });
    expect(button).toHaveAttribute("href", HREF);
    const section = screen.getByRole("region", { name: "O que fazer com esta nota" });
    expect([...section.querySelectorAll("a, button")].at(-1)).toBe(button);
    expect(within(section).getByText(IF_GRAIN)).toBeInTheDocument();
    expect(answers.sale).toBe(1);
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    const items = within(await screen.findByRole("menu")).getAllByRole("menuitem");
    expect(items[0]).toHaveTextContent(REGISTER);
    expect(items[1]).toHaveTextContent(OPEN);
    expect(items[1]).toHaveAttribute("href", HREF);
  });

  it.each<[string, Note, FutureDelivery | null]>([
    ["an ordinary note", received(), { ...sold, kind: null }],
    ["an entry its issuer issued, which the contract's form refuses", received({ is_entry: true }), sold],
    ["the note of a trip", received(), { ...sold, kind: "trip" }],
    ["a note the company issued, attached by hand", received({ company_role: null }), { ...sold, company_role: "issuer" }],
    [
      "a note already used",
      received({
        operation: "purchase",
        operation_id: PURCHASE_ID,
        purchase: { id: PURCHASE_ID, purchased_on: "2026-10-28", status: "pending", opened_from_note: true },
      }),
      sold,
    ],
    ["a note whose sale can't be read", received(), null],
  ])("isn't offered on %s", async (_case, note, sale) => {
    const answers = serve(note, sale);
    renderPage(<InvoicePage id={ID} />);

    await screen.findByRole("heading", { level: 2, name: "A nota" });
    await waitFor(() => expect(answers.sale).toBe(1));
    if (sale?.kind) await screen.findByText(/entrega/i);
    expect(screen.queryByRole("link", { name: OPEN })).toBeNull();
    expect(screen.queryByText(IF_GRAIN)).toBeNull();
  });

  it("isn't offered in a farm", async () => {
    serve(received(), sold);
    renderPage(<InvoicePage id={ID} />, { company: aCompany({ kind: "farm" }) });

    await screen.findByText(/^Venda para entrega futura:/);
    expect(screen.queryByRole("link", { name: OPEN })).toBeNull();
  });

  it.each(["contract:create", "purchase:create"])("isn't offered to who has only %s", async (permission) => {
    serve(received(), sold);
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", permission) });

    await screen.findByText(/^Venda para entrega futura:/);
    expect(screen.queryByRole("link", { name: OPEN })).toBeNull();
    expect(screen.queryByText(IF_GRAIN)).toBeNull();
  });
});
