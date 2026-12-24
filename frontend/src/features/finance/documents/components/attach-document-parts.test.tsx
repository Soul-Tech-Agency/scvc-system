import { configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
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
const KEPT = "27/11 às 14:30";

const HIT = {
  document_id: "dup1",
  file_name: "x.pdf",
  reason: "same_file",
  targets: [{ target: "title", title_id: "t9", settlement_id: null, label: "Energia de agosto" }],
};

type Posted = { form: ParsedForm; key: string | null };

let api: UploadServer;
let posted: Posted[];
let replies: (() => Response)[];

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
    api.failPart = () => ({ status: 422, code: "invalid", message, field: "part" });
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

  it("replaces a document's file with the replace purpose", async () => {
    const document = aDocument({ id: "doc-1" });
    await send(fileOf(600, "novo.pdf"), { kind: "replace", document });
    await screen.findByText("fechado");
    expect(api.opens[0].input).toMatchObject({ purpose: "finance_document_replace", target: { document_id: "doc-1" } });
  });
});

describe("settlement dialog's comprovante in parts", () => {
  it("says the baixa is saved when the upload is interrupted and continues the same upload", async () => {
    serveAccounts([anAccount()]);
    let settlements = 0;
    server.use(
      http.post("/settlements", ({ response }) => {
        settlements += 1;
        return response(201).json({ data: aSettlement() });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const title: Title = aTitle();
    renderPage(<SettlementDialog open onOpenChange={() => undefined} title={title} />);
    const dialog = await screen.findByRole("dialog", { name: `Dar baixa em ${title.description}` });
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    await userEvent.click(within(dialog).getByRole("button", { name: /Comprovante \(opcional\)/ }));
    await userEvent.upload(dialog.querySelector("input[type=file]") as HTMLInputElement, fileOf(2 * PART_SIZE, "pix.pdf"));
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Dar baixa" })).toBeEnabled());
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O envio do comprovante foi interrompido em 50%. A baixa está salva.");
    api.failPart = () => null;
    api.partCalls.length = 0;
    await userEvent.click(screen.getByRole("button", { name: "Tentar enviar de novo" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada. Comprovante anexado."));
    expect(api.partCalls.map((call) => call.n)).toEqual([2]);
    expect(settlements).toBe(1);
  });
});
