import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { anInvoice, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { LOST } from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import { ALREADY_IN_SYSTEM, ASK_WHO_EDITS, SERVER_CONFLICT_MESSAGE, duplicateNote } from "../test/duplicate-note";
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

function gate() {
  let open: () => void = () => undefined;
  const promise = new Promise<void>((resolve) => {
    open = resolve;
  });
  return { promise, open };
}

function serveAttach(reply?: () => Response | Promise<Response>) {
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
const politeStatus = () =>
  screen
    .getAllByRole("status")
    .find((element) => element.tagName === "P" && element.className.includes("sr-only"));

async function continueTo(name: string) {
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await stepHeading(name);
}

async function goBackTo(name: string) {
  await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
  await stepHeading(name);
}

async function chooseXml(name = "nf.xml") {
  await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File(["<nfe/>"], name));
}

async function choosePdf(name = "nf.pdf") {
  await userEvent.upload(await screen.findByLabelText("PDF da nota (opcional)"), new File(["%PDF"], name));
}

async function fillNote(key = VALID_KEY) {
  await userEvent.type(await screen.findByRole("textbox", { name: "Chave de acesso" }), key);
  await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "4821");
}

async function fillIssuer(total = "2196000") {
  await userEvent.type(await screen.findByRole("textbox", { name: "Nome de quem emitiu" }), "Agro Insumos Ltda");
  await userEvent.type(screen.getByRole("textbox", { name: "CPF ou CNPJ de quem emitiu" }), "11222333000181");
  await userEvent.type(screen.getByRole("textbox", { name: "Data da nota" }), "14102026");
  await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), total);
}

async function typeTheWholeNote(pdf = "nf.pdf") {
  await choosePdf(pdf);
  await continueTo("A nota");
  await fillNote();
  await continueTo("Emitente e valor");
  await fillIssuer();
  await continueTo(LINK_STEP);
}

async function sendXml(name = "nf.xml") {
  await chooseXml(name);
  await continueTo(LINK_STEP);
  await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));
}

beforeEach(() => {
  resetNavigation();
  server.use(http.get("/invoices", ({ response }) => response(200).json(pageOf([]))));
});

describe("InvoiceAttachPage files", () => {
  it("refuses an XML over 1 MB and a PDF over 5 MB with their own messages", async () => {
    renderPage(<InvoiceAttachPage />);

    await userEvent.upload(
      await screen.findByLabelText("XML da nota (opcional)"),
      new File([new Uint8Array(1_048_577)], "grande.xml"),
    );
    await userEvent.upload(
      screen.getByLabelText("PDF da nota (opcional)"),
      new File([new Uint8Array(5_242_881)], "grande.pdf"),
    );
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    expect(await screen.findByText("O XML passa de 1 MB. Escolha um arquivo menor.")).toBeInTheDocument();
    expect(screen.getByText("O PDF passa de 5 MB. Escolha um arquivo menor.")).toBeInTheDocument();
    expect(screen.getByText("Etapa 1 de 2")).toBeInTheDocument();
  });

  it("accepts an XML of exactly 1 MB and a PDF of exactly 5 MB", async () => {
    const forms = serveAttach();
    renderPage(<InvoiceAttachPage />);

    await userEvent.upload(
      await screen.findByLabelText("XML da nota (opcional)"),
      new File([new Uint8Array(1_048_576)], "limite.xml"),
    );
    await userEvent.upload(
      screen.getByLabelText("PDF da nota (opcional)"),
      new File([new Uint8Array(5_242_880)], "limite.pdf"),
    );
    await continueTo(LINK_STEP);
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await waitFor(() => expect(forms).toHaveLength(1));
    expect(partsOf(forms[0])).toEqual({ xml: "file:limite.xml", pdf: "file:limite.pdf" });
  });

  it("refuses an XML with another ending", async () => {
    renderPage(<InvoiceAttachPage />);

    await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File(["x"], "nota.txt"), {
      applyAccept: false,
    });
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    expect(await screen.findByText("Use o arquivo XML da nota, com final .xml.")).toBeInTheDocument();
  });

  it("announces the files politely and recounts the steps when the XML is chosen or removed", async () => {
    renderPage(<InvoiceAttachPage />);
    await stepHeading("Arquivos");
    expect(screen.getByText("Etapa 1 de 4")).toBeInTheDocument();

    await chooseXml("nf-4821.xml");
    expect(await screen.findByText("Arquivo escolhido: nf-4821.xml, 1 KB")).toBeInTheDocument();
    expect(await screen.findByText("Agora são 2 etapas.")).toHaveAttribute("role", "status");
    expect(screen.getByText("Etapa 1 de 2")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Remover o arquivo" }));

    expect(await screen.findByText("Agora são 4 etapas.")).toHaveAttribute("role", "status");
    expect(screen.getByText("Etapa 1 de 4")).toBeInTheDocument();
    expect(
      screen.queryByText("Vamos ler os dados da nota no XML. Se houver diferença com o que está no sistema, avisamos."),
    ).toBeNull();
  });

  it("starts with the focus on the XML field and explains the rule of the two files", async () => {
    renderPage(<InvoiceAttachPage />);

    const xml = await screen.findByLabelText("XML da nota (opcional)");
    await waitFor(() => expect(xml).toHaveFocus());
    expect(xml).toHaveAccessibleDescription(/Envie o XML, o PDF ou os dois\./);
    expect(screen.getByLabelText("PDF da nota (opcional)")).toHaveAccessibleDescription(
      /Com o XML, lemos os dados da nota sozinhos; só com o PDF, você digita\./,
    );
  });
});

describe("InvoiceAttachPage typed fields", () => {
  it("asks for 44 numbers and for the digit", async () => {
    renderPage(<InvoiceAttachPage />);

    await choosePdf();
    await continueTo("A nota");
    const key = screen.getByRole("textbox", { name: "Chave de acesso" });
    await userEvent.type(key, "3526101122");
    await userEvent.tab();

    expect(await screen.findByText("A chave de acesso tem 44 números.")).toBeInTheDocument();
    expect(key).toHaveAttribute("aria-invalid", "true");
  });

  it("accepts a pasted key with spaces and dots and cleans it", async () => {
    const forms = serveAttach();
    renderPage(<InvoiceAttachPage />);

    await choosePdf();
    await continueTo("A nota");
    await userEvent.click(screen.getByRole("textbox", { name: "Chave de acesso" }));
    await userEvent.paste(`${VALID_KEY.slice(0, 22)} . ${VALID_KEY.slice(22)}`);
    await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "4821");
    await continueTo("Emitente e valor");
    await fillIssuer("100");
    await continueTo(LINK_STEP);
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await waitFor(() => expect(forms).toHaveLength(1));
    expect(partsOf(forms[0]).access_key).toBe(VALID_KEY);
    expect(partsOf(forms[0]).total).toBe("100");
  });

  it("asks for a total above zero and a valid date", async () => {
    renderPage(<InvoiceAttachPage />);

    await choosePdf();
    await continueTo("A nota");
    await fillNote();
    await continueTo("Emitente e valor");
    await userEvent.type(screen.getByRole("textbox", { name: "Data da nota" }), "31022026");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "0");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    expect(await screen.findByText("Informe um valor maior que zero.")).toBeInTheDocument();
    expect(screen.getByText("Data inválida. Use dd/mm/aaaa.")).toBeInTheDocument();
  });

  it("leaves the key out and does not ask for it when the species is Outra", async () => {
    const forms = serveAttach();
    renderPage(<InvoiceAttachPage />);

    await choosePdf();
    await continueTo("A nota");
    await userEvent.click(screen.getByRole("radio", { name: "Outra" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "77");
    await continueTo("Emitente e valor");
    await userEvent.type(screen.getByRole("textbox", { name: "Nome de quem emitiu" }), "Oficina do Zé");
    await userEvent.type(screen.getByRole("textbox", { name: "CPF ou CNPJ de quem emitiu" }), "52998224725");
    await userEvent.type(screen.getByRole("textbox", { name: "Data da nota" }), "14102026");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "5000");
    await continueTo(LINK_STEP);
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await waitFor(() => expect(forms).toHaveLength(1));
    expect(partsOf(forms[0])).toEqual({
      pdf: "file:nf.pdf",
      kind: "other",
      number: "77",
      issuer_name: "Oficina do Zé",
      issuer_document: "52998224725",
      issued_on: "2026-10-14",
      total: "5000",
    });
  });

  it("asks for the record when a kind of link is chosen without it", async () => {
    server.use(http.get("/purchases", ({ response }) => response(200).json(pageOf([purchase], 50))));
    renderPage(<InvoiceAttachPage />);

    await chooseXml();
    await continueTo(LINK_STEP);
    await userEvent.click(screen.getByRole("combobox", { name: "A que a nota se refere (opcional)" }));
    await userEvent.click(await screen.findByRole("option", { name: "Compra de grão" }));
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    expect(await screen.findByText("Escolha a que a nota se refere, ou deixe sem vínculo.")).toBeInTheDocument();
  });

  it.each([
    ["Compra de grão", " Abra a compra e anexe a nota por lá."],
    ["Frete", " Abra o frete e anexe a nota por lá."],
    ["Venda", " Abra a venda e anexe a nota por lá."],
  ])("says nothing was found among the newest ones of %s, and where else to attach", async (kind, elsewhere) => {
    server.use(
      http.get("/purchases", ({ response }) => response(200).json(pageOf([], 50))),
      http.get("/freights", ({ response }) => response(200).json(pageOf([], 50))),
      http.get("/sales", ({ response }) => response(200).json(pageOf([], 50))),
    );
    renderPage(<InvoiceAttachPage />);

    await chooseXml();
    await continueTo(LINK_STEP);
    await userEvent.click(await screen.findByRole("combobox", { name: "A que a nota se refere (opcional)" }));
    await userEvent.click(await screen.findByRole("option", { name: kind }));
    await userEvent.click(await screen.findByRole("combobox", { name: kind }));

    expect(
      await screen.findByText(`Nenhum registro encontrado nas 50 mais recentes.${elsewhere}`),
    ).toBeInTheDocument();
  });
});

describe("InvoiceAttachPage answers", () => {
  it("says Anexando… and disables the form while the files go", async () => {
    const hold = gate();
    serveAttach(async () => {
      await hold.promise;
      return Response.json({ data: attached, ignored: [], restored: false }, { status: 201 });
    });
    renderPage(<InvoiceAttachPage />);

    await sendXml();

    const pending = await screen.findByRole("button", { name: "Anexando…" });
    expect(pending).toBeDisabled();
    expect(screen.getByRole("button", { name: "Voltar" })).toBeDisabled();
    expect(screen.getByRole("combobox", { name: "A que a nota se refere (opcional)" })).toBeDisabled();
    hold.open();
    await waitFor(() => expect(router.push).toHaveBeenCalled());
  });

  it("keeps the files and the typed data after a network failure", async () => {
    server.use(http.post("/invoices", () => Response.error()));
    renderPage(<InvoiceAttachPage />);

    await typeTheWholeNote("nf-4821.pdf");
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    expect(await screen.findByText(LOST)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Anexar nota" })).toBeEnabled();
    await goBackTo("Emitente e valor");
    expect(screen.getByRole("textbox", { name: "Valor total" })).toHaveValue("21.960,00");
    await goBackTo("A nota");
    expect(screen.getByRole("textbox", { name: "Número" })).toHaveValue("4821");
    await goBackTo("Arquivos");
    expect(screen.getByText("nf-4821.pdf")).toBeInTheDocument();
  });

  it.each([
    ["busy", 503],
    ["timeout", 503],
    ["gateway_error", 502],
  ])("says the note may have been saved after %s and keeps what was chosen", async (code, status) => {
    serveAttach(() => Response.json(errorBody(code, "Tente novamente."), { status }));
    renderPage(<InvoiceAttachPage />);

    await sendXml("nf-4821.xml");

    expect(await screen.findByText(LOST)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Anexar nota" })).toBeEnabled();
    expect(router.push).not.toHaveBeenCalled();
    await goBackTo("Arquivos");
    expect(screen.getByText("nf-4821.xml")).toBeInTheDocument();
  });

  it("puts the repeated key under the field with the way to the list, back on the step of the note", async () => {
    serveAttach(duplicateNote);
    renderPage(<InvoiceAttachPage />);

    await typeTheWholeNote();
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await stepHeading("A nota");
    expect(await screen.findByText(ALREADY_IN_SYSTEM)).toBeInTheDocument();
    expect(screen.queryByText(SERVER_CONFLICT_MESSAGE)).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Procurar na lista de notas" })).toHaveAttribute("href", "/fiscal/notas");
    expect(screen.getByRole("textbox", { name: "Chave de acesso" })).toHaveAttribute("aria-invalid", "true");
    expect(politeStatus()).toHaveTextContent("Voltamos para a etapa 2, A nota: corrija o campo marcado.");
  });

  it("finds the note by the typed key and puts under the field the way to link it", async () => {
    serveAttach(duplicateNote);
    server.use(
      http.get("/purchases/{id}", ({ response }) => response(200).json({ data: purchase })),
      http.get("/invoices", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        const isTheSearch = query.get("document") === "11222333000181" && query.get("from") === "2026-10-14";
        const note = { id: "found", number: "4821", issue: null, operation: null, operation_id: null };
        return response(200).json(pageOf(isTheSearch ? [anInvoice({ ...note, direction: "received" })] : []));
      }),
    );
    renderPage(<InvoiceAttachPage operation="purchase" operationId={purchase.id} />);

    await typeTheWholeNote();
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await stepHeading("A nota");
    expect(await screen.findByText("A nota 4821 já está no sistema, sem vínculo.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ligar à compra" })).toHaveAttribute(
      "href",
      `/fiscal/notas/found/editar?operacao=purchase&operacao_id=${purchase.id}`,
    );
    expect(screen.queryByRole("link", { name: "Procurar na lista de notas" })).not.toBeInTheDocument();
  });

  it("sends who can't read the notes to who can edit them, without a way to a list they can't open", async () => {
    serveAttach(duplicateNote);
    renderPage(<InvoiceAttachPage />, { membership: restrictedTo("invoice:create") });

    await typeTheWholeNote();
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await stepHeading("A nota");
    expect(await screen.findByText(ASK_WHO_EDITS)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Procurar na lista de notas" })).not.toBeInTheDocument();
  });

  it("moves the focus to the key when the repeated key is put under it", async () => {
    serveAttach(duplicateNote);
    renderPage(<InvoiceAttachPage />);

    await typeTheWholeNote();
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await screen.findByText(ALREADY_IN_SYSTEM);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Chave de acesso" })).toHaveFocus(), {
      timeout: 1_500,
    });
  });

  it("shows a removed operation as an alert at the top and reads the newest records again", async () => {
    let reads = 0;
    server.use(
      http.get("/purchases", ({ response }) => {
        reads += 1;
        return response(200).json(pageOf([purchase], 50));
      }),
    );
    serveAttach(() => Response.json(errorBody("not_found", "A compra não foi encontrada."), { status: 404 }));
    renderPage(<InvoiceAttachPage />);

    await chooseXml();
    await continueTo(LINK_STEP);
    await userEvent.click(screen.getByRole("combobox", { name: "A que a nota se refere (opcional)" }));
    await userEvent.click(await screen.findByRole("option", { name: "Compra de grão" }));
    await userEvent.click(screen.getByRole("combobox", { name: "Compra de grão" }));
    await userEvent.click(await screen.findByRole("option", { name: /Compra de Soja · Ana/ }));
    const before = reads;
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A compra não foi encontrada.");
    await waitFor(() => expect(alert).toHaveFocus());
    await waitFor(() => expect(reads).toBeGreaterThan(before));
  });

  it("sends a field the form does not show to an alert at the top", async () => {
    serveAttach(() =>
      Response.json(errorBody("invalid", "O campo série passa de 3 caracteres.", "serie_extra"), { status: 422 }),
    );
    renderPage(<InvoiceAttachPage />);

    await sendXml();

    expect(await screen.findByRole("alert")).toHaveTextContent("O campo série passa de 3 caracteres.");
  });

  it("puts a refused number under its field", async () => {
    serveAttach(() =>
      Response.json(errorBody("invalid", "Informe o número da nota.", "number"), { status: 422 }),
    );
    renderPage(<InvoiceAttachPage />);

    await typeTheWholeNote();
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await waitFor(() => expect(screen.getByRole("textbox", { name: "Número" })).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Número" })).toHaveAttribute("aria-invalid", "true");
  });
});

describe("InvoiceAttachPage leaving", () => {
  it("leaves at once when nothing was typed", async () => {
    renderPage(<InvoiceAttachPage />);

    await stepHeading("Arquivos");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    expect(router.push).toHaveBeenCalledWith("/fiscal/notas");
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("asks before throwing away what was typed and goes back to where it came from", async () => {
    renderPage(<InvoiceAttachPage returnPath="/comercial/compras/p1" />);

    await choosePdf();
    await continueTo("A nota");
    await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "4821");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(dialog).toHaveTextContent("O que você digitou será perdido.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar editando" }));
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: "Número" })).toHaveValue("4821");

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/comercial/compras/p1"));
  });
});

describe("InvoiceEditPage states", () => {
  const withXml = anInvoice({
    id: "r1",
    direction: "received",
    number: "4821",
    issue: null,
    operation: "purchase",
    operation_id: purchase.id,
    files: [{ kind: "received_xml", content_type: "application/xml", size: 12_000 }],
  });
  const withPdf = { ...withXml, files: [{ kind: "received_pdf", content_type: "application/pdf", size: 9 }] };

  function serveNote(invoice: ReturnType<typeof anInvoice>, patch?: () => Response | Promise<Response>) {
    const reads = { count: 0 };
    server.use(
      http.get("/invoices/{id}", ({ response }) => {
        reads.count += 1;
        return response(200).json({ data: invoice });
      }),
      http.get("/purchases/{id}", ({ response }) => response(200).json({ data: purchase })),
      http.get("/purchases", ({ response }) => response(200).json(pageOf([purchase], 50))),
      http.patch("/invoices/{id}", async ({ response }) => (patch ? patch() : response(200).json({ data: invoice }))),
    );
    return reads;
  }

  it("shows the not-found state with the way back to the list", async () => {
    server.use(
      http.get("/invoices/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    renderPage(<InvoiceEditPage id="x" />);

    expect(await screen.findByRole("link", { name: "Voltar para notas" })).toHaveAttribute("href", "/fiscal/notas");
  });

  it("shows the API's message with Tentar de novo when the note does not load", async () => {
    server.use(
      http.get("/invoices/{id}", ({ response }) =>
        response(502).json(errorBody("gateway_error", "Não foi possível ler o financeiro.")),
      ),
    );
    renderPage(<InvoiceEditPage id="x" />);

    expect(await screen.findByText("Não foi possível ler o financeiro.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("shows ForbiddenState without invoice:read and invoice:update", () => {
    renderPage(<InvoiceEditPage id="x" />, { membership: restrictedTo("tax_rule:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("lists the files read-only with their sizes and downloads", async () => {
    serveNote(withXml);
    renderPage(<InvoiceEditPage id="r1" />);

    await screen.findByRole("heading", { level: 1, name: "Editar a nota 4821" });
    expect(screen.getByRole("heading", { level: 2, name: "Arquivos" })).toBeInTheDocument();
    expect(screen.getByText("XML recebido")).toBeInTheDocument();
    expect(screen.getByText(/12 KB/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Baixar XML" })).toBeInTheDocument();
    expect(screen.queryByLabelText("XML da nota (opcional)")).toBeNull();
  });

  it("shows the sections of the typed data only for a note with no XML", async () => {
    serveNote(withPdf);
    renderPage(<InvoiceEditPage id="r1" />);

    expect(await screen.findByRole("textbox", { name: "Número" })).toHaveValue("4821");
    expect(screen.getByRole("heading", { level: 2, name: "A nota" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Emitente e valor" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Baixar PDF" })).toBeInTheDocument();
  });

  it("shows a conflict with Atualizar that reads the note again", async () => {
    const reads = serveNote(withPdf, () =>
      Response.json(errorBody("conflict", "A nota mudou ao mesmo tempo."), { status: 409 }),
    );
    renderPage(<InvoiceEditPage id="r1" />);

    const number = await screen.findByRole("textbox", { name: "Número" });
    await userEvent.clear(number);
    await userEvent.type(number, "9999");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A nota mudou ao mesmo tempo.");
    await waitFor(() => expect(alert.parentElement).toHaveFocus());
    const before = reads.count;
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(reads.count).toBeGreaterThan(before));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Número" })).toHaveValue("4821"));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("doesn't send who edits a paper note to the import, which takes only NF-e", async () => {
    serveNote({ ...withPdf, kind: "other", access_key: null });
    renderPage(<InvoiceEditPage id="r1" />);

    expect(await screen.findByText(/^Os arquivos não mudam\./)).toHaveTextContent(
      "Os arquivos não mudam. Se é a nota errada, remova-a e anexe a certa.",
    );
    expect(screen.queryByRole("link", { name: "Importar notas" })).toBeNull();
  });

  it("shows invoice_read_from_xml as an alert with the API's message", async () => {
    serveNote(withPdf, () =>
      Response.json(
        errorBody(
          "invoice_read_from_xml",
          "Os dados desta nota vieram do XML e não mudam. Se é a nota errada, remova-a e anexe a certa.",
        ),
        { status: 422 },
      ),
    );
    renderPage(<InvoiceEditPage id="r1" />);

    const number = await screen.findByRole("textbox", { name: "Número" });
    await userEvent.type(number, "1");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Os dados desta nota vieram do XML e não mudam. Se é a nota errada, remova-a e anexe a certa.",
    );
  });

  it("shows a removed operation as an alert on a save", async () => {
    serveNote(withXml, () => Response.json(errorBody("not_found", "A compra não foi encontrada."), { status: 404 }));
    renderPage(<InvoiceEditPage id="r1" />);

    await userEvent.click(await screen.findByRole("combobox", { name: "A que a nota se refere (opcional)" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sem vínculo" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("A compra não foi encontrada.");
  });

  it("asks before throwing away a change and goes back to the note", async () => {
    serveNote(withPdf);
    renderPage(<InvoiceEditPage id="r1" />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Número" }), "1");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Descartar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/fiscal/notas/r1"));
  });

  it("keeps no draft of an edit", async () => {
    serveNote(withPdf);
    renderPage(<InvoiceEditPage id="r1" />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Número" }), "1");
    window.dispatchEvent(new Event("pagehide"));

    expect(window.sessionStorage.length).toBe(0);
  });

  it("shows the read-only view with every typed value and a way back", async () => {
    serveNote(withXml);
    renderPage(<InvoiceEditPage id="r1" />, { membership: restrictedTo("invoice:read", "purchase:read") });

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.getByText("Cerealista Boa Safra")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar" })).toHaveAttribute("href", "/fiscal/notas/r1");
    expect(screen.queryByRole("textbox")).toBeNull();
  });
});
