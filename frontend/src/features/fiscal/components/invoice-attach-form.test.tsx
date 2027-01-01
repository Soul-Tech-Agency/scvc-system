import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { invoiceKeys } from "@/lib/records/invoices";
import { anInvoice, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { ALREADY_IN_SYSTEM, SERVER_CONFLICT_MESSAGE, duplicateNote } from "../test/duplicate-note";
import { aPurchase } from "../test/factories";
import { renderPage } from "../test/helpers";
import { InvoiceAttachPage, InvoiceEditPage } from "./invoice-attach-form";

vi.hoisted(async () => {
  const { installNodeMultipart } = await import("@/test/node-multipart");
  await installNodeMultipart();
});

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const VALID_KEY = "35261011222333000181550010000000121000000120";
const attached = anInvoice({ id: "new-note", direction: "received", issue: null });
const purchase = aPurchase();

const LINK_STEP = "A que se refere (opcional)";

function serveAttach(reply?: () => Response) {
  const forms: FormData[] = [];
  server.use(
    http.post("/invoices", async ({ request, response }) => {
      forms.push(await request.formData());
      return reply ? reply() : response(201).json({ data: attached, ignored: [], restored: false });
    }),
  );
  return forms;
}

function partsOf(form: FormData): Record<string, string> {
  const parts: Record<string, string> = {};
  form.forEach((value, key) => {
    parts[key] = typeof value === "string" ? value : `file:${(value as File).name}`;
  });
  return parts;
}

const stepHeading = (name: string) => screen.findByRole("heading", { level: 2, name });

async function continueTo(name: string) {
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await stepHeading(name);
}

async function chooseXml(name = "nf.xml") {
  await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File(["<nfe/>"], name));
}

async function choosePdf(name = "nf.pdf") {
  await userEvent.upload(await screen.findByLabelText("PDF da nota (opcional)"), new File(["%PDF"], name));
}

async function choosePurchase(name: RegExp) {
  await userEvent.click(screen.getByRole("combobox", { name: "Compra de grão" }));
  await userEvent.click(await screen.findByRole("option", { name }));
}

beforeEach(() => {
  resetNavigation();
  server.use(http.get("/invoices", ({ response }) => response(200).json(pageOf([]))));
});

describe("InvoiceAttachPage", () => {
  it("shows ForbiddenState without invoice:create", () => {
    renderPage(<InvoiceAttachPage />, { membership: restrictedTo("invoice:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("asks for a file first, then for the data of the note step by step", async () => {
    serveAttach();
    renderPage(<InvoiceAttachPage />);

    await stepHeading("Arquivos");
    expect(screen.getByText("Etapa 1 de 4")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Envie o XML, o PDF ou os dois.")).toBeInTheDocument();
    expect(screen.queryByText("Informe o número da nota.")).toBeNull();

    await choosePdf();
    await continueTo("A nota");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Informe a chave de acesso.")).toBeInTheDocument();
    expect(screen.getByText("Informe o número da nota.")).toBeInTheDocument();
    expect(screen.queryByText("Informe o nome de quem emitiu a nota.")).toBeNull();

    await userEvent.type(screen.getByRole("textbox", { name: "Chave de acesso" }), VALID_KEY);
    await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "4821");
    await continueTo("Emitente e valor");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Informe o nome de quem emitiu a nota.")).toBeInTheDocument();
    expect(screen.getByText("Informe um CPF ou CNPJ.")).toBeInTheDocument();
    expect(screen.getByText("Informe uma data.")).toBeInTheDocument();
    expect(screen.getByText("Informe o valor total.")).toBeInTheDocument();
  });

  it("sends only the XML when there is one, and opens the note", async () => {
    const success = vi.spyOn(notify, "success");
    const forms = serveAttach();
    renderPage(<InvoiceAttachPage />);

    await chooseXml();

    expect(
      screen.getByText("Vamos ler os dados da nota no XML. Se houver diferença com o que está no sistema, avisamos."),
    ).toBeInTheDocument();
    expect(screen.getByText("Etapa 1 de 2")).toBeInTheDocument();
    await continueTo(LINK_STEP);
    expect(screen.queryByRole("textbox", { name: "Número" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota anexada."));
    expect(partsOf(forms[0])).toEqual({ xml: "file:nf.xml" });
    expect(router.push).toHaveBeenCalledWith("/fiscal/notas/new-note");
  });

  it("sends the typed data with a PDF and the chosen purchase", async () => {
    const forms = serveAttach();
    server.use(http.get("/purchases", ({ response }) => response(200).json(pageOf([purchase], 50))));
    renderPage(<InvoiceAttachPage />);

    await choosePdf("nf-4821.pdf");
    await continueTo("A nota");
    await userEvent.click(screen.getByRole("radio", { name: "NF-e" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Chave de acesso" }), VALID_KEY);
    await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "4821");
    await userEvent.type(screen.getByRole("textbox", { name: "Série (opcional)" }), "1");
    await continueTo("Emitente e valor");
    await userEvent.type(screen.getByRole("textbox", { name: "Nome de quem emitiu" }), "Agro Insumos Ltda");
    await userEvent.type(screen.getByRole("textbox", { name: "CPF ou CNPJ de quem emitiu" }), "11222333000181");
    await userEvent.type(screen.getByRole("textbox", { name: "Data da nota" }), "14102026");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "2196000");
    await continueTo(LINK_STEP);
    await userEvent.click(screen.getByRole("combobox", { name: "A que a nota se refere (opcional)" }));
    await userEvent.click(await screen.findByRole("option", { name: "Compra de grão" }));
    await userEvent.click(screen.getByRole("combobox", { name: "Compra de grão" }));
    const option = await screen.findByRole("option", { name: /Compra de Soja · Ana/ });
    expect(screen.getByText("Mostrando as 50 mais recentes. Digite para filtrar.")).toBeInTheDocument();
    await userEvent.click(option);
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await waitFor(() => expect(forms).toHaveLength(1));
    expect(partsOf(forms[0])).toEqual({
      pdf: "file:nf-4821.pdf",
      kind: "nfe",
      access_key: VALID_KEY,
      number: "4821",
      series: "1",
      issuer_name: "Agro Insumos Ltda",
      issuer_document: "11222333000181",
      issued_on: "2026-10-14",
      total: "2196000",
      operation: "purchase",
      operation_id: purchase.id,
    });
  });

  it("checks the access key's digit before sending", async () => {
    serveAttach();
    renderPage(<InvoiceAttachPage />);

    await choosePdf();
    await continueTo("A nota");
    const key = screen.getByRole("textbox", { name: "Chave de acesso" });
    await userEvent.type(key, `${VALID_KEY.slice(0, 43)}9`);
    await userEvent.tab();
    expect(await screen.findByText("Chave de acesso inválida. Confira os números.")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("radio", { name: "Outra" }));
    expect(screen.getByRole("textbox", { name: "Chave de acesso (opcional)" })).toBeInTheDocument();
  });

  it("starts from the operation in the URL and goes back to it", async () => {
    serveAttach();
    server.use(http.get("/purchases/{id}", ({ response }) => response(200).json({ data: purchase })));
    renderPage(
      <InvoiceAttachPage operation="purchase" operationId={purchase.id} returnPath="/comercial/compras/p1" />,
    );

    await stepHeading("Arquivos");
    await chooseXml();
    await continueTo(LINK_STEP);
    expect(await screen.findByText("Compra de Soja · Ana · 12/10/2026")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/comercial/compras/p1"));
  });

  it("lets the preset link be changed", async () => {
    server.use(
      http.get("/purchases/{id}", ({ response }) => response(200).json({ data: purchase })),
      http.get("/purchases", ({ response }) => response(200).json(pageOf([purchase], 50))),
    );
    renderPage(<InvoiceAttachPage operation="purchase" operationId={purchase.id} />);

    await chooseXml();
    await continueTo(LINK_STEP);
    await userEvent.click(await screen.findByRole("button", { name: "Trocar" }));
    expect(screen.getByRole("combobox", { name: "Compra de grão" })).toHaveTextContent("Compra de Soja · Ana");
  });

  it("says when it doesn't find the sale of the address", async () => {
    server.use(http.get("/sales/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))));
    renderPage(<InvoiceAttachPage operation="sale" operationId="gone" />);

    await chooseXml();
    await continueTo(LINK_STEP);
    expect(await screen.findByText("Não encontramos esta venda nesta companhia.")).toBeInTheDocument();
  });

  it("ignores a return path that is not relative", async () => {
    serveAttach();
    renderPage(<InvoiceAttachPage returnPath="https://evil.example" />);

    await chooseXml();
    await continueTo(LINK_STEP);
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/fiscal/notas/new-note"));
  });

  it("puts a refused XML under its field, back on the step of the files", async () => {
    serveAttach(() =>
      Response.json(errorBody("invalid", "O XML não é uma NF-e nem um CT-e.", "xml"), { status: 422 }),
    );
    renderPage(<InvoiceAttachPage />);

    await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File(["<x/>"], "nf.xml"));
    await continueTo(LINK_STEP);
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await stepHeading("Arquivos");
    expect(await screen.findByText("O XML não é uma NF-e nem um CT-e.")).toBeInTheDocument();
  });

  it("says how to link a note that is already in the system, not the server's general text", async () => {
    serveAttach(duplicateNote);
    renderPage(<InvoiceAttachPage />);

    await chooseXml();
    await continueTo(LINK_STEP);
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(ALREADY_IN_SYSTEM);
    expect(screen.queryByText(SERVER_CONFLICT_MESSAGE)).not.toBeInTheDocument();
    expect(within(alert).getByRole("link", { name: "Procurar na lista de notas" })).toHaveAttribute(
      "href",
      "/fiscal/notas",
    );
    expect(screen.getAllByRole("alert")).toHaveLength(1);
  });

  it("refuses a file with the wrong ending", async () => {
    renderPage(<InvoiceAttachPage />);

    await userEvent.upload(await screen.findByLabelText("PDF da nota (opcional)"), new File(["x"], "nota.txt"), {
      applyAccept: false,
    });
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    expect(await screen.findByText("Use o arquivo PDF da nota, com final .pdf.")).toBeInTheDocument();
  });

  it("says when the member may not read the list of a kind", async () => {
    renderPage(<InvoiceAttachPage />, { membership: restrictedTo("invoice:create", "purchase:read") });

    await chooseXml();
    await continueTo(LINK_STEP);
    await userEvent.click(await screen.findByRole("combobox", { name: "A que a nota se refere (opcional)" }));
    await userEvent.click(await screen.findByRole("option", { name: "Frete" }));

    expect(screen.getByText("Você não tem permissão para ver os fretes.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "A que a nota se refere (opcional)" })).toHaveTextContent(
      "Sem vínculo",
    );
  });
});

describe("InvoiceEditPage", () => {
  const withXml = anInvoice({
    id: "r1",
    direction: "received",
    number: "4821",
    issue: null,
    operation: "purchase",
    operation_id: purchase.id,
    files: [{ kind: "received_xml", content_type: "application/xml", size: 12_000 }],
  });

  function serveNote(invoice: ReturnType<typeof anInvoice>) {
    const bodies: unknown[] = [];
    server.use(
      http.get("/invoices/{id}", ({ response }) => response(200).json({ data: invoice })),
      http.get("/purchases/{id}", ({ response }) => response(200).json({ data: purchase })),
      http.get("/purchases", ({ response }) => response(200).json(pageOf([purchase], 50))),
      http.patch("/invoices/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: invoice });
      }),
    );
    return bodies;
  }

  it("redirects an issued note to its page", async () => {
    serveNote(anInvoice({ id: "i1" }));
    renderPage(<InvoiceEditPage id="i1" />);

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/fiscal/notas/i1"));
  });

  it("edits only the link of a note read from its XML, on one page with sections", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = serveNote(withXml);
    renderPage(<InvoiceEditPage id="r1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Editar a nota 4821" })).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent)).toEqual([
      "Arquivos",
      "A que se refere (opcional)",
    ]);
    expect(screen.queryByText(/Etapa \d de \d/)).toBeNull();
    expect(screen.queryByRole("button", { name: "Continuar" })).toBeNull();
    expect(screen.getByText(/^Os arquivos não mudam\./)).toHaveTextContent(
      "Os arquivos não mudam. Para incluir ou confirmar o XML, use Importar notas. Se é a nota errada, remova-a e anexe a certa.",
    );
    expect(screen.getByRole("link", { name: "Importar notas" })).toHaveAttribute("href", "/fiscal/importar");
    expect(screen.queryByRole("textbox", { name: "Número" })).toBeNull();
    await userEvent.click(screen.getByRole("combobox", { name: "A que a nota se refere (opcional)" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sem vínculo" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([{ operation: null, operation_id: null, expected_operation_id: purchase.id }]);
    expect(router.push).toHaveBeenCalledWith("/fiscal/notas/r1");
  });

  it("opens with the purchase it came from already chosen, links it and goes back there", async () => {
    const bodies = serveNote({ ...withXml, operation: null, operation_id: null });
    renderPage(
      <InvoiceEditPage id="r1" operation="purchase" operationId={purchase.id} returnPath="/comercial/compras/p1" />,
    );

    expect(await screen.findByText("Compra de Soja · Ana · 12/10/2026")).toBeInTheDocument();
    expect(screen.getByText("Salve para ligar esta nota à compra.").closest("[role='status']")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/comercial/compras/p1"));
    expect(bodies).toEqual([{ operation: "purchase", operation_id: purchase.id, expected_operation_id: null }]);
  });

  it("stops saying that saving links it once something else is chosen", async () => {
    serveNote({ ...withXml, operation: null, operation_id: null });
    renderPage(<InvoiceEditPage id="r1" operation="purchase" operationId={purchase.id} />);

    expect(await screen.findByText("Salve para ligar esta nota à compra.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Trocar" }));
    await userEvent.click(screen.getByRole("combobox", { name: "A que a nota se refere (opcional)" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sem vínculo" }));
    expect(screen.queryByText("Salve para ligar esta nota à compra.")).not.toBeInTheDocument();
  });

  it("says before saving that it doesn't find the purchase of the address, and asks for another", async () => {
    const bodies = serveNote({ ...withXml, operation: null, operation_id: null });
    server.use(
      http.get("/purchases/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    renderPage(<InvoiceEditPage id="r1" operation="purchase" operationId="gone" />);

    expect(await screen.findByText("Não encontramos esta compra nesta companhia.")).toBeInTheDocument();
    expect(screen.queryByText(/^Salve para ligar/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Trocar" }));
    expect(screen.getByRole("combobox", { name: "Compra de grão" })).toHaveTextContent("Escolha a compra");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Escolha a que a nota se refere, ou deixe sem vínculo.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("never changes the link a note already has because of the address", async () => {
    serveNote(withXml);
    renderPage(<InvoiceEditPage id="r1" operation="freight" operationId="f1" />);

    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Compra de grão" })).toHaveTextContent("Compra de Soja · Ana"),
    );
    expect(screen.queryByText(/^Salve para ligar/)).not.toBeInTheDocument();
  });

  it("edits the typed fields of a note without XML", async () => {
    const bodies = serveNote({ ...withXml, files: [{ kind: "received_pdf", content_type: "application/pdf", size: 9 }] });
    renderPage(<InvoiceEditPage id="r1" />);

    const number = await screen.findByRole("textbox", { name: "Número" });
    expect(screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent)).toEqual([
      "Arquivos",
      "A nota",
      "Emitente e valor",
      "A que se refere (opcional)",
    ]);
    await userEvent.clear(number);
    await userEvent.type(number, "4822");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ number: "4822" }]));
  });

  async function openAndLinkElsewhere(files: typeof withXml.files) {
    const bodies = serveNote({ ...withXml, operation: null, operation_id: null, files });
    const { queryClient } = renderPage(<InvoiceEditPage id="r1" />);
    await screen.findByRole("combobox", { name: "A que a nota se refere (opcional)" });
    server.use(
      http.get("/invoices/{id}", ({ response }) =>
        response(200).json({ data: { ...withXml, operation_id: "01960000-0000-7000-8000-000000000299", files } }),
      ),
    );
    await act(() => queryClient.invalidateQueries({ queryKey: invoiceKeys.detail("r1") }));
    return bodies;
  }

  it("says which link the form showed, not the one read behind it", async () => {
    const bodies = await openAndLinkElsewhere(withXml.files);

    await userEvent.click(screen.getByRole("combobox", { name: "A que a nota se refere (opcional)" }));
    await userEvent.click(await screen.findByRole("option", { name: "Compra de grão" }));
    await choosePurchase(/Compra de Soja · Ana/);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() =>
      expect(bodies).toEqual([{ operation: "purchase", operation_id: purchase.id, expected_operation_id: null }]),
    );
  });

  it("leaves alone the link somebody made meanwhile when only the number changes", async () => {
    const bodies = await openAndLinkElsewhere([{ kind: "received_pdf", content_type: "application/pdf", size: 9 }]);

    const number = screen.getByRole("textbox", { name: "Número" });
    await userEvent.clear(number);
    await userEvent.type(number, "4822");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ number: "4822" }]));
  });

  it("shows the summary of a form with more than 8 fields when a note without XML fails to save", async () => {
    const bodies = serveNote({ ...withXml, files: [{ kind: "received_pdf", content_type: "application/pdf", size: 9 }] });
    renderPage(<InvoiceEditPage id="r1" />);

    await userEvent.clear(await screen.findByRole("textbox", { name: "Número" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Corrija os campos marcados para continuar.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("keeps the summary of fields hidden when a note with a received XML fails to save", async () => {
    serveNote(withXml);
    const sent: unknown[] = [];
    server.use(
      http.patch("/invoices/{id}", async ({ request }) => {
        sent.push(await request.json());
        return Response.json(errorBody("invalid", "Vínculo inválido.", "operation_id"), { status: 422 });
      }),
    );
    renderPage(<InvoiceEditPage id="r1" />);

    await userEvent.click(await screen.findByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(sent).toHaveLength(1));
    expect(await screen.findByText("Vínculo inválido.")).toBeInTheDocument();
    expect(screen.queryByText("Corrija os campos marcados para continuar.")).toBeNull();
  });

  describe("the purchase of the note (#154, AC-6, AC-42 and AC-47)", () => {
    const HAS_PURCHASE = "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra.";
    const fromNote = { id: purchase.id, purchased_on: "2026-10-28", status: "pending", opened_from_note: true };
    const pdfOnly = [{ kind: "received_pdf", content_type: "application/pdf", size: 9 }];
    const free = { operation: null, operation_id: null, purchase: null };
    const noteWith = (extra: Record<string, unknown>): typeof withXml => ({ ...withXml, ...extra });
    const linkField = () => screen.queryByRole("combobox", { name: "A que a nota se refere (opcional)" });

    it("starts on Compra de grão, with no purchase chosen, when the address says only that", async () => {
      const bodies = serveNote(noteWith(free));
      renderPage(<InvoiceEditPage id="r1" operation="purchase" />);

      expect(await screen.findByRole("combobox", { name: "Compra de grão" })).toHaveTextContent("Escolha a compra");
      expect(screen.queryByText(/^Salve para ligar/)).toBeNull();
      await choosePurchase(/Compra de Soja · Ana/);
      await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

      await waitFor(() =>
        expect(bodies).toEqual([{ operation: "purchase", operation_id: purchase.id, expected_operation_id: null }]),
      );
    });

    it("starts without a link for who can't read the purchases", async () => {
      serveNote(noteWith(free));
      renderPage(<InvoiceEditPage id="r1" operation="purchase" />, {
        membership: restrictedTo("invoice:read", "invoice:update"),
      });

      await screen.findByRole("button", { name: "Salvar" });
      expect(linkField()).toHaveTextContent("Sem vínculo");
    });

    it("keeps the link to the purchase opened from the note, and saves the rest", async () => {
      const bodies = serveNote(noteWith({ purchase: fromNote, files: pdfOnly }));
      renderPage(<InvoiceEditPage id="r1" operation="freight" operationId="f1" />);

      expect(await screen.findByText(HAS_PURCHASE)).toBeInTheDocument();
      expect(screen.getByRole("heading", { level: 2, name: "A que se refere" })).toBeInTheDocument();
      expect(screen.getByText("Compra de 28/10/2026")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "Ver a compra" })).toHaveAttribute(
        "href",
        `/comercial/compras/${purchase.id}`,
      );
      expect(linkField()).toBeNull();
      await userEvent.clear(screen.getByRole("textbox", { name: "Número" }));
      await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "4822");
      await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

      await waitFor(() => expect(bodies).toEqual([{ number: "4822" }]));
    });

    it.each<[string, string[], string]>([
      ["undo it", ["input_purchase:read", "movement:read", "movement:create"], HAS_PURCHASE],
      [
        "only see it",
        ["input_purchase:read"],
        "Esta nota já tem uma compra. Para usar a nota de novo, peça a quem pode estornar a compra.",
      ],
    ])("keeps and links only the purchase of supplies opened from the note, for who can %s (#184, AC-16)", async (_who, permissions, text) => {
      const bodies = serveNote(noteWith({ ...free, input_purchase: { ...fromNote, id: "ip1", status: "registered" } }));
      renderPage(<InvoiceEditPage id="r1" operation="purchase" operationId="p-other" />, {
        membership: restrictedTo("invoice:read", "invoice:update", ...permissions),
      });

      expect(await screen.findByText(text)).toBeInTheDocument();
      expect(screen.getByText("Compra de insumos de 28/10/2026")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "Ver a compra" })).toHaveAttribute(
        "href",
        "/financeiro/compras-de-insumos/ip1",
      );
      expect(linkField()).toBeNull();
      await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

      await waitFor(() =>
        expect(bodies).toEqual([{ operation: "input_purchase", operation_id: "ip1", expected_operation_id: null }]),
      );
    });

    it("links a note imported again only to its own purchase, whatever the address says", async () => {
      const bodies = serveNote(noteWith({ ...free, purchase: fromNote }));
      renderPage(<InvoiceEditPage id="r1" operation="purchase" operationId="p-other" />);

      expect(await screen.findByText("Salve para ligar esta nota à compra.")).toBeInTheDocument();
      expect(linkField()).toBeNull();
      await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

      await waitFor(() =>
        expect(bodies).toEqual([{ operation: "purchase", operation_id: purchase.id, expected_operation_id: null }]),
      );
    });

    it("shows why the server refused the link to its own purchase", async () => {
      serveNote(noteWith({ ...free, purchase: fromNote }));
      server.use(
        http.patch("/invoices/{id}", ({ response }) =>
          response(422).json(errorBody("invalid", "Vínculo inválido.", "operation_id")),
        ),
      );
      renderPage(<InvoiceEditPage id="r1" />);

      await userEvent.click(await screen.findByRole("button", { name: "Salvar" }));

      expect(await screen.findByText("Vínculo inválido.")).toBeInTheDocument();
    });

    it.each([
      ["linked by hand", { ...fromNote, opened_from_note: false }],
      ["canceled", { ...fromNote, status: "canceled" }],
    ])("lets the link to a purchase %s be changed", async (_case, linked) => {
      serveNote(noteWith({ purchase: linked }));
      renderPage(<InvoiceEditPage id="r1" />);

      await screen.findByRole("button", { name: "Salvar" });
      expect(linkField()).toHaveTextContent("Compra de grão");
      expect(screen.queryByText(HAS_PURCHASE)).toBeNull();
    });

    it("says that somebody registered a purchase from the note meanwhile, and Atualizar shows it", async () => {
      serveNote(noteWith(free));
      server.use(
        http.patch("/invoices/{id}", ({ response }) =>
          response(422).json(errorBody("invoice_has_purchase", HAS_PURCHASE)),
        ),
      );
      renderPage(<InvoiceEditPage id="r1" operation="purchase" operationId={purchase.id} />);

      await userEvent.click(await screen.findByRole("button", { name: "Salvar" }));
      const alert = await screen.findByRole("alert");
      expect(alert).toHaveTextContent(HAS_PURCHASE);
      serveNote(noteWith({ ...free, purchase: { ...fromNote, id: "p-new" } }));
      await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));

      expect(await screen.findByRole("link", { name: "Ver a compra" })).toHaveAttribute(
        "href",
        "/comercial/compras/p-new",
      );
      expect(screen.queryByRole("alert")).toBeNull();
      expect(linkField()).toBeNull();
    });
  });

  it("is read-only without invoice:update", async () => {
    serveNote(withXml);
    renderPage(<InvoiceEditPage id="r1" />, { membership: restrictedTo("invoice:read") });

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).toBeNull();
  });
});

describe("a purchase that already has a note (#154, AC-47)", () => {
  const other = aPurchase({ id: "01960000-0000-7000-8000-000000000202", producer_name: "Maria" });
  const ONE = "Esta compra já tem a nota 4820. Se esta é de outra carga, pode ligar também.";

  function serveNotes(...numbers: string[]) {
    const asked: (string | null)[] = [];
    server.use(
      http.get("/purchases/{id}", ({ response }) => response(200).json({ data: purchase })),
      http.get("/purchases", ({ response }) => response(200).json(pageOf([purchase, other], 50))),
      http.get("/invoices", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        asked.push(query.get("operation") === "purchase" ? query.get("operation_id") : null);
        return response(200).json(
          pageOf(numbers.map((number) => anInvoice({ id: `n-${number}`, direction: "received", number, issue: null }))),
        );
      }),
    );
    return asked;
  }

  it.each([
    [["4820"], ONE],
    [["4820", "4819"], "Esta compra já tem as notas 4820 e 4819. Se esta é de outra carga, pode ligar também."],
    [["4820", "4819", "4818", "4817"], "Esta compra já tem 4 notas. Se esta é de outra carga, pode ligar também."],
  ])("warns before attaching when it has %j, attaches all the same and never counts the new one", async (numbers, warning) => {
    const forms = serveAttach();
    const asked = serveNotes(...numbers);
    renderPage(<InvoiceAttachPage operation="purchase" operationId={purchase.id} />);
    await chooseXml();
    await continueTo(LINK_STEP);

    expect((await screen.findByText(warning)).closest("[role='status']")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/fiscal/notas/new-note"));
    expect(forms).toHaveLength(1);
    expect(asked).toEqual([purchase.id]);
  });

  it("warns on the edit about another purchase, never about the one the note is linked to", async () => {
    const asked = serveNotes("4820");
    const note = anInvoice({
      id: "r1",
      direction: "received",
      issue: null,
      operation: "purchase",
      operation_id: purchase.id,
      files: [{ kind: "received_xml", content_type: "application/xml", size: 12_000 }],
    });
    server.use(http.get("/invoices/{id}", ({ response }) => response(200).json({ data: note })));
    renderPage(<InvoiceEditPage id="r1" />);
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Compra de grão" })).toHaveTextContent("Compra de Soja · Ana"),
    );
    expect(asked).toEqual([]);

    await choosePurchase(/Compra de Soja · Maria/);
    expect(await screen.findByText(ONE)).toBeInTheDocument();
    expect(asked).toEqual([other.id]);

    await choosePurchase(/Compra de Soja · Ana/);
    await waitFor(() => expect(screen.queryByText(ONE)).not.toBeInTheDocument());
  });

  it("asks for no notes on behalf of who can't read them", async () => {
    const asked = serveNotes("4820");
    renderPage(<InvoiceAttachPage operation="purchase" operationId={purchase.id} />, {
      membership: restrictedTo("invoice:create", "purchase:read"),
    });
    await chooseXml();
    await continueTo(LINK_STEP);

    expect(await screen.findByText("Compra de Soja · Ana · 12/10/2026")).toBeInTheDocument();
    expect(asked).toEqual([]);
  });
});
