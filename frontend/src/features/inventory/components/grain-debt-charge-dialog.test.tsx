import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation } from "@/test/navigation";
import { ALREADY_SAVED, LOST, REUSED, serveRegister } from "@/test/register-retries";

import {
  aGrainDebt,
  aSummaryRow,
  anAction,
  apiError,
  serveBoardPrice,
  serveCharge,
  serveGrainDebts,
  serveOwnStock,
  serveSummary,
} from "../test/grain-debts";
import { renderPage } from "../test/helpers";
import { GrainDebtsPage } from "./grain-debts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const NO_REVERSAL = "Por enquanto esta cobrança não pode ser estornada. Confira quantidade e preço.";

function plain(text: string | null | undefined): string {
  return (text ?? "").replace(/ /g, " ").replace(/\s+/g, " ").trim();
}

function setup({ board = 6_200 as number | null, rows = [aGrainDebt()] } = {}) {
  serveSummary([aSummaryRow()]);
  let current = rows;
  serveGrainDebts(() => current);
  serveBoardPrice(board);
  serveOwnStock(60_000_000);
  return {
    clear: () => {
      current = [];
    },
  };
}

async function openCharge(user: ReturnType<typeof userEvent.setup>) {
  renderPage(<GrainDebtsPage />);
  await user.click(await screen.findByRole("button", { name: "Cobrar: P1, Milho, Milho 2025/26" }));
  return screen.findByRole("dialog", { name: "Cobrar a dívida de P1" });
}

async function review(user: ReturnType<typeof userEvent.setup>, dialog: HTMLElement, price = "6000") {
  await user.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), price);
  await user.click(within(dialog).getByRole("button", { name: "Conferir" }));
  return screen.findByRole("dialog", { name: "Confira antes de cobrar" });
}

function lostPartialCharge() {
  const partial = anAction({ quantity: 6_000_000, price_per_sack: 6_000 });
  serveSummary([aSummaryRow()]);
  const charges = serveRegister("/grain-debts/charge", { data: partial });
  serveGrainDebts(() => [aGrainDebt({ open_quantity: 18_000_000 - 6_000_000 * charges.saved.size })]);
  serveBoardPrice(6_200);
  serveOwnStock(60_000_000);
  charges.answers = false;
  return charges;
}

async function chargePart(user: ReturnType<typeof userEvent.setup>, dialog: HTMLElement) {
  const quantity = within(dialog).getByRole("textbox", { name: "Quantidade a cobrar" });
  await user.clear(quantity);
  await user.type(quantity, "100");
  const confirm = await review(user, dialog);
  await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
  return confirm;
}

describe("GrainDebtChargeDialog", () => {
  beforeEach(() => {
    resetNavigation();
    vi.restoreAllMocks();
  });

  it("opens with the debt, the open quantity, the lousa of today as the price and today's due date", async () => {
    setup();
    const user = userEvent.setup();
    const dialog = await openCharge(user);

    expect(plain(dialog.querySelector("[data-slot='dialog-description']")?.textContent)).toBe(
      "P1 · Milho · Milho 2025/26 · deve 300,00 sc",
    );
    expect(within(dialog).getByRole("textbox", { name: "Quantidade a cobrar" })).toHaveValue("300,00");
    const price = within(dialog).getByRole("textbox", { name: "Preço por saca" });
    await waitFor(() => expect(price).toHaveValue("62,00"));
    await waitFor(() => expect(price).toHaveFocus());
    expect(within(dialog).getByText("Hoje, se você não mudar. No máximo daqui a 1 ano.")).toBeInTheDocument();
    expect(within(dialog).getByText("Lousa de hoje: R$ 62,00 por saca.")).toBeInTheDocument();

    await user.type(price, "7000");
    expect(price).toHaveValue("70,00");
    await user.click(within(dialog).getByRole("button", { name: "Usar a lousa" }));
    expect(price).toHaveValue("62,00");
  });

  it("charges at the lousa when the price is left as it came, and does not write it again when emptied", async () => {
    setup();
    const bodies = serveCharge(() => anAction({ quantity: 18_000_000, price_per_sack: 6_200 }));
    const user = userEvent.setup();
    const dialog = await openCharge(user);
    const price = within(dialog).getByRole("textbox", { name: "Preço por saca" });
    await waitFor(() => expect(price).toHaveValue("62,00"));
    await user.clear(price);
    await user.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("Informe o preço por saca.")).toBeInTheDocument();
    expect(price).toHaveValue("");

    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await user.click(await screen.findByRole("button", { name: "Cobrar: P1, Milho, Milho 2025/26" }));
    const again = await screen.findByRole("dialog", { name: "Cobrar a dívida de P1" });
    await waitFor(() => expect(within(again).getByRole("textbox", { name: "Preço por saca" })).toHaveValue("62,00"));
    await user.click(within(again).getByRole("button", { name: "Conferir" }));
    const confirm = await screen.findByRole("dialog", { name: "Confira antes de cobrar" });
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    await waitFor(() => expect(bodies).toEqual([expect.objectContaining({ price_per_sack: 6_200 })]));
  });

  it("says when there is no lousa, with the price empty", async () => {
    setup({ board: null });
    const user = userEvent.setup();
    const dialog = await openCharge(user);
    expect(await within(dialog).findByText("Sem lousa para hoje.")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Preço por saca" })).toHaveValue("");
    expect(within(dialog).queryByRole("button", { name: "Usar a lousa" })).toBeNull();
  });

  it("validates the fields before the review", async () => {
    setup({ board: null });
    const user = userEvent.setup();
    const dialog = await openCharge(user);
    const quantity = within(dialog).getByRole("textbox", { name: "Quantidade a cobrar" });
    await user.clear(quantity);
    await user.type(quantity, "301");
    await user.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("Informe o preço por saca.")).toBeInTheDocument();
    expect(plain(within(dialog).getByText(/^A quantidade passa da dívida/).textContent)).toBe(
      "A quantidade passa da dívida em aberto: 300,00 sc.",
    );
    await user.click(within(dialog).getByRole("button", { name: "Cobrar tudo" }));
    expect(quantity).toHaveValue("300,00");
  });

  it("shows the owner's note below the lousa and the live preview", async () => {
    setup();
    const user = userEvent.setup();
    const dialog = await openCharge(user);
    await within(dialog).findByText("Lousa de hoje: R$ 62,00 por saca.");
    const quantity = within(dialog).getByRole("textbox", { name: "Quantidade a cobrar" });
    await user.clear(quantity);
    await user.type(quantity, "100");
    await user.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "6000");
    expect(
      within(dialog).getByText("Preço abaixo da lousa de hoje. Fica registrado com os dois preços."),
    ).toBeInTheDocument();
    const due = todayInBrasilia().split("-").reverse().join("/");
    expect(plain(within(dialog).getAllByText(/^Será vendido/)[0]?.textContent)).toBe(
      `Será vendido do estoque da companhia para P1: 100,00 sc × R$ 60,00 = R$ 6.000,00 a receber, vencendo em ${due}.`,
    );
    expect(plain(within(dialog).getAllByText(/continua devendo/)[0]?.textContent)).toBe(
      "P1 continua devendo 200,00 sc.",
    );
  });

  it("confirms with the quantity, the price and the no-reversal text, then charges", async () => {
    setup();
    const bodies = serveCharge(() => anAction({ quantity: 18_000_000, price_per_sack: 6_000 }));
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    const first = await openCharge(user);
    const confirm = await review(user, first);

    expect(confirm).toHaveAccessibleDescription(/P1 · Milho · Milho 2025\/26 · deve 300,00/);
    expect(within(confirm).getByText(NO_REVERSAL)).toBeInTheDocument();
    expect(plain(within(confirm).getByText("Quantidade a cobrar").nextElementSibling?.textContent)).toBe(
      "300,00 sc (18.000 kg)",
    );
    expect(plain(within(confirm).getByText("Preço por saca").nextElementSibling?.textContent)).toBe(
      "R$ 60,00 por saca",
    );
    await waitFor(() => expect(within(confirm).getByRole("button", { name: "Voltar" })).toHaveFocus());
    expect(screen.getByText("Passo 2 de 2")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([
      {
        owner_id: aGrainDebt().owner_id,
        product_id: aGrainDebt().product_id,
        harvest_id: aGrainDebt().harvest_id,
        quantity: 18_000_000,
        price_per_sack: 6_000,
        expected_open_quantity: 18_000_000,
        due_on: todayInBrasilia(),
        confirmed: true,
      },
    ]);
    expect(plain(success.mock.calls[0]?.[0])).toBe("Dívida cobrada. Conta a receber de R$ 18.000,00 criada.");
  });

  it("says before charging how far below zero the company's stock would go", async () => {
    setup();
    const queries = serveOwnStock(4_800_000);
    const user = userEvent.setup();
    const confirm = await review(user, await openCharge(user));

    const warning = await within(confirm).findByText(/^O estoque da companhia tem/);
    expect(plain(warning.textContent)).toBe(
      "O estoque da companhia tem 80,00 sc de Milho em Milho 2025/26 e ficaria em −220,00 sc com esta cobrança.",
    );
    expect(within(confirm).getByText(NO_REVERSAL)).toBeInTheDocument();
    expect(queries[0]?.get("company_stock")).toBe("true");
    expect(queries[0]?.get("product_id")).toBe(aGrainDebt().product_id);
    expect(await seriousAxeViolations(confirm, { modalOpen: true })).toEqual([]);
  });

  it("counts a harvest without the company's grain as zero", async () => {
    setup();
    serveOwnStock(null);
    const user = userEvent.setup();
    const confirm = await review(user, await openCharge(user));
    const warning = await within(confirm).findByText(/^O estoque da companhia tem/);
    expect(plain(warning.textContent)).toContain("tem 0,00 sc de Milho em Milho 2025/26 e ficaria em −300,00 sc");
  });

  it("says nothing about the stock when it is just enough", async () => {
    setup();
    const queries = serveOwnStock(18_000_000);
    const user = userEvent.setup();
    const dialog = await openCharge(user);
    await waitFor(() => expect(queries).toHaveLength(1));
    const confirm = await review(user, dialog);
    expect(within(confirm).getByText(NO_REVERSAL)).toBeInTheDocument();
    expect(within(confirm).queryByText(/^O estoque da companhia tem/)).toBeNull();
  });

  it("says when the charge left the company's own stock below zero", async () => {
    setup();
    serveCharge(() => anAction({ quantity: 6_000_000, price_per_sack: 6_000 }), -1_200_000);
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    await chargePart(user, await openCharge(user));

    await waitFor(() => expect(success).toHaveBeenCalled());
    expect(plain(success.mock.calls[0]?.[0])).toBe(
      "Dívida cobrada. Conta a receber de R$ 6.000,00 criada. O estoque da companhia ficou em −20,00 sc: registre a entrada ou a transferência que falta.",
    );
  });

  it("sends the same charge again after a lost answer and says it was already saved", async () => {
    const charges = lostPartialCharge();
    const info = vi.spyOn(notify, "info");
    const user = userEvent.setup();
    const confirm = await chargePart(user, await openCharge(user));
    expect(await within(confirm).findByText(LOST)).toBeInTheDocument();
    expect(within(confirm).getByRole("button", { name: "Cobrar" })).toHaveFocus();

    charges.answers = true;
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(charges.sent).toHaveLength(2);
    expect(charges.sent[1]).toEqual(charges.sent[0]);
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
  });

  it("does not charge the rest of the debt when the window is closed and opened after a lost answer", async () => {
    const charges = lostPartialCharge();
    const user = userEvent.setup();
    const lost = await chargePart(user, await openCharge(user));
    await within(lost).findByText(LOST);
    await user.click(within(lost).getByRole("button", { name: "Cancelar" }));
    charges.answers = true;

    expect(await screen.findAllByText(/200,00/)).not.toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "Cobrar: P1, Milho, Milho 2025/26" }));
    const again = await chargePart(user, await screen.findByRole("dialog", { name: "Cobrar a dívida de P1" }));

    expect(await within(again).findByText(REUSED)).toBeInTheDocument();
    expect(charges.saved.size).toBe(1);
    expect(charges.sent[1].key).toBe(charges.sent[0].key);
    expect(within(again).getByRole("button", { name: "Cobrar" })).toBeDisabled();
    expect(within(again).getByRole("link", { name: /^Ver o histórico/ })).toHaveAttribute(
      "href",
      `/estoque/dividas-de-grao?aba=historico&dono=${aGrainDebt().owner_id}`,
    );

    expect(within(again).getByRole("link", { name: /^Ver o histórico/ })).toHaveFocus();
    expect(within(again).queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument();

    await user.click(within(again).getByRole("button", { name: "Registrar outro" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(charges.saved.size).toBe(2);
    expect(charges.sent[2].key).not.toBe(charges.sent[0].key);
  });

  it("offers to refresh, not to register another, while the window still shows the debt from before the charge", async () => {
    const charges = lostPartialCharge();
    const user = userEvent.setup();
    const lost = await chargePart(user, await openCharge(user));
    await within(lost).findByText(LOST);
    charges.answers = true;
    await user.click(within(lost).getByRole("button", { name: "Voltar" }));
    const form = await screen.findByRole("dialog", { name: "Cobrar a dívida de P1" });
    const quantity = within(form).getByRole("textbox", { name: "Quantidade a cobrar" });
    await user.clear(quantity);
    await user.type(quantity, "50");
    await user.click(within(form).getByRole("button", { name: "Conferir" }));
    const confirm = await screen.findByRole("dialog", { name: "Confira antes de cobrar" });
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));

    expect(await within(confirm).findByText(REUSED)).toBeInTheDocument();
    expect(within(confirm).queryByRole("button", { name: "Registrar outro" })).not.toBeInTheDocument();
    await user.click(within(confirm).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(charges.saved.size).toBe(1);

    expect(await screen.findAllByText(/200,00/)).not.toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "Cobrar: P1, Milho, Milho 2025/26" }));
    await chargePart(user, await screen.findByRole("dialog", { name: "Cobrar a dívida de P1" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(charges.saved.size).toBe(2);
  });

  it("goes back to the form keeping what was typed", async () => {
    setup();
    const user = userEvent.setup();
    const confirm = await review(user, await openCharge(user));
    await user.click(within(confirm).getByRole("button", { name: "Voltar" }));
    const dialog = await screen.findByRole("dialog", { name: "Cobrar a dívida de P1" });
    expect(within(dialog).getByRole("textbox", { name: "Preço por saca" })).toHaveValue("60,00");
  });

  it("shows the changed debt with a way to refresh", async () => {
    setup();
    serveCharge(() => apiError(409, "grain_debt_changed", "A dívida mudou."));
    const user = userEvent.setup();
    const confirm = await review(user, await openCharge(user));
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    expect(
      await within(confirm).findByText("Esta dívida mudou desde que você abriu. Atualize e tente de novo."),
    ).toBeInTheDocument();
    await user.click(within(confirm).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("says the company's stock is short", async () => {
    setup();
    serveCharge(() => apiError(422, "insufficient_stock", "Estoque insuficiente."));
    const user = userEvent.setup();
    const confirm = await review(user, await openCharge(user));
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    expect(plain((await within(confirm).findByText(/^O estoque da companhia não tem/)).textContent)).toBe(
      "O estoque da companhia não tem 300,00 sc de Milho em Milho 2025/26 para cobrir esta dívida. Registre as entradas que faltam ou compre o grão antes de cobrar.",
    );
    expect(within(confirm).getByRole("link", { name: "Ver o saldo da companhia" })).toHaveAttribute(
      "href",
      expect.stringContaining("dono=companhia"),
    );
  });

  it("puts a quantity refusal back under the field", async () => {
    setup();
    serveCharge(() =>
      apiError(422, "grain_debt_exceeded", "A quantidade passa da dívida em aberto: 250,00 sc.", { field: "quantity" }),
    );
    const user = userEvent.setup();
    const confirm = await review(user, await openCharge(user));
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    const dialog = await screen.findByRole("dialog", { name: "Cobrar a dívida de P1" });
    expect(await within(dialog).findByText("A quantidade passa da dívida em aberto: 250,00 sc.")).toBeInTheDocument();
  });

  it("explains the owner-only rule below the lousa with the lousa the API read", async () => {
    setup();
    serveCharge(() =>
      apiError(422, "charge_below_board_price_owner_only", "Preço abaixo da lousa.", {
        reference_price_per_sack: 6_500,
      }),
    );
    const user = userEvent.setup();
    const confirm = await review(user, await openCharge(user));
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    expect(
      await within(confirm).findByText(
        "Preço abaixo da lousa de hoje, ou sem lousa cadastrada: só o dono da companhia pode cobrar assim.",
      ),
    ).toBeInTheDocument();
    expect(within(confirm).getByText("A lousa de hoje é R$ 65,00 por saca.")).toBeInTheDocument();
  });

  it("closes and refreshes when the debt is already resolved", async () => {
    const state = setup();
    serveCharge(() => {
      state.clear();
      return apiError(404, "grain_debt_not_found", "Dívida não encontrada.");
    });
    const info = vi.spyOn(notify, "info");
    const user = userEvent.setup();
    const confirm = await review(user, await openCharge(user));
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(info).toHaveBeenCalledWith("Esta dívida já foi resolvida.");
    expect(await screen.findByRole("heading", { name: "Nenhuma dívida de grão em aberto" })).toBeInTheDocument();
  });

  it("shows the unconfirmed refusal in the confirmation step", async () => {
    setup();
    serveCharge(() =>
      apiError(422, "grain_debt_charge_unconfirmed", NO_REVERSAL, { field: "confirmed" }),
    );
    const user = userEvent.setup();
    const confirm = await review(user, await openCharge(user));
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    await waitFor(() =>
      expect(
        within(confirm)
          .getAllByRole("alert")
          .some((alert) => alert.className.includes("destructive") && alert.textContent?.includes(NO_REVERSAL)),
      ).toBe(true),
    );
    expect(screen.getByRole("dialog", { name: "Confira antes de cobrar" })).toBeInTheDocument();
  });

  it("puts the API's value-too-small refusal under the price", async () => {
    setup();
    serveCharge(() =>
      apiError(422, "grain_debt_charge_value_too_small", "O valor da cobrança da dívida de grão fica abaixo de R$ 0,01."),
    );
    const user = userEvent.setup();
    const confirm = await review(user, await openCharge(user));
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    const dialog = await screen.findByRole("dialog", { name: "Cobrar a dívida de P1" });
    expect(
      await within(dialog).findByText("O valor da cobrança da dívida de grão fica abaixo de R$ 0,01."),
    ).toBeInTheDocument();
  });

  it("shows any other refusal from the API and keeps the dialog open", async () => {
    setup();
    serveCharge(() => apiError(403, "forbidden", "Você não tem permissão para esta ação."));
    const user = userEvent.setup();
    const confirm = await review(user, await openCharge(user));
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    expect(await within(confirm).findByText("Você não tem permissão para esta ação.")).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Confira antes de cobrar" })).toBeInTheDocument();
  });

  it("announces the charge and moves focus when the row leaves the list", async () => {
    const state = setup({ rows: [aGrainDebt()] });
    serveCharge(() => {
      state.clear();
      return HttpResponse.json({ data: anAction() }, { status: 201 });
    });
    const user = userEvent.setup();
    const confirm = await review(user, await openCharge(user));
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Dívida de P1 cobrada. Nenhuma dívida em aberto.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("tab", { name: /Em aberto/ })).toHaveFocus());
  });

  it("says the debt was charged in part when the row stays", async () => {
    setup();
    serveCharge(() => anAction({ quantity: 6_000_000 }));
    const user = userEvent.setup();
    const dialog = await openCharge(user);
    const quantity = within(dialog).getByRole("textbox", { name: "Quantidade a cobrar" });
    await user.clear(quantity);
    await user.type(quantity, "100");
    const confirm = await review(user, dialog);
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    expect(await screen.findByText("Dívida de P1 cobrada em parte. Ficam 200,00 sc em aberto.")).toBeInTheDocument();
  });

  it("refreshes the permissions on a 403", async () => {
    setup();
    serveCharge(() => apiError(403, "forbidden", "Você não tem permissão para esta ação."));
    const user = userEvent.setup();
    const { queryClient } = renderPage(<GrainDebtsPage />);
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    await user.click(await screen.findByRole("button", { name: "Cobrar: P1, Milho, Milho 2025/26" }));
    const confirm = await review(user, await screen.findByRole("dialog", { name: "Cobrar a dívida de P1" }));
    await user.click(within(confirm).getByRole("button", { name: "Cobrar" }));
    await within(confirm).findByText("Você não tem permissão para esta ação.");
    expect(invalidate).toHaveBeenCalledWith({ queryKey: companyKeys.all });
  });

  it("has no serious accessibility violations in either step", async () => {
    setup();
    const user = userEvent.setup();
    const dialog = await openCharge(user);
    await within(dialog).findByText("Lousa de hoje: R$ 62,00 por saca.");
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    const confirm = await review(user, dialog);
    expect(await seriousAxeViolations(confirm, { modalOpen: true })).toEqual([]);
  });
});
