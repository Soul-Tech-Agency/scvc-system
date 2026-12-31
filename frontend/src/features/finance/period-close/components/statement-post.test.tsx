import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aHarvest } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { server } from "@/test/msw/server";
import { ALREADY_SAVED, LOST, REUSED, choose, formAlert, press, type } from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import { EXPENSE_ID, INCOME_ID, PLANTING_ID, aCategory, aPlanting } from "@/features/finance/test/factories";
import {
  farmCompany,
  renderPage,
  serveCategories,
  serveHarvests,
  servePlantings,
} from "@/features/finance/test/helpers";

import { POST_LINE_PATH } from "../api/period-close";
import type { Reconciliation, StatementLine } from "../api/types";
import {
  ACCOUNT_ID,
  MONTH,
  SAMPLE_LINE_ID,
  SYNTHETIC_LINE_ID,
  aMatch,
  aMatchedReconciliation,
  aMonthDetail,
  aReconciliation,
  aSampleLine,
  aSyntheticLine,
  aSystemRow,
} from "../test/factories";
import { apiError, closeHttp, failWith, serveMonth, serveMovements, serveReconciliation } from "../test/serve";
import { ReconciliationPage } from "./reconciliation-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const TWIN_ID = "0c000000-0000-4000-8000-000000000003";
const READS = ["bank_statement:reconcile", "transaction:read", "account:read"];
const FEE_LINE = nb("Lançar 27/07/2026, −R$ 47,00, CESTA DE RELACIONAMENTO");
const INCOME_LINE = nb("Lançar 12/07/2026, R$ 1.200,00, LINHA SINTETICA");
const MORE = "Mais detalhes (opcional)";

const page = <ReconciliationPage accountId={ACCOUNT_ID} month={MONTH} />;

function nb(value: string): string {
  return value.replace(/R\$ /g, "R$\u00a0");
}

function missing(lines: StatementLine[], overrides: Partial<Reconciliation> = {}): Reconciliation {
  return aReconciliation({ missing_in_system: lines, missing_in_statement: [], ...overrides });
}

function serve(read: () => Reconciliation) {
  serveMonth(() => aMonthDetail());
  serveMovements();
  const categories = serveCategories([
    aCategory({ name: "Tarifas bancárias" }),
    aCategory({ id: INCOME_ID, name: "Rendimentos", kind: "income" }),
  ]);
  return { reads: serveReconciliation(read), categories };
}

function servePosts(answer: () => Reconciliation | null) {
  const sent: { line: string; key: string | null; body: unknown }[] = [];
  server.use(
    closeHttp.post(POST_LINE_PATH, async ({ params, request, response }) => {
      sent.push({
        line: String(params.line_id),
        key: request.headers.get("Idempotency-Key"),
        body: await request.json(),
      });
      return response(201).json({ data: answer() });
    }),
  );
  return sent;
}

async function openWindow(name = FEE_LINE): Promise<HTMLElement> {
  await press(name);
  return screen.findByRole("dialog", { name: "Lançar do extrato" });
}

async function windowClosed() {
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
}

describe('"Lançar" on a line missing in the system', () => {
  it("is on every line for who reconciles and registers entries (AC-1)", async () => {
    serve(() => missing([aSampleLine(), aSampleLine({ id: TWIN_ID })]));
    const owner = renderPage(page);
    expect(await screen.findAllByRole("button", { name: FEE_LINE })).toHaveLength(2);
    owner.unmount();

    const both = renderPage(page, { membership: restrictedTo(...READS, "transaction:create") });
    expect(await screen.findAllByRole("button", { name: FEE_LINE })).toHaveLength(2);
    both.unmount();

    renderPage(page, { membership: restrictedTo(...READS) });
    expect(await screen.findAllByText("CESTA DE RELACIONAMENTO")).toHaveLength(2);
    expect(screen.queryByRole("button", { name: FEE_LINE })).not.toBeInTheDocument();
  });

  it("names the button by the bank's text, so two lines of the same day and value are told apart", async () => {
    serve(() => missing([aSampleLine(), aSampleLine({ id: TWIN_ID, memo_display: "TARIFA TED" })]));
    const sent = servePosts(() => null);
    renderPage(page);

    expect(await screen.findAllByRole("button", { name: FEE_LINE })).toHaveLength(1);
    await openWindow(nb("Lançar 27/07/2026, −R$ 47,00, TARIFA TED"));
    await choose("Categoria", "Tarifas bancárias");
    await press("Lançar saída");

    await windowClosed();
    expect(sent.map(({ line }) => line)).toEqual([TWIN_ID]);
  });

  it("isn't on a closed account (AC-9)", async () => {
    serve(() => missing([aSampleLine()], { state: "closed" }));
    renderPage(page);

    expect(await screen.findByText("CESTA DE RELACIONAMENTO")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: FEE_LINE })).not.toBeInTheDocument();
  });

  it("opens with what the bank says, the despesas, and the text without the CPF (AC-2, AC-3)", async () => {
    serve(() => missing([aSampleLine({ memo_display: "PIX ENVIADO 123.456.789-09 JOSE" })]));
    renderPage(page);
    const dialog = await openWindow(nb("Lançar 27/07/2026, −R$ 47,00, PIX ENVIADO 123.456.789-09 JOSE"));

    expect(dialog).toHaveAccessibleDescription(nb("Sicredi Principal · 27/07/2026 · Saída de R$ 47,00"));
    const category = within(dialog).getByRole("combobox", { name: "Categoria" });
    await waitFor(() => expect(category).toHaveFocus());
    const description = within(dialog).getByRole("textbox", { name: "Descrição" });
    expect(description).toHaveValue("PIX ENVIADO JOSE");
    expect(description).toHaveAttribute("maxlength", "200");
    expect(description).toHaveAccessibleDescription("Sem CPF e CNPJ. Quem vê os lançamentos lê este texto.");
    expect(
      within(dialog).getByText(
        "É o pagamento ou o recebimento de uma conta? Registre a baixa na conta, que já cria o lançamento. É dinheiro entre contas da empresa? Use a transferência.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Contas a pagar" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar",
    );
    expect(within(dialog).getByRole("link", { name: "Fazer uma transferência" })).toHaveAttribute(
      "href",
      `/financeiro/lancamentos/novo?tipo=transferencia&conta=${ACCOUNT_ID}`,
    );
    expect(within(dialog).getByRole("button", { name: "Lançar saída" })).toBeEnabled();
    expect(within(dialog).queryByRole("button", { name: MORE })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await userEvent.click(category);
    expect(await screen.findByRole("option", { name: "Tarifas bancárias" })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Rendimentos" })).not.toBeInTheDocument();
  });

  it("is an entrada, with the receitas and the bills to receive, for money that came in", async () => {
    serve(() => missing([aSyntheticLine()]));
    renderPage(page, { company: farmCompany });
    const dialog = await openWindow(INCOME_LINE);

    expect(dialog).toHaveAccessibleDescription(nb("Sicredi Principal · 12/07/2026 · Entrada de R$ 1.200,00"));
    expect(within(dialog).getByRole("button", { name: "Lançar entrada" })).toBeEnabled();
    expect(within(dialog).queryByRole("button", { name: MORE })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Contas a receber" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-receber",
    );
    expect(within(dialog).getByRole("link", { name: "Fazer uma transferência" })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos/novo?tipo=transferencia",
    );

    await userEvent.click(within(dialog).getByRole("combobox", { name: "Categoria" }));
    expect(await screen.findByRole("option", { name: "Rendimentos" })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Tarifas bancárias" })).not.toBeInTheDocument();
  });

  it.each([
    [1, false, "O sistema já tem 1 lançamento de R$ 47,00 perto desta data. Se for este dinheiro, feche e use Conciliar."],
    [
      2,
      false,
      "O sistema já tem 2 lançamentos de R$ 47,00 perto desta data. Se um deles for este dinheiro, feche e use Conciliar.",
    ],
    [
      10,
      true,
      "O sistema já tem mais de 10 lançamentos de R$ 47,00 perto desta data. Se um deles for este dinheiro, feche e use Conciliar.",
    ],
  ])("warns about %i similar entries (more than that: %s) and never blocks (AC-6)", async (count, truncated, warning) => {
    const suggestions = Array.from({ length: count }, (_, index) => `t${index}`);
    serve(() => missing([aSampleLine({ suggestions, suggestions_truncated: truncated })]));
    renderPage(page);
    const dialog = await openWindow();

    expect(dialog).toHaveAccessibleDescription(
      nb(`Sicredi Principal · 27/07/2026 · Saída de R$ 47,00 ${warning}`),
    );
    expect(within(dialog).getByRole("button", { name: "Lançar saída" })).toBeEnabled();
  });

  it("saves the entry already matched and goes on to the next line (AC-4)", async () => {
    let data = missing([aSyntheticLine(), aSampleLine()]);
    const { reads } = serve(() => data);
    const sent = servePosts(() => {
      data = missing([aSampleLine()], {
        matched: [
          aMatch({
            kind: "manual",
            created_by_name: "Ana",
            created_at: "2026-08-04T12:00:00Z",
            lines: [aSyntheticLine()],
            transactions: [aSystemRow({ transaction_id: "t9", occurred_on: "2026-07-12", amount_cents: 120000 })],
          }),
        ],
      });
      return data;
    });
    const success = vi.spyOn(notify, "success");
    renderPage(page);
    await openWindow(INCOME_LINE);
    await choose("Categoria", "Rendimentos");
    await type("Descrição", "Rendimento da aplicação");
    const before = reads.requests;
    await press("Lançar entrada");

    await waitFor(() => expect(success).toHaveBeenCalledWith(nb("Lançado e conciliado. Diferença R$ 0,00.")));
    expect(sent).toEqual([
      {
        line: SYNTHETIC_LINE_ID,
        key: expect.stringMatching(/^[0-9a-f-]{36}$/),
        body: { category_id: INCOME_ID, description: "Rendimento da aplicação" },
      },
    ]);
    await windowClosed();
    expect(screen.getByText("Lançado e conciliado. Diferença R$ 0,00.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: INCOME_LINE })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: FEE_LINE })).toHaveFocus());
    expect(reads.requests).toBe(before);
  });

  it("takes only the line it was opened from when two are equal (AC-5)", async () => {
    let data = missing([aSampleLine(), aSampleLine({ id: TWIN_ID })]);
    serve(() => data);
    const sent = servePosts(() => (data = missing([aSampleLine()])));
    renderPage(page);
    const buttons = await screen.findAllByRole("button", { name: FEE_LINE });
    await userEvent.click(buttons[1]!);
    await choose("Categoria", "Tarifas bancárias");
    await press("Lançar saída");

    await windowClosed();
    expect(sent.map(({ line }) => line)).toEqual([TWIN_ID]);
    expect(screen.getAllByRole("button", { name: FEE_LINE })).toHaveLength(1);
  });

  it("goes to the list's heading when no line is left in it", async () => {
    const rows = { missing_in_statement: [aSystemRow({ transaction_id: "t9", amount_cents: 100 })] };
    let data = missing([aSampleLine()], rows);
    serve(() => data);
    servePosts(() => (data = missing([], rows)));
    renderPage(page);
    await openWindow();
    await choose("Categoria", "Tarifas bancárias");
    await press("Lançar saída");

    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 2, name: /^No extrato, falta no sistema/ })).toHaveFocus(),
    );
  });

  it("reads the page again when the answer brings no reconciliation", async () => {
    let data = missing([aSampleLine()]);
    serve(() => data);
    servePosts(() => {
      data = aMatchedReconciliation();
      return null;
    });
    const success = vi.spyOn(notify, "success");
    renderPage(page);
    await openWindow();
    await choose("Categoria", "Tarifas bancárias");
    await press("Lançar saída");

    await waitFor(() => expect(success).toHaveBeenCalledWith("Lançado e conciliado."));
    expect(await screen.findByText("Tudo conciliado. Saldos iguais.")).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Sicredi Principal · julho de 2026" })).toHaveFocus(),
    );
  });

  it("closes without saving, back on the line's button, and never ticks the line", async () => {
    serve(() => missing([aSampleLine()]));
    const sent = servePosts(() => null);
    renderPage(page);
    await openWindow();
    await press("Cancelar");

    await waitFor(() => expect(screen.getByRole("button", { name: FEE_LINE })).toHaveFocus());
    expect(screen.getByRole("checkbox", { name: nb("Selecionar 27/07/2026, −R$ 47,00") })).not.toBeChecked();
    expect(sent).toEqual([]);
  });

  it("asks for the category and the description before sending", async () => {
    serve(() => missing([aSampleLine()]));
    const sent = servePosts(() => null);
    renderPage(page);
    const dialog = await openWindow();
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Descrição" }));
    await press("Lançar saída");

    expect(await within(dialog).findByText("Escolha a categoria.")).toBeInTheDocument();
    expect(within(dialog).getByText("Escreva a descrição.")).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Categoria" })).toHaveFocus());
    expect(sent).toEqual([]);
  });

  it("offers the talhão on a saída of a farm, inside the closed details (AC-2)", async () => {
    serve(() => missing([aSampleLine()]));
    serveHarvests([aHarvest()]);
    servePlantings([aPlanting()]);
    const sent = servePosts(() => aMatchedReconciliation());
    renderPage(page, { company: farmCompany });
    await openWindow();
    await choose("Categoria", "Tarifas bancárias");
    expect(screen.queryByRole("combobox", { name: "Safra" })).not.toBeInTheDocument();
    await press(MORE);
    await choose("Safra", "Soja 2025/26");
    await choose("Talhão (opcional)", "Talhão A");
    await press("Lançar saída");

    await windowClosed();
    expect(sent.map(({ line, body }) => ({ line, body }))).toEqual([
      {
        line: SAMPLE_LINE_ID,
        body: { category_id: EXPENSE_ID, description: "CESTA DE RELACIONAMENTO", planting_id: PLANTING_ID },
      },
    ]);
  });

  it("says who can't see the categories, and hides the bills from who can't read them", async () => {
    serve(() => missing([aSampleLine()]));
    renderPage(page, { membership: restrictedTo(...READS, "transaction:create") });
    const dialog = await openWindow();

    expect(within(dialog).getByText("Você não tem permissão para ver as categorias.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Lançar saída" })).toBeDisabled();
    expect(within(dialog).queryByRole("link", { name: "Contas a pagar" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Fazer uma transferência" })).toBeInTheDocument();
  });

  it("works at 320 px, in the statement's list", async () => {
    setViewportWidth(320);
    serve(() => missing([aSampleLine({ suggestions: ["t1"] })]));
    renderPage(page);
    expect(await screen.findByRole("button", { name: "No extrato (1)", pressed: true })).toBeInTheDocument();
    await openWindow();

    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });
});

describe("a refused entry", () => {
  it.each([
    ["somebody matched the line", 409, "already_matched", "Esta linha ou este lançamento já está conciliado."],
    ["the statement was replaced", 404, "statement_line_gone", "Lançamento ou linha não encontrado neste mês."],
  ])("closes the window and reads the page again when %s (AC-7, AC-8)", async (_case, status, code, message) => {
    const { reads } = serve(() => missing([aSampleLine()]));
    failWith("post", POST_LINE_PATH, status, apiError(code, message));
    const error = vi.spyOn(notify, "error");
    renderPage(page);
    await openWindow();
    await choose("Categoria", "Tarifas bancárias");
    const before = reads.requests;
    await press("Lançar saída");

    await waitFor(() => expect(error).toHaveBeenCalledWith(message));
    await windowClosed();
    await waitFor(() => expect(reads.requests).toBeGreaterThan(before));
    await waitFor(() => expect(screen.getByRole("button", { name: FEE_LINE })).toHaveFocus());
  });

  it("closes the window and says on the page that the account is closed (AC-9)", async () => {
    let data = missing([aSampleLine()]);
    serve(() => data);
    const message =
      "A conta Sicredi Principal está fechada em 07/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta.";
    server.use(
      closeHttp.post(POST_LINE_PATH, ({ response }) => {
        data = missing([aSampleLine()], { state: "closed" });
        return response.untyped(
          Response.json(apiError("period_closed", message, { scope: "account", month: MONTH, account_id: ACCOUNT_ID }), {
            status: 422,
          }),
        );
      }),
    );
    renderPage(page);
    await openWindow();
    await choose("Categoria", "Tarifas bancárias");
    await press("Lançar saída");

    await windowClosed();
    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    await waitFor(() => expect(screen.queryByRole("button", { name: FEE_LINE })).not.toBeInTheDocument());
  });

  it("says that the line already has an entry apart from it, and doesn't let it be sent again", async () => {
    serve(() => missing([aSampleLine({ suggestions: ["t1"] })]));
    const message =
      "Já existe um lançamento de R$ 47,00 em 26/07/2026 que foi separado desta linha. Concilie ou estorne esse lançamento antes de lançar de novo. Se for outro pagamento, use “Novo lançamento”.";
    failWith("post", POST_LINE_PATH, 409, apiError("line_already_posted", message));
    renderPage(page);
    const dialog = await openWindow();
    await choose("Categoria", "Tarifas bancárias");
    await press("Lançar saída");

    await waitFor(() => expect(formAlert()).toHaveTextContent(message));
    expect(within(dialog).getByRole("button", { name: "Lançar saída" })).toBeDisabled();
    await waitFor(() => expect(formAlert()).toHaveFocus());
    await press("Cancelar");
    await windowClosed();
  });

  it.each([
    [
      "the date is before the account's opening",
      422,
      apiError("invalid", "A conta começou em 01/08/2026.", { field: "occurred_on" }),
      "A conta começou em 01/08/2026.",
    ],
    ["the person lost the permission", 403, apiError("forbidden", "Você não tem permissão."), "Você não tem permissão."],
    ["the category was removed", 404, apiError("not_found", "Registro não encontrado."), "Registro não encontrado."],
  ])("keeps the window and what was typed when %s (AC-8)", async (_case, status, body, message) => {
    serve(() => missing([aSampleLine()]));
    failWith("post", POST_LINE_PATH, status, body);
    renderPage(page);
    const dialog = await openWindow();
    await choose("Categoria", "Tarifas bancárias");
    await type("Descrição", "Pacote de julho");
    await press("Lançar saída");

    await waitFor(() => expect(formAlert()).toHaveTextContent(message));
    expect(within(dialog).getByRole("textbox", { name: "Descrição" })).toHaveValue("Pacote de julho");
    expect(within(dialog).getByRole("combobox", { name: "Categoria" })).toHaveTextContent("Tarifas bancárias");
    expect(within(dialog).getByRole("button", { name: "Lançar saída" })).toBeEnabled();
  });

  it.each([
    ["Descrição", "textbox", apiError("invalid", "Use no máximo 200 letras.", { field: "description" })],
    ["Categoria", "combobox", apiError("category_kind_mismatch", "Escolha uma categoria de despesa.")],
  ])("puts the server's sentence on %s", async (field, role, body) => {
    const { categories } = serve(() => missing([aSampleLine()]));
    failWith("post", POST_LINE_PATH, 422, body);
    renderPage(page);
    const dialog = await openWindow();
    await choose("Categoria", "Tarifas bancárias");
    const before = categories.queries.length;
    await press("Lançar saída");

    await waitFor(() =>
      expect(within(dialog).getByRole(role, { name: field })).toHaveAccessibleDescription(body.error.message),
    );
    if (role === "combobox") await waitFor(() => expect(categories.queries.length).toBeGreaterThan(before));
  });
});

describe("a lost answer", () => {
  it("sends the same entry again with the same key, and nothing is duplicated (AC-7)", async () => {
    let data = missing([aSampleLine()]);
    serve(() => data);
    const keys: (string | null)[] = [];
    server.use(
      closeHttp.post(POST_LINE_PATH, ({ request, response }) => {
        keys.push(request.headers.get("Idempotency-Key"));
        data = aMatchedReconciliation();
        return keys.length === 1 ? response.untyped(HttpResponse.error()) : response(200).json({ data });
      }),
    );
    const info = vi.spyOn(notify, "info");
    renderPage(page);
    await openWindow();
    await choose("Categoria", "Tarifas bancárias");
    await press("Lançar saída");
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    expect(await screen.findByText("Tudo conciliado. Saldos iguais.")).toBeInTheDocument();

    await press("Lançar saída");
    await waitFor(() => expect(info).toHaveBeenCalledWith(ALREADY_SAVED));
    await windowClosed();
    expect(screen.getByText(ALREADY_SAVED)).toBeInTheDocument();
    expect(keys).toHaveLength(2);
    expect(keys[1]).toBe(keys[0]);
  });

  it("asks before sending other data, and the line still makes one entry only", async () => {
    serve(() => missing([aSampleLine()]));
    const matched = "Esta linha ou este lançamento já está conciliado.";
    const answers: (() => Response)[] = [
      () => HttpResponse.error(),
      () => Response.json(apiError("idempotency_key_reused", REUSED), { status: 422 }),
      () => Response.json(apiError("already_matched", matched), { status: 409 }),
    ];
    const keys: (string | null)[] = [];
    server.use(
      closeHttp.post(POST_LINE_PATH, ({ request, response }) => {
        keys.push(request.headers.get("Idempotency-Key"));
        return response.untyped(answers[keys.length - 1]!());
      }),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(page);
    await openWindow();
    await choose("Categoria", "Tarifas bancárias");
    await press("Lançar saída");
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    await type("Descrição", "Outro texto");
    await press("Lançar saída");
    await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));

    await press("Registrar outro");
    await waitFor(() => expect(error).toHaveBeenCalledWith(matched));
    await windowClosed();
    expect(keys[1]).toBe(keys[0]);
    expect(keys[2]).not.toBe(keys[0]);
  });
});
