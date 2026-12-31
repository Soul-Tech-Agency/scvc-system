import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { anInvoice, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aPurchase } from "../test/factories";
import { activeCompany, renderPage } from "../test/helpers";
import { InvoiceAttachPage } from "./invoice-attach-form";

vi.hoisted(async () => {
  const { installNodeMultipart } = await import("@/test/node-multipart");
  await installNodeMultipart();
});

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const VALID_KEY = "35261011222333000181550010000000121000000120";
const RETURN = "/comercial/compras/p1";
const NOTE = "/fiscal/notas/back";
const WITH_ITS_FILES = "A nota 4821 estava removida e voltou para a lista com os arquivos que já tinha.";
const UNLINKED = "Ela voltou sem vínculo.";
const pdf = { kind: "received_pdf", content_type: "application/pdf", size: 9 };
const xml = { kind: "received_xml", content_type: "application/xml", size: 9 };
const note = anInvoice({
  id: "back",
  number: "4821",
  direction: "received",
  issue: null,
  operation: null,
  operation_id: null,
});

const restored = (ignored: string[], data: object = note) => () => Response.json({ data, ignored, restored: true });
const refused = (status: number, code: string, message: string, field?: string) => () =>
  Response.json(errorBody(code, message, field), { status });

function serveAttach(...answers: (() => Response)[]) {
  const sent: Record<string, string>[] = [];
  server.use(
    http.post("/invoices", async ({ request, response }) => {
      const parts: Record<string, string> = {};
      (await request.formData()).forEach((value, key) => {
        parts[key] = typeof value === "string" ? value : "file";
      });
      sent.push(parts);
      return response.untyped(answers[Math.min(sent.length, answers.length) - 1]());
    }),
  );
  return sent;
}

const press = (name: string) => userEvent.click(screen.getByRole("button", { name }));
const xmlField = () => screen.findByLabelText("XML da nota (opcional)");
const restoredWindow = () => screen.findByRole("dialog", { name: "Nota restaurada" });
const linesOf = (dialog: HTMLElement) => [...dialog.querySelectorAll("p")].map((line) => line.textContent);

async function send() {
  await press("Continuar");
  await userEvent.click(await screen.findByRole("button", { name: "Anexar nota" }));
}

async function sendXml() {
  await userEvent.upload(await xmlField(), new File(["<nfe/>"], "nf.xml"));
  await send();
}

async function sendTyped() {
  await userEvent.upload(await screen.findByLabelText("PDF da nota (opcional)"), new File(["%PDF"], "nf.pdf"));
  await press("Continuar");
  await userEvent.type(await screen.findByRole("textbox", { name: "Chave de acesso" }), VALID_KEY);
  await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "4821");
  await press("Continuar");
  await userEvent.type(await screen.findByRole("textbox", { name: "Nome de quem emitiu" }), "Cerealista Exemplo");
  await userEvent.type(screen.getByRole("textbox", { name: "CPF ou CNPJ de quem emitiu" }), "11222333000181");
  await userEvent.type(screen.getByRole("textbox", { name: "Data da nota" }), "14102026");
  await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "100000");
  await send();
}

beforeEach(() => {
  resetNavigation();
  setActiveCompanyId(activeCompany.id);
  server.use(http.get("/invoices", ({ response }) => response(200).json(pageOf([]))));
});

describe("attaching a removed note brings it back (AC-38)", () => {
  it("says so in a window that stays until it is closed, in place of the toast", async () => {
    const success = vi.spyOn(notify, "success");
    serveAttach(restored(["xml"]));
    renderPage(<InvoiceAttachPage />);
    await sendXml();

    const dialog = await restoredWindow();
    expect(linesOf(dialog)).toEqual([
      WITH_ITS_FILES,
      "O XML enviado tem o mesmo conteúdo do que a nota já tinha.",
      UNLINKED,
    ]);
    expect(dialog).toHaveAccessibleDescription(expect.stringContaining(WITH_ITS_FILES));
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Ver a nota" })).toHaveFocus());
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    expect(success).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it.each([
    ["Ver a nota", RETURN, NOTE],
    ["Voltar", RETURN, RETURN],
    ["Fechar", RETURN, RETURN],
    ["Esc", RETURN, RETURN],
    ["Esc", undefined, NOTE],
  ])("%s, opened from %s, goes to %s", async (way, returnPath, destination) => {
    serveAttach(restored([]));
    renderPage(<InvoiceAttachPage returnPath={returnPath} />);
    await sendXml();

    const dialog = await restoredWindow();
    if (way === "Esc") await userEvent.keyboard("{Escape}");
    else await userEvent.click(within(dialog).getByRole("button", { name: way }));

    expect(router.push.mock.calls).toEqual([[destination]]);
  });

  it.each([
    [
      "with an XML",
      [xml, pdf],
      "Os dados digitados não foram usados: os dados desta nota vêm do XML.",
    ],
    ["without one", [pdf], "Os dados digitados não foram usados. Para mudá-los, use Editar."],
  ])("reads the note %s to say why the typed data were not used", async (_case, files, line) => {
    serveAttach(restored(["fields", "pdf"]));
    server.use(http.get("/invoices/{id}", ({ response }) => response(200).json({ data: { ...note, files } })));
    renderPage(<InvoiceAttachPage />);
    await sendTyped();

    expect(linesOf(await restoredWindow())).toEqual([
      WITH_ITS_FILES,
      "O PDF enviado não foi usado: a nota continua com o PDF que já tinha.",
      line,
      UNLINKED,
    ]);
  });

  it("still says that the typed data were not used when the note can't be read", async () => {
    serveAttach(restored(["fields", "pdf"]));
    server.use(
      http.get("/invoices/{id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderPage(<InvoiceAttachPage />);
    await sendTyped();

    expect(linesOf(await restoredWindow())).toContain("Os dados digitados não foram usados.");
  });

  it("neither reads nor offers the note to who can't see notes", async () => {
    let reads = 0;
    serveAttach(restored(["fields"], { id: "back" }));
    server.use(
      http.get("/invoices/{id}", ({ response }) => {
        reads += 1;
        return response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação."));
      }),
    );
    renderPage(<InvoiceAttachPage returnPath={RETURN} />, { membership: restrictedTo("invoice:create") });
    await sendTyped();

    const dialog = await restoredWindow();
    expect(linesOf(dialog)).toEqual([
      "Esta nota estava removida e voltou para a lista.",
      "Os dados digitados não foram usados.",
    ]);
    expect(within(dialog).queryByRole("button", { name: "Ver a nota" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toBeInTheDocument();
    expect(reads).toBe(0);
  });

  it("tells who left the form before the answer with a short message", async () => {
    const success = vi.spyOn(notify, "success");
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    let sent = 0;
    server.use(
      http.post("/invoices", async ({ response }) => {
        sent += 1;
        await held;
        return response.untyped(restored(["xml"])());
      }),
    );
    const page = renderPage(<InvoiceAttachPage />);
    await sendXml();
    await waitFor(() => expect(sent).toBe(1));
    page.unmount();
    release();

    await waitFor(() => expect(success).toHaveBeenCalledWith(WITH_ITS_FILES));
    expect(router.push).not.toHaveBeenCalled();
  });
});

describe("a removed note that doesn't come back", () => {
  const REASON = "Este XML não tem assinatura digital.";
  const KEEP = "Manter esta nota marcada como “Assinatura não verificada”";
  const unverified = refused(422, "signature_not_verified", REASON, "xml");

  it("asks under the XML before keeping one whose signature doesn't verify", async () => {
    const sent = serveAttach(unverified, unverified, restored([]));
    renderPage(<InvoiceAttachPage />);
    await sendXml();

    expect(await xmlField()).toHaveAccessibleDescription(expect.stringContaining(REASON));
    expect(screen.getByRole("checkbox", { name: KEEP })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: KEEP })).toHaveAccessibleDescription(
      "Só anexe se você conhece quem enviou o arquivo.",
    );
    expect(await seriousAxeViolations()).toEqual([]);

    await send();
    await userEvent.click(await screen.findByRole("checkbox", { name: KEEP }));
    await press("Continuar");
    await screen.findByRole("button", { name: "Anexar nota" });
    await press("Voltar");
    expect(await xmlField()).toHaveAccessibleDescription(expect.stringContaining(REASON));
    expect(screen.getByRole("checkbox", { name: KEEP })).toBeChecked();
    await send();

    expect(linesOf(await restoredWindow())).toContain(
      "O XML enviado foi adicionado à nota, e os dados agora vêm dele.",
    );
    expect(sent).toEqual([{ xml: "file" }, { xml: "file" }, { xml: "file", keep_unverified_signature: "true" }]);
  });

  it("forgets the choice when another XML is chosen", async () => {
    const sent = serveAttach(unverified, restored([]));
    renderPage(<InvoiceAttachPage />);
    await sendXml();
    await userEvent.click(await screen.findByRole("checkbox", { name: KEEP }));

    await userEvent.upload(await xmlField(), new File(["<nfe/>"], "outra.xml"));
    expect(screen.queryByRole("checkbox", { name: KEEP })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(REASON)).not.toBeInTheDocument());
    await send();

    await restoredWindow();
    expect(sent[1]).toEqual({ xml: "file" });
  });

  it("says under the XML that a different one restores nothing", async () => {
    const message = "Conteúdo diferente da nota removida com esta chave. A nota não foi restaurada.";
    serveAttach(refused(409, "conflicting_content", message, "xml"));
    renderPage(<InvoiceAttachPage />);
    await sendXml();

    const field = await xmlField();
    expect(field).toBeInvalid();
    expect(field).toHaveAccessibleDescription(expect.stringContaining(message));
    expect(screen.queryByRole("checkbox", { name: KEEP })).not.toBeInTheDocument();
  });

  it("keeps on the screen that its purchase allows no other link", async () => {
    const message = "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra.";
    const purchase = aPurchase();
    serveAttach(refused(422, "invoice_has_purchase", message));
    server.use(http.get("/purchases/{id}", ({ response }) => response(200).json({ data: purchase })));
    renderPage(<InvoiceAttachPage operation="purchase" operationId={purchase.id} />);
    await sendXml();

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(screen.getByRole("button", { name: "Anexar nota" })).toBeInTheDocument();
  });
});
