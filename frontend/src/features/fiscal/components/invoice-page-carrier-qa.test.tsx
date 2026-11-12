import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aTicketFreight, anInvoice, anIssue, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aSale } from "../test/factories";
import { renderPage } from "../test/helpers";
import { InvoicePage } from "./invoice-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const ID = "01960000-0000-7000-8000-0000000000d9";
const TICKET = "01960000-0000-7000-8000-0000000000e1";
const MESSAGE = "Não é possível emitir NF-e: o transportador Transp. Alfa está sem CPF/CNPJ.";
const ASK_CARRIER = "Peça a quem cadastra parceiros para completar o CPF/CNPJ do transportador.";

const rejected = anInvoice({
  id: ID,
  issue: anIssue({
    status: "rejected",
    environment: "production",
    answers: [
      {
        step: "transmission",
        result: "rejected",
        code: "539",
        message: "Rejeitada",
        reference: null,
        answered_at: "2026-10-14T14:31:09Z",
      },
    ],
  }),
});

function serve(ticketId: string | null) {
  const freightQueries: string[] = [];
  server.use(
    http.get("/invoices/{id}", ({ response }) => response(200).json({ data: rejected })),
    http.get("/invoices", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
    http.get("/sales/{id}", ({ response }) =>
      response(200).json({ data: aSale({ buyer_id: "buyer-1", buyer_name: "Empresa B", ticket_id: ticketId }) }),
    ),
    http.get("/freights", ({ request, response }) => {
      freightQueries.push(new URL(request.url).search);
      return response(200).json(pageOf([aTicketFreight({ ticket_id: TICKET })], 1));
    }),
    http.post("/invoices/{id}/retry", ({ response }) => response(422).json(errorBody("carrier_incomplete", MESSAGE))),
  );
  return freightQueries;
}

async function retry() {
  const status = await screen.findByRole("region", { name: "Situação: Rejeitada" });
  await userEvent.click(within(status).getByRole("button", { name: "Reenviar nota" }));
  return screen.findByRole("alert");
}

beforeEach(() => resetNavigation());

describe("InvoicePage, a carrier without CPF/CNPJ refuses the retry", () => {
  it("links to the carrier found through the sale's ticket, never to the buyer", async () => {
    const queries = serve(TICKET);
    renderPage(<InvoicePage id={ID} />, {
      membership: restrictedTo("invoice:read", "invoice:create", "sale:read", "partner:update", "freight:read"),
    });

    const alert = await retry();
    expect(alert).toHaveTextContent(MESSAGE);
    const link = await within(alert).findByRole("link", { name: "Completar o cadastro de Transp. Alfa" });
    expect(link).toHaveAttribute("href", expect.stringMatching(/^\/parceiros\/(?!buyer-1$)/));
    expect(within(alert).queryByRole("link", { name: /Empresa B/ })).toBeNull();
    expect(queries).toEqual([`?ticket_id=${TICKET}&per_page=1`]);
  });

  it("shows the default line and reads no freight when the sale has no ticket", async () => {
    const queries = serve(null);
    renderPage(<InvoicePage id={ID} />, {
      membership: restrictedTo("invoice:read", "invoice:create", "sale:read", "partner:update", "freight:read"),
    });

    const alert = await retry();
    expect(alert).toHaveTextContent(ASK_CARRIER);
    expect(within(alert).queryByRole("link")).toBeNull();
    expect(queries).toEqual([]);
  });
});
