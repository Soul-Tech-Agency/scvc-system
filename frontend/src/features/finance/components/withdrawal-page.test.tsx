import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { MOVEMENT_ID, TICKET_ID, TITLE_ID, WITHDRAWAL_ID, aWithdrawal, sacks, someSettings } from "../test/factories";
import { farmCompany, renderPage, serveWithdrawal } from "../test/helpers";
import { WithdrawalPage } from "./withdrawal-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

const pending = aWithdrawal({
  status: "pending",
  charge: null,
  ticket_id: null,
  ticket_scale_code: null,
  title_id: null,
  title_description: null,
  title_amount: null,
  title_status: null,
  title_next_due_on: null,
  title_has_settlements: null,
});

function serveSettingsOf(fee: number | null) {
  server.use(
    http.get("/finance/settings", ({ response }) =>
      response(200).json({ data: someSettings({ drying_cleaning_fee_per_sack: fee }) }),
    ),
  );
}

describe("WithdrawalPage", () => {
  it("shows a withdrawal with its fee, its conta, and how to undo it from the ticket", async () => {
    serveSettingsOf(300);
    serveWithdrawal(() => aWithdrawal());
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Retirada de Milho" })).toBeInTheDocument();
    expect(screen.getByText("João da Silva · 14/10/2026")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Situação: Taxa definida" })).toBeInTheDocument();
    expect(plain(screen.getByText(/^A retirada está registrada/))).toBe(
      "A retirada está registrada: R$ 900,00 a receber de João da Silva, com a taxa de R$ 3,00 por saca.",
    );
    expect(screen.getAllByRole("link", { name: "Ver a conta a receber" })[0]).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${TITLE_ID}`,
    );
    expect(screen.getByRole("link", { name: "Taxa de secagem e limpeza de Milho em 14/10/2026" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ticket 48213" })).toHaveAttribute("href", `/balanca/tickets/${TICKET_ID}`);
    expect(screen.getByRole("link", { name: "Ver o movimento" })).toHaveAttribute("href", `/estoque/movimentos/${MOVEMENT_ID}`);
    expect(screen.getByText("Você pode mudar a taxa ou deixar de cobrar enquanto a conta não tem baixa.")).toBeInTheDocument();
    expect(screen.getByText(/^Esta retirada veio de um ticket\. Para desfazer/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o ticket" })).toBeInTheDocument();
  });

  it("defines the fee of a withdrawal while the company has no default", async () => {
    serveSettingsOf(null);
    const success = vi.spyOn(notify, "success");
    let current = pending;
    serveWithdrawal(() => current);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/withdrawals/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        current = aWithdrawal({ ...pending, status: "priced", charge: { fee_per_sack: 0, value: 0 } });
        return response(200).json({ data: current });
      }),
    );
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Sem taxa" })).toBeInTheDocument();
    expect(screen.getByText("A taxa de secagem e limpeza por saca.")).toBeInTheDocument();
    expect(await screen.findByText("A taxa padrão ainda não foi definida em Configurações.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Definir a taxa padrão" })).toHaveAttribute("href", "/financeiro/configuracoes");
    expect(screen.getByText("Ainda não há: ela nasce quando a taxa for definida.")).toBeInTheDocument();
    expect(screen.getByText("Saída manual")).toBeInTheDocument();

    const status = screen.getByRole("heading", { level: 2, name: "Situação: Sem taxa" }).closest("[role='status']");
    await userEvent.click(within(status as HTMLElement).getByRole("button", { name: "Definir taxa" }));
    const dialog = await screen.findByRole("dialog", { name: "Definir a taxa da retirada de Milho" });
    const fee = within(dialog).getByRole("textbox", { name: "Taxa de secagem e limpeza" });
    await waitFor(() => expect(fee).toHaveFocus());
    expect(plain(within(dialog).getByText(/^A companhia ainda não definiu a taxa padrão/))).toBe(
      "A companhia ainda não definiu a taxa padrão. Você pode defini-la em Configurações.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir taxa" }));
    expect(await within(dialog).findByText("Informe a taxa. Use R$ 0,00 para não cobrar.")).toBeInTheDocument();
    await userEvent.type(fee, "0");
    expect(within(dialog).getByText("Com taxa de R$ 0,00 não há conta a receber.", { ignore: "[role=status]" })).toBeInTheDocument();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(success).toHaveBeenCalledWith("Taxa definida."));
    expect(bodies).toEqual([{ fee_per_sack: 0 }]);
    expect(await screen.findByText("A taxa é R$ 0,00, então não há cobrança.")).toBeInTheDocument();
    expect(screen.getByText("Não há: a taxa é R$ 0,00.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Situação: Taxa definida" })).toHaveFocus();
  });

  it("sends the fee the retirada already has, and says it cannot change after a baixa", async () => {
    serveSettingsOf(300);
    const success = vi.spyOn(notify, "success");
    serveWithdrawal(() => aWithdrawal());
    const bodies: unknown[] = [];
    server.use(
      http.patch("/withdrawals/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return bodies.length === 1
          ? response(200).json({ data: aWithdrawal() })
          : response(422).json(errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes."));
      }),
    );
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    const status = (await screen.findByRole("heading", { level: 2, name: "Situação: Taxa definida" })).closest("[role='status']");
    await userEvent.click(within(status as HTMLElement).getByRole("button", { name: "Definir taxa" }));
    let dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir taxa" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Taxa definida."));
    expect(bodies).toEqual([{ fee_per_sack: 300 }]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await userEvent.click(within(status as HTMLElement).getByRole("button", { name: "Definir taxa" }));
    dialog = await screen.findByRole("dialog");
    const fee = within(dialog).getByRole("textbox", { name: "Taxa de secagem e limpeza" });
    await userEvent.clear(fee);
    await userEvent.type(fee, "250");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir taxa" }));
    expect(await within(dialog).findByText("A conta já tem baixas. Estorne as baixas antes.")).toBeInTheDocument();
    expect(within(dialog).getByText("Estorne a baixa da conta a receber antes de mudar a taxa.")).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Ver a conta a receber" })).toBeInTheDocument();
  });

  it("stops charging a withdrawal and refreshes when it was undone meanwhile", async () => {
    serveSettingsOf(300);
    const success = vi.spyOn(notify, "success");
    let current = aWithdrawal();
    serveWithdrawal(() => current);
    let fail = true;
    server.use(
      http.post("/withdrawals/{id}/cancel", ({ response }) => {
        if (fail) {
          fail = false;
          return response(422).json(errorBody("withdrawal_undone", "Esta retirada foi cancelada ou desfeita."));
        }
        current = aWithdrawal({ status: "canceled", title_id: null });
        return response(200).json({ data: current });
      }),
    );
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Não cobrar" }));
    let dialog = await screen.findByRole("alertdialog", { name: "Não cobrar esta retirada?" });
    expect(dialog).toHaveAccessibleDescription(/a conta a receber dela é estornada/);
    expect(dialog).toHaveAccessibleDescription(
      /Esta ação não pode ser desfeita\. Se você pode precisar cobrar depois, use Definir taxa com R\$ 0,00\./,
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Não cobrar" }));
    expect(await within(dialog).findByText("Esta retirada foi cancelada ou desfeita.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());

    await userEvent.click(screen.getByRole("button", { name: "Não cobrar" }));
    dialog = await screen.findByRole("alertdialog", { name: "Não cobrar esta retirada?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Não cobrar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Retirada não cobrada."));
    expect(await screen.findByText("Esta retirada não é cobrada. A conta a receber foi estornada.")).toBeInTheDocument();
    expect(screen.getByText("Nada a receber: a retirada não é cobrada.")).toBeInTheDocument();
    expect(screen.getByText("Nada a corrigir.")).toBeInTheDocument();
  });

  it("links the reversed bill of a withdrawal that is not charged, when the server sends it", async () => {
    serveSettingsOf(300);
    serveWithdrawal(() => aWithdrawal({ status: "canceled", title_status: "reversed", title_next_due_on: null }));
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    const money = await screen.findByRole("region", { name: "No financeiro e no estoque" });
    expect(
      within(money).getByRole("link", { name: "Taxa de secagem e limpeza de Milho em 14/10/2026" }),
    ).toHaveAttribute("href", `/financeiro/contas-a-receber/${TITLE_ID}`);
    expect(within(money).getByText("Estornada")).toBeInTheDocument();
    expect(screen.queryByText("Nada a receber: a retirada não é cobrada.")).not.toBeInTheDocument();
  });

  it("sends who can't reverse a baixa to who can, on the page", async () => {
    let current = aWithdrawal({ title_has_settlements: true, ticket_id: null });
    serveWithdrawal(() => current);
    const membership = restrictedTo("withdrawal:read");
    const priced = renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />, { membership });
    expect(
      await screen.findByText(
        "A conta a receber já tem baixa. Para mudar a taxa, peça a quem pode estornar a baixa antes.",
      ),
    ).toBeInTheDocument();
    priced.unmount();

    current = aWithdrawal({ status: "reverted", title_has_settlements: true });
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />, { membership });
    expect(await screen.findByText(/Peça a quem pode estornar as baixas da conta para fechá-la\.$/)).toBeInTheDocument();
    expect(screen.getByText("Peça a quem pode estornar as baixas da conta a receber.")).toBeInTheDocument();
  });

  it("sends who can't reverse a baixa to who can, when the fee or the não cobrar is refused", async () => {
    serveSettingsOf(300);
    serveWithdrawal(() => aWithdrawal());
    const refusal = errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes.");
    server.use(
      http.patch("/withdrawals/{id}", ({ response }) => response(422).json(refusal)),
      http.post("/withdrawals/{id}/cancel", ({ response }) => response(422).json(refusal)),
    );
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />, {
      membership: restrictedTo("withdrawal:read", "withdrawal:update"),
    });
    const asked = "Peça a quem pode estornar a baixa da conta a receber antes de mudar a taxa.";
    await userEvent.click(await screen.findByRole("button", { name: "Não cobrar" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Não cobrar esta retirada?" });
    await userEvent.click(within(confirm).getByRole("button", { name: "Não cobrar" }));
    expect(await within(confirm).findByText(asked)).toBeInTheDocument();
    await userEvent.click(within(confirm).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());

    const status = screen.getByRole("heading", { level: 2, name: "Situação: Taxa definida" }).closest("[role='status']");
    await userEvent.click(within(status as HTMLElement).getByRole("button", { name: "Definir taxa" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir taxa" }));
    expect(await within(dialog).findByText(asked)).toBeInTheDocument();
  });

  it("keeps the fee and the não cobrar disabled after a baixa", async () => {
    serveSettingsOf(300);
    serveWithdrawal(() => aWithdrawal({ title_has_settlements: true, ticket_id: null }));
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(
      await screen.findByText("A conta a receber já tem baixa. Para mudar a taxa, estorne a baixa antes."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Definir taxa" })).not.toBeInTheDocument();
    expect(
      screen.getByText("Esta saída foi registrada à mão. Para desfazer, abra o movimento e use Estornar."),
    ).toBeInTheDocument();
    const movements = screen.getAllByRole("link", { name: "Ver o movimento" });
    expect(movements).toHaveLength(2);
    for (const link of movements) expect(link).toHaveAttribute("href", `/estoque/movimentos/${MOVEMENT_ID}`);
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: /^Definir taxa/ })).toHaveAttribute("aria-disabled", "true");
    expect(within(menu).getByRole("menuitem", { name: /^Não cobrar/ })).toHaveAccessibleDescription("A cobrança já tem baixa.");
  });

  it("explains a Desfeita and the page states", async () => {
    serveSettingsOf(300);
    serveWithdrawal(() => aWithdrawal({ status: "reverted", title_has_settlements: true }));
    const first = renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Desfeita" })).toBeInTheDocument();
    expect(screen.getByText("Estorne as baixas da conta a receber.")).toBeInTheDocument();
    first.unmount();

    server.use(
      http.get("/withdrawals/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    const second = renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />);
    expect(await screen.findByRole("link", { name: "Voltar para retiradas" })).toHaveAttribute("href", "/comercial/retiradas");
    second.unmount();

    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />, { membership: restrictedTo("sale:read") });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("asks a member who is not an owner to ask for the default fee", async () => {
    serveSettingsOf(null);
    serveWithdrawal(() => pending);
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />, { membership: restrictedTo("withdrawal:read") });
    expect(await screen.findByText("Peça a um dono da companhia para definir a taxa padrão.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Definir taxa" })).not.toBeInTheDocument();
  });
});

describe("WithdrawalPage on a farm", () => {
  function serveCountedSettings() {
    const settings = vi.fn();
    server.use(
      http.get("/finance/settings", ({ response }) => {
        settings();
        return response(200).json({ data: someSettings({ drying_cleaning_fee_per_sack: null }) });
      }),
    );
    return settings;
  }

  it("says the grain left, what passed the balance, and how to undo it, with no word about the fee", async () => {
    setViewportWidth(320);
    const settings = serveCountedSettings();
    serveWithdrawal(() =>
      aWithdrawal({
        ...pending,
        charged_quantity: sacks(200),
        uncovered_quantity: sacks(100),
        partner_contract_linkable: true,
      }),
    );
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />, { company: farmCompany });
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Registrada" })).toBeInTheDocument();
    expect(screen.getByText("O grão deste produtor saiu do estoque da fazenda.")).toBeInTheDocument();
    expect(plain(screen.getByText(/^Na hora da saída/))).toBe(
      "Na hora da saída, 100,00 sc passaram do saldo do produtor. Se ele ainda dever, a dívida está em Dívidas de grão.",
    );
    expect(
      screen.getByText("Esta saída foi registrada à mão. Para desfazer, abra o movimento e use Estornar."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o movimento" })).toHaveAttribute("href", `/estoque/movimentos/${MOVEMENT_ID}`);
    expect(screen.getByText("Além do saldo")).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/taxa|cobra|conta a receber|contrato de sócio|a comprar|R\$/i);
    expect(settings).not.toHaveBeenCalled();
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver o movimento",
      "Ver histórico",
    ]);
  });

  it.each([
    ["with the way to the movement", undefined, 1],
    ["without the way for who may not see the movements", restrictedTo("withdrawal:read"), 0],
  ])("explains a canceled one %s", async (_name, membership, links) => {
    serveCountedSettings();
    serveWithdrawal(() => aWithdrawal({ ...pending, status: "canceled" }));
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />, { company: farmCompany, membership });
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Cancelada" })).toBeInTheDocument();
    expect(
      screen.getByText("Esta retirada foi cancelada. O movimento dela mostra se o grão voltou ao estoque."),
    ).toBeInTheDocument();
    expect(screen.queryAllByRole("link", { name: "Ver o movimento" })).toHaveLength(links);
    expect(document.body).not.toHaveTextContent(/taxa|cobra|conta a receber/i);
  });

  it.each([
    ["priced" as const, "Situação: Registrada"],
    ["reverted" as const, "Situação: Desfeita"],
  ])("keeps the way to the bill a %s withdrawal already has", async (status, heading) => {
    serveCountedSettings();
    serveWithdrawal(() => aWithdrawal({ status, ticket_id: null, ticket_scale_code: null, title_has_settlements: true }));
    renderPage(<WithdrawalPage id={WITHDRAWAL_ID} />, { company: farmCompany });
    expect(await screen.findByRole("heading", { level: 2, name: heading })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Taxa de secagem e limpeza de Milho em 14/10/2026" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${TITLE_ID}`,
    );
    expect(screen.queryByRole("button", { name: /Definir taxa|Não cobrar/ })).not.toBeInTheDocument();
  });
});
