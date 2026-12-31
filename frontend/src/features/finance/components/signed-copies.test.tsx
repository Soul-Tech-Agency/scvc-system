import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { CONTRACT_ID } from "../test/factories";
import { renderPage, serveContract } from "../test/helpers";
import {
  USER_BETO,
  anAttachment,
  apiFailure,
  serveAttachmentRoutes,
  withCopies,
} from "../test/signed-copies";
import { ContractPage } from "./contract-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });

const pdfRow = anAttachment();
const removedRow = anAttachment({
  id: "01960000-0000-7000-8000-0000000003a2",
  file_name: "contrato-004-2026-2.jpg",
  kind: "photo",
  content_type: "image/jpeg",
  removed_by: { user_id: USER_BETO, name: "Beto" },
  removed_at: "2026-10-30T20:00:00Z",
});

function pdf(name = "scan.pdf") {
  return new File(["%PDF-1.4"], name, { type: "application/pdf" });
}

function manyCopies(count: number) {
  return Array.from({ length: count }, (_, index) =>
    anAttachment({ id: `01960000-0000-7000-8000-00000000040${index}`, file_name: `contrato-004-2026-${index + 1}.pdf` }),
  );
}

beforeEach(() => resetNavigation());

describe("Signed copies on the contract page", () => {
  it("lists the files with the system's name, who sent them, and the removed ones as a line", async () => {
    serveContract(() => withCopies([pdfRow, removedRow]));
    serveAttachmentRoutes();
    renderPage(<ContractPage id={CONTRACT_ID} />);

    expect(await screen.findByRole("heading", { level: 2, name: "Vias assinadas (1)" })).toBeInTheDocument();
    const item = screen.getByRole("listitem", { name: "contrato-004-2026-1.pdf" });
    expect(within(item).getByText(/^PDF · 3,2 MB · enviado por Ana em /)).toBeInTheDocument();
    expect(screen.getByText(/^Via removida por Beto em /)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Assinado: ir para as vias assinadas" })).toBeInTheDocument();
  });

  it("names a sender the API no longer finds as an ex-member", async () => {
    serveContract(() => withCopies([anAttachment({ uploaded_by: { user_id: USER_BETO, name: null } })]));
    renderPage(<ContractPage id={CONTRACT_ID} />);

    expect(await screen.findByText(/enviado por Usuário \(não é mais membro\) em /)).toBeInTheDocument();
  });

  it("marks a contract with no files as Sem via assinada and offers the first upload", async () => {
    serveContract(() => withCopies([]));
    renderPage(<ContractPage id={CONTRACT_ID} />);

    expect(await screen.findByText("Nenhuma via assinada.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Sem via assinada: ir para as vias assinadas" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Adicionar vias" })).toBeEnabled();
  });

  it("does not draw the add control for who can only read, and says so", async () => {
    serveContract(() => withCopies([pdfRow]));
    renderPage(<ContractPage id={CONTRACT_ID} />, { membership: restrictedTo("contract:read") });

    expect(await screen.findByRole("heading", { level: 2, name: "Vias assinadas (1)" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Adicionar vias" })).not.toBeInTheDocument();
    expect(screen.getByText("Você pode ver as vias, mas não anexar nem remover.")).toBeInTheDocument();
  });

  it("offers no Remover to who can only read, even for a file that member sent", async () => {
    serveContract(() => withCopies([pdfRow]));
    renderPage(<ContractPage id={CONTRACT_ID} />, { membership: restrictedTo("contract:read") });

    await userEvent.click(await screen.findByRole("button", { name: "Ações da via contrato-004-2026-1.pdf" }));

    expect(await screen.findByRole("menuitem", { name: "Baixar" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Remover" })).not.toBeInTheDocument();
  });

  it("offers Remover to who has contract:update", async () => {
    serveContract(() => withCopies([pdfRow]));
    renderPage(<ContractPage id={CONTRACT_ID} />, { membership: restrictedTo("contract:read", "contract:update") });

    await userEvent.click(await screen.findByRole("button", { name: "Ações da via contrato-004-2026-1.pdf" }));

    expect(await screen.findByRole("menuitem", { name: "Remover" })).toBeInTheDocument();
  });

  it("disables the add button at 10 files and says why", async () => {
    serveContract(() => withCopies(manyCopies(10)));
    renderPage(<ContractPage id={CONTRACT_ID} />);

    expect(await screen.findByRole("button", { name: "Adicionar vias" })).toBeDisabled();
    expect(screen.getByText("Este contrato já tem 10 arquivos. Remova um para enviar outro.")).toBeInTheDocument();
  });

  it("removes a file after the confirmation and reads the contract again", async () => {
    const success = vi.spyOn(notify, "success");
    let copies = [pdfRow];
    serveContract(() => withCopies(copies));
    const calls = serveAttachmentRoutes();
    renderPage(<ContractPage id={CONTRACT_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da via contrato-004-2026-1.pdf" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover esta via?" });
    expect(dialog).toHaveTextContent("Sem ela, o contrato volta a ficar sem via assinada.");
    copies = [{ ...pdfRow, removed_at: "2026-10-30T21:00:00Z", removed_by: pdfRow.uploaded_by }];
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(calls.removed).toEqual([pdfRow.id]));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Via removida."));
    expect(await screen.findByText(/^Via removida por Ana em /)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Sem via assinada: ir para as vias assinadas" })).toBeInTheDocument();
  });

  it("opens a PDF in a tab without an opener, through a blob forced to application/pdf", async () => {
    serveContract(() => withCopies([pdfRow]));
    serveAttachmentRoutes();
    const create = vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:pdf");
    vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
    const tab = { opener: "x" as unknown, location: { href: "" }, close: vi.fn() };
    const open = vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
    renderPage(<ContractPage id={CONTRACT_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Abrir contrato-004-2026-1.pdf" }));

    await waitFor(() => expect(tab.location.href).toBe("blob:pdf"));
    expect(open).toHaveBeenCalledWith("about:blank", "_blank");
    expect(tab.opener).toBeNull();
    const blob = create.mock.calls[0][0] as Blob;
    expect(blob.type).toBe("application/pdf");
  });

  it("tells the user when the browser blocks the tab, and fetches nothing", async () => {
    const error = vi.spyOn(notify, "error");
    serveContract(() => withCopies([pdfRow]));
    const calls = serveAttachmentRoutes();
    vi.spyOn(window, "open").mockReturnValue(null);
    const create = vi.spyOn(URL, "createObjectURL");
    renderPage(<ContractPage id={CONTRACT_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Abrir contrato-004-2026-1.pdf" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("O navegador bloqueou a abertura. Use Baixar."));
    expect(create).not.toHaveBeenCalled();
    expect(calls.uploads).toBe(0);
  });

  it("offers only Baixar for a document that is not a PDF", async () => {
    serveContract(() =>
      withCopies([anAttachment({ content_type: "text/html", file_name: "contrato-004-2026-1.html" })]),
    );
    renderPage(<ContractPage id={CONTRACT_ID} />);

    expect(await screen.findByRole("button", { name: "Baixar contrato-004-2026-1.html" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Abrir contrato-004-2026-1.html" })).not.toBeInTheDocument();
  });

  it("does not keep a photo preview in the cache after the row goes away", async () => {
    const photo = anAttachment({
      id: "01960000-0000-7000-8000-0000000003b1",
      kind: "photo",
      content_type: "image/jpeg",
      file_name: "contrato-004-2026-1.jpg",
    });
    serveContract(() => withCopies([photo]));
    serveAttachmentRoutes();
    vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:preview");
    vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
    const { queryClient, unmount } = renderPage(<ContractPage id={CONTRACT_ID} />);

    await waitFor(() =>
      expect(queryClient.getQueryCache().findAll({ queryKey: ["contract-attachment-preview"] })).toHaveLength(1),
    );
    unmount();
    await waitFor(() =>
      expect(queryClient.getQueryCache().findAll({ queryKey: ["contract-attachment-preview"] })).toHaveLength(0),
    );
  });

  it("keeps the focus on the list when the open photo is removed meanwhile", async () => {
    const photo = anAttachment({ kind: "photo", content_type: "image/jpeg", file_name: "contrato-004-2026-1.jpg" });
    let copies = [photo];
    serveContract(() => withCopies(copies));
    serveAttachmentRoutes();
    const { queryClient } = renderPage(<ContractPage id={CONTRACT_ID} />);
    const list = (await screen.findByRole("listitem", { name: photo.file_name })).closest("ul");
    await userEvent.click(screen.getByRole("button", { name: `Abrir ${photo.file_name}` }));
    expect(await screen.findByRole("dialog", { name: "Foto 1 de 1" })).toBeInTheDocument();

    copies = [{ ...photo, removed_by: { user_id: USER_BETO, name: "Beto" }, removed_at: "2026-10-30T20:00:00Z" }];
    void queryClient.invalidateQueries();

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(list).toHaveFocus());
  });

  it("sends a PDF and closes the sheet when every file ends", async () => {
    const success = vi.spyOn(notify, "success");
    let copies = [] as ReturnType<typeof anAttachment>[];
    serveContract(() => withCopies(copies));
    const calls = serveAttachmentRoutes();
    renderPage(<ContractPage id={CONTRACT_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Adicionar vias" }));
    const sheet = await screen.findByRole("dialog", { name: "Adicionar vias assinadas" });
    await userEvent.upload(within(sheet).getByLabelText("Escolher arquivos"), pdf());
    expect(within(sheet).getByText("PDF 1 · 8 B".replace(" · 8 B", ""), { exact: false })).toBeInTheDocument();
    expect(within(sheet).getByText("Vias: 1 de 10")).toBeInTheDocument();
    copies = [pdfRow];
    await userEvent.click(within(sheet).getByRole("button", { name: "Enviar" }));

    await waitFor(() => expect(calls.uploads).toBe(1));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Via enviada."));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Adicionar vias assinadas" })).not.toBeInTheDocument());
    expect(await screen.findByRole("heading", { level: 2, name: "Vias assinadas (1)" })).toBeInTheDocument();
  });

  it("tells the screen reader about the only file in the singular", async () => {
    serveContract(() => withCopies([]));
    serveAttachmentRoutes();
    renderPage(<ContractPage id={CONTRACT_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Adicionar vias" }));
    const sheet = await screen.findByRole("dialog", { name: "Adicionar vias assinadas" });
    const said: string[] = [];
    const observer = new MutationObserver((records) => {
      for (const { addedNodes } of records) addedNodes.forEach((node) => said.push(node.textContent ?? ""));
    });
    observer.observe(sheet, { childList: true, subtree: true });
    await userEvent.upload(within(sheet).getByLabelText("Escolher arquivos"), pdf());
    await userEvent.click(within(sheet).getByRole("button", { name: "Enviar" }));

    await waitFor(() => expect(said).toContain("1 de 1 arquivo enviado."));
    observer.disconnect();
  });

  it("keeps a failed file in the sheet with Reenviar and sends it again alone", async () => {
    serveContract(() => withCopies([]));
    const calls = serveAttachmentRoutes((call) =>
      call === 1
        ? apiFailure(500, "internal", "Erro interno. Tente novamente.")
        : new Response(JSON.stringify({ data: anAttachment({ id: "new" }) }), {
            status: 200,
            headers: { "Content-Type": "application/json" },
          }),
    );
    renderPage(<ContractPage id={CONTRACT_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Adicionar vias" }));
    const sheet = await screen.findByRole("dialog", { name: "Adicionar vias assinadas" });
    await userEvent.upload(within(sheet).getByLabelText("Escolher arquivos"), pdf());
    await userEvent.click(within(sheet).getByRole("button", { name: "Enviar" }));

    expect(await within(sheet).findByText(/Erro interno\. Tente novamente\./)).toBeInTheDocument();
    expect(within(sheet).getByText(/1 arquivo não foi enviado/)).toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("button", { name: "Reenviar PDF 1" }));

    await waitFor(() => expect(calls.uploads).toBe(2));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Adicionar vias assinadas" })).not.toBeInTheDocument());
  });

  it("refuses a file that is neither PDF nor photo, with the API's wording", async () => {
    serveContract(() => withCopies([]));
    renderPage(<ContractPage id={CONTRACT_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Adicionar vias" }));
    const sheet = await screen.findByRole("dialog", { name: "Adicionar vias assinadas" });
    await userEvent.upload(
      within(sheet).getByLabelText("Escolher arquivos"),
      new File(["x"], "contrato.docx", { type: "application/msword" }),
      { applyAccept: false },
    );

    expect(
      await within(sheet).findByText(/Envie o contrato assinado em PDF ou foto \(JPG, PNG ou WEBP\)\./),
    ).toBeInTheDocument();
    expect(within(sheet).getByRole("button", { name: /Remover da lista/ })).toBeInTheDocument();
    expect(within(sheet).getByRole("button", { name: "Enviar" })).toBeDisabled();
  });
});

describe("The signed copies of a closed contract", () => {
  const OWNER_REMOVES = "Contrato encerrado: só o dono remove uma via assinada.";
  const FULL = "Este contrato já tem 10 arquivos. Como está encerrado, só o dono remove um.";
  const REFUSAL = "Este contrato está encerrado. Só o dono pode remover a via assinada, pela tela do contrato.";
  const editor = () => ({ membership: restrictedTo("contract:read", "contract:update") });
  const closed = (attachments: Parameters<typeof withCopies>[0]) =>
    withCopies(attachments, { status: "closed", closed_at: "2026-11-20T12:00:00Z" });

  async function openMenu() {
    await userEvent.click(await screen.findByRole("button", { name: "Ações da via contrato-004-2026-1.pdf" }));
    await screen.findByRole("menuitem", { name: "Baixar" });
  }

  it("still takes copies from who edits, and says that only the owner removes one", async () => {
    serveContract(() => closed([pdfRow]));
    renderPage(<ContractPage id={CONTRACT_ID} />, editor());

    expect(await screen.findByText(OWNER_REMOVES)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Adicionar vias" })).toBeEnabled();
    await openMenu();
    expect(screen.getByRole("menuitem", { name: "Abrir" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Remover" })).not.toBeInTheDocument();
  });

  it("says nothing about removing when the only copy was already removed", async () => {
    serveContract(() => closed([removedRow]));
    renderPage(<ContractPage id={CONTRACT_ID} />, editor());

    expect(await screen.findByText(/^Via removida por Beto em /)).toBeInTheDocument();
    expect(screen.queryByText(OWNER_REMOVES)).not.toBeInTheDocument();
  });

  it("doesn't tell who edits to remove one of the 10 files", async () => {
    serveContract(() => closed(manyCopies(10)));
    renderPage(<ContractPage id={CONTRACT_ID} />, editor());

    expect(await screen.findByText(FULL)).toBeInTheDocument();
    expect(screen.getByText(OWNER_REMOVES)).toBeInTheDocument();
    expect(screen.queryByText(/Remova um para enviar outro/)).not.toBeInTheDocument();
  });

  it("says the same while the 10th file is being added", async () => {
    serveContract(() => closed(manyCopies(9)));
    renderPage(<ContractPage id={CONTRACT_ID} />, editor());

    await userEvent.click(await screen.findByRole("button", { name: "Adicionar vias" }));
    const sheet = await screen.findByRole("dialog", { name: "Adicionar vias assinadas" });
    await userEvent.upload(within(sheet).getByLabelText("Escolher arquivos"), pdf());
    expect(await within(sheet).findByText(FULL)).toBeInTheDocument();
  });

  it("reminds the owner that the contract is closed before the file is erased", async () => {
    serveContract(() => closed([pdfRow]));
    renderPage(<ContractPage id={CONTRACT_ID} />);

    await openMenu();
    expect(screen.queryByText(OWNER_REMOVES)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("menuitem", { name: "Remover" }));
    expect(await screen.findByRole("alertdialog", { name: "Remover esta via?" })).toHaveAccessibleDescription(
      "O contrato está encerrado. O arquivo contrato-004-2026-1.pdf é apagado de vez e não há como recuperá-lo. O contrato continua. Sem ela, o contrato volta a ficar sem via assinada.",
    );
  });

  it("keeps the file of a contract closed after the page opened, and shows who can remove it", async () => {
    let contract = withCopies([pdfRow]);
    serveContract(() => contract);
    server.use(
      http.delete("/contracts/{id}/attachments/{attachment_id}", ({ response }) =>
        response(403).json(errorBody("forbidden", REFUSAL)),
      ),
    );
    renderPage(<ContractPage id={CONTRACT_ID} />, editor());

    await openMenu();
    expect(screen.queryByText(OWNER_REMOVES)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover esta via?" });
    expect(dialog).not.toHaveTextContent("O contrato está encerrado.");
    contract = closed([pdfRow]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await within(dialog).findByText(REFUSAL)).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Remover" })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Fechar" }));
    expect(await screen.findByText(OWNER_REMOVES)).toBeInTheDocument();
    await openMenu();
    expect(screen.queryByRole("menuitem", { name: "Remover" })).not.toBeInTheDocument();
  });
});
