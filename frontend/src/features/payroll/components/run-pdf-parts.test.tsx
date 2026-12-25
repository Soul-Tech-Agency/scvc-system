import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { parseMultipart, URL_OF, type ParsedForm } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { server } from "@/test/msw/server";
import { PART_SIZE, serveUploads, type UploadServer } from "@/test/msw/uploads";
import { renderWithProviders } from "@/test/render";
import { fileOf, shortenPartRetries } from "@/test/uploads";

import { attachRunDocument } from "../api/runs";
import { RUN_PDF_TEXTS, RunPdfUpload, attachedNotice } from "./run-pdf-upload";

vi.mock("@/lib/api/upload-release", () => ({ isReleased: () => true }));

const RUN = "01960000-0000-7000-8000-00000000f001";

let api: UploadServer;
let forms: ParsedForm[];
const onAttached = vi.fn(async () => undefined);

beforeEach(() => {
  shortenPartRetries();
  setActiveCompanyId("0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10");
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
  onAttached.mockClear();
  api = serveUploads();
  forms = [];
  server.use(
    rawHttp.post(URL_OF(`/payroll/runs/${RUN}/documents`), async ({ request }) => {
      forms.push(parseMultipart(await request.text(), request.headers.get("Content-Type") ?? ""));
      return HttpResponse.json({ data: {} }, { status: 201 });
    }),
  );
});

async function send(file: File) {
  const { container } = renderWithProviders(<RunPdfUpload runId={RUN} onAttached={onAttached} />);
  await userEvent.upload(container.querySelector("input[type=file]") as HTMLInputElement, file);
  await userEvent.click(screen.getByRole("button", { name: "Anexar PDF" }));
  return container;
}

describe("attachRunDocument", () => {
  it.each([
    { status: 201, alreadyAttached: false },
    { status: 200, alreadyAttached: true },
  ])("tells a new document from one the run already had ($status)", async ({ status, alreadyAttached }) => {
    const document = { document_id: "d1", attached_at: "2026-11-20T12:00:00Z" };
    server.use(rawHttp.post(URL_OF(`/payroll/runs/${RUN}/documents`), () => HttpResponse.json({ data: document }, { status })));
    await expect(attachRunDocument(RUN, fileOf(600, "folha.pdf"))).resolves.toEqual({ document, alreadyAttached });
  });
});

describe("attachedNotice", () => {
  const document = {
    document_id: "d1",
    document_date: "2026-11-05",
    attached_at: "2026-11-20T12:00:00Z",
    attached_by: "u1",
    media_type: "application/pdf",
    purged: false,
    retain_until: "2031-11-20",
    size_bytes: 600,
  };

  it("uses the report's own date, only for a report the run already had", () => {
    expect(attachedNotice({ document, alreadyAttached: true })).toBe("Este relatório já estava anexado, com data de 05/11/2026.");
    expect(attachedNotice({ document, alreadyAttached: false })).toBe(RUN_PDF_TEXTS.attached);
    expect(attachedNotice({ document: { ...document, document_date: null }, alreadyAttached: true })).toBe(RUN_PDF_TEXTS.attached);
  });
});

describe("RunPdfUpload in parts", () => {
  it("says the report was already attached, with the date of the first one", async () => {
    const success = vi.spyOn(notify, "success");
    server.use(
      rawHttp.post(URL_OF(`/payroll/runs/${RUN}/documents`), () =>
        HttpResponse.json({ data: { document_id: "d1", document_date: "2026-11-30", attached_at: "2026-12-02T12:00:00Z" } }, { status: 200 }),
      ),
    );
    await send(fileOf(600, "folha.pdf"));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Este relatório já estava anexado, com data de 30/11/2026."));
    expect(success).toHaveBeenCalledTimes(1);
    expect(onAttached).toHaveBeenCalledTimes(1);
  });

  it("continues an interrupted file and goes back to the empty field at the end", async () => {
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    const container = await send(fileOf(2 * PART_SIZE, "folha.pdf"));
    expect(await screen.findByText("Envio interrompido em 50%.")).toBeInTheDocument();
    expect(screen.queryByText(/Nada foi guardado/)).not.toBeInTheDocument();
    expect(api.opens[0].input).toMatchObject({ purpose: "payroll_run_document", target: { run_id: RUN } });

    api.failPart = () => null;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo o envio de folha.pdf" }));
    await waitFor(() => expect(onAttached).toHaveBeenCalledTimes(1));
    expect(forms).toHaveLength(1);
    expect(forms[0].get("file_name")).toBe("folha.pdf");
    expect(container.querySelector("input[type=file]")).not.toBeNull();
    expect(screen.queryByText("folha.pdf")).not.toBeInTheDocument();
  });

  it("cancels in the company the page opened with, and reads the run again when the answer was lost", async () => {
    server.use(rawHttp.post(URL_OF(`/payroll/runs/${RUN}/documents`), () => HttpResponse.error()));
    await send(fileOf(PART_SIZE, "folha.pdf"));
    await screen.findByText("Envio interrompido em 100%.");
    act(() => setActiveCompanyId("0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a11"));
    await userEvent.click(screen.getByRole("button", { name: "Cancelar envio de folha.pdf" }));
    await waitFor(() => expect(onAttached).toHaveBeenCalledTimes(1));
    expect(api.canceledBy).toEqual(["0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10"]);
  });

  it("cancels from the row and gives the field back", async () => {
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    const container = await send(fileOf(2 * PART_SIZE, "folha.pdf"));
    await screen.findByText("Envio interrompido em 50%.");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar envio de folha.pdf" }));
    await waitFor(() => expect(container.querySelector("input[type=file]")).not.toBeNull());
    expect(api.canceled).toHaveLength(1);
    expect(forms).toEqual([]);
  });
});
