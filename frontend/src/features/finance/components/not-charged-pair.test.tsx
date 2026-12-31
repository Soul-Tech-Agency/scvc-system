import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, delay } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { clearActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { forgetRegisterKeys } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { ALREADY_SAVED, LOST } from "@/test/register-retries";

import { INSTALLMENTS_NOT_CHARGED_TEXTS } from "../lib/not-charged-texts";
import { TITLE_ID, aTitle } from "../test/factories";
import { activeCompany, renderPage, serveCategories, servePayables, serveTitle, serveTitles } from "../test/helpers";
import { OFFSET_ID, REASON, anEntry, failureBody, type Failure } from "../test/not-charged";
import { TitlePage } from "./title-page";
import { TitlesPage } from "./titles-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Preview = components["schemas"]["IntercompanySettlementPreviewData"];
type Title = ReturnType<typeof aTitle>;
type Answer = Failure | "network" | null;

const OTHER_ID = "01960000-0000-7000-8000-0000000000c2";
const PAIR_ID = "01960000-0000-7000-8000-0000000002f1";
const OPEN = 800_000;
const FORBIDDEN: Failure = { status: 403, code: "forbidden", message: "Você não tem permissão para esta ação." };

function aPairTitle(overrides: Partial<Title> = {}): Title {
  return aTitle({
    kind: "receivable",
    origin: "intercompany_receivable",
    description: "Acerto entre companhias",
    partner_id: null,
    partner_name: null,
    counterpart_company_name: "Fazenda Modelo",
    amount: OPEN,
    open_amount: OPEN,
    can_not_charge: false,
    can_not_charge_pair: true,
    ...overrides,
  });
}

function aPairPreview(overrides: Partial<Preview> = {}): Preview {
  return {
    amount: OPEN,
    settled_on: todayInBrasilia(),
    reason: REASON,
    preview_token: "v1.first",
    this_company: {
      company_name: "Cerealista Modelo",
      title_kind: "receivable",
      description: "Acerto entre companhias",
      amount: 900_000,
      open_amount: OPEN,
      open_after: 0,
    },
    other_company: { company_name: "Fazenda Modelo", title_kind: "payable", fits: true },
    ...overrides,
  };
}

function waivedTitle(overrides: Partial<Title> = {}): Title {
  return aPairTitle({
    status: "not_charged",
    open_amount: 0,
    version: 4,
    can_not_charge_pair: false,
    not_charged_amount: OPEN,
    not_charged: [
      anEntry({ purpose: "intercompany_not_charged", intercompany_settlement_id: PAIR_ID, amount: OPEN }),
    ],
    ...overrides,
  });
}

function servePair({
  previews = [aPairPreview()],
  registers = [],
  reverses = [],
}: { previews?: (Preview | Failure)[]; registers?: Answer[]; reverses?: Answer[] } = {}) {
  const world = {
    previews: [] as unknown[],
    registers: [] as { key: string | null; body: unknown }[],
    reverses: [] as { id: string; body: unknown }[],
    single: 0,
    companies: [] as (string | null)[],
    keys: new Set<string>(),
  };
  const pair = {
    id: PAIR_ID,
    kind: "not_charged",
    amount: OPEN,
    settled_on: todayInBrasilia(),
    reason: REASON,
    created_at: "2026-12-14T15:00:00Z",
    offset_id: OFFSET_ID,
    other_company_name: "Fazenda Modelo",
    reversed: null,
  };
  server.use(
    http.post("/intercompany-settlements/preview", async ({ request, response }) => {
      world.companies.push(request.headers.get("X-Company-Id"));
      world.previews.push(await request.json());
      const step = previews[Math.min(world.previews.length, previews.length) - 1] ?? aPairPreview();
      if ("code" in step) return response.untyped(Response.json(failureBody(step), { status: step.status }));
      return response(200).json({ data: step });
    }),
    http.post("/intercompany-settlements", async ({ request, response }) => {
      const key = request.headers.get("Idempotency-Key");
      world.companies.push(request.headers.get("X-Company-Id"));
      world.registers.push({ key, body: await request.json() });
      const answer = registers[world.registers.length - 1] ?? null;
      await delay(20);
      const repeated = key !== null && world.keys.has(key);
      if (key && (answer === null || answer === "network")) world.keys.add(key);
      if (answer === "network") return response.untyped(HttpResponse.error());
      if (answer) return response.untyped(Response.json(failureBody(answer), { status: answer.status }));
      return repeated ? response(200).json({ data: pair }) : response(201).json({ data: pair });
    }),
    http.post("/intercompany-settlements/{id}/reverse", async ({ params, request, response }) => {
      world.companies.push(request.headers.get("X-Company-Id"));
      world.reverses.push({ id: params.id, body: await request.json() });
      const answer = reverses[world.reverses.length - 1] ?? null;
      if (answer === "network") return response.untyped(HttpResponse.error());
      if (answer) return response.untyped(Response.json(failureBody(answer), { status: answer.status }));
      return response(200).json({ data: pair });
    }),
    http.post("/titles/{id}/not-charged/preview", ({ response }) => {
      world.single += 1;
      return response.untyped(HttpResponse.error());
    }),
    http.post("/offsets/{id}/reverse", ({ response }) => {
      world.single += 1;
      return response.untyped(HttpResponse.error());
    }),
  );
  return world;
}

async function openDialog() {
  await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Não cobrar" }));
  return screen.findByRole("dialog", { name: "Não cobrar entre companhias" });
}

async function fillAndCheck(dialog: HTMLElement) {
  await userEvent.click(within(dialog).getByRole("button", { name: "Hoje" }));
  await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), REASON);
  await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
}

async function toReview() {
  const dialog = await openDialog();
  await fillAndCheck(dialog);
  await within(dialog).findByRole("heading", { name: "Confira antes de confirmar" });
  return dialog;
}

const confirm = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));

afterEach(() => clearActiveCompanyId());

beforeEach(() => {
  forgetRegisterKeys();
  vi.spyOn(notify, "success").mockImplementation(() => 1);
});

describe("Não cobrar entre companhias: who sees it", () => {
  it.each([false, null])("is not drawn when can_not_charge_pair is %s", async (can) => {
    serveTitle(() => aPairTitle({ can_not_charge_pair: can }));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await screen.findByRole("menu");
    expect(screen.queryByRole("menuitem", { name: "Não cobrar" })).not.toBeInTheDocument();
  });

  it("has the same words on the side that owes, never Dívida perdoada", async () => {
    servePair();
    serveTitle(() => aPairTitle({ kind: "payable", origin: "intercompany_payable" }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog();
    expect(within(dialog).getByRole("textbox", { name: "Valor que não será cobrado" })).toBeInTheDocument();
    expect(within(dialog).queryByText(/perdoad/i)).not.toBeInTheDocument();
  });
});

describe("Não cobrar entre companhias: the two steps", () => {
  it("shows what changes in each company, and no figure of the other, before it registers with the token", async () => {
    const world = servePair();
    serveTitle(() => (world.registers.length === 0 ? aPairTitle() : waivedTitle()));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    expect(within(dialog).getByText("Acerto entre companhias · Fazenda Modelo · em aberto R$ 8.000,00")).toBeInTheDocument();
    expect(within(dialog).getByText(/^Vale para as duas companhias ao mesmo tempo\. O valor deixa de ser cobrado nas duas contas\./)).toBeInTheDocument();
    expect(within(dialog).getByText("Em aberto nesta companhia: R$ 8.000,00.")).toBeInTheDocument();
    await fillAndCheck(dialog);

    const here = await within(dialog).findByRole("region", { name: /^Nesta companhia, ?Cerealista Modelo$/ });
    expect(here).toHaveTextContent("A receber");
    expect(here).toHaveTextContent("Valor da contaR$ 9.000,00");
    expect(here).toHaveTextContent("Em aberto agoraR$ 8.000,00");
    expect(here).toHaveTextContent("Fica em abertoR$ 0,00");
    const there = within(dialog).getByRole("region", { name: /^Na outra companhia, ?Fazenda Modelo$/ });
    expect(there).toHaveTextContent("A pagar");
    expect(there).toHaveTextContent("Deixam de ser cobrados R$ 8.000,00.");
    expect(there).not.toHaveTextContent(/Em aberto agora|Fica em aberto|Valor da conta/);
    expect(within(dialog).getByText(/é preciso ser dono das duas companhias\.$/)).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus();
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);

    const body = { kind: "not_charged", title_id: TITLE_ID, amount: OPEN, settled_on: todayInBrasilia(), reason: REASON, version: 3 };
    expect(world.previews).toEqual([body]);
    await confirm(dialog);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(world.registers).toEqual([{ key: expect.any(String), body: { ...body, preview_token: "v1.first" } }]);
    expect(notify.success).toHaveBeenCalledWith("Não cobrado registrado nas duas companhias.");
    expect(world.single).toBe(0);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Não cobrado", level: 2 })).toHaveFocus());
    expect(screen.getByText("Feito junto com a Fazenda Modelo.")).toBeInTheDocument();
  });

  it("keeps Confirmar off when the amount doesn't fit in the other company", async () => {
    servePair({
      previews: [aPairPreview({ other_company: { company_name: "Fazenda Modelo", title_kind: "payable", fits: false } })],
    });
    serveTitle(() => aPairTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await toReview();
    expect(within(dialog).getByText("O valor passa do que está em aberto na outra companhia.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Confirmar" })).toBeDisabled();
  });

  it("says nothing was confirmed when the answer is lost, and repeats the same key", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    const world = servePair({ registers: ["network"] });
    serveTitle(() => (world.registers.length === 0 ? aPairTitle() : waivedTitle()));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await toReview();
    await confirm(dialog);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(LOST);
    expect(notify.success).not.toHaveBeenCalled();

    await confirm(dialog);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(world.registers).toHaveLength(2);
    expect(world.registers[1]).toEqual(world.registers[0]);
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("sends one request on a double click", async () => {
    const world = servePair();
    serveTitle(() => aPairTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await toReview();
    await userEvent.dblClick(within(dialog).getByRole("button", { name: "Confirmar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(world.registers).toHaveLength(1);
  });

  it("stays in the conta's company when the active one changes with the dialog open", async () => {
    setActiveCompanyId(activeCompany.id);
    const world = servePair();
    serveTitle(() => aPairTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    act(() => setActiveCompanyId(OTHER_ID));
    await fillAndCheck(dialog);
    await within(dialog).findByRole("heading", { name: "Confira antes de confirmar" });
    await confirm(dialog);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(world.companies).toEqual([activeCompany.id, activeCompany.id]);
  });

  it("asks for a new preview on preview_stale and registers with the new token", async () => {
    const world = servePair({
      previews: [aPairPreview(), aPairPreview({ preview_token: "v1.second" })],
      registers: [{ status: 409, code: "preview_stale", message: "x" }],
    });
    serveTitle(() => aPairTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await toReview();
    await confirm(dialog);
    await userEvent.click(await within(dialog).findByRole("button", { name: "Conferir de novo" }));
    await waitFor(() => expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument());
    await confirm(dialog);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(world.previews).toHaveLength(2);
    expect(world.registers[1]?.body).toMatchObject({ preview_token: "v1.second" });
  });

  it.each<[string, Failure, string]>([
    ["a purged side", { status: 422, code: "intercompany_payment_side_purged", message: "A outra companhia foi excluída." }, "Fechar"],
    ["not a pair", { status: 422, code: "intercompany_settlement_titles", message: "Estas contas não são um acerto." }, "Atualizar"],
  ])("shows the API's refusal as it comes: %s", async (_name, failure, button) => {
    servePair({ previews: [failure] });
    serveTitle(() => aPairTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fillAndCheck(dialog);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(failure.message);
    expect(within(dialog).getByText(button, { selector: "button" })).toBeInTheDocument();
  });

  it("says who can on a 403, whatever the API's words", async () => {
    servePair({ previews: [FORBIDDEN] });
    serveTitle(() => aPairTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fillAndCheck(dialog);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      /^Só quem é dono das duas companhias pode não cobrar este valor\.$/,
    );
    expect(within(dialog).getByText("Fechar", { selector: "button" })).toBeInTheDocument();
  });

  it("puts the API's words about the side under the amount", async () => {
    const message = "O valor passa do que está em aberto na outra companhia.";
    servePair({ previews: [{ status: 422, code: "settlement_exceeds_installment", message }] });
    serveTitle(() => aPairTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fillAndCheck(dialog);
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Valor que não será cobrado" })).toBeInvalid();
  });
});

describe("Estornar entre companhias", () => {
  async function openReverse() {
    const name = `Estornar o Não cobrado entre companhias de 14/12/2026, ${formatMoney(OPEN)}`;
    await userEvent.click(await screen.findByRole("button", { name }));
    const dialog = await screen.findByRole("dialog", { name: "Estornar o Não cobrado nas duas companhias?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançado na conta errada.");
    return dialog;
  }

  const send = (dialog: HTMLElement) =>
    userEvent.click(within(dialog).getByRole("button", { name: "Estornar nas duas" }));

  it("reverses the pair from the side that owes, with this conta's version", async () => {
    const world = servePair();
    serveTitle(() => waivedTitle({ kind: "payable", origin: "intercompany_payable" }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findAllByText("Não cobrado", { selector: "[data-slot='badge']" })).not.toHaveLength(0);
    expect(screen.queryAllByText(/perdoad/i).map((element) => element.textContent)).toEqual([
      INSTALLMENTS_NOT_CHARGED_TEXTS.footnote,
    ]);
    const dialog = await openReverse();
    expect(within(dialog).getByText(/^As duas contas voltam a ficar em aberto em R\$ 8\.000,00: a daqui e a da Fazenda Modelo\./)).toBeInTheDocument();
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await send(dialog);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(world.reverses).toEqual([{ id: PAIR_ID, body: { reason: "Lançado na conta errada.", version: 4 } }]);
    expect(world.single).toBe(0);
    expect(notify.success).toHaveBeenCalledWith("Não cobrado estornado nas duas companhias.");
  });

  it("never says it was reversed when the answer is lost; a second try tells it already was", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePair({ reverses: ["network", { status: 404, code: "not_found", message: "x" }] });
    serveTitle(() => waivedTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openReverse();
    await send(dialog);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(LOST);
    await send(dialog);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(error).toHaveBeenCalledWith("Este Não cobrado já foi estornado.");
    expect(notify.success).not.toHaveBeenCalled();
  });

  it.each<[Failure, string]>([
    [FORBIDDEN, "Só quem é dono das duas companhias pode estornar."],
    [
      { status: 422, code: "intercompany_settlement_side_purged", message: "A outra companhia foi excluída." },
      "A outra companhia foi excluída.",
    ],
  ])("closes the way after a refusal: %o", async (failure, message) => {
    servePair({ reverses: [failure] });
    serveTitle(() => waivedTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openReverse();
    await send(dialog);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).queryByRole("button", { name: "Estornar nas duas" })).not.toBeInTheDocument();
  });

  it("stays in the conta's company when the active one changes with the dialog open", async () => {
    setActiveCompanyId(activeCompany.id);
    const world = servePair();
    serveTitle(() => waivedTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openReverse();
    act(() => setActiveCompanyId(OTHER_ID));
    await send(dialog);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(world.companies).toEqual([activeCompany.id]);
  });
});

describe("the filtered list of contas a pagar", () => {
  it("says Não cobrado for a pair and Perdoado for a creditor's", async () => {
    const pair = Object.assign(
      aPairTitle({
        kind: "payable",
        origin: "intercompany_payable",
        description: "Despesa dividida",
        status: "not_charged",
        open_amount: 0,
      }),
      { not_charged_amount: OPEN },
    );
    const forgiven = Object.assign(
      aTitle({ id: PAIR_ID, kind: "payable", description: "Frete", status: "not_charged", open_amount: 0 }),
      { not_charged_amount: 50_000 },
    );
    serveCategories([]);
    serveTitles(() => [pair, forgiven]);
    servePayables([
      { type: "title", title: pair, bill: null },
      { type: "title", title: forgiven, bill: null },
    ]);
    renderPage(<TitlesPage kind="payable" />, { searchParams: "?nao-cobrado=sim" });
    const table = await screen.findByRole("table");
    const pairRow = (await within(table).findByRole("link", { name: "Despesa dividida" })).closest("tr");
    const forgivenRow = within(table).getByRole("link", { name: "Frete" }).closest("tr");
    expect(pairRow).toHaveTextContent("Não cobrado R$ 8.000,00");
    expect(pairRow).not.toHaveTextContent(/perdoad/i);
    expect(forgivenRow).toHaveTextContent("Perdoado R$ 500,00");
    expect(forgivenRow).toHaveTextContent("Perdoado pelo credor");
  });
});
