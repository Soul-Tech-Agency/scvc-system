import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { restrictedTo } from "@/test/render";

import { renderPage } from "@/features/finance/test/helpers";

import { CASH_ID, MONTH, aCashAccount, aMonthAccount, aMonthDetail } from "../test/factories";
import { apiError, failWith, serveMonth } from "../test/serve";
import { MonthPage } from "./month-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

afterEach(() => {
  vi.restoreAllMocks();
});

const BANK_B = "0b8f2c1e-4d3a-4e5f-9a6b-7c8d9e0f1a2b";

const REOPENED = () => aMonthDetail({ state: "reopened", accounts: [aMonthAccount({ state: "closed" })] });
const CLOSED = () =>
  aMonthDetail({ state: "closed", closed_at: "2026-08-04T12:00:00Z", accounts: [aMonthAccount({ state: "closed" })] });

async function openCloseDialog(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "Fechar mês" }));
  return screen.findByRole("alertdialog", { name: "Fechar o mês de julho de 2026?" });
}

describe("month close and reopen, QA (#129 deploy 2)", () => {
  it("draws neither Fechar mês nor Reabrir mês for a member who is not the owner", async () => {
    serveMonth(REOPENED);
    const first = renderPage(<MonthPage month={MONTH} />, {
      membership: restrictedTo("account:read", "bank_statement:create", "bank_statement:reconcile"),
    });
    expect(await screen.findByText("Sicredi Principal")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Fechar mês" })).not.toBeInTheDocument();
    first.unmount();

    serveMonth(CLOSED);
    renderPage(<MonthPage month={MONTH} />, { membership: restrictedTo("account:read") });
    expect(await screen.findByText("Sicredi Principal")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Reabrir mês" })).not.toBeInTheDocument();
  });

  it("lists every open account of the refusal as a link, and ignores entries without an id", async () => {
    serveMonth(REOPENED);
    failWith(
      "post",
      "/period-closes/months/{month}/close",
      422,
      apiError("month_accounts_open", "Ainda há contas abertas neste mês.", {
        open_accounts: [{ id: CASH_ID, name: "Caixa da balança" }, { name: "Sem id" }, { id: BANK_B, name: "Banco B" }, "x", { id: "nao-uuid", name: "Fora do formato" }, { id: BANK_B + "0", name: " " }],
      }),
    );
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    const dialog = await openCloseDialog(user);

    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));

    expect(await within(dialog).findByText("Ainda há contas abertas neste mês.")).toBeInTheDocument();
    expect(within(dialog).getAllByRole("link").map((link) => link.textContent)).toEqual(["Caixa da balança", "Banco B"]);
    expect(within(dialog).getByRole("link", { name: "Banco B" })).toHaveAttribute("href", `/financeiro/fechamento/${MONTH}/${BANK_B}`);
    expect(within(dialog).queryByText("Sem id")).not.toBeInTheDocument();
    expect(within(dialog).queryByText("Fora do formato")).not.toBeInTheDocument();
    expect(dialog).toHaveTextContent(/Falta fechar: Caixa da balança, Banco B\./);
  });

  it("shows the API message of period_not_ended without account links", async () => {
    serveMonth(REOPENED);
    failWith("post", "/period-closes/months/{month}/close", 422, apiError("period_not_ended", "O mês 07/2026 ainda não terminou."));
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    const dialog = await openCloseDialog(user);

    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));

    expect(await within(dialog).findByText("O mês 07/2026 ainda não terminou.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("link")).not.toBeInTheDocument();
    expect(dialog).not.toHaveTextContent("Falta fechar");
  });

  it("shows the API message of a 422 invalid (no account registered) and keeps the dialog open", async () => {
    serveMonth(REOPENED);
    failWith("post", "/period-closes/months/{month}/close", 422, apiError("invalid", "Cadastre uma conta antes de fechar um mês."));
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    const dialog = await openCloseDialog(user);

    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));

    expect(await within(dialog).findByText("Cadastre uma conta antes de fechar um mês.")).toBeInTheDocument();
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    expect(within(dialog).queryByRole("link")).not.toBeInTheDocument();
  });

  it("clears the open-accounts line when the dialog is opened again", async () => {
    serveMonth(REOPENED);
    failWith(
      "post",
      "/period-closes/months/{month}/close",
      422,
      apiError("month_accounts_open", "Ainda há contas abertas neste mês.", { open_accounts: [{ id: CASH_ID, name: "Caixa da balança" }] }),
    );
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    const dialog = await openCloseDialog(user);
    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));
    await within(dialog).findByRole("link", { name: "Caixa da balança" });

    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    const again = await openCloseDialog(user);

    expect(within(again).queryByRole("link", { name: "Caixa da balança" })).not.toBeInTheDocument();
  });

  it("keeps the close dialog accessible with the refusal open, and returns focus to Fechar mês on cancel", async () => {
    serveMonth(REOPENED);
    failWith(
      "post",
      "/period-closes/months/{month}/close",
      422,
      apiError("month_accounts_open", "Ainda há contas abertas neste mês.", { open_accounts: [{ id: CASH_ID, name: "Caixa da balança" }] }),
    );
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    const dialog = await openCloseDialog(user);
    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));
    await within(dialog).findByRole("link", { name: "Caixa da balança" });

    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Fechar mês" })).toHaveFocus());
  });

  it("asks for the reason before reopening the month, with no request sent", async () => {
    serveMonth(CLOSED);
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Reabrir mês" }));
    const dialog = await screen.findByRole("dialog");

    await user.click(within(dialog).getByRole("button", { name: "Reabrir mês" }));

    expect(await within(dialog).findByRole("alert")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Motivo")).toBeInvalid();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("keeps the typed reason when the reopen fails with a server error", async () => {
    serveMonth(CLOSED);
    failWith("post", "/period-closes/months/{month}/reopen", 503, apiError("service_unavailable", "Serviço indisponível."));
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Reabrir mês" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByLabelText("Motivo"), "Nota atrasada de julho.");

    await user.click(within(dialog).getByRole("button", { name: "Reabrir mês" }));

    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Reabrir mês" })).toBeEnabled());
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Motivo")).toHaveValue("Nota atrasada de julho.");
  });

  it("tells a repeated month reopen by 409 period_not_closed and reads the month again", async () => {
    const reads = serveMonth(CLOSED);
    failWith("post", "/period-closes/months/{month}/reopen", 409, apiError("period_not_closed", "Esse mês já estava reaberto."));
    const info = vi.spyOn(notify, "info");
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Reabrir mês" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByLabelText("Motivo"), "Nota atrasada de julho.");
    const before = reads.requests;

    await user.click(within(dialog).getByRole("button", { name: "Reabrir mês" }));

    await waitFor(() => expect(info).toHaveBeenCalledWith("Esse mês já tinha sido reaberto."));
    await waitFor(() => expect(reads.requests).toBeGreaterThan(before));
  });

  it("keeps the close dialog open with the conflict text on a 409 and reads the month again", async () => {
    const reads = serveMonth(REOPENED);
    failWith("post", "/period-closes/months/{month}/close", 409, apiError("conflict", "O mês mudou. Tente de novo."));
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    const dialog = await openCloseDialog(user);
    const before = reads.requests;

    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));

    expect(await within(dialog).findByText("Outra pessoa mexeu neste fechamento ao mesmo tempo. Tente de novo.")).toBeInTheDocument();
    await waitFor(() => expect(reads.requests).toBeGreaterThan(before));
  });

  it("shows no account labelled as removed", async () => {
    serveMonth(() => aMonthDetail({ accounts: [aCashAccount({ account: { id: CASH_ID, name: "Caixa antigo", kind: "cash", removed: true } })] }));
    renderPage(<MonthPage month={MONTH} />);

    expect(await screen.findByText("Caixa antigo")).toBeInTheDocument();
    expect(screen.queryByText(/removida/i)).not.toBeInTheDocument();
  });
});
