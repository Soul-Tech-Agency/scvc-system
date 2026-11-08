import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { describe, expect, it, vi } from "vitest";

import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { renderPage } from "../test/helpers";
import { PDF_DIALOG_TEXTS, PdfFieldsDialog, type PdfDialogMode } from "./pdf-fields-dialog";
import { BATCH_ID, aRow } from "./test-fixtures";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const KEY = "35261011222333000181550010000000121000000120";
const pdfRow = aRow({ id: "pdf-1", media: "pdf", original_name: "danfe-77.pdf", result_code: "pdf_pending", note: null, signature: null });
const url = `${API_URL}/invoice-imports/${BATCH_ID}/files/pdf-1`;

function setup(mode: PdfDialogMode = "none", foundKey: string | null = null, row = pdfRow) {
  const onSaved = vi.fn();
  const onOpenChange = vi.fn();
  const onEnded = vi.fn();
  renderPage(
    <PdfFieldsDialog
      batchId={BATCH_ID}
      row={row}
      mode={mode}
      foundKey={foundKey}
      open
      onOpenChange={onOpenChange}
      onSaved={onSaved}
      onEnded={onEnded}
    />,
  );
  return { onSaved, onOpenChange, onEnded };
}

const field = (name: string) => screen.getByRole("textbox", { name: new RegExp(name) });

describe("PdfFieldsDialog", () => {
  it("says the key was found and fills what comes from it", async () => {
    setup("found", KEY);
    expect(await screen.findByText(PDF_DIALOG_TEXTS.found)).toBeInTheDocument();
    expect(field("Número")).toHaveValue("12");
    expect(field("Série")).toHaveValue("1");
    expect(screen.getAllByText("Da chave").length).toBeGreaterThanOrEqual(3);
  });

  it("asks for the typed data when there is no key", async () => {
    setup("none");
    expect(await screen.findByText(PDF_DIALOG_TEXTS.none)).toBeInTheDocument();
    expect(field("Número")).toHaveValue("");
  });

  it("says the PDF could not be opened when the download failed", async () => {
    setup("download-failed");
    expect(await screen.findByText(new RegExp(PDF_DIALOG_TEXTS.downloadFailed))).toBeInTheDocument();
  });

  it("shows what is missing and sends nothing", async () => {
    let sent = 0;
    server.use(
      http.patch(url, () => {
        sent += 1;
        return HttpResponse.json({ data: pdfRow });
      }),
    );
    setup("none");
    await userEvent.click(await screen.findByRole("button", { name: "Salvar os dados" }));
    expect(await screen.findByText(PDF_DIALOG_TEXTS.number)).toBeInTheDocument();
    expect(screen.getByText(PDF_DIALOG_TEXTS.issuerName)).toBeInTheDocument();
    expect(sent).toBe(0);
  });

  it("puts the API's field error on the field", async () => {
    server.use(
      http.patch(url, () =>
        HttpResponse.json(
          { error: { code: "invalid", message: "O número não confere com a chave.", field: "fields.number" } },
          { status: 422 },
        ),
      ),
    );
    const { onSaved } = setup("found", KEY);
    await userEvent.type(field("Nome de quem emitiu"), "Agro Insumos Ltda");
    await userEvent.type(screen.getByLabelText(/Data da nota/), "14102026");
    await userEvent.type(screen.getByLabelText(/Valor total/), "21960,00");
    await userEvent.click(screen.getByRole("button", { name: "Salvar os dados" }));
    expect(await screen.findByText("O número não confere com a chave.")).toBeInTheDocument();
    expect(onSaved).not.toHaveBeenCalled();
  });

  it("saves the fields, hands the row back and closes", async () => {
    let body: unknown = null;
    server.use(
      http.patch(url, async ({ request }) => {
        body = await request.json();
        return HttpResponse.json({ data: { ...pdfRow, result_code: "pdf_ready" } });
      }),
    );
    const { onSaved, onOpenChange } = setup("found", KEY);
    await userEvent.type(field("Nome de quem emitiu"), "Agro Insumos Ltda");
    await userEvent.type(screen.getByLabelText(/Data da nota/), "14102026");
    await userEvent.type(screen.getByLabelText(/Valor total/), "21960,00");
    await userEvent.click(screen.getByRole("button", { name: "Salvar os dados" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalledTimes(1));
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(body).toMatchObject({
      fields: { access_key: KEY, number: "12", series: "1", issuer_name: "Agro Insumos Ltda", issued_on: "2026-10-14" },
    });
  });

  it("tells the page when the batch closed under the dialog", async () => {
    server.use(
      http.patch(url, () =>
        HttpResponse.json({ error: { code: "invoice_import_closed", message: "Lote fechado.", field: null } }, { status: 422 }),
      ),
    );
    const { onEnded, onOpenChange } = setup("found", KEY);
    await userEvent.type(field("Nome de quem emitiu"), "Agro Insumos Ltda");
    await userEvent.type(screen.getByLabelText(/Data da nota/), "14102026");
    await userEvent.type(screen.getByLabelText(/Valor total/), "21960,00");
    await userEvent.click(screen.getByRole("button", { name: "Salvar os dados" }));
    await waitFor(() => expect(onEnded).toHaveBeenCalledTimes(1));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("keeps the dialog on a network problem and offers to try again", async () => {
    server.use(http.patch(url, () => HttpResponse.error()));
    setup("found", KEY);
    await userEvent.type(field("Nome de quem emitiu"), "Agro Insumos Ltda");
    await userEvent.type(screen.getByLabelText(/Data da nota/), "14102026");
    await userEvent.type(screen.getByLabelText(/Valor total/), "21960,00");
    await userEvent.click(screen.getByRole("button", { name: "Salvar os dados" }));
    expect(await screen.findByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    expect(screen.getAllByRole("alert").length).toBeGreaterThan(0);
  });

  it("asks before throwing typed data away", async () => {
    const { onOpenChange } = setup("none");
    await userEvent.type(await screen.findByRole("textbox", { name: /Nome de quem emitiu/ }), "Agro");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const confirm = await screen.findByRole("dialog", { name: PDF_DIALOG_TEXTS.discardTitle });
    expect(onOpenChange).not.toHaveBeenCalled();
    await userEvent.click(within(confirm).getByRole("button", { name: "Descartar" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("closes at once when nothing was typed", async () => {
    const { onOpenChange } = setup("none");
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});
