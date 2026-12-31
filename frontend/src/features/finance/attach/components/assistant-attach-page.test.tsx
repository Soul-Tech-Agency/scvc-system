import { act, configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ACTIVE_COMPANY_KEY } from "@/lib/active-company";
import { aCompany, errorBody, pageOf } from "@/test/factories";
import { aDocument, parseMultipart, URL_OF, type ParsedForm } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { resetNavigation, setLocation } from "@/test/navigation";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";

import type { AttachTargetItem, AttachTargets } from "../api/paths";
import { AssistantAttachPage } from "./assistant-attach-page";
import { AttachSuccess } from "./attach-success";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const COMPANY = "0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10";
const ACTIVE = "01960000-0000-7000-8000-0000000000c9";
const A = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f55";
const B = "6a7b8c9d-0e1f-4a2b-9c3d-4e5f6a7b8c9d";
const NBSP = / /g;

const company = aCompany({ id: COMPANY, name: "Fazenda Boa Vista" });
const activeCompany = aCompany({ id: ACTIVE, name: "Cerealista Boa Safra" });

function settlement(id: string, installment: number, overrides: Partial<AttachTargetItem> = {}): AttachTargetItem {
  return {
    id,
    state: "ok",
    message: null,
    offset: false,
    documents_count: 0,
    limit: 10,
    partner_ids: [],
    label: { net: 5000000, settled_on: "2026-10-03", installment_number: installment, title_id: "t1", title_kind: "receivable", title_description: "Venda soja TX", partner_id: "p1", partner_name: "TX" },
    ...overrides,
  };
}

function body(targets: AttachTargetItem[], overrides: Partial<AttachTargets> = {}) {
  return { data: { target: "settlement", types: ["comprovante", "recibo", "outro"], attach_url: null, targets, ...overrides } };
}

type Calls = { companies: number; targets: string[]; headers: (string | null)[] };

function serve(targetsReply: () => Response, companies = [company, activeCompany]): Calls {
  const calls: Calls = { companies: 0, targets: [], headers: [] };
  server.use(
    rawHttp.get(URL_OF("/companies"), () => {
      calls.companies += 1;
      return HttpResponse.json(pageOf(companies));
    }),
    rawHttp.get(URL_OF("/attach-targets"), ({ request }) => {
      calls.targets.push(new URL(request.url).search);
      calls.headers.push(request.headers.get("X-Company-Id"));
      return targetsReply();
    }),
    rawHttp.get(URL_OF("/documents/duplicates"), () => HttpResponse.json({ duplicates: [], restricted_count: 0 })),
  );
  return calls;
}

function open(query: string) {
  setLocation("/anexar", query);
  return renderWithProviders(<AssistantAttachPage />);
}

const LINK = `empresa=${COMPANY}&alvo=baixa&ids=${A}&tipo=comprovante`;

beforeEach(() => {
  resetNavigation();
  window.localStorage.setItem(ACTIVE_COMPANY_KEY, ACTIVE);
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
});

async function chooseFiles(...files: File[]) {
  const input = document.querySelector<HTMLInputElement>("input[type=file]");
  if (!input) throw new Error("no file input");
  await userEvent.upload(input, files);
}

const pdf = (name = "pix-tx-0310.pdf") => new File(["%PDF-1.4"], name, { type: "application/pdf" });

async function attach(name: string | RegExp) {
  const button = await screen.findByRole("button", { name });
  await waitFor(() => expect(button).toBeEnabled());
  await userEvent.click(button);
}

type Posted = { form: ParsedForm; key: string | null; company: string | null };

function servePost(reply: (index: number, form: ParsedForm) => Response): Posted[] {
  const posted: Posted[] = [];
  server.use(
    rawHttp.post(URL_OF("/documents"), async ({ request }) => {
      const form = parseMultipart(await request.text(), request.headers.get("Content-Type") ?? "");
      posted.push({
        form,
        key: request.headers.get("Idempotency-Key"),
        company: request.headers.get("X-Company-Id"),
      });
      return reply(posted.length, form);
    }),
  );
  return posted;
}

const created = () => HttpResponse.json({ data: aDocument({ id: "new" }) }, { status: 201 });

describe("AssistantAttachPage: blocking states", () => {
  it("renders the company loading state without a skeleton inside a paragraph (valid HTML, no hydration error)", async () => {
    server.use(rawHttp.get(URL_OF("/companies"), () => new Promise<Response>(() => undefined)));
    const { container } = open(LINK);
    const loading = await screen.findAllByText("Carregando…");
    for (const item of loading) expect(item.closest("p")).toBeNull();
    expect(container.querySelector("p [data-slot='skeleton']")).toBeNull();
    for (const paragraph of container.querySelectorAll("p")) {
      expect(paragraph.querySelector("div")).toBeNull();
    }
  });

  it("lists two attached files that share a name without duplicate React keys", () => {
    const error = vi.spyOn(console, "error").mockImplementation(() => undefined);
    renderWithProviders(
      <AttachSuccess kind="baixa" targets={[settlement(A, 1)]} names={["pix.pdf", "pix.pdf"]} documents={[]} canView={false} onAnother={() => undefined} />,
    );
    expect(screen.getAllByText("pix.pdf")).toHaveLength(2);
    expect(error.mock.calls.flat().join(" ")).not.toMatch(/same key|unique "key"/);
    error.mockRestore();
  });

  it("shows Link incompleto before any call (AC-3)", async () => {
    const calls = serve(() => HttpResponse.json(body([])));
    open(`empresa=${COMPANY}&alvo=baixa`);
    expect(await screen.findByRole("heading", { level: 1, name: "Link incompleto" })).toBeInTheDocument();
    expect(screen.getByText("Peça um novo link ao assistente.")).toBeInTheDocument();
    expect(screen.queryByText("Carregando…")).not.toBeInTheDocument();
    for (const link of screen.getAllByRole("link", { name: "Ir para o sistema" })) expect(link).toHaveAttribute("href", "/");
    expect(calls.companies).toBe(0);
    expect(calls.targets).toEqual([]);
  });

  it("refuses a company the member does not have, without reading the targets (AC-5)", async () => {
    const calls = serve(() => HttpResponse.json(body([])), [activeCompany]);
    open(LINK);
    expect(await screen.findByRole("heading", { name: "Este link não é para você" })).toBeInTheDocument();
    expect(calls.targets).toEqual([]);
    expect(screen.queryByText(/Fazenda Boa Vista/)).not.toBeInTheDocument();
  });

  it("shows the screen's 403 text for the kind (AC-5)", async () => {
    serve(() => HttpResponse.json(errorBody("forbidden", "x"), { status: 403 }));
    open(LINK);
    expect(await screen.findByText("Você não tem permissão para anexar arquivos nesta baixa.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Anexar/ })).not.toBeInTheDocument();
  });

  it("shows not found when a target is missing, even if the others exist (AC-4)", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 1), { ...settlement(B, 2), state: "not_found", label: null, documents_count: null }])));
    open(`empresa=${COMPANY}&alvo=baixa&ids=${A},${B}`);
    expect(await screen.findByRole("heading", { name: "Não encontramos onde anexar" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Anexar/ })).not.toBeInTheDocument();
  });

  it("shows a reversed baixa with the API message and no file field (AC-4)", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2, { state: "reversed", message: "Esta baixa foi estornada: não recebe novos documentos.", documents_count: 1 })])));
    open(LINK);
    expect(await screen.findByText("Baixa estornada")).toBeInTheDocument();
    expect(screen.getByText("Esta baixa foi estornada: não recebe novos documentos.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Escolher arquivos/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Anexar" })).not.toBeInTheDocument();
  });

  it("blocks a target already at 10 documents", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2, { state: "full", documents_count: 10 })])));
    open(LINK);
    expect(await screen.findByText("10 de 10")).toBeInTheDocument();
    expect(screen.getByText(/já tem 10 documentos/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Anexar" })).not.toBeInTheDocument();
  });
});

describe("AssistantAttachPage: preview (AC-6)", () => {
  it("reads the targets with the link's company header and never changes the active company (AC-5)", async () => {
    const calls = serve(() => HttpResponse.json(body([settlement(A, 2)])));
    open(LINK);
    expect(await screen.findByRole("heading", { level: 1, name: "Anexar comprovante" })).toBeInTheDocument();
    expect(screen.getByText("Empresa: Fazenda Boa Vista")).toBeInTheDocument();
    expect(document.body.textContent?.replace(NBSP, " ")).toContain("Baixa de R$ 50.000,00 de 03/10/2026 · parcela 2 · Venda soja TX · TX");
    expect(screen.getByText("0 de 10")).toBeInTheDocument();
    expect(calls.headers).toEqual([COMPANY]);
    expect(calls.targets[0]).toContain(`target=settlement`);
    expect(window.localStorage.getItem(ACTIVE_COMPANY_KEY)).toBe(ACTIVE);
    expect(screen.getByText("Este pedido é da empresa Fazenda Boa Vista. O anexo vai para ela, não para Cerealista Boa Safra.")).toBeInTheDocument();
  });

  it("offers the route's types, with the suggestion chosen and its helper", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2)])));
    open(LINK);
    const select = await screen.findByRole("combobox", { name: "Tipo do documento" });
    expect(select).toHaveTextContent("Comprovante de pagamento");
    expect(screen.getByText("Sugerido pelo assistente. Você pode trocar.")).toBeInTheDocument();
  });

  it("takes the heading focus back if it is lost on load, without stealing it from a field", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2)])));
    open(LINK);
    const heading = await screen.findByRole("heading", { name: "Anexar comprovante" });
    await waitFor(() => expect(heading).toHaveFocus());
    heading.blur();
    await waitFor(() => expect(heading).toHaveFocus());
    const select = screen.getByRole("combobox", { name: "Tipo do documento" });
    select.focus();
    await new Promise((resolve) => setTimeout(resolve, 1200));
    expect(select).toHaveFocus();
  });

  it("drops a suggestion that is not among the route's types, with no helper", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2)])));
    open(`empresa=${COMPANY}&alvo=baixa&ids=${A}&tipo=boleto`);
    const select = await screen.findByRole("combobox", { name: "Tipo do documento" });
    expect(select).toHaveTextContent("Escolha o tipo");
    expect(screen.queryByText(/Sugerido pelo assistente/)).not.toBeInTheDocument();
  });

  it("fixes an offset baixa on Outro with the hint and the badge", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2, { offset: true })], { types: ["outro"] })));
    open(LINK);
    const select = await screen.findByRole("combobox", { name: "Tipo do documento" });
    expect(select).toHaveTextContent("Outro");
    expect(screen.getByText("Compensado na troca")).toBeInTheDocument();
    expect(screen.getByText("Esta baixa é uma compensação da troca: não houve pagamento, então o tipo é Outro.")).toBeInTheDocument();
  });

  it("says which baixas a file links to when there are several, and collapses from the 6th", async () => {
    const ids = Array.from({ length: 7 }, (_, index) => `00000000-0000-4000-8000-${String(index).padStart(12, "0")}`);
    serve(() => HttpResponse.json(body(ids.map((id, index) => settlement(id, index + 1)))));
    open(`empresa=${COMPANY}&alvo=baixa&ids=${ids.join(",")}`);
    expect(await screen.findByText("Cada arquivo fica ligado às 7 baixas.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ver as 2" })).toBeInTheDocument();
  });

  it("asks for the type and a file on submit, sending nothing (AC-6)", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2)])));
    const posted = servePost(created);
    open(`empresa=${COMPANY}&alvo=baixa&ids=${A}`);
    await attach("Anexar");
    expect(await screen.findByText("Escolha o tipo do documento.")).toBeInTheDocument();
    expect(screen.getByText("Escolha pelo menos um arquivo.")).toBeInTheDocument();
    expect(posted).toEqual([]);
  });
});

describe("AssistantAttachPage: attaching (AC-7)", () => {
  it("sends one POST per file with every target, its own Idempotency-Key and the link's company; then reads again", async () => {
    const calls = serve(() => HttpResponse.json(body([settlement(A, 1), settlement(B, 2)])));
    const posted = servePost(created);
    open(`empresa=${COMPANY}&alvo=baixa&ids=${A},${B}&tipo=comprovante`);
    await screen.findByText("Cada arquivo fica ligado às 2 baixas.");
    await chooseFiles(pdf("a.pdf"), pdf("b.pdf"));
    await attach("Anexar 2 arquivos");
    expect(await screen.findByRole("heading", { name: "Pronto. Volte à conversa e diga que terminou." })).toHaveFocus();
    expect(posted).toHaveLength(2);
    for (const { form, key, company: sentCompany } of posted) {
      expect(form.get("type")).toBe("comprovante");
      expect(JSON.parse(String(form.get("links")))).toEqual([{ target: "settlement", id: A }, { target: "settlement", id: B }]);
      expect(sentCompany).toBe(COMPANY);
      expect(key).toMatch(/^[0-9a-f-]{36}$/);
    }
    expect(posted[0].key).not.toBe(posted[1].key);
    expect(screen.getByText(/2 arquivos anexados em 2 baixas/)).toBeInTheDocument();
    await waitFor(() => expect(calls.targets.length).toBeGreaterThanOrEqual(2));
    expect(window.localStorage.getItem(ACTIVE_COMPANY_KEY)).toBe(ACTIVE);
  });

  it("sends nothing while a file is still being read, then sends it once it is ready", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 1)])));
    const posted = servePost(created);
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      rawHttp.get(URL_OF("/documents/duplicates"), async () => {
        await gate;
        return HttpResponse.json({ duplicates: [], restricted_count: 0 });
      }),
    );
    open(LINK);
    await screen.findByRole("heading", { level: 1, name: "Anexar comprovante" });
    await chooseFiles(pdf());
    const button = await screen.findByRole("button", { name: /Anexar/ });
    expect(button).toBeDisabled();
    // Enter in a field and a forced submit reach the handler without the button.
    fireEvent.submit(button.closest("form") as HTMLFormElement);
    expect(posted).toHaveLength(0);
    release();
    await waitFor(() => expect(screen.getByRole("button", { name: "Anexar 1 arquivo" })).toBeEnabled());
    await userEvent.click(screen.getByRole("button", { name: "Anexar 1 arquivo" }));
    expect(await screen.findByRole("heading", { name: "Pronto. Volte à conversa e diga que terminou." })).toBeInTheDocument();
    expect(posted).toHaveLength(1);
  });

  it("shows the divergence the API found after the attach", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2)])));
    servePost(() =>
      HttpResponse.json({ data: aDocument({ id: "d", warnings: { divergence: { amount: 4800000, linked_net_total: 5000000, settlements: [] }, duplicates: [] } }) }, { status: 201 }),
    );
    open(LINK);
    await screen.findByRole("heading", { name: "Anexar comprovante" });
    await chooseFiles(pdf());
    await attach("Anexar 1 arquivo");
    expect(await screen.findByText("Divergência de valor")).toBeInTheDocument();
    expect(document.body.textContent?.replace(NBSP, " ")).toContain("O comprovante diz R$ 48.000,00; a baixa pagou R$ 50.000,00.");
  });

  it("warns about a duplicate under the file without links, and still attaches when asked (AC-7)", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2)])));
    server.use(
      rawHttp.get(URL_OF("/documents/duplicates"), () =>
        HttpResponse.json({
          duplicates: [{ document_id: "x", file_name: "pix.pdf", reason: "same_file", targets: [{ target: "settlement", title_id: "t9", settlement_id: "s9", label: "Baixa de 02/10" }] }],
          restricted_count: 0,
        }),
      ),
    );
    const posted = servePost(created);
    open(LINK);
    await screen.findByRole("heading", { name: "Anexar comprovante" });
    await chooseFiles(pdf());
    const notice = await screen.findByRole("group", { name: "Possível duplicidade" });
    expect(within(notice).queryByRole("link")).not.toBeInTheDocument();
    expect(posted).toEqual([]);
    await attach("Anexar 1 arquivo");
    await screen.findByRole("heading", { name: "Pronto. Volte à conversa e diga que terminou." });
    expect(posted).toHaveLength(1);
  });

  it("offers Anexar mesmo assim on a 409 possible_duplicate and resends with confirm_duplicate and a new key", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2)])));
    const posted = servePost((index) =>
      index === 1
        ? HttpResponse.json({ error: { code: "possible_duplicate", message: "Possível duplicidade.", field: null, details: { duplicates: [] } } }, { status: 409 })
        : created(),
    );
    open(LINK);
    await screen.findByRole("heading", { name: "Anexar comprovante" });
    await chooseFiles(pdf());
    await attach("Anexar 1 arquivo");
    expect(screen.queryByRole("button", { name: "Vincular o mesmo documento" })).not.toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Anexar mesmo assim" }));
    await screen.findByRole("heading", { name: "Pronto. Volte à conversa e diga que terminou." });
    expect(posted[1].form.get("confirm_duplicate")).toBe("true");
    expect(posted[1].key).not.toBe(posted[0].key);
  });

  it("says nothing was stored on a 503 and retries with the same key (AC-13)", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2)])));
    const posted = servePost((index) => (index === 1 ? HttpResponse.json(errorBody("internal", "Erro interno."), { status: 500 }) : created()));
    open(LINK);
    await screen.findByRole("heading", { name: "Anexar comprovante" });
    await chooseFiles(pdf());
    await attach("Anexar 1 arquivo");
    expect(await screen.findByText("Nada foi guardado deste arquivo.")).toBeInTheDocument();
    expect(screen.getByText("1 arquivo não foi anexado. Toque em Tentar de novo ou remova da lista.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo os 1" }));
    await screen.findByRole("heading", { name: "Pronto. Volte à conversa e diga que terminou." });
    expect(posted[1].key).toBe(posted[0].key);
  });

  it("uses a new key when the body changed after an ambiguous failure, so key_reused cannot loop", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2)])));
    const posted = servePost((index) => (index === 1 ? HttpResponse.json(errorBody("internal", "Erro interno."), { status: 500 }) : created()));
    open(LINK);
    await screen.findByRole("heading", { name: "Anexar comprovante" });
    await chooseFiles(pdf());
    await attach("Anexar 1 arquivo");
    expect(await screen.findByText("Nada foi guardado deste arquivo.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("combobox", { name: "Tipo do documento" }));
    await userEvent.click(await screen.findByRole("option", { name: /Recibo/ }));
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo os 1" }));
    await screen.findByRole("heading", { name: "Pronto. Volte à conversa e diga que terminou." });
    expect(posted[1].form.get("type")).not.toBe(posted[0].form.get("type"));
    expect(posted[1].key).not.toBe(posted[0].key);
  });

  it("refuses a file with the API message (note already attached) and keeps the others (AC-7)", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2)])));
    servePost((_index, form) =>
      form.file()?.name === "a.pdf"
        ? HttpResponse.json(errorBody("note_already_attached", "Esta nota já está anexada em outra conta."), { status: 409 })
        : created(),
    );
    open(`empresa=${COMPANY}&alvo=baixa&ids=${A}&tipo=outro`);
    await screen.findByRole("heading", { name: "Anexar documento" });
    await chooseFiles(pdf("a.pdf"), pdf("b.pdf"));
    await attach("Anexar 2 arquivos");
    expect(await screen.findByText("1 de 2 arquivos anexados.")).toBeInTheDocument();
    expect(screen.getByRole("listitem", { name: "a.pdf: Recusado" })).toHaveTextContent("Esta nota já está anexada em outra conta.");
    expect(screen.getByRole("listitem", { name: "b.pdf: Anexado" })).toBeInTheDocument();
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 50));
    });
    expect(screen.queryByRole("heading", { name: "Pronto. Volte à conversa e diga que terminou." })).not.toBeInTheDocument();
    expect(screen.getByText("Esta nota já está anexada em outra conta.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover a.pdf" }));
    expect(await screen.findByRole("heading", { name: "Pronto. Volte à conversa e diga que terminou." })).toBeInTheDocument();
  });

  it("does not keep a file refused on the device, so the others still end in success", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2)])));
    const posted = servePost(() => created());
    open(`empresa=${COMPANY}&alvo=baixa&ids=${A}&tipo=outro`);
    await screen.findByRole("heading", { name: "Anexar documento" });
    await chooseFiles(new File(["not a photo"], "foto.jpg", { type: "image/jpeg" }), pdf("b.pdf"));
    expect(await screen.findByRole("listitem", { name: "foto.jpg: Recusado" })).toHaveTextContent(
      "O arquivo não é do tipo que parece. Envie um PDF, JPG, PNG, HEIC ou XML.",
    );
    await attach(/^Anexar \d arquivos?$/);
    expect(await screen.findByRole("heading", { name: "Pronto. Volte à conversa e diga que terminou." })).toBeInTheDocument();
    expect(within(screen.getByRole("list", { name: "Arquivos anexados" })).getAllByRole("listitem").map((item) => item.textContent)).toEqual(["b.pdf"]);
    expect(posted).toHaveLength(1);
  });

  it("replaces the page with the blocking state when a send answers 403, listing what stayed", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2)])));
    servePost(() => HttpResponse.json(errorBody("forbidden", "x"), { status: 403 }));
    open(LINK);
    await screen.findByRole("heading", { name: "Anexar comprovante" });
    await chooseFiles(pdf());
    await attach("Anexar 1 arquivo");
    expect(await screen.findByText("Você não tem permissão para anexar arquivos nesta baixa.")).toBeInTheDocument();
  });

  it("limits the choice to the free slots of the fullest target", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2, { documents_count: 9 })])));
    open(LINK);
    await screen.findByText("9 de 10");
    await chooseFiles(pdf("a.pdf"), pdf("b.pdf"));
    expect(await screen.findByText("Só cabem 1 arquivos em este destino. Os primeiros foram adicionados.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Anexar 1 arquivo" })).toBeInTheDocument();
  });

  it("removes a file from the list before sending (AC-8: nothing else is offered)", async () => {
    serve(() => HttpResponse.json(body([settlement(A, 2)])));
    open(LINK);
    await screen.findByRole("heading", { name: "Anexar comprovante" });
    await chooseFiles(pdf("a.pdf"));
    await userEvent.click(await screen.findByRole("button", { name: "Remover a.pdf" }));
    expect(screen.queryByText("a.pdf")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Substituir|Desvincular|Vincular/ })).not.toBeInTheDocument();
  });
});

describe("AssistantAttachPage: contract (AC-14)", () => {
  it("attaches the signed copy to the contract with the link's company", async () => {
    const contract: AttachTargetItem = {
      id: A,
      state: "ok",
      message: null,
      offset: null,
      documents_count: 3,
      limit: 10,
      partner_ids: [],
      label: { kind: "sale", number: "004/2026", status: "open", partner_id: "p2", partner_name: "Agro Comércio" },
    };
    serve(() => HttpResponse.json(body([contract], { target: "contract", types: [] })));
    const seen: (string | null)[] = [];
    server.use(
      rawHttp.post(URL_OF(`/contracts/${A}/attachments`), ({ request }) => {
        seen.push(request.headers.get("X-Company-Id"));
        return HttpResponse.json({ data: { id: "att", kind: "document", content_type: "application/pdf", size_bytes: 8, created_at: "2026-10-03T10:00:00Z", created_by: null } }, { status: 201 });
      }),
    );
    open(`empresa=${COMPANY}&alvo=contrato&ids=${A}`);
    expect(await screen.findByRole("heading", { level: 1, name: "Anexar via assinada" })).toBeInTheDocument();
    await screen.findByText("3 de 10");
    expect(document.body.textContent).toContain("Contrato de venda 004/2026 · Agro Comércio");
    expect(screen.getByText("3 de 10")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Tipo do documento" })).not.toBeInTheDocument();
    await chooseFiles(pdf("contrato.pdf"));
    await attach("Anexar 1 arquivo");
    await screen.findByRole("heading", { name: "Pronto. Volte à conversa e diga que terminou." });
    expect(seen).toEqual([COMPANY]);
  });
});
