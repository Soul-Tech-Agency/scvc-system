import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import { financeSettingsKeys } from "../api/keys";
import { someSettings } from "../test/factories";
import { renderPage, servePartners, serveSettings } from "../test/helpers";
import { FinanceSettingsPage } from "./settings-page";
import { shareholdersConfirmText } from "./settings-sections";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const MAGNO = { partner_id: "01960000-0000-7000-8000-0000000004a1", partner_name: "Magno Antonio Moreira Lemos" };
const CLOVITO = { partner_id: "01960000-0000-7000-8000-0000000004a2", partner_name: "Clovis Barbosa da Costa Neto" };

function capturePatch(reply: (body: Record<string, unknown>) => Response | ReturnType<typeof someSettings>) {
  const bodies: Record<string, unknown>[] = [];
  server.use(
    http.patch("/finance/settings", async ({ request, response }) => {
      const body = (await request.json()) as Record<string, unknown>;
      bodies.push(body);
      const answer = reply(body);
      return answer instanceof Response ? answer : response(200).json({ data: answer, meta: { withdrawals_in_closed_months: 0 } });
    }),
  );
  return bodies;
}

describe("FinanceSettingsPage: sócios and prazos", () => {
  it("adds a sócio, confirms, and sends the whole list", async () => {
    serveSettings(someSettings({ shareholders: [MAGNO] }));
    servePartners([aPartner({ id: CLOVITO.partner_id, name: CLOVITO.partner_name })]);
    const bodies = capturePatch(() => someSettings({ shareholders: [CLOVITO, MAGNO] }));
    const success = vi.spyOn(notify, "success");
    renderPage(<FinanceSettingsPage />);

    expect(await screen.findByRole("heading", { level: 2, name: "Sócios" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Salvar sócios" })).toBeDisabled();
    await userEvent.click(screen.getByRole("combobox", { name: /^Adicionar sócio/ }));
    await userEvent.click(await screen.findByRole("option", { name: /^Clovis Barbosa/ }));
    expect(screen.getByRole("button", { name: "Remover o sócio Clovis Barbosa da Costa Neto" })).toBeInTheDocument();
    expect(screen.getByText("Mudanças ainda não salvas.")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Salvar sócios" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Mudar os sócios?" });
    expect(within(dialog).getByText("Entra: Clovis Barbosa da Costa Neto.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Mudar sócios" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([{ shareholder_ids: [MAGNO.partner_id, CLOVITO.partner_id] }]);
    await waitFor(() => expect(screen.getByRole("button", { name: "Salvar sócios" })).toBeDisabled());
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("removes a sócio, moves the focus, and names who leaves", async () => {
    serveSettings(someSettings({ shareholders: [CLOVITO, MAGNO] }));
    renderPage(<FinanceSettingsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Remover o sócio Clovis Barbosa da Costa Neto" }));
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Remover o sócio Magno Antonio Moreira Lemos" })).toHaveFocus(),
    );
    expect(screen.getByText("Clovis Barbosa da Costa Neto saiu da lista. Falta salvar.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Salvar sócios" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Mudar os sócios?" });
    expect(within(dialog).getByText("Sai: Clovis Barbosa da Costa Neto.")).toBeInTheDocument();
    expect(within(dialog).getByText(/aos produtores e na linha Terceiros do fechamento de safra/)).toBeInTheDocument();
  });

  it("shows a removed partner and the 404 with its hint", async () => {
    serveSettings(someSettings({ shareholders: [{ partner_id: MAGNO.partner_id, partner_name: null }, CLOVITO] }));
    capturePatch(() =>
      Response.json(errorBody("not_found", "Parceiro não encontrado."), { status: 404 }),
    );
    renderPage(<FinanceSettingsPage />);

    expect(await screen.findByText("Parceiro removido")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover o sócio Clovis Barbosa da Costa Neto" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar sócios" }));
    await userEvent.click(await screen.findByRole("button", { name: "Mudar sócios" }));
    expect(await screen.findByText("Parceiro não encontrado.")).toBeInTheDocument();
    expect(screen.getByText("Tire da lista quem não está mais no cadastro e salve de novo.")).toBeInTheDocument();
  });

  it("puts the API's limit of sócios under the field", async () => {
    serveSettings(someSettings({ shareholders: [MAGNO, CLOVITO] }));
    capturePatch(() =>
      Response.json(errorBody("invalid", "Informe no máximo 50 sócios.", "shareholder_ids"), { status: 422 }),
    );
    renderPage(<FinanceSettingsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Remover o sócio Magno Antonio Moreira Lemos" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar sócios" }));
    await userEvent.click(await screen.findByRole("button", { name: "Mudar sócios" }));
    expect(await screen.findByText("Informe no máximo 50 sócios.")).toBeInTheDocument();
  });

  it("saves only the term that changed and clears an emptied one", async () => {
    serveSettings(someSettings({ buyer_payment_business_days: 2, producer_payment_business_days: 3 }));
    const bodies = capturePatch(() => someSettings({ buyer_payment_business_days: null, producer_payment_business_days: 3 }));
    const success = vi.spyOn(notify, "success");
    const { queryClient } = renderPage(<FinanceSettingsPage />);

    const buyer = await screen.findByRole("textbox", { name: /^Prazo do comprador em dias úteis/ });
    expect(buyer).toHaveValue("2");
    expect(
      screen.getByText(
        "Contam de segunda a sexta, sem os feriados nacionais (inclusive Carnaval, Sexta-feira Santa e Corpus Christi).",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Os prazos do comprador e do produtor valem para as próximas compras e vendas sem contrato, e dá para mudar a data em cada uma. Se o preço vier dias depois, o prazo conta do dia do preço. Contas que já existem não mudam. Contratos e retiradas não usam estes prazos. O assistente também os usa para dizer quanto grão a companhia ainda pode receber.",
      ),
    ).toBeInTheDocument();
    expect(buyer).toHaveAccessibleDescription(
      "Depois da venda sem contrato, em quantos dias úteis vence a conta a receber. Em branco, vence no dia da venda.",
    );
    queryClient.setQueryData([...financeSettingsKeys.defaultDue(), "2026-03-10"], { sale: null, purchase: null });
    await userEvent.clear(buyer);
    await userEvent.click(screen.getByRole("button", { name: "Salvar prazos" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([{ buyer_payment_business_days: null }]);
    expect(queryClient.getQueryData([...financeSettingsKeys.defaultDue(), "2026-03-10"])).toBeUndefined();
  });

  it("saves the shortfall charge term in business days", async () => {
    serveSettings(someSettings());
    const bodies = capturePatch(() => someSettings({ shortfall_charge_term_business_days: 5 }));
    renderPage(<FinanceSettingsPage />);

    const term = await screen.findByRole("textbox", { name: /^Prazo da cobrança de isenção em dias úteis/ });
    expect(term).toHaveAccessibleDescription(
      "Proposto como vencimento quando o financeiro aprova uma taxa de secagem e limpeza a cobrar (isenção excedida). Em branco, vence no dia da aprovação. Deixe em branco para limpar.",
    );
    await userEvent.type(term, "5");
    await userEvent.click(screen.getByRole("button", { name: "Salvar prazos" }));
    await waitFor(() => expect(bodies).toEqual([{ shortfall_charge_term_business_days: 5 }]));
  });

  it("refuses a term above 365", async () => {
    serveSettings(someSettings());
    const bodies = capturePatch(() => someSettings());
    renderPage(<FinanceSettingsPage />);

    await userEvent.type(await screen.findByRole("textbox", { name: /^Prazo do produtor em dias úteis/ }), "400");
    await userEvent.click(screen.getByRole("button", { name: "Salvar prazos" }));
    expect(await screen.findByText("Informe um número inteiro de 0 a 365.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("shows the sócios and the terms as text to a member who is not an owner", async () => {
    serveSettings(someSettings({ shareholders: [MAGNO], buyer_payment_business_days: 2 }));
    renderPage(<FinanceSettingsPage />, { membership: restrictedTo("sale:read") });

    expect(await screen.findByText("Magno Antonio Moreira Lemos")).toBeInTheDocument();
    expect(screen.getByText("Prazo do comprador: 2 dias úteis")).toBeInTheDocument();
    expect(screen.getByText("Prazo do produtor: Não informado")).toBeInTheDocument();
    expect(screen.getByText("Prazo da cobrança de isenção: Não informado")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Salvar/ })).not.toBeInTheDocument();
  });

  it("says the name is unavailable to a member who can not read partners", async () => {
    serveSettings(someSettings({ shareholders: [{ partner_id: MAGNO.partner_id, partner_name: null }] }));
    renderPage(<FinanceSettingsPage />, { membership: restrictedTo("sale:read") });

    expect(await screen.findByText("Sócio (nome não disponível)")).toBeInTheDocument();
    expect(screen.queryByText("Parceiro removido")).not.toBeInTheDocument();
  });

  it("keeps Parceiro removido for a member who can read partners", async () => {
    serveSettings(someSettings({ shareholders: [{ partner_id: MAGNO.partner_id, partner_name: null }] }));
    renderPage(<FinanceSettingsPage />, { membership: restrictedTo("sale:read", "partner:read") });

    expect(await screen.findByText("Parceiro removido")).toBeInTheDocument();
  });

  it("disables the picker at 50 sócios and says so", async () => {
    const fifty = Array.from({ length: 50 }, (_, index) => ({
      partner_id: `01960000-0000-7000-8000-${String(index).padStart(12, "0")}`,
      partner_name: `Sócio ${index}`,
    }));
    serveSettings(someSettings({ shareholders: fifty }));
    renderPage(<FinanceSettingsPage />);

    expect(await screen.findByText("Informe no máximo 50 sócios.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: /^Adicionar sócio/ })).toBeDisabled();
  });

  it("describes the page with the single text of the grain merchant, with no farm variant", async () => {
    serveSettings(someSettings());
    renderInCompany(<FinanceSettingsPage />, { company: aCompany({ kind: "grain_merchant" }) });

    expect(
      await screen.findByText("Valores da retirada, quem são os sócios e os prazos de pagamento."),
    ).toBeInTheDocument();
    expect(await screen.findByText(/não conta como de terceiros no fechamento de safra\.$/)).toBeInTheDocument();
    expect(screen.queryByText("Valores da retirada e quem são os sócios.")).not.toBeInTheDocument();
  });

  it("leaves the terms out on a farm", async () => {
    serveSettings(someSettings());
    renderInCompany(<FinanceSettingsPage />, { company: aCompany({ kind: "farm" }) });

    expect(await screen.findByRole("heading", { level: 2, name: "Sócios" })).toBeInTheDocument();
    expect(screen.getByText(/Nenhum sócio informado: todo o grão/)).toBeInTheDocument();
    expect(screen.getByText(/não conta como de terceiros na posição da safra\.$/)).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Prazos de pagamento" })).not.toBeInTheDocument();
  });

  it("names the closing, and not the removed position, in the confirmation of a grain merchant", () => {
    expect(shareholdersConfirmText([MAGNO], [CLOVITO], { grainMerchant: true }).at(-1)).toBe(
      "O grão de quem entra passa a contar como da casa. O grão de quem sai passa a contar como de terceiros: entra na conta do que a companhia deve aos produtores e na linha Terceiros do fechamento de safra. Os fechamentos de safra que já foram feitos não mudam.",
    );
  });

  it("writes the confirmation for a farm without the panel", () => {
    expect(shareholdersConfirmText([MAGNO], [CLOVITO], { grainMerchant: false })).toEqual([
      "Entra: Clovis Barbosa da Costa Neto.",
      "Sai: Magno Antonio Moreira Lemos.",
      "O grão de quem entra passa a contar como da casa. O grão de quem sai passa a contar como de terceiros: entra na linha Terceiros da posição da safra. Os fechamentos de safra que já foram feitos não mudam.",
    ]);
  });
});
