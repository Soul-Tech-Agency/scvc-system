import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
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
  removed_by: { user_id: USER_BETO, name: "Beto", member: true },
  removed_at: "2026-10-30T20:00:00Z",
});

function pdf(name = "scan.pdf") {
  return new File(["%PDF-1.4"], name, { type: "application/pdf" });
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

  it("disables the add button at 10 files and says why", async () => {
    const ten = Array.from({ length: 10 }, (_, index) =>
      anAttachment({ id: `01960000-0000-7000-8000-00000000040${index}`, file_name: `contrato-004-2026-${index + 1}.pdf` }),
    );
    serveContract(() => withCopies(ten));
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

  it("opens a PDF in a new tab through a blob", async () => {
    serveContract(() => withCopies([pdfRow]));
    serveAttachmentRoutes();
    const create = vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:pdf");
    vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
    const open = vi.spyOn(window, "open").mockReturnValue({} as Window);
    renderPage(<ContractPage id={CONTRACT_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Abrir contrato-004-2026-1.pdf" }));

    await waitFor(() => expect(open).toHaveBeenCalledWith("blob:pdf", "_blank"));
    expect(create).toHaveBeenCalled();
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
