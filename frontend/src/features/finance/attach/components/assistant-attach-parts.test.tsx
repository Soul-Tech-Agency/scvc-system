import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ACTIVE_COMPANY_KEY } from "@/lib/active-company";
import { aCompany, pageOf } from "@/test/factories";
import { aDocument, parseMultipart, URL_OF, type ParsedForm } from "@/test/finance-documents/factories";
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
      ? { ...base, offset: null, label: { kind: "sale", number: "004/2026", status: "open", partner_id: "p2", partner_name: "Agro Comércio" } }
      : {
          ...base,
          offset: false,
          label: { net: 5000000, settled_on: "2026-10-03", installment_number: 1, title_id: "t1", title_kind: "receivable", title_description: "Venda soja", partner_id: "p1", partner_name: "RK" },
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

describe("AssistantAttachPage sending documents in parts", () => {
  const created = () => HttpResponse.json({ data: aDocument({ id: "new" }) }, { status: 201 });

  it("locks the type while an interrupted file can continue", async () => {
    openPage("baixa", "/documents", created);
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    await attach([fileOf(2 * PART_SIZE, "pix.pdf")]);
    await within(await row("pix.pdf")).findByText("Envio interrompido em 50%.");
    expect(screen.getByRole("combobox")).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar envio de pix.pdf" }));
    await waitFor(() => expect(screen.getByRole("combobox")).toBeEnabled());
  });

  it("keeps an interrupted file while the other one is attached, then continues it with the same key", async () => {
    const posted = openPage("baixa", "/documents", created);
    let first: string | null = null;
    api.failPart = ({ id, n }) => {
      if (n === 1) return null;
      first ??= id;
      return id === first ? "network" : null;
    };
    await attach([fileOf(2 * PART_SIZE, "pix-1.pdf"), fileOf(600, "pix-2.pdf")]);
    expect(await within(await row("pix-1.pdf")).findByText("Envio interrompido em 50%.")).toBeInTheDocument();
    expect(await within(await row("pix-2.pdf")).findByText("Enviado")).toBeInTheDocument();
    expect(screen.getByText("1 arquivo com envio interrompido. Tente de novo ou cancele.")).toBeInTheDocument();
    expect(screen.getByText("1 de 2 arquivos enviados")).toBeInTheDocument();
    expect(posted).toHaveLength(1);

    api.failPart = () => null;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo o envio de pix-1.pdf" }));
    await screen.findByRole("heading", { name: DONE });
    expect(posted.map(({ form }) => form.get("file_name"))).toEqual(["pix-2.pdf", "pix-1.pdf"]);
    expect(api.opens[0].input).toMatchObject({
      purpose: "finance_document",
      target: { type: "comprovante", links: [{ target: "settlement", id: TARGET }] },
    });
  });

  it("gives the page's own duplicate question back after the parts, and does not send them again", async () => {
    let asked = false;
    const posted = openPage("baixa", "/documents", () => {
      if (asked) return created();
      asked = true;
      return HttpResponse.json({ error: { code: "possible_duplicate", message: "x", field: null, duplicates: [] } }, { status: 409 });
    });
    await attach([fileOf(2 * PART_SIZE, "pix-1.pdf")]);
    const anyway = await screen.findByRole("button", { name: "Anexar mesmo assim" });
    api.partCalls.length = 0;
    await userEvent.click(anyway);
    await screen.findByRole("heading", { name: DONE });
    expect(api.partCalls).toEqual([]);
    expect(posted[1].form.get("confirm_duplicate")).toBe("true");
  });

  it("takes a canceled file off the list and discards it on the server", async () => {
    openPage("baixa", "/documents", created);
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    await attach([fileOf(2 * PART_SIZE, "pix-1.pdf")]);
    await screen.findByText("Envio interrompido em 50%.");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar envio de pix-1.pdf" }));
    await waitFor(() => expect(screen.queryByRole("list", { name: "Arquivos escolhidos" })).not.toBeInTheDocument());
    expect(api.canceled).toHaveLength(1);
  });
});
