import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { TitleEditPage } from "../../components/title-form";
import { TitlePage } from "../../components/title-page";
import { TitlesPage } from "../../components/titles-page";
import { TITLE_ID, aCategory, aSettlement, aTitle, anAccount } from "../../test/factories";
import {
  renderPage,
  serveAccounts,
  serveCategories,
  servePartners,
  serveHarvests,
  servePlantings,
  serveTitle,
  serveTitles,
} from "../../test/helpers";
import { PAYMENT_ID, failure, sharedHttp } from "../test/serve";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const OTHER = "Fazenda São Carlos";
const EXPENSE_TITLE = "71000000-0000-4000-8000-000000000001";

function settlementTitle(origin: "intercompany_payable" | "intercompany_receivable") {
  return Object.assign(
    aTitle({
      kind: origin === "intercompany_payable" ? "payable" : "receivable",
      description: "Acerto com a Fazenda",
      partner_id: null,
      partner_name: null,
      category_name: "Acerto entre companhias (a pagar)",
      category_system_key: "intercompany_payable",
      origin,
      origin_id: PAYMENT_ID,
    }),
    { counterpart_company_name: OTHER },
  );
}

const PAYMENT = {
  id: PAYMENT_ID,
  other_company_name: OTHER,
  account_name: "Cartão SCVC",
  description: "Energia de setembro",
  amount: 125_000,
  interest: 0,
  discount: 0,
  net: 125_000,
  settled_on: "2026-11-11",
  other_company_purged: false,
  credit_card: false,
  refunds: [],
  reversed: false,
  created_at: "2026-11-11T12:00:00Z",
};

describe("inter-company titles (AC-5, AC-11)", () => {
  it("names the company in the list instead of a parceiro and filters by origin only as sent to the API", async () => {
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    const served = serveTitles(() => [settlementTitle("intercompany_payable")]);
    renderPage(<TitlesPage kind="payable" />, {
      searchParams: `origem=intercompany_payable&origem_id=${PAYMENT_ID}`,
    });

    const row = await screen.findByText(/Acerto entre companhias \(a pagar\)/);
    expect(row.textContent).toContain(`${OTHER} · Acerto entre companhias (a pagar)`);
    expect(row.querySelector(".sr-only")?.textContent).toContain("companhia");
    expect(screen.getByText("Só esta origem: Acerto entre companhias")).toBeInTheDocument();
    const query = served.queries.find((each) => each.has("origin"));
    expect(query?.get("origin")).toBe("intercompany_payable");
    expect(query?.get("origin_id")).toBe(PAYMENT_ID);
  });

  it("shows B's payable with the company, its origin line and the link to the paid conta", async () => {
    serveTitle(() => settlementTitle("intercompany_payable"));
    server.use(
      sharedHttp.get("/intercompany-payments/{id}", ({ response }) =>
        response(200).json({
          data: {
            ...PAYMENT,
            side: "expense",
            expense: { settlement_id: "s1", title_id: EXPENSE_TITLE, installment_number: 1, payable_title_id: TITLE_ID },
            account: null,
          },
        }),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    expect(await screen.findByText(OTHER)).toBeInTheDocument();
    expect(screen.getByText("Outra companhia")).toBeInTheDocument();
    expect(await screen.findByText("Pagamento de “Energia de setembro” com a conta Cartão SCVC da Fazenda São Carlos em 11/11/2026")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a conta paga" })).toHaveAttribute("href", `/financeiro/contas-a-pagar/${EXPENSE_TITLE}`);
    expect(screen.getByText("Do sistema")).toBeInTheDocument();
  });

  it("shows A's receivable mirrored, linking to the statement of its own account", async () => {
    serveTitle(() => settlementTitle("intercompany_receivable"));
    server.use(
      sharedHttp.get("/intercompany-payments/{id}", ({ response }) =>
        response(200).json({
          data: {
            ...PAYMENT,
            side: "account",
            other_company_name: "Cerealista Pioneiro",
            amount: null,
            interest: null,
            discount: null,
            expense: null,
            account: { account_id: "ac1", transaction_id: "t1", receivable_title_id: TITLE_ID },
          },
        }),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);

    expect(await screen.findByText("Pagamento de “Energia de setembro” da Cerealista Pioneiro com a conta Cartão SCVC em 11/11/2026")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver no extrato" })).toHaveAttribute("href", "/financeiro/lancamentos?conta=ac1");
  });

  it("offers no correction for an inter-company baixa on the conta page", async () => {
    serveTitle(() =>
      Object.assign(settlementTitle("intercompany_payable"), {
        settlements: [
          Object.assign(aSettlement({ account_id: null, account_name: null, kind: "intercompany" }), {
            intercompany: { payment_id: PAYMENT_ID, account_name: "Cartão SCVC", company_name: OTHER },
          }),
        ],
      }),
    );
    server.use(sharedHttp.get("/intercompany-payments/{id}", ({ response }) => response.untyped(failure(404, "not_found", "Registro não encontrado."))));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const baixas = await screen.findByRole("table", { name: "Baixas da conta" });
    expect(within(baixas).getByText(`Paga com a conta Cartão SCVC da ${OTHER}`)).toBeInTheDocument();
    expect(within(baixas).queryByRole("button", { name: /Corrigir a baixa/ })).not.toBeInTheDocument();
    expect(within(baixas).getByRole("button", { name: /Estornar a baixa/ })).toBeInTheDocument();
  });

  it("takes a comprovante on B's inter-company baixa like any baixa (AC-36)", async () => {
    serveTitle(() =>
      Object.assign(settlementTitle("intercompany_payable"), {
        settlements: [
          Object.assign(aSettlement({ account_id: null, account_name: null, kind: "intercompany" }), {
            intercompany: { payment_id: PAYMENT_ID, account_name: "Cartão SCVC", company_name: OTHER },
            receipt_missing: true,
            documents_count: 0,
          }),
        ],
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const baixas = await screen.findByRole("table", { name: "Baixas da conta" });
    expect(within(baixas).getByText("Sem comprovante")).toBeInTheDocument();
    await userEvent.click(within(baixas).getByRole("button", { name: /Anexar comprovante à baixa de/ }));
    expect(await screen.findByRole("dialog", { name: /Anexar comprovante à baixa de/ })).toBeInTheDocument();
  });

  it("shows nothing of B's receipt on A's receivable even when its baixa carries receipt data (AC-37)", async () => {
    serveTitle(() =>
      Object.assign(settlementTitle("intercompany_receivable"), {
        settlements: [
          Object.assign(aSettlement({ account_id: null, account_name: null, kind: "intercompany" }), {
            intercompany: { payment_id: PAYMENT_ID, account_name: "Cartão SCVC", company_name: OTHER },
            receipt_missing: true,
            documents_count: 2,
          }),
        ],
      }),
    );
    server.use(
      sharedHttp.get("/intercompany-payments/{id}", ({ response }) =>
        response(200).json({
          data: {
            ...PAYMENT,
            side: "account",
            amount: null,
            interest: null,
            discount: null,
            expense: null,
            account: { account_id: "ac1", transaction_id: "t1", receivable_title_id: TITLE_ID },
          },
        }),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);

    const baixas = await screen.findByRole("table", { name: "Baixas da conta" });
    expect(within(baixas).getByText(`Paga com a conta Cartão SCVC da ${OTHER}`)).toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "Ver no extrato" })).toBeInTheDocument();
    expect(within(baixas).queryByText(/comprovante/i)).not.toBeInTheDocument();
    expect(within(baixas).queryByRole("button", { name: /comprovante|Ver \(/i })).not.toBeInTheDocument();
    expect(screen.queryByText("Sem comprovante")).not.toBeInTheDocument();
  });

  it("keeps the receipt line and upload on A's own ordinary baixa of the receivable, and none on the inter-company row (AC-37)", async () => {
    serveTitle(() =>
      Object.assign(settlementTitle("intercompany_receivable"), {
        settlements: [
          Object.assign(aSettlement({ id: "s-own", settled_on: "2026-11-12" }), {
            receipt_missing: true,
            documents_count: 0,
          }),
          Object.assign(aSettlement({ id: "s-ic", settled_on: "2026-11-11", account_id: null, account_name: null, kind: "intercompany" }), {
            intercompany: { payment_id: PAYMENT_ID, account_name: "Cartão SCVC", company_name: OTHER },
            receipt_missing: true,
            documents_count: 3,
          }),
        ],
      }),
    );
    server.use(sharedHttp.get("/intercompany-payments/{id}", ({ response }) => response.untyped(failure(404, "not_found", "Registro não encontrado."))));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);

    const baixas = await screen.findByRole("table", { name: "Baixas da conta" });
    expect(await within(baixas).findByText("Sem comprovante")).toBeInTheDocument();
    expect(within(baixas).getAllByText("Sem comprovante")).toHaveLength(1);
    expect(within(baixas).getByRole("button", { name: "Anexar comprovante à baixa de 12/11/2026" })).toBeInTheDocument();
    expect(within(baixas).queryByRole("button", { name: /à baixa de 11\/11\/2026/ })).not.toBeInTheDocument();
    expect(within(baixas).queryByRole("button", { name: /Ver \(3\)|3 comprovantes/ })).not.toBeInTheDocument();
  });

  it("hides Estornar for a member without shared_account:use (AC-3)", async () => {
    serveTitle(() =>
      Object.assign(settlementTitle("intercompany_payable"), {
        settlements: [
          Object.assign(aSettlement({ account_id: null, account_name: null, kind: "intercompany" }), {
            intercompany: { payment_id: PAYMENT_ID, account_name: "Cartão SCVC", company_name: OTHER },
          }),
        ],
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("title:read", "settlement:read", "settlement:delete", "account:read"),
    });

    const baixas = await screen.findByRole("table", { name: "Baixas da conta" });
    expect(within(baixas).queryByRole("button", { name: /Estornar a baixa/ })).not.toBeInTheDocument();
  });

  it("locks the category of the acerto in the edit form and says why", async () => {
    servePartners([]);
    serveCategories([aCategory()]);
    serveHarvests([]);
    servePlantings([]);
    serveTitle(() => settlementTitle("intercompany_payable"));
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);

    expect(await screen.findByText("A categoria do acerto entre companhias não muda.")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Categoria" })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByText(/Esta conta vem de um acerto entre companhias/)).toBeInTheDocument());
  });
});
