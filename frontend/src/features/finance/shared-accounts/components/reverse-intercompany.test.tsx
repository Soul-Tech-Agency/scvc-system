import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";
import { otherTabChooses } from "@/test/other-tab";
import { restrictedTo } from "@/test/render";

import { ReverseSettlementDialog } from "../../components/settlement-dialog";
import { TransactionsPage } from "../../components/transactions-page";
import { aSettlement, aTransaction, anAccount } from "../../test/factories";
import { giveReason, renderPage, serveAccounts, serveTransactions } from "../../test/helpers";
import { PAYMENT_ID, failure, sharedHttp } from "../test/serve";
import { ReverseIntercompanyDialog } from "./reverse-intercompany-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const OTHER = "Fazenda São Carlos";

function serveDelete(respond: () => Response): string[] {
  const calls: string[] = [];
  server.use(
    sharedHttp.delete("/intercompany-payments/{id}", ({ params, response }) => {
      calls.push(String(params.id));
      return response.untyped(respond());
    }),
  );
  return calls;
}

const noContent = () => new Response(null, { status: 204 });

function renderSide(side: "expense" | "account", onReversed = vi.fn(), onRefresh = vi.fn()) {
  renderPage(
    <ReverseIntercompanyDialog
      side={side}
      paymentId={PAYMENT_ID}
      company={OTHER}
      title="Estornar?"
      description="Descrição"
      open
      onOpenChange={vi.fn()}
      onReversed={onReversed}
      onRefresh={onRefresh}
    />,
  );
  return { onReversed, onRefresh };
}

describe("ReverseIntercompanyDialog", () => {
  it("reverses from the expense side and tells it (AC-10)", async () => {
    const calls = serveDelete(noContent);
    const success = vi.spyOn(notify, "success");
    const { onReversed } = renderSide("expense");

    await giveReason();
    await userEvent.click(await screen.findByRole("button", { name: "Estornar baixa" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa estornada."));
    expect(calls).toEqual([PAYMENT_ID]);
    expect(onReversed).toHaveBeenCalled();
  });

  it("reverses from the account side with its own words (AC-30)", async () => {
    serveDelete(noContent);
    const success = vi.spyOn(notify, "success");
    renderSide("account");

    await giveReason();
    await userEvent.click(await screen.findByRole("button", { name: "Estornar pagamento" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Pagamento estornado."));
  });

  it("says the payment is already gone on a 404", async () => {
    serveDelete(() => failure(404, "not_found", "Registro não encontrado."));
    const info = vi.spyOn(notify, "info");
    const { onRefresh } = renderSide("account");

    await giveReason();
    await userEvent.click(await screen.findByRole("button", { name: "Estornar pagamento" }));

    await waitFor(() => expect(info).toHaveBeenCalledWith("Este pagamento já foi estornado."));
    expect(onRefresh).toHaveBeenCalled();
  });

  it("refuses after the other side was purged and leaves only Fechar (AC-28)", async () => {
    serveDelete(() =>
      failure(422, "intercompany_payment_side_purged", "A outra companhia foi excluída; este pagamento não pode mais ser estornado."),
    );
    renderSide("expense");

    await giveReason();
    await userEvent.click(await screen.findByRole("button", { name: "Estornar baixa" }));

    const dialog = await screen.findByRole("alertdialog");
    expect(await within(dialog).findByText(/A outra companhia foi excluída/)).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Fechar" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Estornar baixa" })).not.toBeInTheDocument();
  });

  it("points to the owner of the other company when the owner is no longer shared (AC-31)", async () => {
    serveDelete(() => failure(422, "account_not_offered", "Esta conta não está disponível para esta companhia."));
    renderSide("expense");

    await giveReason();
    await userEvent.click(await screen.findByRole("button", { name: "Estornar baixa" }));

    expect(await screen.findByText(`Um dono da ${OTHER} ainda pode estornar este pagamento, pela ${OTHER}.`)).toBeInTheDocument();
  });

  it("links to the acerto when it already has baixas", async () => {
    serveDelete(() =>
      failure(422, "intercompany_title_has_settlements", "O acerto entre as companhias já tem baixas. Estorne-as antes."),
    );
    renderSide("expense");

    await giveReason();
    await userEvent.click(await screen.findByRole("button", { name: "Estornar baixa" }));

    expect(await screen.findByText("O acerto entre as companhias já tem baixas. Estorne-as antes.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o acerto" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar?origem=intercompany_payable&origem_id=${PAYMENT_ID}`,
    );
  });

  it("sends the reason, and asks for it before calling the API", async () => {
    const bodies: unknown[] = [];
    server.use(
      sharedHttp.delete("/intercompany-payments/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response.untyped(noContent());
      }),
    );
    const { onReversed } = renderSide("account");

    await userEvent.click(await screen.findByRole("button", { name: "Estornar pagamento" }));
    const reason = screen.getByRole("textbox", { name: "Motivo do estorno" });
    expect(reason).toHaveAccessibleDescription("Informe o motivo do estorno.");
    expect(bodies).toEqual([]);

    await giveReason("  Pago pela conta errada.  ");
    await userEvent.click(screen.getByRole("button", { name: "Estornar pagamento" }));
    await waitFor(() => expect(onReversed).toHaveBeenCalled());
    expect(bodies).toEqual([{ reason: "Pago pela conta errada." }]);
  });
});

const MISTAKE = "Foi digitado por engano: nenhum dinheiro saiu nem entrou";
const WRONG_DATA = "O pagamento existe, lancei com dado errado";

function keepBodies(refusal?: string): unknown[] {
  const bodies: unknown[] = [];
  server.use(
    sharedHttp.delete("/intercompany-payments/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      return response.untyped(
        refusal && bodies.length === 1 ? failure(422, "refund_proof_required", refusal) : noContent(),
      );
    }),
  );
  return bodies;
}

describe("a payment of another company typed by mistake", () => {
  it.each([
    [MISTAKE, { no_money_moved: true }],
    [WRONG_DATA, { wrong_data: true }],
  ])("is stated from the account's side only after the API asks for the proof: %s", async (choice, statement) => {
    const refusal = `Falta o comprovante de que o dinheiro foi devolvido. Anexe o comprovante na baixa, na companhia ${OTHER}, antes de estornar. Se a baixa foi digitada por engano e nenhum dinheiro saiu nem entrou, marque essa opção e escreva o motivo.`;
    const bodies = keepBodies(refusal);
    const { onReversed } = renderSide("account");
    await giveReason("Pago em duplicidade.");
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Estornar pagamento" }));

    expect(await screen.findByText(refusal)).toBeInTheDocument();
    expect(onReversed).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("radio", { name: choice }));
    await userEvent.click(screen.getByRole("button", { name: "Estornar pagamento" }));
    await waitFor(() => expect(onReversed).toHaveBeenCalledOnce());
    expect(bodies).toEqual([
      { reason: "Pago em duplicidade." },
      { reason: "Pago em duplicidade.", ...statement },
    ]);
  });

  it("keeps a refusal of the choice inside the window", async () => {
    const message = "Escolha uma opção ou a outra. Nada foi estornado.";
    serveDelete(() => failure(422, "invalid", message, "no_money_moved"));
    const error = vi.spyOn(notify, "error");
    renderSide("account");
    await giveReason();
    await userEvent.click(screen.getByRole("button", { name: "Estornar pagamento" }));
    expect(await within(screen.getByRole("alertdialog")).findByRole("alert")).toHaveTextContent(message);
    expect(error).not.toHaveBeenCalled();
  });

  it("is one of the choices in the company of the expense, and needs no proof", async () => {
    const bodies = keepBodies();
    const settlement = {
      ...aSettlement({ account_id: null, kind: "intercompany", settled_on: "2026-11-11" }),
      intercompany: { payment_id: PAYMENT_ID, account_name: "Cartão SCVC", company_name: OTHER },
      refund_proof_required: true,
    };
    renderPage(
      <ReverseSettlementDialog
        settlement={settlement}
        open
        onOpenChange={vi.fn()}
        undone={false}
        onReversed={vi.fn()}
        onRefresh={vi.fn()}
      />,
    );

    expect(await screen.findByLabelText("Comprovante da devolução")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "O dinheiro foi devolvido" })).toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: MISTAKE }));
    expect(screen.queryByLabelText("Comprovante da devolução")).not.toBeInTheDocument();
    await giveReason("Digitada na conta errada.");
    await userEvent.click(screen.getByRole("button", { name: "Estornar baixa" }));
    await waitFor(() => expect(bodies).toEqual([{ reason: "Digitada na conta errada.", no_money_moved: true }]));
  });
});

describe("ReverseSettlementDialog with an inter-company baixa", () => {
  it("uses the payment route, not DELETE /settlements (AC-10)", async () => {
    const calls = serveDelete(noContent);
    const settlement = {
      ...aSettlement({ account_id: null, kind: "intercompany", settled_on: "2026-11-11" }),
      intercompany: { payment_id: PAYMENT_ID, account_name: "Cartão SCVC", company_name: OTHER },
    };
    renderPage(
      <ReverseSettlementDialog
        settlement={settlement}
        open
        onOpenChange={vi.fn()}
        undone={false}
        onReversed={vi.fn()}
        onRefresh={vi.fn()}
      />,
    );

    expect(await screen.findByText("Estornar a baixa de 11/11/2026?")).toBeInTheDocument();
    expect(screen.getByText(/lançamento sai da conta Cartão SCVC da Fazenda São Carlos/)).toBeInTheDocument();
    await giveReason();
    await userEvent.click(screen.getByRole("button", { name: "Estornar baixa" }));

    await waitFor(() => expect(calls).toEqual([PAYMENT_ID]));
  });
});

describe("A's statement line (AC-11, AC-30)", () => {
  const paid = {
    ...aTransaction({
      id: "01960000-0000-7000-8000-0000000000e1",
      description: "Energia de setembro",
      amount: 125_000,
      origin: "intercompany",
      category_id: null,
      category_name: null,
    }),
    intercompany: { payment_id: PAYMENT_ID, company_name: "Cerealista Pioneiro", refund_id: null },
  };

  async function openMenu() {
    serveAccounts([anAccount()]);
    serveTransactions(() => [paid]);
    return userEvent.click(await screen.findByRole("button", { name: "Ações do lançamento Energia de setembro" }));
  }

  it("labels the line on both sides of the table and lets an owner reverse it", async () => {
    const calls = serveDelete(noContent);
    renderPage(<TransactionsPage />);
    await openMenu();

    expect(await screen.findAllByText("Pagamento da Cerealista Pioneiro: Energia de setembro")).not.toHaveLength(0);
    expect(screen.getAllByText(/Pago para a Cerealista Pioneiro · cria uma conta a receber/).length).toBeGreaterThan(0);
    expect(await screen.findByRole("menuitem", { name: /^Estornar\s*Vem de um pagamento/ })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    expect(screen.getByText("Vem de um pagamento da Cerealista Pioneiro: use Estornar pagamento.")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("menuitem", { name: "Estornar pagamento" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar o pagamento da Cerealista Pioneiro?" });
    expect(dialog).toHaveTextContent("O lançamento de R$ 1.250,00 sai desta conta");
    await giveReason();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar pagamento" }));

    await waitFor(() => expect(calls).toEqual([PAYMENT_ID]));
  });

  it("reverses in the company shown after another tab chose another company", async () => {
    setActiveCompanyId("company-1");
    const companies: (string | null)[] = [];
    server.use(
      sharedHttp.delete("/intercompany-payments/{id}", ({ request, response }) => {
        companies.push(request.headers.get("X-Company-Id"));
        return response.untyped(noContent());
      }),
    );
    renderPage(<TransactionsPage />);
    await openMenu();
    await userEvent.click(await screen.findByRole("menuitem", { name: "Estornar pagamento" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar o pagamento da Cerealista Pioneiro?" });

    otherTabChooses("company-2");
    await giveReason();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar pagamento" }));

    await waitFor(() => expect(companies).toEqual(["company-1"]));
  });

  it("shows nothing about a receipt on A's statement line (AC-37)", async () => {
    renderPage(<TransactionsPage />);
    await openMenu();

    expect(await screen.findAllByText("Pagamento da Cerealista Pioneiro: Energia de setembro")).not.toHaveLength(0);
    expect(screen.queryByText(/comprovante/i)).not.toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: /comprovante|documento/i })).not.toBeInTheDocument();
  });

  it("gives a member who is not an owner no reversal and a different hint", async () => {
    renderPage(<TransactionsPage />, {
      membership: restrictedTo("transaction:read", "transaction:delete", "account:read"),
    });
    await openMenu();

    expect(await screen.findByText(/só um dono desta companhia ou a Cerealista Pioneiro pode estornar/)).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Estornar pagamento" })).not.toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Editar" })).not.toBeInTheDocument();
  });
});

