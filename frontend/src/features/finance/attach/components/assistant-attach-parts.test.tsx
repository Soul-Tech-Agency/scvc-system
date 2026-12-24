import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ACTIVE_COMPANY_KEY } from "@/lib/active-company";
import { aCompany, pageOf } from "@/test/factories";
import { parseMultipart, URL_OF, type ParsedForm } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { server } from "@/test/msw/server";
import { PART_SIZE, serveUploads, type UploadServer } from "@/test/msw/uploads";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";
import { fileOf, shortenPartRetries } from "@/test/uploads";

import type { AttachTargetItem } from "../api/paths";
import { AssistantAttachPage } from "./assistant-attach-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("@/lib/api/upload-release", () => ({ isReleased: () => true }));
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

const COMPANY = "0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10";
const ACTIVE = "01960000-0000-7000-8000-0000000000c9";
const TARGET = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f55";
const DONE = "Pronto. Volte à conversa e diga que terminou.";

type Posted = { form: ParsedForm; key: string | null; company: string | null };

let api: UploadServer;

beforeEach(() => {
  resetNavigation();
  shortenPartRetries();
  window.localStorage.setItem(ACTIVE_COMPANY_KEY, ACTIVE);
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
  api = serveUploads();
});

function openPage(kind: "contrato" | "baixa", route: string, reply: () => Response): Posted[] {
  const posted: Posted[] = [];
  const base = { id: TARGET, state: "ok" as const, message: null, limit: 10, documents_count: 0, partner_ids: [] };
  const target: AttachTargetItem =
    kind === "contrato"
      ? { ...base, offset: null, label: { kind: "sale", number: "004/2026", status: "open", partner_name: "Agro Comércio" } }
      : {
          ...base,
          offset: false,
          label: { net: 5000000, settled_on: "2026-10-03", installment_number: 1, title_id: "t1", title_kind: "receivable", title_description: "Venda soja", partner_name: "RK" },
        };
  server.use(
    rawHttp.get(URL_OF("/companies"), () =>
      HttpResponse.json(pageOf([aCompany({ id: COMPANY, name: "Fazenda Boa Vista" }), aCompany({ id: ACTIVE, name: "Cerealista Boa Safra" })])),
    ),
    rawHttp.get(URL_OF("/attach-targets"), () =>
      HttpResponse.json({
        data: {
          target: kind === "contrato" ? "contract" : "settlement",
          types: kind === "contrato" ? [] : ["comprovante", "recibo", "outro"],
          attach_url: null,
          targets: [target],
        },
      }),
    ),
    rawHttp.get(URL_OF("/documents/duplicates"), () => HttpResponse.json({ duplicates: [], restricted_count: 0 })),
    rawHttp.post(URL_OF(route), async ({ request }) => {
      posted.push({
        form: parseMultipart(await request.text(), request.headers.get("Content-Type") ?? ""),
        key: request.headers.get("Idempotency-Key"),
        company: request.headers.get("X-Company-Id"),
      });
      return reply();
    }),
  );
  setLocation("/anexar", `empresa=${COMPANY}&alvo=${kind}&ids=${TARGET}${kind === "baixa" ? "&tipo=comprovante" : ""}`);
  renderWithProviders(<AssistantAttachPage />);
  return posted;
}

async function attach(files: File[]) {
  await screen.findByRole("button", { name: "Anexar" });
  const input = document.querySelector<HTMLInputElement>("input[type=file]");
  if (!input) throw new Error("no file input");
  await userEvent.upload(input, files);
  const button = await screen.findByRole("button", { name: files.length === 1 ? "Anexar 1 arquivo" : `Anexar ${files.length} arquivos` });
  await waitFor(() => expect(button).toBeEnabled());
  await userEvent.click(button);
}

const row = async (name: string) => {
  const list = await screen.findByRole("list", { name: "Arquivos escolhidos" });
  const found = within(list).getAllByRole("listitem").find((item) => item.textContent?.includes(name));
  if (!found) throw new Error(`no row ${name}`);
  return found;
};

describe("AssistantAttachPage sending a contract's copy in parts", () => {
  it("opens with the link's company, continues after a drop and ends in success", async () => {
    const posted = openPage("contrato", `/contracts/${TARGET}/attachments`, () =>
      HttpResponse.json({ data: { id: "att" } }, { status: 201 }),
    );
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    await attach([fileOf(2 * PART_SIZE, "contrato.pdf")]);
    expect(await within(await row("PDF 1")).findByText("Envio interrompido em 50%.")).toBeInTheDocument();
    expect(screen.queryByText(/não foi enviado/)).not.toBeInTheDocument();
    expect(api.opens[0]).toMatchObject({
      company: COMPANY,
      input: { purpose: "finance_contract_attachment", target: { contract_id: TARGET } },
    });
    api.failPart = () => null;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo o envio de PDF 1" }));
    await screen.findByRole("heading", { name: DONE });
    expect(posted).toHaveLength(1);
    expect(posted[0].company).toBe(COMPANY);
    expect(posted[0].form.has("upload_id")).toBe(true);
  });
});
