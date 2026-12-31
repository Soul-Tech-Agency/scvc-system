import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, expect, it, vi } from "vitest";

import { aCategory } from "@/features/finance/test/factories";
import { serveCategories } from "@/features/finance/test/helpers";
import { renderPage } from "@/features/fiscal/test/helpers";
import { anInvoice, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { InvoiceRoute } from "./invoice-route";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const note = anInvoice({
  direction: "received",
  operation: null,
  operation_id: null,
  issue: null,
  source: "xml",
  signature: "valid",
  duplicatas: { state: "read", count: 1, total: 2_196_000 },
});

beforeEach(() => resetNavigation());

it("takes the person to the category left empty in the bill made from the duplicatas", async () => {
  serveCategories([aCategory()]);
  server.use(
    http.get("/invoices/{id}", ({ response }) => response(200).json({ data: note })),
    http.get("/invoices", ({ response }) => response(200).json(pageOf([]))),
    rawHttp.get("*/fiscal-notes/:id/title-draft", () =>
      HttpResponse.json({
        data: {
          invoice_id: note.id,
          kind: "payable",
          partner: { id: "p1", name: "Agro Insumos Ltda" },
          partner_missing: false,
          installments: [{ number: 1, due_on: "2026-11-14", amount: 2_196_000 }],
          total: 2_196_000,
          note_total: 2_196_000,
          description: "NF-e 4821 – Agro Insumos Ltda",
          note_mark: "verified",
          warnings: { total_differs: false, past_due: null, registered: [], from_producer: false, file_unread: false },
          existing_title: null,
          draft_sha256: "abc",
        },
      }),
    ),
  );
  renderPage(<InvoiceRoute id={note.id} />);

  await userEvent.click(await screen.findByRole("button", { name: "Criar conta a pagar a partir das duplicatas" }));
  const dialog = await screen.findByRole("dialog");
  const category = await within(dialog).findByRole("combobox", { name: "Categoria" });
  await userEvent.click(within(dialog).getByRole("button", { name: "Criar conta a pagar" }));

  expect(await within(dialog).findByText("Escolha a categoria.")).toBeInTheDocument();
  await waitFor(() => expect(category).toHaveFocus());
});
