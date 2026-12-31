import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { draftKey } from "@/lib/drafts";
import { anInvoice, aUser, errorBody, pageOf } from "@/test/factories";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { aPurchase } from "../test/factories";
import { activeCompany, meQueryClient, renderPage } from "../test/helpers";
import { InvoiceAttachPage, InvoiceEditPage } from "./invoice-attach-form";

vi.hoisted(async () => {
  const { installNodeMultipart } = await import("@/test/node-multipart");
  await installNodeMultipart();
});

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

const VALID_KEY = "35261011222333000181550010000000121000000120";
const ISSUER_CNPJ = "11444777000161";
const KEY = draftKey(aUser().id, activeCompany.id, "nota-recebida");
const LINK_STEP = "A que se refere (opcional)";
const purchase = aPurchase();
const attached = anInvoice({ id: "new-note", direction: "received", issue: null });

const stepHeading = (name: string) => screen.findByRole("heading", { level: 2, name });
const politeStatus = () =>
  screen
    .getAllByRole("status")
    .find((element) => element.tagName === "P" && element.className.includes("sr-only"));

async function continueTo(name: string) {
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await stepHeading(name);
}

async function choosePdf(name = "nf-4821.pdf") {
  await userEvent.upload(await screen.findByLabelText("PDF da nota (opcional)"), new File(["%PDF"], name));
}

async function chooseXml(name = "nf.xml") {
  await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File(["<nfe/>"], name));
}

beforeEach(() => {
  resetNavigation();
  server.use(http.get("/invoices", ({ response }) => response(200).json(pageOf([]))));
  server.use(http.post("/invoices", ({ response }) => response(201).json({ data: attached, ignored: [], restored: false })));
});

describe("InvoiceAttachPage moving between the steps", () => {
  it("keeps the chosen file and the typed data when the person goes back and comes forward", async () => {
    renderPage(<InvoiceAttachPage />);

    await choosePdf("nf-4821.pdf");
    await continueTo("A nota");
    await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "4821");
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));

    await stepHeading("Arquivos");
    expect(await screen.findByText("nf-4821.pdf")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover o arquivo" })).toBeInTheDocument();
    expect(screen.getByText("Etapa 1 de 4")).toBeInTheDocument();
    await continueTo("A nota");
    expect(screen.getByRole("textbox", { name: "Número" })).toHaveValue("4821");
  });

  it("brings an etapa beyond the furthest step down to the files", async () => {
    renderPage(<InvoiceAttachPage />, { searchParams: "?etapa=3" });

    await stepHeading("Arquivos");
    expect(screen.getByText("Etapa 1 de 4")).toBeInTheDocument();
  });

  it("goes to the next step with Enter in the number of the note, from the keyboard alone", async () => {
    renderPage(<InvoiceAttachPage />);

    await choosePdf();
    await continueTo("A nota");
    await userEvent.type(screen.getByRole("textbox", { name: "Chave de acesso" }), VALID_KEY);
    await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "4821{Enter}");

    await stepHeading("Emitente e valor");
    expect(politeStatus()).toHaveTextContent("Etapa 3 de 4: Emitente e valor");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome de quem emitiu" })).toHaveFocus());
  });

  it("stays on the step and shows what is missing when Enter is pressed in an empty field", async () => {
    renderPage(<InvoiceAttachPage />);

    await choosePdf();
    await continueTo("A nota");
    await userEvent.click(screen.getByRole("textbox", { name: "Número" }));
    await userEvent.keyboard("{Enter}");

    expect(await screen.findByText("Informe a chave de acesso.")).toBeInTheDocument();
    expect(screen.getByText("Informe o número da nota.")).toBeInTheDocument();
    expect(politeStatus()).toHaveTextContent("Corrija 2 campos para continuar.");
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("A nota");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Chave de acesso" })).toHaveFocus());
  });

  it("sends the person back to the issuer step when the API refuses the total", async () => {
    server.use(
      http.post("/invoices", ({ response }) =>
        response(422).json(errorBody("invalid", "Informe um valor maior que zero.", "total")),
      ),
    );
    renderPage(<InvoiceAttachPage />);

    await choosePdf();
    await continueTo("A nota");
    await userEvent.type(screen.getByRole("textbox", { name: "Chave de acesso" }), VALID_KEY);
    await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "4821");
    await continueTo("Emitente e valor");
    await userEvent.type(screen.getByRole("textbox", { name: "Nome de quem emitiu" }), "Agro Insumos Ltda");
    await userEvent.type(screen.getByRole("textbox", { name: "CPF ou CNPJ de quem emitiu" }), ISSUER_CNPJ);
    await userEvent.type(screen.getByRole("textbox", { name: "Data da nota" }), "14102026");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "2196000");
    await continueTo(LINK_STEP);
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await stepHeading("Emitente e valor");
    expect(politeStatus()).toHaveTextContent(
      "Voltamos para a etapa 3, Emitente e valor: corrija o campo marcado.",
    );
    expect(screen.getByRole("textbox", { name: "Valor total" })).toHaveAttribute("aria-invalid", "true");
    expect(router.push).not.toHaveBeenCalled();
  });
});

describe("InvoiceAttachPage draft", () => {
  it("opens a restored draft on its step, and a Voltar from there finds the typed note", async () => {
    window.sessionStorage.setItem(
      KEY,
      JSON.stringify({
        version: 1,
        savedAt: new Date().toISOString(),
        step: "emitente",
        furthest: "emitente",
        values: { kind: "nfe", number: "4821", issuer_name: "Agro Insumos Ltda" },
        omitted: ["pdf", "issuer_document"],
      }),
    );
    renderPage(<InvoiceAttachPage />, { queryClient: meQueryClient() });

    await stepHeading("Emitente e valor");
    expect(screen.getByText("Etapa 3 de 4")).toBeInTheDocument();
    expect(politeStatus()).toHaveTextContent(
      "Recuperamos o que você digitou. Etapa 3 de 4: Emitente e valor.",
    );
    expect(screen.getByRole("textbox", { name: "Nome de quem emitiu" })).toHaveValue("Agro Insumos Ltda");
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await stepHeading("A nota");
    expect(screen.getByRole("textbox", { name: "Número" })).toHaveValue("4821");
  });

  it("clears the draft when the note is attached", async () => {
    renderPage(<InvoiceAttachPage />, { queryClient: meQueryClient() });

    await chooseXml();
    await continueTo(LINK_STEP);
    window.dispatchEvent(new Event("pagehide"));
    expect(window.sessionStorage.getItem(KEY)).not.toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/fiscal/notas/new-note"));
    expect(window.sessionStorage.getItem(KEY)).toBeNull();
  });
});

describe("InvoiceAttachPage accessibility", () => {
  it("has no serious violation on the files step, empty and with an XML chosen", async () => {
    renderPage(<InvoiceAttachPage />);
    await stepHeading("Arquivos");

    expect(await seriousAxeViolations()).toEqual([]);

    await chooseXml();
    await screen.findByText("Arquivo escolhido: nf.xml, 1 KB");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious violation on the note and issuer steps, with their errors shown", async () => {
    renderPage(<InvoiceAttachPage />);

    await choosePdf();
    await continueTo("A nota");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await screen.findByText("Informe a chave de acesso.");
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.type(screen.getByRole("textbox", { name: "Chave de acesso" }), VALID_KEY);
    await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "4821");
    await continueTo("Emitente e valor");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await screen.findByText("Informe o nome de quem emitiu a nota.");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious violation on the link step with a preset operation and with the repeated key alert", async () => {
    server.use(
      http.get("/purchases/{id}", ({ response }) => response(200).json({ data: purchase })),
      http.post("/invoices", ({ response }) =>
        response(409).json(errorBody("conflict", "Já existe uma nota com esta chave de acesso.")),
      ),
    );
    renderPage(<InvoiceAttachPage operation="purchase" operationId={purchase.id} />);

    await chooseXml();
    await continueTo(LINK_STEP);
    await screen.findByText("Compra de Soja · Ana · 12/10/2026");
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByRole("link", { name: "Procurar na lista de notas" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious violation with the restored notice and with the question about discarding open", async () => {
    window.sessionStorage.setItem(
      KEY,
      JSON.stringify({
        version: 1,
        savedAt: new Date().toISOString(),
        step: "emitente",
        furthest: "emitente",
        values: { number: "4821", issuer_name: "Agro Insumos Ltda" },
        omitted: ["pdf", "issuer_document"],
      }),
    );
    renderPage(<InvoiceAttachPage />, { queryClient: meQueryClient() });
    await screen.findByText("Recuperamos o que você digitou.");
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });
});

describe("InvoiceEditPage accessibility and keyboard", () => {
  const withPdf = anInvoice({
    id: "r1",
    direction: "received",
    number: "4821",
    issue: null,
    operation: "purchase",
    operation_id: purchase.id,
    files: [{ kind: "received_pdf", content_type: "application/pdf", size: 9 }],
  });
  const withXml = { ...withPdf, files: [{ kind: "received_xml", content_type: "application/xml", size: 12_000 }] };

  function serveNote(invoice: typeof withPdf) {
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

  it("has no serious violation on the page of a note with a PDF only", async () => {
    serveNote(withPdf);
    renderPage(<InvoiceEditPage id="r1" />);
    await screen.findByRole("textbox", { name: "Número" });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious violation on the page of a note read from its XML", async () => {
    serveNote(withXml);
    renderPage(<InvoiceEditPage id="r1" />);
    await screen.findByRole("button", { name: "Baixar XML" });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("saves with Enter in the number and shows no steps, progress, or review", async () => {
    const bodies = serveNote(withPdf);
    renderPage(<InvoiceEditPage id="r1" />);

    const number = await screen.findByRole("textbox", { name: "Número" });
    expect(screen.queryByRole("navigation", { name: "Etapas" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Voltar" })).toBeNull();
    expect(screen.queryByRole("heading", { level: 2, name: "Conferir" })).toBeNull();
    await userEvent.clear(number);
    await userEvent.type(number, "4822{Enter}");

    await waitFor(() => expect(bodies).toEqual([{ number: "4822" }]));
    expect(router.push).toHaveBeenCalledWith("/fiscal/notas/r1");
  });
});
