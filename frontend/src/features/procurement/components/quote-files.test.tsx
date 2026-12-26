import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { serveUploads } from "@/test/msw/uploads";
import { resetNavigation } from "@/test/navigation";
import { fileOf, gate, shortenPartRetries } from "@/test/uploads";

import type { QuoteFile } from "../api/quote-files";
import { THREE_QUOTES, aRequest } from "../test/factories";
import { BUYER, member, renderPage, serveMe, serveNames, serveRequest, serveSettings } from "../test/helpers";
import { PurchaseRequestPage } from "./purchase-request-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const DETAILS: NonNullable<QuoteFile["details"]> = {
  kind: "pdf",
  content_type: "application/pdf",
  uploaded_by: "01960000-0000-7000-8000-0000000000c1",
  uploaded_by_name: "Ana",
  uploaded_at: "2026-10-17T11:32:00Z",
  removable: true,
};

function aFile(id: string, name: string, details: Partial<typeof DETAILS> = {}): QuoteFile {
  return { id, name, size_bytes: 1_258_291, details: { ...DETAILS, ...details } };
}

function serveFiles(initial: QuoteFile[]) {
  const state = { files: initial, sent: [] as unknown[], removed: [] as string[], status: 201 as 200 | 201, canSend: true };
  const base = "/purchase-requests/{id}/quotes/{quote_id}/files";
  server.use(
    http.get(base, ({ response }) => response(200).json({ data: state.files, meta: { can_send: state.canSend } })),
    http.post(base, async ({ request, params, response }) => {
      const body = await request.json();
      state.sent.push([params.id, params.quote_id, body.file_name]);
      const added = aFile(`n${state.sent.length}`, body.file_name ?? "");
      if (state.status === 201) state.files = [...state.files, added];
      return response(state.status).json({ data: added });
    }),
    http.delete(`${base}/{file_id}`, ({ params, response }) => {
      state.removed.push(params.file_id);
      state.files = state.files.filter((file) => file.id !== params.file_id);
      return response(204).empty();
    }),
  );
  return state;
}

async function openFiles(files: QuoteFile[], { membership = BUYER, canSend = true }: { membership?: typeof BUYER; canSend?: boolean } = {}) {
  serveRequest(aRequest({ status: "quoting", quotes: THREE_QUOTES, lowest_total: 41000 }));
  const state = serveFiles(files);
  state.canSend = canSend;
  const uploads = serveUploads();
  renderPage(<PurchaseRequestPage id="request-12" />, { membership });
  await userEvent.click(await screen.findByRole("button", { name: "Ações da cotação Loja B" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Arquivos" }));
  const sheet = await screen.findByRole("dialog", { name: "Loja B" });
  return { state, uploads, sheet, block: within(sheet) };
}

describe("QuoteFiles", () => {
  beforeEach(() => {
    resetNavigation();
    shortenPartRetries();
    setActiveCompanyId("0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10");
    vi.spyOn(notify, "success");
    vi.spyOn(notify, "info");
    serveMe();
    serveNames();
    serveSettings(false);
  });

  it("lists the quote's files and sends one in parts to that quote (AC-17)", async () => {
    const { state, uploads, sheet, block } = await openFiles([aFile("f1", "orcamento.pdf")]);
    expect(await block.findByText(/^PDF · 1,2 MB · Ana/)).toBeInTheDocument();
    expect(await seriousAxeViolations(sheet)).toEqual([]);

    await userEvent.upload(await block.findByLabelText("Adicionar arquivo"), fileOf(500, "nota.pdf"));

    expect(await block.findByRole("button", { name: "Ver nota.pdf" })).toBeInTheDocument();
    expect(uploads.opens.map(({ input }) => [input.purpose, input.target])).toEqual([
      ["procurement_quote_file", { request_id: "request-12", quote_id: "quote-b" }],
    ]);
    expect(state.sent).toEqual([["request-12", "quote-b", "nota.pdf"]]);
    expect(notify.success).toHaveBeenCalledWith("Arquivo adicionado.");
  });

  it("takes no more than 5, and says when the file was already there", async () => {
    const four = [1, 2, 3, 4].map((index) => aFile(`f${index}`, `${index}.pdf`));
    const { state, block } = await openFiles(four);
    state.status = 200;
    const input = await block.findByLabelText("Adicionar arquivo");
    await userEvent.upload(input, fileOf(500, "1.pdf"));
    await waitFor(() => expect(notify.info).toHaveBeenCalledWith("Este arquivo já estava na cotação."));
    state.status = 201;
    await waitFor(() => expect(input).toBeEnabled());
    await userEvent.upload(input, fileOf(501, "5.pdf"));
    expect(await block.findByRole("button", { name: "Ver 5.pdf" })).toBeInTheDocument();
    expect((await block.findAllByText("Esta cotação já tem 5 arquivos.")).length).toBeGreaterThan(0);
    expect(input).toBeDisabled();
  });

  it("asks before the sheet closes while a file is sent", async () => {
    const { uploads, block } = await openFiles([]);
    const part = gate();
    uploads.onPart = () => part.wait;
    await userEvent.upload(await block.findByLabelText("Adicionar arquivo"), fileOf(500, "nota.pdf"));
    await waitFor(() => expect(uploads.partCalls).toHaveLength(1));

    await userEvent.keyboard("{Escape}");
    const question = within(await screen.findByRole("alertdialog", { name: "Sair sem terminar o envio?" }));
    expect(question.getByText("O envio para. Para continuar, abra esta cotação de novo e escolha o mesmo arquivo.")).toBeInTheDocument();
    await userEvent.click(question.getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(screen.getByRole("dialog", { name: "Loja B" })).toBeInTheDocument();

    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Sair desta tela" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Loja B" })).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: "Ações da cotação Loja B" })).toHaveFocus());
    part.open();
  });

  it("gives the focus back after a photo and after the sheet", async () => {
    const { block } = await openFiles([aFile("f1", "camera.png", { kind: "photo", content_type: "image/png" })]);
    const see = await block.findByRole("button", { name: "Ver camera.png" });
    await userEvent.click(see);
    expect(await screen.findByRole("dialog", { name: "Foto 1 de 1" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(see).toHaveFocus());
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.getByRole("button", { name: "Ações da cotação Loja B" })).toHaveFocus());
  });

  it("removes a file after asking", async () => {
    const { state, block } = await openFiles([aFile("f1", "orcamento.pdf"), aFile("f2", "outro.pdf", { removable: false })]);
    expect(await block.findByText("outro.pdf")).toBeInTheDocument();
    expect(block.queryByRole("button", { name: "Ações do arquivo outro.pdf" })).toBeInTheDocument();
    await userEvent.click(block.getByRole("button", { name: "Ações do arquivo orcamento.pdf" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o arquivo “orcamento.pdf”?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(state.removed).toEqual(["f1"]));
    await waitFor(() => expect(block.queryByText("orcamento.pdf")).not.toBeInTheDocument());
  });

  it("asks before the sheet closes with a file that stopped, and closes with one that can't be sent", async () => {
    const { uploads, block } = await openFiles([]);
    uploads.failPart = () => "network";
    await userEvent.upload(await block.findByLabelText("Adicionar arquivo"), fileOf(500, "nota.pdf"));
    expect(await block.findByRole("button", { name: "Tentar de novo o envio de nota.pdf" })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    const question = await screen.findByRole("alertdialog", { name: "Sair sem terminar o envio?" });
    await userEvent.click(within(question).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(question).not.toBeInTheDocument());
    await userEvent.click(block.getByRole("button", { name: /^(Cancelar envio de|Remover) / }));
    const cancel = screen.queryByRole("alertdialog");
    if (cancel) await userEvent.click(within(cancel).getByRole("button", { name: "Cancelar envio" }));
    await waitFor(() => expect(block.queryByText("nota.pdf")).not.toBeInTheDocument());
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Loja B" })).not.toBeInTheDocument());
  });

  it("reads the list again before refusing a 5th file whose answer was lost", async () => {
    const four = [1, 2, 3, 4].map((index) => aFile(`f${index}`, `${index}.pdf`));
    const { state, uploads, block } = await openFiles(four);
    let listFails = false;
    server.use(
      http.get("/purchase-requests/{id}/quotes/{quote_id}/files", ({ response }) =>
        listFails ? response.untyped(Response.error()) : response(200).json({ data: state.files, meta: { can_send: true } }),
      ),
      http.post("/purchase-requests/{id}/quotes/{quote_id}/files", ({ response }) => {
        state.files = [...four, { ...aFile("f5", "5.pdf"), size_bytes: 500 }];
        listFails = true;
        return response.untyped(Response.error());
      }),
    );
    await userEvent.upload(await block.findByLabelText("Adicionar arquivo"), fileOf(500, "5.pdf"));
    const again = await block.findByRole("button", { name: "Tentar de novo o envio de 5.pdf" });
    listFails = false;
    uploads.onOpen = () => ({ status: 422, code: "quote_file_limit", message: "Esta cotação já tem 5 arquivos." });
    await userEvent.click(again);
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Arquivo adicionado."));
    expect(await block.findByRole("button", { name: "Ver 5.pdf" })).toBeInTheDocument();
    expect(block.queryByText(/^Não enviado/)).not.toBeInTheDocument();
  });

  it("offers sending by what the server says, not by the member's permissions", async () => {
    const reader = member(["purchase_request:read", "quote:read"]);
    const { block } = await openFiles([aFile("f1", "orcamento.pdf")], { membership: reader });
    expect(await block.findByLabelText("Adicionar arquivo")).toBeInTheDocument();
  });

  it("lets who registered the quote, without quote:update, send a file and remove only his own", async () => {
    const quoter = member(["purchase_request:read", "quote:read", "quote:create"]);
    const files = [aFile("f1", "minha.pdf"), aFile("f2", "outra.pdf", { removable: false })];
    const { block } = await openFiles(files, { membership: quoter });
    expect(await block.findByLabelText("Adicionar arquivo")).toBeInTheDocument();
    await userEvent.click(block.getByRole("button", { name: "Ações do arquivo outra.pdf" }));
    expect(await screen.findByRole("menu")).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Remover" })).not.toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await block.findByRole("button", { name: "Ações do arquivo minha.pdf" }));
    expect(await screen.findByRole("menuitem", { name: "Remover" })).toBeInTheDocument();
  });

  it("only shows the files when nothing can be sent", async () => {
    const { block } = await openFiles([aFile("f1", "orcamento.pdf", { removable: false })], { canSend: false });
    expect(await block.findByText("orcamento.pdf")).toBeInTheDocument();
    expect(block.queryByLabelText("Adicionar arquivo")).not.toBeInTheDocument();
  });

  it("says there is no file when nothing can be sent", async () => {
    const { block } = await openFiles([], { canSend: false });
    expect(await block.findByText("Nenhum arquivo.")).toBeInTheDocument();
    expect(block.queryByLabelText("Adicionar arquivo")).not.toBeInTheDocument();
  });
});
