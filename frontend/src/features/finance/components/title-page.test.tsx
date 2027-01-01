import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { ENCONTRO_LABEL } from "../lib/encontro-texts";
import { NOT_CHARGED_KIND_TEXTS } from "../lib/not-charged-texts";
import { PAID_BY_OTHER_TEXTS } from "../lib/paid-by-other-texts";
import { PLANTING_ID, TITLE_ID, aSettlement, aTitle, anAccount, anInstallment } from "../test/factories";
import { giveReason, farmCompany, renderPage, serveAccounts, serveTitle } from "../test/helpers";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const purchase = aTitle({
  description: "Compra de Soja em 14/10/2026",
  partner_name: "João da Silva",
  category_name: "Compra de grão",
  category_system_key: "grain_purchase",
  origin: "purchase",
  origin_id: "01960000-0000-7000-8000-000000000201",
  origin_status: "priced",
  amount: 2_196_000,
  settled_amount: 1_098_000,
  open_amount: 1_098_000,
  status: "partial",
  overdue: true,
  has_settlements: true,
  installments: [
    anInstallment({ number: 1, due_on: "2026-10-13", amount: 1_098_000, settled: 1_098_000, open: 0, status: "settled" }),
    anInstallment({ number: 2, due_on: "2026-10-14", amount: 1_098_000, open: 1_098_000, overdue: true }),
  ],
  settlements: [aSettlement({ settled_on: "2026-10-13" })],
});

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

describe("TitlePage", () => {
  it("cuts a long description in the heading and shows it whole in A conta", async () => {
    resetNavigation();
    const long = "a".repeat(300);
    serveTitle(() => aTitle({ description: long }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByRole("heading", { level: 1, name: `${"a".repeat(200)}…` })).toBeInTheDocument();
    expect(screen.getByText(long)).toBeInTheDocument();
  });

  it("shows the conta, its parcelas and its baixas", async () => {
    resetNavigation();
    serveTitle(() => purchase);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Compra de Soja em 14/10/2026" })).toBeInTheDocument();
    expect(screen.getByText("A pagar")).toBeInTheDocument();
    expect(screen.getAllByText("Vencida").length).toBeGreaterThan(0);
    expect(screen.getByRole("link", { name: "João da Silva" })).toHaveAttribute(
      "href",
      "/parceiros/01960000-0000-7000-8000-0000000000b1",
    );
    expect(screen.getByText("Do sistema")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Compra de grão" })).toHaveAttribute(
      "href",
      "/comercial/compras/01960000-0000-7000-8000-000000000201",
    );
    const parcelas = screen.getByRole("table", { name: "Parcelas da conta" });
    expect(within(parcelas).getByText("Paga")).toBeInTheDocument();
    expect(within(parcelas).queryByRole("button", { name: "Dar baixa na parcela 1" })).not.toBeInTheDocument();
    expect(within(parcelas).getByRole("button", { name: "Dar baixa na parcela 2" })).toBeInTheDocument();
    const baixas = screen.getByRole("table", { name: "Baixas da conta" });
    expect(within(baixas).getByRole("link", { name: "Sicredi Principal" })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos?conta=01960000-0000-7000-8000-0000000000f1",
    );
    expect(screen.getByText("O que sai da conta é o valor, mais juros e multa, menos o desconto.")).toBeInTheDocument();
    expect(screen.queryByRole("list", { name: "Baixas estornadas" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o histórico desta conta" })).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?entidade=title&registro=${TITLE_ID}`,
    );

    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await screen.findByRole("menuitem", { name: "Ver histórico" });
    expect(screen.queryByRole("menuitem", { name: /Remover/ })).not.toBeInTheDocument();
  });

  it("says which operation created the conta, with a link only for who can open it", async () => {
    const text = "Esta conta foi criada por uma compra. Para tirar, desfaça a operação.";
    serveTitle(() => purchase);
    const owner = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a compra" })).toHaveAttribute(
      "href",
      "/comercial/compras/01960000-0000-7000-8000-000000000201",
    );
    owner.unmount();

    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver a compra" })).not.toBeInTheDocument();
  });

  it("shows 'Sem favorecido' without a link or 'Como pagar' on a payee-less conta", async () => {
    resetNavigation();
    serveTitle(() => aTitle({ partner_id: null, partner_name: null }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText("Sem favorecido")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Sem favorecido" })).not.toBeInTheDocument();
    expect(screen.queryByText("Como pagar")).not.toBeInTheDocument();
  });

  it("gives a baixa on a parcela and moves the focus to the parcelas", async () => {
    let settled = false;
    serveAccounts([anAccount()]);
    serveTitle(() =>
      settled
        ? { ...purchase, status: "settled", open_amount: 0, installments: purchase.installments.map((each) => ({ ...each, open: 0, status: "settled", overdue: false })) }
        : purchase,
    );
    const bodies: unknown[] = [];
    server.use(
      http.post("/settlements", async ({ request, response }) => {
        bodies.push(await request.json());
        settled = true;
        return response(201).json({ data: aSettlement() });
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    await userEvent.click(await screen.findByRole("button", { name: "Dar baixa na parcela 2" }));
    const dialog = await screen.findByRole("dialog");
    expect(plain(within(dialog).getByText(/^Parcela 2 de 2/))).toBe(
      "Parcela 2 de 2 · vence 14/10/2026 · falta R$ 10.980,00",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Parcelas" })).toHaveFocus());
    expect(bodies).toEqual([expect.objectContaining({ installment_number: 2, amount: 1_098_000, version: 3 })]);
    expect((await screen.findAllByText("Paga", { selector: "[data-slot=badge]" })).length).toBe(3);
    expect(screen.queryByRole("button", { name: "Dar baixa" })).not.toBeInTheDocument();
  });

  it("estorna a baixa after confirming, and says so when it was already gone", async () => {
    const success = vi.spyOn(notify, "success");
    const info = vi.spyOn(notify, "info");
    serveTitle(() => purchase);
    let calls = 0;
    server.use(
      http.delete("/settlements/{id}", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(200).json({ data: aSettlement() })
          : response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    await userEvent.click(await screen.findByRole("button", { name: "Estornar a baixa de 13/10/2026" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Estornar a baixa de 13/10/2026?" });
    expect(confirm).toHaveTextContent(
      "A baixa é desfeita e o lançamento dela sai da conta Sicredi Principal. A parcela 1 volta a ficar em aberto.",
    );
    await giveReason();
    await userEvent.click(within(confirm).getByRole("button", { name: "Estornar baixa" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa estornada."));
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Baixas" })).toHaveFocus());

    await userEvent.click(screen.getByRole("button", { name: "Estornar a baixa de 13/10/2026" }));
    await giveReason();
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Estornar baixa" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith("Essa baixa não existe mais."));
  });

  it("sends who can't reverse a baixa to who can", async () => {
    serveTitle(() => ({ ...purchase, origin_status: "reverted" }));
    const kept = renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    expect(
      await screen.findByText(/foi mantida\. Peça a quem pode estornar as baixas dela para fechar a conta\.$/),
    ).toBeInTheDocument();
    kept.unmount();

    serveTitle(() => aTitle({ has_settlements: true, status: "partial", settlements: [aSettlement({ amount: 1_000 })] }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read", "title:delete") });
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: /Remover/ })).toHaveAccessibleDescription(
      "Peça a quem pode estornar as baixas antes.",
    );
  });

  it("explains a conta kept by an operation undone in the stock", async () => {
    serveTitle(() => ({ ...purchase, origin_status: "reverted" }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(
      await screen.findByText(
        "A compra foi desfeita no estoque, mas esta conta já tinha baixa e foi mantida. Estorne as baixas dela para fechar a conta.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a compra" })).toBeInTheDocument();
    expect(screen.queryByText(/Esta conta foi criada por/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Estornar a baixa de 13/10/2026" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("A operação desta conta foi desfeita: quando não houver mais baixa, a conta fica estornada, sem nada em aberto.");
    expect(dialog).not.toHaveTextContent("volta a ficar em aberto");
  });

  const undone = {
    ...purchase,
    origin_status: "reverted",
    open_amount: 0,
    overdue: false,
    next_due_on: null,
    no_longer_owed_amount: 1_098_000,
    can_not_charge: true,
    can_encontro: true,
    installments: [
      ...purchase.installments.slice(0, 1),
      anInstallment({ number: 2, due_on: "2026-10-14", amount: 1_098_000, open: 0 }),
    ],
  };
  const OWED = "R$ 10.980,00 não são mais devidos. Estorne as baixas para fechar a conta.";

  it("offers no payment on a bill nobody owes any more, and leads to the baixas to reverse", async () => {
    serveTitle(() => undone);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText(OWED)).toBeInTheDocument();
    expect(screen.queryByText("Vencida")).not.toBeInTheDocument();
    expect(screen.getByText("Não é mais devida")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Dar baixa/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Corrigir a baixa/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: ENCONTRO_LABEL })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await screen.findByRole("menuitem", { name: "Ver histórico" });
    expect(screen.queryByRole("menuitem", { name: PAID_BY_OTHER_TEXTS.action })).not.toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: NOT_CHARGED_KIND_TEXTS.payable.action })).not.toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Ver as baixas" }));
    expect(screen.getByRole("heading", { level: 2, name: "Baixas" })).toHaveFocus();
    expect(screen.getByRole("button", { name: "Estornar a baixa de 13/10/2026" })).toBeInTheDocument();
  });

  it("sends who can't reverse to who can, on a bill nobody owes any more", async () => {
    serveTitle(() => undone);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    expect(
      await screen.findByText(
        "R$ 10.980,00 não são mais devidos. Peça a quem pode estornar as baixas para fechar a conta.",
      ),
    ).toBeInTheDocument();
  });

  it("lets who can only pay attach a document to a bill nobody owes any more", async () => {
    serveTitle(() => undone);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("title:read", "settlement:read", "settlement:create"),
    });
    expect(await screen.findByText(/não são mais devidos/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Dar baixa/ })).not.toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Anexar documento" })).toBeEnabled();
  });

  it("keeps every offer while the API doesn't send what is no longer owed", async () => {
    serveTitle(() => ({ ...purchase, origin_status: "reverted", can_not_charge: true, can_encontro: true }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByRole("button", { name: "Dar baixa" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: ENCONTRO_LABEL })).toBeInTheDocument();
    expect(screen.queryByText(/não são mais devidos/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ver as baixas" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: PAID_BY_OTHER_TEXTS.action })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: NOT_CHARGED_KIND_TEXTS.payable.action })).toBeInTheDocument();
  });

  it.each([
    ["cancele o pagamento e registre de novo", ["employee_payment:create", "partner:read", "category:read"]],
    ["peça a quem pode cancelar o pagamento e registrar de novo", []],
  ])("explains how to correct a payment to an employee: %s", async (how, permissions) => {
    serveTitle(() => aTitle({ origin: "employee_payment", origin_id: "01960000-0000-7000-8000-0000000005a1" }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("title:read", "employee_payment:delete", ...permissions),
    });
    expect(
      await screen.findByText(
        `Esta conta é de um pagamento a funcionário. O valor não muda: para corrigir, ${how}. O vencimento pode ser mudado enquanto não houver baixa.`,
      ),
    ).toBeInTheDocument();
  });

  it("redirects a conta opened with the other route", async () => {
    resetNavigation();
    serveTitle(() => aTitle({ kind: "receivable" }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(`/financeiro/contas-a-receber/${TITLE_ID}`));
  });

  it("shows the not-found state and the read-only actions", async () => {
    server.use(
      http.get("/titles/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para contas a receber" })).toBeInTheDocument();
  });

  it("hides the actions the member may not do", async () => {
    serveTitle(() => aTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });
    expect(await screen.findByRole("heading", { level: 1, name: "Energia de setembro" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Dar baixa" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Editar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mais ações" })).not.toBeInTheDocument();
    expect(screen.getByText("CPFL")).toBeInTheDocument();
    expect(screen.getByText("Nenhuma baixa nesta conta.")).toBeInTheDocument();
  });
});

describe("TitlePage talhão", () => {
  const withPlanting = aTitle({ planting_id: PLANTING_ID, planting_name: "Talhão A · Soja 2025/26" });

  it("links the talhão of the conta for a member with field:read", async () => {
    resetNavigation();
    serveTitle(() => withPlanting);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { company: farmCompany });
    expect(await screen.findByRole("link", { name: "Talhão A · Soja 2025/26" })).toHaveAttribute(
      "href",
      `/lavoura/plantios/${PLANTING_ID}`,
    );
    expect(screen.getByText("Talhão")).toBeInTheDocument();
  });

  it("shows it as text without field:read, and nothing when the conta has no talhão", async () => {
    resetNavigation();
    serveTitle(() => withPlanting);
    const { unmount } = renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      company: farmCompany,
      membership: restrictedTo("title:read"),
    });
    expect(await screen.findByText("Talhão A · Soja 2025/26")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Talhão A · Soja 2025/26" })).not.toBeInTheDocument();
    unmount();

    serveTitle(() => aTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { company: farmCompany });
    await screen.findByRole("heading", { level: 1 });
    expect(screen.queryByText("Talhão")).not.toBeInTheDocument();
  });
});

describe("TitlePage máquina", () => {
  it("names the machine of the conta, and nothing when it has none", async () => {
    resetNavigation();
    serveTitle(() => aTitle({ machine_id: "m1", machine_name: "Trator azul" }));
    const { unmount } = renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { company: farmCompany });
    expect(await screen.findByText("Trator azul")).toBeInTheDocument();
    expect(screen.getByText("Máquina")).toBeInTheDocument();
    unmount();

    serveTitle(() => aTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { company: farmCompany });
    await screen.findByRole("heading", { level: 1 });
    expect(screen.queryByText("Máquina")).not.toBeInTheDocument();
  });
});
