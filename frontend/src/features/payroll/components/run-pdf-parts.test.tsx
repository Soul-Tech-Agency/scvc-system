import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { parseMultipart, URL_OF, type ParsedForm } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { server } from "@/test/msw/server";
import { PART_SIZE, serveUploads, type UploadServer } from "@/test/msw/uploads";
import { renderWithProviders } from "@/test/render";
import { fileOf, shortenPartRetries } from "@/test/uploads";

import { attachRunDocument } from "../api/runs";
import { RunPdfUpload } from "./run-pdf-upload";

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

describe("RunPdfUpload in parts", () => {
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
