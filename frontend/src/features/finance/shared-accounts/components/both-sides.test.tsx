import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { server } from "@/test/msw/server";

import { TitlePage } from "../../components/title-page";
import { TitlesPage } from "../../components/titles-page";
import {
  ACCOUNT_ID,
  SETTLEMENT_ID,
  TITLE_ID,
  aCategory,
  aSettlement,
  aTitle,
  anAccount,
  anInstallment,
} from "../../test/factories";
import { renderPage, serveAccounts, serveCategories, serveTitle, serveTitles } from "../../test/helpers";
import { BOTH_SIDES_TEXTS } from "../texts";
import { failure, serveLinks, sharedHttp } from "../test/serve";
import { SharedAccountsPage } from "./shared-accounts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Terms = components["schemas"]["BothSidesTermsData"];

const OTHER = "Fazenda Modelo";
const OTHER_ACCOUNT = "ac000000-0000-4000-8000-0000000000d1";
const PAIR_ID = "01960000-0000-7000-8000-0000000003f1";
const OPEN = 100_000;

const PAIR = {
  id: PAIR_ID,
  settlement_id: SETTLEMENT_ID,
  other_company_name: OTHER,
  amount: OPEN,
  settled_on: "2026-12-14",
  created_at: "2026-12-14T15:00:00Z",
};

function aBalance(overrides: Partial<ReturnType<typeof aTitle>> = {}) {
  return aTitle({
    kind: "payable",
    origin: "intercompany_payable",
    description: "Acerto entre companhias",
    partner_id: null,
    partner_name: null,
    counterpart_company_name: OTHER,
    amount: OPEN,
    open_amount: OPEN,
    installments: [anInstallment({ amount: OPEN, open: OPEN })],
    can_settle_both_sides: true,
    ...overrides,
  });
}

function serveTerms(overrides: Partial<Terms> = {}) {
  server.use(
    sharedHttp.get("/intercompany-settlements/both-sides", ({ response }) =>
      response(200).json({
        data: {
          other_company_name: OTHER,
          version: 7,
          open_amount: OPEN,
          differs: false,
          other_accounts: [{ id: OTHER_ACCOUNT, name: "Banco Modelo" }],
          ...overrides,
        },
      }),
    ),
  );
}

async function openDialog() {
  await userEvent.click(await screen.findByRole("button", { name: "Baixar nas duas companhias" }));
  return screen.findByRole("dialog", { name: "Baixar nas duas companhias" });
}

async function choose(dialog: HTMLElement, label: string, option: RegExp) {
  await userEvent.click(within(dialog).getByRole("combobox", { name: label }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

describe("paying a balance in both companies", () => {
  it("asks for one account of each company and sends one request", async () => {
    serveTitle(() => aBalance());
    serveAccounts([anAccount()]);
    serveTerms();
    const bodies: unknown[] = [];
    server.use(
      sharedHttp.post("/intercompany-settlements/both-sides", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: PAIR });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const dialog = await openDialog();
    await within(dialog).findByText(/entra na conta da Fazenda Modelo/);
    expect(await seriousAxeViolations(dialog)).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Baixar nas duas" }));
    expect(await within(dialog).findAllByText("Escolha a conta.")).toHaveLength(2);
    expect(bodies).toHaveLength(0);

    await choose(dialog, "Sai da conta (desta companhia)", /Sicredi Principal/);
    await choose(dialog, "Entra na conta (Fazenda Modelo)", /Banco Modelo/);
    await userEvent.click(within(dialog).getByRole("button", { name: "Baixar nas duas" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada nas duas companhias."));
    expect(bodies).toEqual([
      {
        title_id: TITLE_ID,
        version: 7,
        account_id: ACCOUNT_ID,
        other_account_id: OTHER_ACCOUNT,
        amount: OPEN,
        settled_on: todayInBrasilia(),
      },
    ]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("shows the refusal and keeps what was filled in", async () => {
    serveTitle(() => aBalance());
    serveAccounts([anAccount()]);
    serveTerms();
    const message = "O mês 12/2026 está fechado na empresa Fazenda Modelo.";
    server.use(
      sharedHttp.post("/intercompany-settlements/both-sides", ({ response }) =>
        response.untyped(failure(422, "period_closed", message)),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const dialog = await openDialog();
    await within(dialog).findByText(/entra na conta da Fazenda Modelo/);
    await choose(dialog, "Sai da conta (desta companhia)", /Sicredi Principal/);
    await choose(dialog, "Entra na conta (Fazenda Modelo)", /Banco Modelo/);
    await userEvent.click(within(dialog).getByRole("button", { name: "Baixar nas duas" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).getByRole("combobox", { name: "Entra na conta (Fazenda Modelo)" })).toHaveTextContent(
      "Banco Modelo",
    );
  });

  it("offers no form when the companies already differ", async () => {
    serveTitle(() => aBalance());
    serveTerms({ differs: true });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const dialog = await openDialog();

    expect(await within(dialog).findByText(BOTH_SIDES_TEXTS.differs)).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Baixar nas duas" })).not.toBeInTheDocument();
  });

  it("keeps the ordinary payment, and hides this one when the API says it can't", async () => {
    serveTitle(() => aBalance({ can_settle_both_sides: false }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    expect(await screen.findByRole("button", { name: "Dar baixa" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Baixar nas duas companhias" })).not.toBeInTheDocument();
  });
});

describe("paying only one side", () => {
  const WARNING = "Esta baixa vale só nesta companhia. O lado da outra não muda.";
  const settle = () => screen.findByRole("button", { name: "Dar baixa" });
  const both = () => screen.getByRole("button", { name: "Baixar nas duas companhias" });
  const comesBefore = (first: HTMLElement, second: HTMLElement) =>
    Boolean(first.compareDocumentPosition(second) & Node.DOCUMENT_POSITION_FOLLOWING);

  it("puts paying both first when the API refuses one side, and leads to it from “Dar baixa”", async () => {
    serveTitle(() => aBalance({ one_side_settlement: "refused" }));
    serveAccounts([anAccount()]);
    serveTerms();
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const button = await settle();
    expect(comesBefore(both(), button)).toBe(true);

    await userEvent.click(await settle());
    const dialog = await screen.findByRole("dialog", { name: "Dar baixa em Acerto entre companhias" });
    expect(await within(dialog).findByText(BOTH_SIDES_TEXTS.useBoth)).toHaveTextContent(
      "ou quando a data é anterior à abertura das contas de uma das duas.",
    );
    expect(await seriousAxeViolations(dialog)).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Baixar nas duas companhias" }));
    const paysBoth = await screen.findByRole("dialog", { name: "Baixar nas duas companhias" });
    expect(await within(paysBoth).findByText(/entra na conta da Fazenda Modelo/)).toBeInTheDocument();
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
  });

  it.each([
    ["to who can't pay both", false],
    ["when the other company has no account for it", true],
  ])("warns, before “Dar baixa”, that the other company's side doesn't change, %s", async (_, can_settle_both_sides) => {
    serveTitle(() => aBalance({ can_settle_both_sides, one_side_settlement: "alone" }));
    serveAccounts([anAccount()]);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(await settle());
    const dialog = await screen.findByRole("dialog", { name: "Dar baixa em Acerto entre companhias" });
    expect(await within(dialog).findByText(WARNING)).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Baixar nas duas companhias" })).not.toBeInTheDocument();
  });

  it("warns from the list too", async () => {
    serveCategories([aCategory()]);
    serveAccounts([anAccount()]);
    serveTitles(() => [aBalance()]);
    serveTitle(() => aBalance({ one_side_settlement: "alone" }));
    renderPage(<TitlesPage kind="payable" />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da conta Acerto entre companhias" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Dar baixa em Acerto entre companhias" }));
    const dialog = await screen.findByRole("dialog", { name: "Dar baixa em Acerto entre companhias" });
    expect(await within(dialog).findByText(WARNING)).toBeInTheDocument();
  });

  it("changes nothing while the API doesn't say it", async () => {
    serveTitle(() => aBalance());
    serveAccounts([anAccount()]);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(comesBefore(await settle(), both())).toBe(true);
    await userEvent.click(await settle());
    const dialog = await screen.findByRole("dialog", { name: "Dar baixa em Acerto entre companhias" });
    expect(await within(dialog).findByRole("textbox", { name: "Valor pago" })).toHaveValue("1.000,00");
    expect(within(dialog).queryByText(WARNING)).not.toBeInTheDocument();
    expect(within(dialog).queryByText(BOTH_SIDES_TEXTS.useBoth)).not.toBeInTheDocument();
  });

  it("shows the refusal in the form and keeps what was filled in", async () => {
    const message =
      'Esta conta também existe na outra companhia. Use "Baixar nas duas companhias" para as duas ficarem iguais.';
    let refused = false;
    serveTitle(() => aBalance(refused ? { one_side_settlement: "refused" } : {}));
    serveAccounts([anAccount()]);
    server.use(
      sharedHttp.post("/settlements", ({ response }) => {
        refused = true;
        return response.untyped(failure(422, "settlement_one_side_only", message));
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(await settle());
    const dialog = await screen.findByRole("dialog", { name: "Dar baixa em Acerto entre companhias" });
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Pagar com" })).toHaveTextContent("Sicredi Principal"),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).getByRole("textbox", { name: "Valor pago" })).toHaveValue("1.000,00");
    expect(await within(dialog).findByRole("button", { name: "Baixar nas duas companhias" })).toBeInTheDocument();
  });
});

describe("undoing it", () => {
  it("undoes both companies together, with a reason, and offers no correction of one side", async () => {
    serveTitle(() =>
      aBalance({
        version: 9,
        settlements: [aSettlement({ amount: OPEN, both_sides: { id: PAIR_ID, company_name: OTHER } })],
      }),
    );
    const sent: unknown[] = [];
    server.use(
      sharedHttp.post("/intercompany-settlements/both-sides/{id}/reverse", async ({ params, request, response }) => {
        sent.push([params.id, await request.json()]);
        return response(200).json({ data: PAIR });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const settlements = await screen.findByRole("table", { name: "Baixas da conta" });
    expect(within(settlements).getByText("Baixada também na Fazenda Modelo")).toBeInTheDocument();
    expect(within(settlements).queryByRole("button", { name: /Corrigir a baixa/ })).not.toBeInTheDocument();
    await userEvent.click(within(settlements).getByRole("button", { name: /Estornar a baixa/ }));
    const dialog = await screen.findByRole("alertdialog", { name: /nas duas companhias\?$/ });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar nas duas" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa estornada nas duas companhias."));
    expect(sent).toEqual([[PAIR_ID, { reason: "Conta errada.", version: 9 }]]);
  });
});

describe("the balances that differ", () => {
  it("lists them on the page of the accounts between companies, to read only", async () => {
    serveAccounts([]);
    serveLinks([]);
    server.use(
      sharedHttp.get("/intercompany-settlements/differing", ({ response }) =>
        response(200).json({
          data: [{ title_id: TITLE_ID, open_amount: 7_000, other_company_name: OTHER, other_open_amount: 10_000 }],
        }),
      ),
    );
    renderPage(<SharedAccountsPage />);

    const list = await screen.findByRole("list", { name: "Acertos com valores diferentes" });
    expect(within(list).getByText("Em aberto na Fazenda Modelo")).toBeInTheDocument();
    expect(within(list).getByRole("link", { name: /Ver a conta com a Fazenda Modelo/ })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${TITLE_ID}`,
    );
    expect(within(list).queryByRole("button")).not.toBeInTheDocument();
  });
});
