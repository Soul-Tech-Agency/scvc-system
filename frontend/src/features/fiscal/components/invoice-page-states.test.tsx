import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { anInvoice, anIssue, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aSale } from "../test/factories";
import { renderPage } from "../test/helpers";
import { InvoicePage } from "./invoice-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Invoice = ReturnType<typeof anInvoice>;
type Answer = NonNullable<Invoice["issue"]>["answers"][number];

const ID = "01960000-0000-7000-8000-0000000000d9";

const sent: Answer = {
  step: "transmission",
  result: "processing",
  code: "103",
  message: "Lote recebido com sucesso",
  reference: "351000000000001",
  answered_at: "2026-10-14T14:31:07Z",
};
const authorizedAnswer: Answer = {
  step: "query",
  result: "authorized",
  code: "100",
  message: "Autorizado o uso da NF-e",
  reference: "135260000123",
  answered_at: "2026-10-14T14:31:09Z",
};
const rejectedAnswer: Answer = {
  step: "transmission",
  result: "rejected",
  code: "539",
  message: "Duplicidade de NF-e, com diferença na chave de acesso",
  reference: null,
  answered_at: "2026-10-14T14:31:09Z",
};

const authorized = anInvoice({ id: ID, issue: anIssue({ answers: [sent, authorizedAnswer] }) });
const processing = anInvoice({ id: ID, issue: anIssue({ status: "processing", answers: [sent] }) });
const rejected = anInvoice({
  id: ID,
  issue: anIssue({ status: "rejected", environment: "production", answers: [rejectedAnswer] }),
});

function serveInvoice(...sequence: Invoice[]) {
  let index = 0;
  const reads = { count: 0 };
  server.use(
    http.get("/invoices/{id}", ({ response }) => {
      reads.count += 1;
      const current = sequence[Math.min(index, sequence.length - 1)];
      index += 1;
      return response(200).json({ data: current });
    }),
    http.get("/invoices", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
    http.get("/sales/{id}", ({ response }) =>
      response(200).json({ data: aSale({ buyer_id: "p1", buyer_name: "Empresa B" }) }),
    ),
  );
  return reads;
}

function retryRefusal(code: string, message: string, status = 422) {
  server.use(
    http.post("/invoices/{id}/retry", ({ response }) => response(status as 422).json(errorBody(code, message))),
  );
}

async function clickRetry() {
  const status = await screen.findByRole("region", { name: "Situação: Rejeitada" });
  await userEvent.click(within(status).getByRole("button", { name: "Reenviar nota" }));
  return status;
}

beforeEach(() => resetNavigation());

describe("InvoicePage loading and errors", () => {
  it("shows the breadcrumb and the title area at once, then the skeleton", async () => {
    server.use(http.get("/invoices/{id}", async () => new Promise(() => undefined)));
    renderPage(<InvoicePage id={ID} />);

    expect(screen.getByRole("navigation", { name: /breadcrumb|trilha/i })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Nota" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveAttribute("aria-busy", "true");
  });

  it("shows the API's message with Tentar de novo when the note does not load", async () => {
    let fail = true;
    server.use(
      http.get("/invoices/{id}", ({ response }) =>
        fail
          ? response(502).json(errorBody("gateway_error", "Não foi possível ler o financeiro."))
          : response(200).json({ data: authorized }),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText("Não foi possível ler o financeiro.")).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("heading", { level: 1, name: "Nota 12" })).toBeInTheDocument();
  });

  it("shows ForbiddenState when the API refuses the note with 403", async () => {
    server.use(
      http.get("/invoices/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});

describe("InvoicePage facts", () => {
  it("names the removed customer, the removed rule, and a note without key or series", async () => {
    serveInvoice(
      anInvoice({
        id: ID,
        series: null,
        access_key: null,
        recipient_name: null,
        recipient_document: null,
        issue: anIssue({ tax_rule_name: null, answers: [sent, authorizedAnswer] }),
      }),
    );
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", "tax_rule:read") });

    expect(await screen.findByRole("heading", { level: 1, name: "Nota 12" })).toBeInTheDocument();
    expect(screen.getByText("Cliente removido · 14/10/2026")).toBeInTheDocument();
    expect(screen.getByText("Regra removida")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Regra removida" })).toBeNull();
    expect(screen.getByText("12")).toBeInTheDocument();
  });

  it("shows the rule as plain text without tax_rule:read and the operation without its permission", async () => {
    serveInvoice(authorized);
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read") });

    await screen.findByRole("heading", { level: 1, name: "Nota 12" });
    expect(screen.getByText("Venda de milho a produtor rural")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Venda de milho a produtor rural" })).toBeNull();
    const venda = screen.getByText("Vínculo").closest("div");
    expect(venda).toHaveTextContent("Venda");
    expect(within(venda as HTMLElement).queryByRole("link")).toBeNull();
    expect(screen.queryByRole("link", { name: "Ver o histórico desta nota" })).toBeNull();
  });

  it("shows the production environment and the production note without the test alert", async () => {
    serveInvoice(anInvoice({ id: ID, issue: anIssue({ environment: "production", answers: [sent, authorizedAnswer] }) }));
    renderPage(<InvoicePage id={ID} />);

    await screen.findByRole("region", { name: "Situação: Autorizada" });
    expect(screen.queryByText("Nota de teste: foi emitida em homologação e não tem valor fiscal.")).toBeNull();
    expect(screen.getByText("Ambiente").nextElementSibling).toHaveTextContent("Produção");
  });

  it("shows each answer of SEFAZ in the order it came, with the step and the protocol", async () => {
    serveInvoice(authorized);
    renderPage(<InvoicePage id={ID} />);

    const table = await screen.findByRole("table", { name: "Respostas da SEFAZ" });
    const headers = within(table).getAllByRole("columnheader").map((header) => header.textContent);
    expect(headers).toEqual(["Quando", "Etapa", "Resultado", "Código", "Mensagem", "Protocolo ou recibo"]);
    const rows = within(table).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("351000000000001");
    expect(rows[2]).toHaveTextContent("135260000123");
  });

  it("shows a dash for an answer without a protocol", async () => {
    serveInvoice(rejected);
    renderPage(<InvoicePage id={ID} />);

    const table = await screen.findByRole("table", { name: "Respostas da SEFAZ" });
    expect(within(table).getAllByRole("row")[1]).toHaveTextContent("—");
  });

  it("shows the answers as one block each on a phone", async () => {
    setViewportWidth(360);
    serveInvoice(authorized);
    renderPage(<InvoicePage id={ID} />);

    const list = await screen.findByRole("list", { name: "Respostas da SEFAZ" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(2);
    expect(list).toHaveTextContent("100 · Autorizado o uso da NF-e");
  });
});

describe("InvoicePage menu and primary actions", () => {
  it("offers Cancelar nota in the menu only with invoice:update", async () => {
    serveInvoice(authorized);
    const view = renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", "invoice:update") });

    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Cancelar nota" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Baixar XML" })).toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Baixar DANFE (PDF)" })).toBeNull();
    view.unmount();

    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read") });
    await screen.findByRole("heading", { level: 1, name: "Nota 12" });
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    expect(within(await screen.findByRole("menu")).queryByRole("menuitem", { name: "Cancelar nota" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Cancelar nota" })).toBeNull();
  });

  it("draws no menu for a denied note that no one can act on", async () => {
    serveInvoice(
      anInvoice({
        id: ID,
        operation: null,
        operation_id: null,
        issue: anIssue({ status: "denied", answers: [{ ...rejectedAnswer, result: "denied", code: "301" }] }),
      }),
    );
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read") });

    await screen.findByRole("region", { name: "Situação: Denegada" });
    expect(screen.queryByRole("button", { name: "Mais ações" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Baixar DANFE (PDF)" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Reenviar nota" })).toBeNull();
    expect(
      screen.getByText("Uma nota denegada não pode ser corrigida nem reenviada. Fale com o seu contador antes de emitir outra."),
    ).toBeInTheDocument();
  });

  it("keeps both downloads of a canceled note in the menu, with no primary button", async () => {
    serveInvoice(
      anInvoice({
        id: ID,
        operation: null,
        operation_id: null,
        issue: anIssue({
          status: "canceled",
          cancellation: { reason: "Venda desfeita a pedido do comprador", protocol: "1", canceled_at: "2026-10-16T12:00:00Z" },
          answers: [sent],
        }),
      }),
    );
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read") });

    await screen.findByRole("region", { name: "Situação: Cancelada" });
    expect(screen.queryByRole("button", { name: "Reenviar nota" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Baixar XML" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Baixar DANFE (PDF)" })).toBeInTheDocument();
  });

  it("hides Reenviar nota from a member without invoice:create", async () => {
    serveInvoice(rejected);
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read") });

    const status = await screen.findByRole("region", { name: "Situação: Rejeitada" });
    expect(within(status).queryByRole("button", { name: "Reenviar nota" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Reenviar nota" })).toBeNull();
  });

  it("puts Reenviar nota in the header on a phone as well as in the block", async () => {
    setViewportWidth(360);
    serveInvoice(rejected);
    renderPage(<InvoicePage id={ID} />);

    await screen.findByRole("region", { name: "Situação: Rejeitada" });
    expect(screen.getAllByRole("button", { name: "Reenviar nota" }).length).toBeGreaterThanOrEqual(2);
  });

  it("puts Atualizar in the header on a phone while the note is processing", async () => {
    setViewportWidth(360);
    serveInvoice(processing);
    renderPage(<InvoicePage id={ID} />);

    await screen.findByRole("region", { name: "Situação: Processando" });
    expect(screen.getAllByRole("button", { name: "Atualizar" }).length).toBeGreaterThanOrEqual(2);
  });

  it("offers Atualizar and Aguarde in the processing note and no files yet", async () => {
    serveInvoice(processing);
    renderPage(<InvoicePage id={ID} />);

    await screen.findByRole("region", { name: "Situação: Processando" });
    expect(screen.getByText("Aguarde a resposta da SEFAZ. Se demorar, use Atualizar.")).toBeInTheDocument();
    expect(screen.getByText("Os arquivos ficam disponíveis quando a SEFAZ autorizar a nota.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Baixar XML" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Baixar DANFE (PDF)" })).toBeNull();
  });

  it("reads the note again when Atualizar is pressed", async () => {
    const reads = serveInvoice(processing);
    renderPage(<InvoicePage id={ID} />);

    const status = await screen.findByRole("region", { name: "Situação: Processando" });
    const before = reads.count;
    await userEvent.click(within(status).getByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(reads.count).toBeGreaterThan(before));
  });
});

describe("InvoicePage polling", () => {
  afterEach(() => {
    vi.useRealTimers();
    Object.defineProperty(document, "visibilityState", { configurable: true, value: "visible" });
  });

  async function tick(ms: number) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(ms);
    });
  }

  async function settleUntil(done: () => boolean) {
    for (let step = 0; step < 100 && !done(); step += 1) await tick(50);
  }

  it("reads a processing note every 3 seconds, stops after 40 tries, and offers Atualizar", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"] });
    vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
    const reads = serveInvoice(processing);
    renderPage(<InvoicePage id={ID} />);

    await tick(50);
    expect(screen.getByRole("region", { name: "Situação: Processando" })).toBeInTheDocument();
    expect(reads.count).toBe(1);
    await tick(3_000);
    expect(reads.count).toBe(2);
    expect(screen.queryByText("A SEFAZ ainda não respondeu. Isso pode levar alguns minutos.")).toBeNull();

    for (let step = 0; step < 45; step += 1) await tick(3_000);

    expect(reads.count).toBe(41);
    expect(screen.getByText("A SEFAZ ainda não respondeu. Isso pode levar alguns minutos.")).toBeInTheDocument();
    await tick(60_000);
    expect(reads.count).toBe(41);
  });

  it("does not read the note while the tab is hidden and goes on when it comes back", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"] });
    vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
    const reads = serveInvoice(processing);
    renderPage(<InvoicePage id={ID} />);

    await tick(50);
    Object.defineProperty(document, "visibilityState", { configurable: true, value: "hidden" });
    document.dispatchEvent(new Event("visibilitychange"));
    const before = reads.count;
    await tick(30_000);
    expect(reads.count).toBe(before);

    Object.defineProperty(document, "visibilityState", { configurable: true, value: "visible" });
    document.dispatchEvent(new Event("visibilitychange"));
    await tick(6_000);
    expect(reads.count).toBeGreaterThan(before);
  });

  it("says the situation changed with a polite status and no toast", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"] });
    vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
    const success = vi.spyOn(notify, "success");
    serveInvoice(processing, authorized);
    renderPage(<InvoicePage id={ID} />);

    await tick(50);
    await tick(3_000);
    await settleUntil(() => screen.queryByRole("region", { name: "Situação: Autorizada" }) !== null);

    expect(screen.getByRole("region", { name: "Situação: Autorizada" })).toBeInTheDocument();
    expect(screen.getByText("Situação da nota: Autorizada.")).toBeInTheDocument();
    expect(success).not.toHaveBeenCalled();
  });
});

describe("InvoicePage retry refusals", () => {
  it("offers the profile to an owner when the certificate or the profile is not valid", async () => {
    serveInvoice(rejected);
    retryRefusal(
      "fiscal_profile_incomplete",
      "Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.",
    );
    renderPage(<InvoicePage id={ID} />);

    await clickRetry();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.");
    expect(within(alert).getByRole("link", { name: "Abrir o perfil fiscal" })).toHaveAttribute("href", "/fiscal/perfil");
  });

  it("tells a member who is not an owner whom to ask", async () => {
    serveInvoice(rejected);
    retryRefusal(
      "fiscal_profile_incomplete",
      "Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.",
    );
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", "invoice:create") });

    await clickRetry();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "Peça a um dono da companhia para completar o perfil fiscal ou enviar um novo certificado.",
    );
    expect(within(alert).queryByRole("link")).toBeNull();
  });

  it("offers the profile for an exhausted series to an owner only", async () => {
    serveInvoice(rejected);
    retryRefusal("series_exhausted", "A série chegou ao último número. Mude a série no perfil fiscal.");
    renderPage(<InvoicePage id={ID} />);

    await clickRetry();
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByRole("link", { name: "Abrir o perfil fiscal" })).toBeInTheDocument();
  });

  it("links to the buyer's registry for an incomplete recipient when the member may fix it", async () => {
    serveInvoice(rejected);
    retryRefusal(
      "recipient_incomplete",
      "O cadastro do cliente está incompleto: endereço. Complete-o antes de emitir a nota.",
    );
    renderPage(<InvoicePage id={ID} />, {
      membership: restrictedTo("invoice:read", "invoice:create", "sale:read", "partner:update"),
    });

    await clickRetry();
    const alert = await screen.findByRole("alert");
    expect(await within(alert).findByRole("link", { name: "Completar o cadastro de Empresa B" })).toHaveAttribute(
      "href",
      "/parceiros/p1",
    );
  });

  it("tells whom to ask when the member cannot fix the buyer's registry", async () => {
    serveInvoice(rejected);
    retryRefusal(
      "recipient_incomplete",
      "O cadastro do cliente está incompleto: endereço. Complete-o antes de emitir a nota.",
    );
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", "invoice:create") });

    await clickRetry();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "Peça a quem cadastra parceiros para completar o nome, o documento e o endereço do comprador.",
    );
  });

  it("links to the product's fiscal data or tells whom to ask when the NCM is missing", async () => {
    serveInvoice(rejected);
    retryRefusal("product_without_ncm", "O produto da venda não tem NCM. Informe os dados fiscais do produto.");
    const view = renderPage(<InvoicePage id={ID} />, {
      membership: restrictedTo("invoice:read", "invoice:create", "product_tax:update"),
    });

    await clickRetry();
    expect(within(await screen.findByRole("alert")).getByRole("link", { name: "Informar o NCM do produto" })).toHaveAttribute(
      "href",
      "/fiscal/produtos",
    );
    view.unmount();

    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", "invoice:create") });
    await clickRetry();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Peça a quem cuida dos dados fiscais para informar o NCM do produto.",
    );
  });

  it("links to the tax rules when there is no rule for the sale", async () => {
    serveInvoice(rejected);
    retryRefusal(
      "tax_rule_missing",
      "Não há regra fiscal para venda a produtor rural fora do estado. Cadastre-a com o seu contador.",
    );
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", "invoice:create", "tax_rule:read") });

    await clickRetry();
    expect(within(await screen.findByRole("alert")).getByRole("link", { name: "Abrir as regras fiscais" })).toHaveAttribute(
      "href",
      "/fiscal/regras",
    );
  });

  const PENDING_LINES = [
    "Falta preencher os impostos na regra fiscal Venda a produtor rural. Preencha em Fiscal > Regras fiscais.",
    "Falta preencher a série da nota fiscal. Preencha no Perfil fiscal.",
    "Falta preencher o número da última nota emitida em produção. Preencha no Perfil fiscal.",
  ];

  it("lists each pending item on its own line with one link to the profile for an owner", async () => {
    serveInvoice(rejected);
    retryRefusal("nfe_data_pending", PENDING_LINES.join("\n"));
    renderPage(<InvoicePage id={ID} />);

    await clickRetry();
    const alert = await screen.findByRole("alert");
    const items = within(alert).getAllByRole("listitem");
    expect(items.map((item) => item.textContent)).toEqual(PENDING_LINES);
    expect(within(alert).getAllByRole("link", { name: "Abrir o perfil fiscal" })).toHaveLength(1);
    expect(within(alert).getByRole("link", { name: "Abrir o perfil fiscal" })).toHaveAttribute("href", "/fiscal/perfil");
    expect(within(alert).getByRole("link", { name: "Abrir as regras fiscais" })).toHaveAttribute("href", "/fiscal/regras");
    expect(alert).not.toHaveTextContent("contador");
  });

  it("asks someone who is not an owner to have the profile filled", async () => {
    serveInvoice(rejected);
    retryRefusal("nfe_data_pending", PENDING_LINES.slice(1).join("\n"));
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", "invoice:create") });

    await clickRetry();
    const alert = await screen.findByRole("alert");
    expect(within(alert).getAllByRole("listitem")).toHaveLength(2);
    expect(alert).toHaveTextContent("Peça a um dono da companhia para preencher o perfil fiscal.");
    expect(within(alert).queryByRole("link")).toBeNull();
  });

  it("sends an unbuildable MEI note to the accountant and a long text to its owner", async () => {
    serveInvoice(rejected);
    retryRefusal("nfe_not_buildable", "O motor de NF-e ainda não emite pelo regime MEI (CRT 4).");
    const view = renderPage(<InvoicePage id={ID} />);

    await clickRetry();
    expect(await screen.findByRole("alert")).toHaveTextContent("Fale com o seu contador.");
    view.unmount();

    retryRefusal("nfe_not_buildable", "O nome do cliente passa de 60 caracteres, o limite da NF-e. Corrija antes de emitir a nota.");
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", "invoice:create") });
    await clickRetry();
    expect(await screen.findByRole("alert")).toHaveTextContent("Peça a quem cuida desse cadastro para corrigir.");
  });

  it("shows the refusals with no fix as the message alone", async () => {
    serveInvoice(rejected);
    retryRefusal(
      "sale_not_priced",
      "A nota só é emitida para uma venda com todo o preço definido. Esta venda está sem preço.",
    );
    renderPage(<InvoicePage id={ID} />);

    await clickRetry();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A nota só é emitida para uma venda com todo o preço definido. Esta venda está sem preço.");
    expect(within(alert).queryByRole("link")).toBeNull();
  });

  it("asks before another note beside one issued outside, and only then sends the yes", async () => {
    const message = "Esta venda já tem a nota 1203, emitida fora do sistema. Confirme para emitir outra.";
    const bodies: string[] = [];
    serveInvoice(rejected);
    server.use(
      http.post("/invoices/{id}/retry", async ({ request, response }) => {
        bodies.push(await request.text());
        return bodies.length === 1
          ? response(422).json(errorBody("sale_has_outside_note", message))
          : response(200).json({ data: processing });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    await clickRetry();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(message);
    await userEvent.click(within(alert).getByRole("button", { name: "Emitir outra nota" }));

    expect(await screen.findByRole("heading", { name: "Situação: Processando" })).toHaveFocus();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(bodies).toEqual(["", JSON.stringify({ confirm_second_note: true })]);
  });

  it("shows a 404 of the retry as the same alert with the API's message", async () => {
    serveInvoice(rejected);
    retryRefusal("not_found", "A venda não foi encontrada.", 404);
    renderPage(<InvoicePage id={ID} />);

    await clickRetry();
    expect(await screen.findByRole("alert")).toHaveTextContent("A venda não foi encontrada.");
  });

  it("shows a 409 as an alert with Atualizar", async () => {
    serveInvoice(rejected);
    retryRefusal("conflict", "Outro número foi tomado ao mesmo tempo.", 409);
    renderPage(<InvoicePage id={ID} />);

    await clickRetry();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Outro número foi tomado ao mesmo tempo.");
    expect(within(alert).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("says it does not know when the gateway fails", async () => {
    serveInvoice(rejected);
    retryRefusal("gateway_error", "A SEFAZ não respondeu.", 502);
    renderPage(<InvoicePage id={ID} />);

    await clickRetry();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Não sabemos se a nota foi enviada. Atualize a página antes de tentar de novo.");
    expect(within(alert).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("toasts an authorized answer and shows the new situation", async () => {
    const success = vi.spyOn(notify, "success");
    serveInvoice(rejected);
    server.use(http.post("/invoices/{id}/retry", ({ response }) => response(200).json({ data: authorized })));
    renderPage(<InvoicePage id={ID} />);

    await clickRetry();

    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota autorizada."));
    expect(await screen.findByRole("region", { name: "Situação: Autorizada" })).toBeInTheDocument();
  });

  it("says Reenviando… while the retry runs and disables the button", async () => {
    serveInvoice(rejected);
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/invoices/{id}/retry", async ({ response }) => {
        await hold;
        return response(200).json({ data: processing });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    const status = await clickRetry();
    const pending = await within(status).findByRole("button", { name: "Reenviando…" });
    expect(pending).toBeDisabled();
    release();
    await screen.findByRole("region", { name: "Situação: Processando" });
  });
});

describe("InvoicePage timeouts of the routes that wait for SEFAZ", () => {
  it("does not guess after a 503 timeout of the retry: the module goes on and may have sent it", async () => {
    serveInvoice(rejected);
    retryRefusal("timeout", "A requisição demorou demais. Tente novamente em instantes.", 503);
    renderPage(<InvoicePage id={ID} />);

    await clickRetry();

    expect(
      await screen.findByText("Não sabemos se a nota foi enviada. Atualize a página antes de tentar de novo.", {}, { timeout: 1_000 }),
    ).toBeInTheDocument();
  });

  it("shows the API's message in a toast after a 503 timeout of the retry", async () => {
    const error = vi.spyOn(notify, "error");
    serveInvoice(rejected);
    retryRefusal("timeout", "A requisição demorou demais. Tente novamente em instantes.", 503);
    renderPage(<InvoicePage id={ID} />);

    await clickRetry();

    await waitFor(() => expect(error).toHaveBeenCalledWith("A requisição demorou demais. Tente novamente em instantes."));
  });
});

describe("CancelInvoiceDialog states", () => {
  async function openCancel() {
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar nota" }));
    return screen.findByRole("dialog", { name: "Cancelar a nota 12?" });
  }

  async function submitReason(dialog: HTMLElement, reason = "Venda desfeita a pedido do comprador") {
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do cancelamento" }), reason);
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar nota" }));
  }

  it("explains the deadline and asks for a reason, counting the characters", async () => {
    serveInvoice(authorized);
    renderPage(<InvoicePage id={ID} />);

    const dialog = await openCancel();
    expect(dialog).toHaveTextContent(
      "A SEFAZ só aceita o cancelamento dentro do prazo dela. Depois de cancelada, a venda pode receber uma nova nota.",
    );
    await userEvent.type(within(dialog).getByRole("textbox"), "Venda desfeita");
    expect(dialog).toHaveTextContent("14 de 255 caracteres. Escreva pelo menos 15.");
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toBeInTheDocument();
  });

  it("asks for the reason when it is empty and refuses one over 255 characters", async () => {
    serveInvoice(authorized);
    let called = false;
    server.use(
      http.post("/invoices/{id}/cancel", ({ response }) => {
        called = true;
        return response(200).json({ data: authorized });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    const dialog = await openCancel();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar nota" }));
    expect(await within(dialog).findByText("Informe o motivo do cancelamento.")).toBeInTheDocument();

    const field = within(dialog).getByRole("textbox", { name: "Motivo do cancelamento" });
    await userEvent.click(field);
    await userEvent.paste("a".repeat(256));
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar nota" }));
    expect(await within(dialog).findByText("O motivo pode ter no máximo 255 caracteres.")).toBeInTheDocument();
    expect(called).toBe(false);
  });

  it("closes on Voltar with no request and starts empty the next time", async () => {
    serveInvoice(authorized);
    let called = false;
    server.use(
      http.post("/invoices/{id}/cancel", ({ response }) => {
        called = true;
        return response(200).json({ data: authorized });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    let dialog = await openCancel();
    await userEvent.type(within(dialog).getByRole("textbox"), "Venda desfeita a pedido");
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(called).toBe(false);

    dialog = await openCancel();
    expect(within(dialog).getByRole("textbox")).toHaveValue("");
  });

  it("says Cancelando… and disables both buttons while it runs", async () => {
    serveInvoice(authorized);
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/invoices/{id}/cancel", async ({ response }) => {
        await hold;
        return response(200).json({ data: authorized });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    const dialog = await openCancel();
    await submitReason(dialog);

    const pending = await within(dialog).findByRole("button", { name: "Cancelando…" });
    expect(pending).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toBeDisabled();
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("puts a reason the API refuses under the field", async () => {
    serveInvoice(authorized);
    server.use(
      http.post("/invoices/{id}/cancel", ({ response }) =>
        response(422).json(errorBody("invalid", "O motivo deve ter de 15 a 255 caracteres.", "reason")),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    const dialog = await openCancel();
    await submitReason(dialog);

    expect(await within(dialog).findByText("O motivo deve ter de 15 a 255 caracteres.")).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Motivo do cancelamento" })).toHaveFocus());
  });

  it("offers Atualizar when the note is no longer authorized", async () => {
    serveInvoice(authorized);
    server.use(
      http.post("/invoices/{id}/cancel", ({ response }) =>
        response(422).json(errorBody("invoice_not_authorized", "Só uma nota autorizada pela SEFAZ pode ser cancelada.")),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    const dialog = await openCancel();
    await submitReason(dialog);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Só uma nota autorizada pela SEFAZ pode ser cancelada.");
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("links an owner to the profile when there is no valid certificate", async () => {
    serveInvoice(authorized);
    server.use(
      http.post("/invoices/{id}/cancel", ({ response }) =>
        response(422).json(
          errorBody(
            "fiscal_profile_incomplete",
            "Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.",
          ),
        ),
      ),
    );
    const view = renderPage(<InvoicePage id={ID} />);

    let dialog = await openCancel();
    await submitReason(dialog);
    expect(await within(dialog).findByRole("link", { name: "Abrir o perfil fiscal" })).toHaveAttribute(
      "href",
      "/fiscal/perfil",
    );
    view.unmount();

    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", "invoice:update") });
    dialog = await openCancel();
    await submitReason(dialog);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Para emitir notas, complete o perfil fiscal");
    expect(within(dialog).queryByRole("link", { name: "Abrir o perfil fiscal" })).toBeNull();
  });

  it("shows a toast and closes when the member may not cancel", async () => {
    const error = vi.spyOn(notify, "error");
    serveInvoice(authorized);
    server.use(
      http.post("/invoices/{id}/cancel", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    const dialog = await openCancel();
    await submitReason(dialog);

    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
  });

  it("moves the focus to the status heading after the note was canceled", async () => {
    const canceledNote = anInvoice({
      id: ID,
      issue: anIssue({
        status: "canceled",
        cancellation: { reason: "Venda desfeita a pedido do comprador", protocol: "1", canceled_at: "2026-10-16T12:00:00Z" },
      }),
    });
    const reads = serveInvoice(authorized);
    server.use(
      http.post("/invoices/{id}/cancel", ({ response }) => {
        server.use(http.get("/invoices/{id}", ({ response: next }) => next(200).json({ data: canceledNote })));
        return response(200).json({ data: canceledNote });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    const dialog = await openCancel();
    await submitReason(dialog);

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(screen.getByRole("heading", { name: "Situação: Cancelada" })).toHaveFocus());
    expect(reads.count).toBeGreaterThan(0);
  });
});

describe("the cancel dialog on opening", () => {
  it("does not show a validation error before the person typed anything", async () => {
    serveInvoice(authorized);
    renderPage(<InvoicePage id={ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Cancelar nota" }));
    const dialog = await screen.findByRole("dialog", { name: "Cancelar a nota 12?" });

    expect(within(dialog).getByRole("textbox", { name: "Motivo do cancelamento" })).toHaveFocus();
    expect(within(dialog).queryByText("Informe o motivo do cancelamento.")).toBeNull();
  });
});

describe("InvoicePage downloads", () => {
  it("shows the API's message when the DANFE cannot be rendered", async () => {
    const error = vi.spyOn(notify, "error");
    serveInvoice(authorized);
    server.use(
      http.get("/invoices/{id}/pdf", ({ response }) =>
        response(502).json(errorBody("gateway_error", "Não foi possível gerar o DANFE.")),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    const status = await screen.findByRole("region", { name: "Situação: Autorizada" });
    await userEvent.click(within(status).getByRole("button", { name: "Baixar DANFE (PDF)" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Não foi possível gerar o DANFE."));
  });

  it("saves the XML under the name the API gives and says it was saved", async () => {
    const created: string[] = [];
    const createObjectURL = vi.fn(() => "blob:nota");
    vi.stubGlobal("URL", Object.assign(URL, { createObjectURL, revokeObjectURL: vi.fn() }));
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
      created.push(this.download);
    });
    serveInvoice(authorized);
    server.use(
      http.get("/invoices/{id}/xml", () =>
        new Response("<xml/>", {
          headers: {
            "Content-Type": "application/xml",
            "Content-Disposition": 'attachment; filename="35261011222333000181550010000000121000000120.xml"',
          },
        }),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    const status = await screen.findByRole("region", { name: "Situação: Autorizada" });
    await userEvent.click(within(status).getByRole("button", { name: "Baixar XML" }));

    await waitFor(() => expect(created).toEqual(["35261011222333000181550010000000121000000120.xml"]));
    expect((await screen.findAllByText("Arquivo baixado.")).length).toBeGreaterThan(0);
    click.mockRestore();
  });

  it("names the file after the access key when the API gives no name", async () => {
    const created: string[] = [];
    vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: vi.fn(() => "blob:nota"), revokeObjectURL: vi.fn() }));
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
      created.push(this.download);
    });
    serveInvoice(authorized);
    server.use(
      http.get("/invoices/{id}/xml", () => new Response("<xml/>", { headers: { "Content-Type": "application/xml" } })),
    );
    renderPage(<InvoicePage id={ID} />);

    const status = await screen.findByRole("region", { name: "Situação: Autorizada" });
    await userEvent.click(within(status).getByRole("button", { name: "Baixar XML" }));

    await waitFor(() => expect(created).toEqual(["nota-35261011222333000181550010000000121000000120.xml"]));
    click.mockRestore();
  });

  it("shows only the files a received note has", async () => {
    serveInvoice(
      anInvoice({
        id: ID,
        direction: "received",
        number: "4821",
        series: null,
        issue: null,
        operation: null,
        operation_id: null,
        files: [{ kind: "received_pdf", content_type: "application/pdf", size: 310_000 }],
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    await screen.findByText("Nota recebida: a companhia guarda os arquivos e os dados.");
    expect(screen.getByText("PDF recebido")).toBeInTheDocument();
    expect(screen.queryByText("XML recebido")).toBeNull();
    expect(screen.getAllByRole("button", { name: "Baixar PDF" }).length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "Baixar XML" })).toBeNull();
  });

  it("hides the editing and removal of a received note from a member who only reads", async () => {
    serveInvoice(
      anInvoice({ id: ID, direction: "received", number: "4821", issue: null, operation: null, operation_id: null }),
    );
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read") });

    await screen.findByText("Nota recebida: a companhia guarda os arquivos e os dados.");
    expect(screen.queryByRole("link", { name: "Editar" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Remover nota" })).toBeNull();
    expect(
      screen.getByText(
        "Para mudar o vínculo ou os dados digitados, use Editar. Os arquivos não mudam. Se é a nota errada, remova-a e anexe a certa.",
      ),
    ).toBeInTheDocument();
  });

  it.each(["invoice:create", "invoice_import:create"])("leads who has %s to the import of an XML", async (permission) => {
    serveInvoice(
      anInvoice({ id: ID, direction: "received", number: "4821", issue: null, operation: null, operation_id: null }),
    );
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", permission) });

    const link = await screen.findByRole("link", { name: "Importar notas" });
    expect(link).toHaveAttribute("href", "/fiscal/importar");
    expect(link.parentElement).toHaveTextContent(
      "Para mudar o vínculo ou os dados digitados, use Editar. Os arquivos não mudam. Para incluir ou confirmar o XML, use Importar notas. Se é a nota errada, remova-a e anexe a certa.",
    );
  });

  it.each<[string, Partial<Invoice>]>([
    ["a paper note without an access key", { kind: "other", access_key: null }],
    ["a CT-e", { kind: "cte" }],
  ])("doesn't send the owner to the import for %s, which it can't complete", async (_case, note) => {
    serveInvoice(
      anInvoice({ id: ID, direction: "received", number: "4821", issue: null, operation: null, operation_id: null, ...note }),
    );
    renderPage(<InvoicePage id={ID} />);

    expect(
      await screen.findByText(
        "Para mudar o vínculo ou os dados digitados, use Editar. Os arquivos não mudam. Se é a nota errada, remova-a e anexe a certa.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Importar notas" })).toBeNull();
  });
});
