import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { invoiceKeys } from "@/lib/records/invoices";
import { anInvoice, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { createTestQueryClient, restrictedTo } from "@/test/render";

import { importKeys } from "../import/import-queries";
import { aBatch } from "../import/test-fixtures";
import { noteMarks } from "../lib/note-import-fields";
import { renderPage } from "../test/helpers";
import { InvoicePage } from "./invoice-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Invoice = ReturnType<typeof anInvoice>;

const ID = "01960000-0000-7000-8000-0000000000e1";

const DRAFT = {
  invoice_id: ID,
  kind: "payable",
  partner: { id: "p1", name: "Agro Insumos Ltda" },
  partner_missing: false,
  installments: [
    { number: 1, due_on: "2026-11-14", amount: 1050000 },
    { number: 2, due_on: "2026-12-14", amount: 1050000 },
  ],
  total: 2100000,
  note_total: 2196000,
  description: "NF-e 4821 – Agro Insumos Ltda",
  note_mark: "verified",
  warnings: { total_differs: true, past_due: null, registered: [], from_producer: false, file_unread: false },
  existing_title: null,
  draft_sha256: "abc",
};

function received(extra: Record<string, unknown> = {}): Invoice {
  return {
    ...anInvoice({
      id: ID,
      direction: "received",
      number: "4821",
      series: null,
      issuer_name: "Agro Insumos Ltda",
      issuer_document: "98765432000110",
      recipient_name: null,
      recipient_document: null,
      operation: null,
      operation_id: null,
      issue: null,
      files: [{ kind: "received_xml", content_type: "application/xml", size: 12_000 }],
    }),
    ...extra,
  };
}

function serve(note: Invoice) {
  server.use(
    http.get("/invoices/{id}", ({ response }) => response(200).json({ data: note })),
    http.get("/invoices", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
  );
}

beforeEach(() => resetNavigation());

describe("note marks (design import.md 10)", () => {
  it("marks a typed note only as Sem XML, although its signature is absent", () => {
    expect(noteMarks(received({ source: "pdf_typed", signature: "absent" }))).toEqual({
      noXml: true,
      unverifiedSignature: false,
    });
  });

  it.each(["invalid", "absent", "valid_unchained"])("warns on an XML note whose signature is %s", (signature) => {
    expect(noteMarks(received({ source: "xml", signature }))).toEqual({ noXml: false, unverifiedSignature: true });
  });

  it.each(["valid", "valid_legacy_chain", "not_checked"])("does not warn on %s", (signature) => {
    expect(noteMarks(received({ source: "xml", signature })).unverifiedSignature).toBe(false);
  });

  it("marks nothing on an issued note or an older note", () => {
    expect(noteMarks({ ...received({ source: "pdf_typed" }), direction: "issued" }).noXml).toBe(false);
    expect(noteMarks(received())).toEqual({ noXml: false, unverifiedSignature: false });
  });
});

describe("InvoicePage: imported received note", () => {
  it("says where the data came from and the signature verdict", async () => {
    serve(
      received({
        source: "xml",
        signature: "invalid",
        signature_problem: "digest_mismatch",
        signature_kept_by_name: null,
        signature_kept_at: "2026-11-02T10:00:00Z",
        protocol: null,
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText("Lidos do XML")).toBeInTheDocument();
    expect(screen.getByText(/Não verificada: mantida por um membro em/)).toBeInTheDocument();
    expect(screen.getByText("Sem protocolo no arquivo")).toBeInTheDocument();
    expect(screen.getAllByText("Assinatura não verificada").length).toBeGreaterThan(0);
  });

  it("shows no signature line for a typed note, only Sem XML", async () => {
    serve(received({ source: "pdf_typed", signature: "absent" }));
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText("Digitados: sem XML")).toBeInTheDocument();
    expect(screen.getAllByText("Sem XML").length).toBeGreaterThan(0);
    expect(screen.queryByText("Assinatura digital")).not.toBeInTheDocument();
    expect(screen.queryByText("Assinatura não verificada")).not.toBeInTheDocument();
  });

  it("reads Sem operação when the note has no link", async () => {
    serve(received({ source: "xml", signature: "valid" }));
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText("Sem operação")).toBeInTheDocument();
  });
});

describe("InvoicePage: contract shapes (ADR 0018 A7)", () => {
  it("reads the protocol as { status, number }", async () => {
    serve(received({ source: "xml", signature: "valid", protocol: { status: 100, number: "135261000000001" } }));
    renderPage(<InvoicePage id={ID} />);

    expect(
      await screen.findByText("Protocolo informado no arquivo (não consultado na SEFAZ): 135261000000001"),
    ).toBeInTheDocument();
  });

  it("does not claim who kept an unverified signature when nobody did", async () => {
    serve(received({ source: "xml", signature: "absent", signature_problem: "absent", signature_kept_by_name: null, signature_kept_at: null }));
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText("Não verificada")).toBeInTheDocument();
    expect(screen.queryByText(/mantida por/)).not.toBeInTheDocument();
  });

  it("names the keeper when the API sends one", async () => {
    serve(received({ source: "xml", signature: "invalid", signature_problem: "digest_mismatch", signature_kept_by_name: "Ana Souza", signature_kept_at: "2026-11-02T10:00:00Z" }));
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText(/Não verificada: mantida por Ana Souza em/)).toBeInTheDocument();
  });

  it("keeps the dash for an issued note without operation", async () => {
    serve({ ...received(), direction: "issued", operation: null, operation_id: null });
    renderPage(<InvoicePage id={ID} />);

    await screen.findByText("Vínculo");
    expect(screen.queryByText("Sem operação")).not.toBeInTheDocument();
  });

  it("hides the create action once the note has a title, even a hidden one", async () => {
    serve(received({ source: "xml", signature: "valid", duplicatas: { state: "read", count: 2, total: 1 }, title: { hidden: true } }));
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText("Esta nota gerou uma conta.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Criar conta/ })).not.toBeInTheDocument();
  });
});

describe("InvoicePage: link suggestion (11.2)", () => {
  const suggestion = {
    kind: "purchase",
    id: "01960000-0000-7000-8000-0000000000f1",
    label: "Compra",
    date: "2026-10-10",
  };

  it("links only when the member presses Vincular", async () => {
    const user = userEvent.setup();
    const bodies: unknown[] = [];
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    serve(received({ source: "xml", signature: "valid", link_suggestion: suggestion }));
    server.use(
      http.patch("/invoices/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: received({ source: "xml", signature: "valid", operation: "purchase", operation_id: suggestion.id }) });
      }),
    );
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(importKeys.batch("b1"), aBatch());
    renderPage(<InvoicePage id={ID} />, { queryClient });

    expect(await screen.findByText("Sugestão de vínculo")).toBeInTheDocument();
    expect(screen.getByText(/mesmo parceiro e mesmo valor/)).toHaveTextContent(
      "Compra · 10/10/2026: mesmo parceiro e mesmo valor.",
    );
    expect(bodies).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Vincular" }));

    await waitFor(() =>
      expect(bodies).toEqual([{ operation: "purchase", operation_id: suggestion.id, expected_operation_id: null }]),
    );
    expect(success).toHaveBeenCalledWith("Nota vinculada.");
    await waitFor(() => expect(queryClient.getQueryState(importKeys.batch("b1"))?.isInvalidated).toBe(true));
    await waitFor(() => expect(screen.queryByText("Sugestão de vínculo")).not.toBeInTheDocument());
    await waitFor(() =>
      expect(document.getElementById("invoice-link-value")?.contains(document.activeElement)).toBe(true),
    );
  });

  it("explains invoice_has_title and keeps the alert", async () => {
    const user = userEvent.setup();
    serve(received({ source: "xml", signature: "valid", link_suggestion: suggestion }));
    server.use(
      http.patch("/invoices/{id}", ({ response }) =>
        response(422).json({ error: { code: "invoice_has_title", message: "x" } }),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    await user.click(await screen.findByRole("button", { name: "Vincular" }));

    expect(await screen.findByText(/Esta nota já gerou uma conta\. Remova a conta/)).toBeInTheDocument();
    expect(screen.getByText("Sugestão de vínculo")).toBeInTheDocument();
  });

  it("says that somebody linked the note first, and Atualizar goes to that link", async () => {
    const user = userEvent.setup();
    const message = "Esta nota já foi ligada. Atualize para ver.";
    serve(received({ source: "xml", signature: "valid", link_suggestion: suggestion }));
    server.use(http.patch("/invoices/{id}", ({ response }) => response(409).json(errorBody("conflict", message))));
    renderPage(<InvoicePage id={ID} />);

    await user.click(await screen.findByRole("button", { name: "Vincular" }));
    expect(await screen.findByText(message)).toBeInTheDocument();
    serve(received({ source: "xml", signature: "valid", operation: "freight", operation_id: "f-maria" }));
    await user.click(screen.getByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(screen.queryByText("Sugestão de vínculo")).not.toBeInTheDocument());
    expect(screen.queryByText(message)).not.toBeInTheDocument();
    await waitFor(() =>
      expect(document.getElementById("invoice-link-value")?.contains(document.activeElement)).toBe(true),
    );
  });

  it("offers Escolher outro as a link to the edit page", async () => {
    serve(received({ source: "xml", signature: "valid", link_suggestion: suggestion }));
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByRole("link", { name: "Escolher outro" })).toHaveAttribute("href", `/fiscal/notas/${ID}/editar`);
  });
});

describe("InvoicePage: duplicatas (11.3)", () => {
  it("draws no section for none or an older note", async () => {
    serve(received({ source: "xml", signature: "valid", duplicatas: { state: "none" } }));
    renderPage(<InvoicePage id={ID} />);

    await screen.findByText("Lidos do XML");
    expect(screen.queryByRole("heading", { name: "Duplicatas" })).not.toBeInTheDocument();
  });

  it("says unreadable duplicatas without an action", async () => {
    serve(received({ source: "xml", signature: "valid", duplicatas: { state: "unreadable" } }));
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText("As duplicatas desta nota não puderam ser lidas.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Criar conta/ })).not.toBeInTheDocument();
  });

  it("links the title the note already generated", async () => {
    serve(
      received({
        source: "xml",
        signature: "valid",
        duplicatas: { state: "read", count: 2, total: 2100000 },
        title: { id: "t1", kind: "payable", description: "NF-e 4821" },
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    const link = await screen.findByRole("link", { name: "NF-e 4821" });
    expect(link).toHaveAttribute("href", "/financeiro/contas-a-pagar/t1");
    expect(screen.queryByRole("button", { name: /Criar conta/ })).not.toBeInTheDocument();
  });

  it("previews the installments, warns of an equal bill and creates the title with the draft hash", async () => {
    const user = userEvent.setup();
    const bodies: unknown[] = [];
    serve(
      received({
        source: "xml",
        signature: "valid",
        duplicatas: { state: "read", count: 2, total: 2100000 },
        title: null,
      }),
    );
    server.use(
      rawHttp.get("*/fiscal-notes/:id/title-draft", () => HttpResponse.json({ data: DRAFT })),
      rawHttp.post("*/titles/from-fiscal-note", async ({ request }) => {
        bodies.push(await request.json());
        if (bodies.length === 1) {
          return HttpResponse.json(
            {
              error: {
                code: "possible_duplicate_title",
                message: "Já existe uma conta igual a esta.",
                duplicates: [{ id: "t1", description: "Adubo", amount: 2100000, due_on: "2026-11-14" }],
              },
            },
            { status: 409 },
          );
        }
        server.use(
          http.get("/invoices/{id}", ({ response }) =>
            response(200).json({
              data: received({
                source: "xml",
                signature: "valid",
                duplicatas: { state: "read", count: 2, total: 2100000 },
                title: { id: "t9", kind: "payable", description: "NF-e 4821" },
              }),
            }),
          ),
        );
        return HttpResponse.json({ created: true, data: { id: "t9" } }, { status: 201 });
      }),
    );
    renderPage(
      <InvoicePage
        id={ID}
        renderCategory={({ id, onChange }) => (
          <button id={id} type="button" onClick={() => onChange("cat-1")}>
            Escolher categoria de teste
          </button>
        )}
      />,
    );

    await user.click(await screen.findByRole("button", { name: "Criar conta a pagar a partir das duplicatas" }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByText(/A soma das parcelas/)).toBeInTheDocument();
    expect(within(dialog).getByRole("table", { name: "Parcelas das duplicatas" })).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await user.click(within(dialog).getByRole("button", { name: /Categoria/ }));
    await user.click(within(dialog).getByRole("button", { name: "Criar conta a pagar" }));

    const warning = await screen.findByRole("alertdialog", { name: "Esta conta parece repetida" });
    expect(within(warning).getByText(/^Adubo: /)).toBeInTheDocument();
    await user.click(within(warning).getByRole("button", { name: "Salvar assim mesmo" }));

    const body = { invoice_id: ID, category_id: "cat-1", draft_sha256: "abc" };
    await waitFor(() => expect(bodies).toEqual([body, { ...body, confirm_duplicate: true }]));
    expect(await screen.findByRole("link", { name: "NF-e 4821" })).toHaveFocus();
  });

  it.each([
    {
      who: "sends who registers purchases to Compras de insumos on a bill to pay",
      kind: "payable",
      permissions: ["input_purchase:create"],
      ending:
        "O estoque não muda. Se o item entra no estoque, registre antes em Compras de insumos e ligue a nota; não crie a conta aqui.",
    },
    {
      who: "tells who doesn't register purchases to ask for it on a bill to pay",
      kind: "payable",
      permissions: [],
      ending:
        "O estoque não muda. Se o item entra no estoque, não crie a conta aqui: peça a quem pode registrar em Compras de insumos e ligar a nota.",
    },
    {
      who: "says nothing of the stock's purchase on a bill to receive",
      kind: "receivable",
      permissions: ["input_purchase:create"],
      ending: "O estoque não muda.",
    },
  ])("$who", async ({ kind, permissions, ending }) => {
    serve(
      received({ source: "xml", signature: "valid", duplicatas: { state: "read", count: 2, total: 2100000 }, title: null }),
    );
    server.use(rawHttp.get("*/fiscal-notes/:id/title-draft", () => HttpResponse.json({ data: { ...DRAFT, kind } })));
    renderPage(<InvoicePage id={ID} renderCategory={() => null} />, {
      membership: restrictedTo("invoice:read", "title:create", ...permissions),
    });

    await userEvent.click(await screen.findByRole("button", { name: /a partir das duplicatas$/ }));

    const note = await screen.findByText(/^Cria só a conta, com estas parcelas\./);
    expect(note.textContent).toBe(`Cria só a conta, com estas parcelas. ${ending}`);
  });

  it.each(["possible_duplicate_title", "fiscal_note_unread"])(
    "shows what may be the same bill, the producer and the lost file, and asks before creating on %s",
    async (code) => {
      const user = userEvent.setup();
      const bodies: unknown[] = [];
      serve(
        received({
          source: "xml",
          signature: "valid",
          duplicatas: { state: "read", count: 2, total: 2100000 },
          title: null,
        }),
      );
      server.use(
        rawHttp.get("*/fiscal-notes/:id/title-draft", () =>
          HttpResponse.json({
            data: {
              ...DRAFT,
              warnings: {
                ...DRAFT.warnings,
                registered: [
                  { kind: "purchase", id: "c1", label: "Compra de 10/11/2026", date: "2026-11-10", amount: 2196000 },
                  { kind: "title", id: "t1", label: "Adubo", date: "2026-11-12", amount: 2100000 },
                  { kind: "freight", id: null, label: null, date: "2026-11-13", amount: 2100000 },
                ],
                from_producer: true,
                file_unread: true,
              },
            },
          }),
        ),
        rawHttp.post("*/titles/from-fiscal-note", async ({ request }) => {
          bodies.push(await request.json());
          return bodies.length === 1
            ? HttpResponse.json({ error: { code, message: "Confira a nota antes de salvar." } }, { status: 409 })
            : HttpResponse.json({ created: true, data: { id: "t9" } }, { status: 201 });
        }),
      );
      renderPage(
        <InvoicePage
          id={ID}
          renderCategory={({ id, onChange }) => (
            <button id={id} type="button" onClick={() => onChange("cat-1")}>
              Escolher categoria de teste
            </button>
          )}
        />,
      );

      await user.click(await screen.findByRole("button", { name: "Criar conta a pagar a partir das duplicatas" }));
      const dialog = await screen.findByRole("dialog");
      expect(await within(dialog).findByText(/^Compra de 10\/11\/2026: R\$\s21\.960,00$/)).toBeInTheDocument();
      expect(within(dialog).getByText(/^Adubo: R\$\s21\.000,00, lançada em 12\/11\/2026$/)).toBeInTheDocument();
      expect(
        within(dialog).getByText(/^Um registro que você não pode ver: R\$\s21\.000,00, de 13\/11\/2026$/),
      ).toBeInTheDocument();
      expect(within(dialog).getByText(/sem o desconto do Funrural/)).toBeInTheDocument();
      expect(within(dialog).getByText(/Não foi possível ler o arquivo guardado/)).toBeInTheDocument();
      expect(within(dialog).queryByText(/Compras de insumos/)).toBeNull();

      await user.click(within(dialog).getByRole("button", { name: /Categoria/ }));
      await user.click(within(dialog).getByRole("button", { name: "Criar conta a pagar" }));

      const question = await screen.findByRole("alertdialog", { name: "Confira antes de criar a conta" });
      expect(within(question).getByText("Confira a nota antes de salvar.")).toBeInTheDocument();
      await user.click(within(question).getByRole("button", { name: "Salvar assim mesmo" }));

      const body = { invoice_id: ID, category_id: "cat-1", draft_sha256: "abc" };
      await waitFor(() => expect(bodies).toEqual([body, { ...body, confirm_duplicate: true }]));
    },
  );
});

describe("InvoicePage: a bill refused because the note already has a purchase (11.4)", () => {
  it("says so and reads the note again, so the page behind has the purchase", async () => {
    const user = userEvent.setup();
    const read = {
      source: "xml",
      signature: "valid",
      duplicatas: { state: "read", count: 2, total: 2100000 },
      title: null,
    };
    let note = received(read);
    server.use(
      http.get("/invoices/{id}", ({ response }) => response(200).json({ data: note })),
      http.get("/invoices", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
      rawHttp.get("*/fiscal-notes/:id/title-draft", () => HttpResponse.json({ data: DRAFT })),
      rawHttp.post("*/titles/from-fiscal-note", () => {
        const purchase = { id: "p1", purchased_on: "2026-11-10", status: "pending", opened_from_note: false };
        note = received({ ...read, operation: "purchase", operation_id: "p1", purchase });
        return HttpResponse.json(
          { error: { code: "invoice_operation_has_title", message: "Texto do servidor." } },
          { status: 422 },
        );
      }),
    );
    renderPage(
      <InvoicePage
        id={ID}
        renderCategory={({ id, onChange }) => (
          <button id={id} type="button" onClick={() => onChange("cat-1")}>
            Escolher categoria de teste
          </button>
        )}
      />,
    );

    await user.click(await screen.findByRole("button", { name: "Criar conta a pagar a partir das duplicatas" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(await within(dialog).findByRole("button", { name: /Categoria/ }));
    await user.click(within(dialog).getByRole("button", { name: "Criar conta a pagar" }));

    expect(
      await within(dialog).findByText("Esta nota já tem uma compra, uma venda ou um frete, que já gerou a conta."),
    ).toBeInTheDocument();
    expect(await screen.findByText("Compra de 10/11/2026")).toBeInTheDocument();
    expect(screen.queryByText("Sem operação")).toBeNull();
    expect(dialog).toBeInTheDocument();
  });
});

describe("InvoicePage: the partner form and back (11.4)", () => {
  const withDuplicatas = received({
    source: "xml",
    signature: "valid",
    duplicatas: { state: "read", count: 1, total: 2196000 },
    title: null,
  });

  it("sends whoever may register to the partner form, with only the note's id", async () => {
    serve(withDuplicatas);
    server.use(
      rawHttp.get("*/fiscal-notes/:id/title-draft", () =>
        HttpResponse.json({
          data: {
            invoice_id: ID,
            kind: "payable",
            partner: null,
            partner_missing: true,
            installments: [{ number: 1, due_on: "2026-11-14", amount: 2196000 }],
            total: 2196000,
            note_total: 2196000,
            description: "NF-e 4821 – Agro Insumos Ltda",
            note_mark: "verified",
            warnings: { total_differs: false, past_due: null, registered: [], from_producer: false, file_unread: false },
            existing_title: null,
            draft_sha256: "abc",
          },
        }),
      ),
    );
    renderPage(<InvoicePage id={ID} renderCategory={() => null} />);
    await userEvent.click(await screen.findByRole("button", { name: "Criar conta a pagar a partir das duplicatas" }));

    expect(await screen.findByRole("link", { name: "Cadastrar parceiro" })).toHaveAttribute(
      "href",
      `/parceiros/novo?nota=${ID}&retorno=/fiscal/notas/${ID}`,
    );
  });

  it("says that he was registered, reads the note again and clears the address", async () => {
    let reads = 0;
    serve(withDuplicatas);
    server.use(
      http.get("/invoices/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: withDuplicatas });
      }),
    );
    const queryClient = createTestQueryClient();
    queryClient.setDefaultOptions({ queries: { retry: false, staleTime: Infinity } });
    queryClient.setQueryData(invoiceKeys.detail(ID), withDuplicatas);
    setLocation(`/fiscal/notas/${ID}`, "parceiro=p1");
    renderPage(<InvoicePage id={ID} />, { queryClient });

    expect(await screen.findByText("Parceiro cadastrado.")).toBeInTheDocument();
    expect(router.replace).toHaveBeenCalledWith(`/fiscal/notas/${ID}`);
    await waitFor(() => expect(reads).toBe(1));
  });

  it("says nothing when it comes back without a partner", async () => {
    serve(withDuplicatas);
    renderPage(<InvoicePage id={ID} />);

    await screen.findByText("Lidos do XML");
    expect(screen.queryByText("Parceiro cadastrado.")).not.toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
  });
});
