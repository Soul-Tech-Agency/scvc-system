import { QueryClient } from "@tanstack/react-query";
import { act, configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Title } from "@/features/finance/api/titles";
import { SettlementDialog } from "@/features/finance/components/settlement-dialog";
import { aSettlement, aTitle, anAccount } from "@/features/finance/test/factories";
import { renderPage, serveAccounts } from "@/features/finance/test/helpers";
import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aDocument, parseMultipart, URL_OF, type ParsedForm } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { PART_SIZE, serveUploads, type UploadServer } from "@/test/msw/uploads";
import { fileOf, gate, shortenPartRetries } from "@/test/uploads";

import { AttachDocumentDialog, type AttachMode } from "./attach-document-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("@/lib/api/upload-release", () => ({ isReleased: () => true }));
vi.mock("../lib/photo", async (original) => ({
  ...(await original<typeof import("../lib/photo")>()),
  prepareUpload: vi.fn(async (file: File) => ({ file, capturedAt: null })),
}));
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

const COMPANY = "0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10";
const OTHER = "0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a11";
const KEPT = "27/11 às 14:30";

const HIT = {
  document_id: "dup1",
  file_name: "x.pdf",
  reason: "same_file",
  targets: [{ target: "title", title_id: "t9", settlement_id: null, label: "Energia de agosto" }],
};

type Posted = { form: ParsedForm; key: string | null; company: string | null };

function comeBack() {
  act(() => {
    window.dispatchEvent(new Event("online"));
    document.dispatchEvent(new Event("visibilitychange"));
  });
}

const pauseABit = () => act(() => new Promise((resolve) => setTimeout(resolve, 80)));

let api: UploadServer;
let posted: Posted[];
let replies: (() => Response | Promise<Response>)[];

beforeEach(() => {
  shortenPartRetries();
  setActiveCompanyId(COMPANY);
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
  api = serveUploads();
  posted = [];
  replies = [];
  const attach = async ({ request }: { request: Request }) => {
    posted.push({
      form: parseMultipart(await request.text(), request.headers.get("Content-Type") ?? ""),
      key: request.headers.get("Idempotency-Key"),
      company: request.headers.get("X-Company-Id"),
    });
    return (replies.shift() ?? (() => HttpResponse.json({ data: aDocument({ id: "new" }) }, { status: 201 })))();
  };
  server.use(
    rawHttp.get(URL_OF("/documents/duplicates"), () => HttpResponse.json({ duplicates: [], restricted_count: 0 })),
    rawHttp.post(URL_OF("/documents"), attach),
    rawHttp.post(URL_OF("/documents/:id/replace"), attach),
  );
});

function Host({ mode }: { mode?: AttachMode }) {
  const [open, setOpen] = useState(true);
  return (
    <>
      <h1>Conta</h1>
      {open ? null : <p>fechado</p>}
      <AttachDocumentDialog
        open={open}
        onOpenChange={setOpen}
        target={{ kind: "title", id: "t1", label: "Energia de setembro" }}
        mode={mode}
      />
    </>
  );
}

async function send(file: File, mode?: AttachMode) {
  renderPage(<Host mode={mode} />);
  const dialog = await screen.findByRole("dialog");
  await userEvent.upload(dialog.querySelector("input[type=file]") as HTMLInputElement, file);
  if (!mode) {
    await userEvent.click(within(dialog).getByRole("combobox", { name: /Tipo do documento/ }));
    await userEvent.click(await screen.findByRole("option", { name: "Outro" }));
  }
  const button = within(dialog).getByRole("button", { name: mode ? "Substituir" : "Anexar" });
  await waitFor(() => expect(button).toBeEnabled());
  await userEvent.click(button);
  return dialog;
}

describe("AttachDocumentDialog sending in parts", () => {
  it("turns the file block into the row and locks the leaving controls while it sends", async () => {
    const hold = gate();
    api.onPart = ({ n }) => (n > 2 ? hold.wait : undefined);
    const dialog = await send(fileOf(4 * PART_SIZE, "boleto.pdf"));

    expect(await within(dialog).findByText("Enviando… 50%")).toBeInTheDocument();
    expect(within(dialog).getByText(`Pode ser continuado até ${KEPT}.`)).toBeInTheDocument();
    expect(dialog.querySelector("input[type=file]")).toBeNull();
    expect(dialog).not.toHaveTextContent("Enviando o arquivo:");
    expect(within(dialog).getByText("Aguarde o envio terminar.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    fireEvent.keyDown(dialog, { key: "Escape" });
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);

    hold.open();
    expect(await screen.findByText("fechado")).toBeInTheDocument();
    expect(api.opens[0].input).toMatchObject({
      purpose: "finance_document",
      target: { type: "outro", links: [{ target: "title", id: "t1" }] },
    });
    expect(posted).toHaveLength(1);
    expect(posted[0].form.get("file_name")).toBe("boleto.pdf");
    expect(posted[0].form.has("upload_id")).toBe(true);
    expect(posted[0].form.has("file")).toBe(false);
    expect(posted[0].form.get("type")).toBe("outro");
  });

  it("says until when an interrupted file is kept when leaving, then continues it", async () => {
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    const dialog = await send(fileOf(2 * PART_SIZE, "boleto.pdf"));
    expect(await within(dialog).findByText("Envio interrompido em 50%.")).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    const ask = await screen.findByRole("alertdialog", { name: "Descartar o documento?" });
    expect(ask).toHaveTextContent(
      `O arquivo e os dados digitados ainda não foram enviados. O envio fica guardado até ${KEPT}.`,
    );
    await userEvent.click(within(ask).getByRole("button", { name: "Continuar editando" }));

    api.failPart = () => null;
    api.partCalls.length = 0;
    await userEvent.click(within(dialog).getByRole("button", { name: "Tentar de novo o envio de boleto.pdf" }));
    await screen.findByText("fechado");
    expect(api.partCalls.map((call) => call.n)).toEqual([2]);
    expect(posted).toHaveLength(1);
  });

  it("goes back to the file field when the upload is canceled, keeping the form", async () => {
    const hold = gate();
    api.onPart = ({ n }) => (n > 1 ? hold.wait : undefined);
    const dialog = await send(fileOf(3 * PART_SIZE, "boleto.pdf"));
    await within(dialog).findByText("Enviando… 33%");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar envio de boleto.pdf" }));
    await waitFor(() => expect(dialog.querySelector("input[type=file]")).not.toBeNull());
    expect(api.canceled).toHaveLength(1);
    expect(within(dialog).getByText("Envio cancelado.")).toBeInTheDocument();
    expect(within(dialog).getByRole("combobox", { name: /Tipo do documento/ })).toHaveTextContent("Outro");
    expect(within(dialog).getByRole("button", { name: "Anexar" })).toBeEnabled();
    expect(posted).toEqual([]);
    hold.open();
  });

  it("shows a refused type on the row before any progress and clears the file on remove", async () => {
    const message = "Envie um PDF, uma foto ou o XML da nota.";
    api.failPart = () => ({ status: 422, code: "invalid", message, field: "file" });
    const dialog = await send(fileOf(3 * PART_SIZE, "boleto.pdf"));
    expect(await within(dialog).findAllByText(message)).not.toHaveLength(0);
    expect(dialog).not.toHaveTextContent("%");
    expect(within(dialog).getByRole("button", { name: "Anexar" })).toBeDisabled();
    await userEvent.click(within(dialog).getByRole("button", { name: /Remover da lista/ }));
    expect(dialog.querySelector("input[type=file]")).not.toBeNull();
    expect(within(dialog).queryByText("boleto.pdf")).not.toBeInTheDocument();
  });

  it("keeps the dialog's own answer to a duplicate, without sending the parts again", async () => {
    replies = [
      () => HttpResponse.json({ error: { code: "possible_duplicate", message: "x", field: null, duplicates: [HIT] } }, { status: 409 }),
    ];
    const dialog = await send(fileOf(2 * PART_SIZE, "boleto.pdf"));
    const anyway = await within(dialog).findByRole("button", { name: "Anexar mesmo assim" });
    expect(dialog.querySelector("input[type=file]")).not.toBeNull();
    api.partCalls.length = 0;
    await userEvent.click(anyway);
    await screen.findByText("fechado");
    expect(api.partCalls).toEqual([]);
    expect(posted[1].form.get("confirm_duplicate")).toBe("true");
    expect(posted[1].key).not.toBe(posted[0].key);
  });

  it("locks the type, the data and the links while the interrupted file can continue", async () => {
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    const dialog = await send(fileOf(2 * PART_SIZE, "boleto.pdf"));
    await within(dialog).findByText("Envio interrompido em 50%.");
    await userEvent.click(within(dialog).getByRole("button", { name: /Dados do documento/ }));
    expect(within(dialog).getByRole("combobox", { name: /Tipo do documento/ })).toBeDisabled();
    const fields = within(dialog).getAllByRole("textbox");
    expect(fields.length).toBeGreaterThan(0);
    for (const field of fields) expect(field).toBeDisabled();

    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar envio de boleto.pdf" }));
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: /Tipo do documento/ })).toBeEnabled());
  });

  it("sends nothing while it asks about leaving, and continues after Continuar editando", async () => {
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    const dialog = await send(fileOf(2 * PART_SIZE, "boleto.pdf"));
    await within(dialog).findByText("Envio interrompido em 50%.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    const ask = await screen.findByRole("alertdialog", { name: "Descartar o documento?" });
    api.failPart = () => null;
    api.partCalls.length = 0;
    api.opens.length = 0;
    comeBack();
    await pauseABit();
    expect(api.opens).toEqual([]);
    expect(api.partCalls).toEqual([]);

    await userEvent.click(within(ask).getByRole("button", { name: "Continuar editando" }));
    await screen.findByText("fechado");
    expect(posted).toHaveLength(1);
  });

  it("attaches nothing when the member discards after the connection came back", async () => {
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    const dialog = await send(fileOf(2 * PART_SIZE, "boleto.pdf"));
    await within(dialog).findByText("Envio interrompido em 50%.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    const ask = await screen.findByRole("alertdialog", { name: "Descartar o documento?" });
    api.failPart = () => null;
    comeBack();
    await userEvent.click(within(ask).getByRole("button", { name: "Descartar" }));
    await screen.findByText("fechado");
    comeBack();
    await pauseABit();
    expect(posted).toEqual([]);
  });

  it("sends nothing while it asks about canceling the upload", async () => {
    api.failPart = ({ n }) => (n > 2 ? "network" : null);
    const dialog = await send(fileOf(3 * PART_SIZE, "boleto.pdf"));
    await within(dialog).findByText("Envio interrompido em 66%.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar envio de boleto.pdf" }));
    const ask = await screen.findByRole("alertdialog", { name: "Cancelar o envio?" });
    api.failPart = () => null;
    api.opens.length = 0;
    comeBack();
    await pauseABit();
    expect(api.opens).toEqual([]);
    await userEvent.click(within(ask).getByRole("button", { name: "Cancelar envio" }));
    await waitFor(() => expect(api.canceled).toHaveLength(1));
    await pauseABit();
    expect(api.opens).toEqual([]);
    expect(posted).toEqual([]);
  });

  it("keeps the company the dialog opened with when another tab switches it", async () => {
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    const dialog = await send(fileOf(2 * PART_SIZE, "boleto.pdf"));
    await within(dialog).findByText("Envio interrompido em 50%.");
    act(() => setActiveCompanyId(OTHER));
    api.failPart = () => null;
    await userEvent.click(within(dialog).getByRole("button", { name: "Tentar de novo o envio de boleto.pdf" }));
    await screen.findByText("fechado");
    expect(new Set(api.opens.map((each) => each.company))).toEqual(new Set([COMPANY]));
    expect(new Set(api.partCalls.map((each) => each.company))).toEqual(new Set([COMPANY]));
    expect(posted.map((each) => each.company)).toEqual([COMPANY]);
  });

  it("cancels in the company the dialog opened with", async () => {
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    const dialog = await send(fileOf(2 * PART_SIZE, "boleto.pdf"));
    await within(dialog).findByText("Envio interrompido em 50%.");
    act(() => setActiveCompanyId(OTHER));
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar envio de boleto.pdf" }));
    await waitFor(() => expect(api.canceledBy).toEqual([COMPANY]));
  });

  it("repeats the same Idempotency-Key when the final answer was lost", async () => {
    replies = [() => HttpResponse.error()];
    const dialog = await send(fileOf(2 * PART_SIZE, "boleto.pdf"));
    await within(dialog).findByText("Envio interrompido em 100%.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Tentar de novo o envio de boleto.pdf" }));
    await screen.findByText("fechado");
    expect(posted).toHaveLength(2);
    expect(posted[0].key).toBeTruthy();
    expect(posted[1].key).toBe(posted[0].key);
  });

  it("reads the list again when it cancels an upload whose final answer was lost", async () => {
    replies = [() => HttpResponse.error()];
    const dialog = await send(fileOf(PART_SIZE, "boleto.pdf"));
    await within(dialog).findByText("Envio interrompido em 100%.");
    const invalidate = vi.spyOn(QueryClient.prototype, "invalidateQueries");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar envio de boleto.pdf" }));
    await waitFor(() => expect(invalidate).toHaveBeenCalled());
    invalidate.mockRestore();
  });

  it("moves the focus to the row when Cancelar envio goes away", async () => {
    const hold = gate();
    const answer = gate();
    api.onPart = ({ n }) => (n > 1 ? hold.wait : undefined);
    replies = [() => answer.wait.then(() => HttpResponse.json({ data: aDocument({ id: "new" }) }, { status: 201 }))];
    const dialog = await send(fileOf(2 * PART_SIZE, "boleto.pdf"));
    const button = await within(dialog).findByRole("button", { name: "Cancelar envio de boleto.pdf" });
    act(() => button.focus());
    hold.open();
    await within(dialog).findByText("Anexando…");
    expect(dialog.querySelector("[data-upload-status]")).toHaveFocus();
    answer.open();
    await screen.findByText("fechado");
  });

  it("treats a part refused by size as an interruption, not as a file over 20 MB", async () => {
    api.failPart = ({ n }) => (n > 1 ? { status: 413, code: "payload_too_large", message: "O arquivo passa de 20 MB." } : null);
    const dialog = await send(fileOf(2 * PART_SIZE, "boleto.pdf"));
    expect(await within(dialog).findByText("Envio interrompido em 50%.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Cancelar envio de boleto.pdf" })).toBeEnabled();
    expect(dialog).not.toHaveTextContent("O arquivo passa de 20 MB");
  });

  it("links the document that already exists in the company the dialog opened with", async () => {
    const linked: (string | null)[] = [];
    server.use(
      rawHttp.post(URL_OF("/documents/:id/links"), ({ request }) => {
        linked.push(request.headers.get("X-Company-Id"));
        return HttpResponse.json({ data: aDocument({ id: "dup1" }) });
      }),
    );
    replies = [
      () => HttpResponse.json({ error: { code: "possible_duplicate", message: "x", field: null, duplicates: [HIT] } }, { status: 409 }),
    ];
    const dialog = await send(fileOf(600, "boleto.pdf"));
    const same = await within(dialog).findByRole("button", { name: "Vincular o mesmo documento" });
    act(() => setActiveCompanyId(OTHER));
    await userEvent.click(same);
    await screen.findByText("fechado");
    expect(linked).toEqual([COMPANY]);
  });

  it("looks for duplicates, by file and by access key, in the company the dialog opened with", async () => {
    const asked: string[] = [];
    server.use(
      rawHttp.get(URL_OF("/documents/duplicates"), ({ request }) => {
        const by = new URL(request.url).searchParams.has("sha256") ? "file" : "key";
        asked.push(`${by} ${request.headers.get("X-Company-Id")}`);
        return HttpResponse.json({ duplicates: [], restricted_count: 0 });
      }),
    );
    renderPage(<Host />);
    const dialog = await screen.findByRole("dialog");
    act(() => setActiveCompanyId(OTHER));
    await userEvent.upload(dialog.querySelector("input[type=file]") as HTMLInputElement, fileOf(600, "pix.pdf"));
    await waitFor(() => expect(asked).toEqual([`file ${COMPANY}`]));
    await userEvent.click(within(dialog).getByRole("combobox", { name: /Tipo do documento/ }));
    await userEvent.click(await screen.findByRole("option", { name: "Nota fiscal" }));
    const toggle = within(dialog).getByRole("button", { name: /Dados do documento/ });
    if (toggle.getAttribute("aria-expanded") !== "true") await userEvent.click(toggle);
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Chave de acesso/ }), "3526");
    await userEvent.tab();
    await waitFor(() => expect(asked).toEqual([`file ${COMPANY}`, `key ${COMPANY}`]));
  });

  it("reads the XML in the company the dialog opened with", async () => {
    const read: (string | null)[] = [];
    server.use(
      rawHttp.post(URL_OF("/documents/xml-preview"), ({ request }) => {
        read.push(request.headers.get("X-Company-Id"));
        return HttpResponse.json({ error: { code: "invalid", message: "XML recusado.", field: "file" } }, { status: 422 });
      }),
    );
    renderPage(<Host />);
    const dialog = await screen.findByRole("dialog");
    act(() => setActiveCompanyId(OTHER));
    await userEvent.upload(dialog.querySelector("input[type=file]") as HTMLInputElement, fileOf(600, "nota.xml", "text/xml"));
    expect(await within(dialog).findByText("XML recusado.")).toBeInTheDocument();
    expect(read).toEqual([COMPANY]);
  });

  it("saves the edited data in the company the dialog opened with", async () => {
    const saved: (string | null)[] = [];
    const document = aDocument({ id: "doc-1", type: "outro", fields: {} });
    server.use(
      rawHttp.patch(URL_OF("/documents/:id"), ({ request }) => {
        saved.push(request.headers.get("X-Company-Id"));
        return HttpResponse.json({ data: document });
      }),
    );
    renderPage(<Host mode={{ kind: "edit", document }} />);
    const dialog = await screen.findByRole("dialog");
    act(() => setActiveCompanyId(OTHER));
    const toggle = within(dialog).getByRole("button", { name: /Dados do documento/ });
    if (toggle.getAttribute("aria-expanded") !== "true") await userEvent.click(toggle);
    const field = within(dialog).getAllByRole("textbox").find((each) => !(each as HTMLInputElement).disabled);
    if (!field) throw new Error("no field to edit");
    await userEvent.type(field, "1");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar alterações" }));
    await waitFor(() => expect(saved).toEqual([COMPANY]));
  });

  it("replaces a document's file with the replace purpose", async () => {
    const document = aDocument({ id: "doc-1" });
    await send(fileOf(600, "novo.pdf"), { kind: "replace", document });
    await screen.findByText("fechado");
    expect(api.opens[0].input).toMatchObject({ purpose: "finance_document_replace", target: { document_id: "doc-1" } });
  });
});

describe("settlement dialog's comprovante in parts", () => {
  let settlements: number;

  async function settle(file: File) {
    serveAccounts([anAccount()]);
    settlements = 0;
    server.use(
      http.post("/settlements", ({ response }) => {
        settlements += 1;
        return response(201).json({ data: aSettlement() });
      }),
    );
    const title: Title = aTitle();
    const onOpenChange = vi.fn();
    renderPage(<SettlementDialog open onOpenChange={onOpenChange} title={title} />);
    const dialog = await screen.findByRole("dialog", { name: `Dar baixa em ${title.description}` });
    await userEvent.click(within(dialog).getByRole("button", { name: /Comprovante \(opcional\)/ }));
    await userEvent.upload(dialog.querySelector("input[type=file]") as HTMLInputElement, file);
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Dar baixa" })).toBeEnabled());
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    return { dialog, onOpenChange };
  }

  it("says the baixa is saved when the upload is interrupted and continues the same upload on the row", async () => {
    const success = vi.spyOn(notify, "success");
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    await settle(fileOf(2 * PART_SIZE, "pix.pdf"));
    expect(await screen.findByText("O envio do comprovante foi interrompido em 50%. A baixa está salva.")).toBeInTheDocument();

    const hold = gate();
    api.failPart = () => null;
    api.partCalls.length = 0;
    api.onPart = () => hold.wait;
    await userEvent.click(screen.getByRole("button", { name: "Tentar enviar de novo" }));
    expect(await screen.findByText("Enviando… 50%")).toBeInTheDocument();
    expect(screen.queryByText(/foi interrompido em 50%\. A baixa/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cancelar envio de pix.pdf" })).toHaveFocus();
    hold.open();
    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada. Comprovante anexado."));
    expect(api.partCalls.map((call) => call.n)).toEqual([2]);
    expect(settlements).toBe(1);
  });

  it("shows the percentage and lets the member cancel, keeping the baixa without the comprovante", async () => {
    const hold = gate();
    api.onPart = ({ n }) => (n > 1 ? hold.wait : undefined);
    const { dialog, onOpenChange } = await settle(fileOf(4 * PART_SIZE, "pix.pdf"));
    expect(await within(dialog).findByText("Enviando… 25%")).toBeInTheDocument();
    expect(dialog).toHaveAccessibleName("Baixa registrada");
    expect(within(dialog).queryByRole("button", { name: /Dar baixa|comprovante…/ })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Cancelar envio de pix.pdf" })).toHaveFocus();
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar envio de pix.pdf" }));
    const result = await screen.findByRole("dialog", { name: "Baixa registrada" });
    expect(result).toHaveTextContent("O comprovante não foi enviado.");
    expect(result).toHaveTextContent("A baixa está salva. Você pode tentar enviar de novo agora ou anexar depois, na conta.");
    expect(result).not.toHaveTextContent("Erro interno");
    await waitFor(() => expect(api.canceled).toHaveLength(1));
    expect(posted).toEqual([]);
    expect(settlements).toBe(1);

    await userEvent.click(within(result).getByRole("button", { name: "Fechar sem o comprovante" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
    hold.open();
  });

  it("keeps Anexar mesmo assim when the interrupted try continues", async () => {
    replies = [
      () => HttpResponse.json({ error: { code: "possible_duplicate", message: "x", field: null, duplicates: [HIT] } }, { status: 409 }),
      () => HttpResponse.error(),
    ];
    const success = vi.spyOn(notify, "success");
    await settle(fileOf(2 * PART_SIZE, "pix.pdf"));
    await userEvent.click(await screen.findByRole("button", { name: "Anexar mesmo assim" }));
    const interrupted = await screen.findByText(/foi interrompido em 100%/);
    await waitFor(() => expect(interrupted.closest("[role='alert']")).toHaveFocus());
    comeBack();
    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada. Comprovante anexado."));
    expect(posted.map((each) => each.form.get("confirm_duplicate") ?? null)).toEqual([null, "true", "true"]);
    expect(posted[2].key).toBe(posted[1].key);
  });

  it("keeps the company of the baixa when another tab switches it", async () => {
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    await settle(fileOf(2 * PART_SIZE, "pix.pdf"));
    await screen.findByText(/foi interrompido em 50%/);
    act(() => setActiveCompanyId(OTHER));
    api.failPart = () => null;
    await userEvent.click(screen.getByRole("button", { name: "Tentar enviar de novo" }));
    await waitFor(() => expect(posted).toHaveLength(1));
    expect(posted[0].company).toBe(COMPANY);
    expect(new Set(api.partCalls.map((each) => each.company))).toEqual(new Set([COMPANY]));
  });

  it.each(["tries again", "cancels"])("keeps the company of the first try when the switch came before the failure and it %s", async (next) => {
    const held = gate();
    api.onPart = ({ n }) => (n > 1 ? held.wait : undefined);
    await settle(fileOf(2 * PART_SIZE, "pix.pdf"));
    await screen.findByText("Enviando… 50%");
    act(() => setActiveCompanyId(OTHER));
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    held.open();
    await screen.findByText(/foi interrompido em 50%/);

    const again = gate();
    api.failPart = () => null;
    api.onPart = () => again.wait;
    await userEvent.click(screen.getByRole("button", { name: "Tentar enviar de novo" }));
    const cancel = await screen.findByRole("button", { name: "Cancelar envio de pix.pdf" });
    if (next === "cancels") {
      await screen.findByText("Enviando… 50%");
      await userEvent.click(cancel);
      await waitFor(() => expect(api.canceledBy).toEqual([COMPANY]));
      again.open();
    } else {
      again.open();
      await waitFor(() => expect(posted.map((each) => each.company)).toEqual([COMPANY]));
    }
    expect(api.opens.length).toBeGreaterThan(1);
    expect(new Set(api.opens.map((each) => each.company))).toEqual(new Set([COMPANY]));
    expect(new Set(api.partCalls.map((each) => each.company))).toEqual(new Set([COMPANY]));
  });

  it("links the document that already exists in the company of the first try", async () => {
    const linked: (string | null)[] = [];
    server.use(
      rawHttp.post(URL_OF("/documents/:id/links"), ({ request }) => {
        linked.push(request.headers.get("X-Company-Id"));
        return HttpResponse.json({ data: aDocument({ id: "dup1" }) });
      }),
    );
    const answer = gate();
    const duplicate = { error: { code: "possible_duplicate", message: "x", field: null, duplicates: [HIT] } };
    replies = [() => answer.wait.then(() => HttpResponse.json(duplicate, { status: 409 }))];
    const success = vi.spyOn(notify, "success");
    await settle(fileOf(600, "pix.pdf"));
    await waitFor(() => expect(posted).toHaveLength(1));
    act(() => setActiveCompanyId(OTHER));
    answer.open();
    await userEvent.click(await screen.findByRole("button", { name: "Vincular o mesmo documento" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Comprovante vinculado."));
    expect(linked).toEqual([COMPANY]);
  });

  it("looks for a repeated comprovante in the company the dialog opened with", async () => {
    const asked: (string | null)[] = [];
    server.use(
      rawHttp.get(URL_OF("/documents/duplicates"), ({ request }) => {
        asked.push(request.headers.get("X-Company-Id"));
        return HttpResponse.json({ duplicates: [], restricted_count: 0 });
      }),
    );
    serveAccounts([anAccount()]);
    renderPage(<SettlementDialog open onOpenChange={vi.fn()} title={aTitle()} />);
    const dialog = await screen.findByRole("dialog", { name: /Dar baixa em/ });
    await userEvent.click(within(dialog).getByRole("button", { name: /Comprovante \(opcional\)/ }));
    act(() => setActiveCompanyId(OTHER));
    await userEvent.upload(dialog.querySelector("input[type=file]") as HTMLInputElement, fileOf(600, "pix.pdf"));
    await waitFor(() => expect(asked).toEqual([COMPANY]));
  });

  it("cancels a second try too and stays on the result", async () => {
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    await settle(fileOf(3 * PART_SIZE, "pix.pdf"));
    await screen.findByText(/foi interrompido em 33%/);
    const hold = gate();
    api.failPart = () => null;
    api.onPart = () => hold.wait;
    await userEvent.click(screen.getByRole("button", { name: "Tentar enviar de novo" }));
    await screen.findByText("Enviando… 33%");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar envio de pix.pdf" }));
    expect(await screen.findByText("O comprovante não foi enviado.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Fechar sem o comprovante" })).toBeEnabled();
    expect(api.canceled).toHaveLength(1);
    hold.open();
  });
});
