import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { RemovedAccount } from "../api/accounts";
import { aCashBox, anAccount } from "../test/factories";
import { renderPage } from "../test/helpers";
import { RemovedAccountsPage } from "./removed-accounts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const bank: RemovedAccount = {
  ...anAccount({ balance: 0, deleted_at: "2026-12-20T15:00:00Z" }),
  version: 4,
};
const cash: RemovedAccount = {
  ...aCashBox({ balance: -480_000, deleted_at: "2026-11-03T15:00:00Z" }),
  version: 2,
};

function serveRemoved(rows: () => RemovedAccount[]) {
  const queries: URLSearchParams[] = [];
  server.use(
    http.get("/accounts/removed", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams);
      const data = rows();
      return response(200).json({ data, meta: { page: 1, per_page: 100, total: data.length } });
    }),
  );
  return queries;
}

async function openDialog(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Restaurar a conta ${name}` }));
  return screen.findByRole("alertdialog", { name: `Restaurar a conta ${name}?` });
}

describe("RemovedAccountsPage", () => {
  it("lists the removed accounts with the date and the balance", async () => {
    const queries = serveRemoved(() => [bank, cash]);
    renderPage(<RemovedAccountsPage />);

    const table = await screen.findByRole("table", { name: "Lista de contas removidas" });
    expect(queries[0]?.get("per_page")).toBe("100");
    expect(screen.getByText("2 contas")).toBeInTheDocument();
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByText("Sicredi Principal")).toBeInTheDocument();
    expect(within(rows[1]).getByText("748 · Ag. 0101 · 12345-6")).toBeInTheDocument();
    expect(within(rows[1]).getByText("20/12/2026")).toBeInTheDocument();
    expect(within(rows[2]).getByText("não informado")).toBeInTheDocument();
    expect(within(rows[2]).getByText("−R$ 4.800,00")).toHaveClass("text-destructive");
    expect(screen.getAllByRole("link", { name: "Contas e caixa" })[0]).toHaveAttribute("href", "/financeiro/contas");
  });

  it("restores an account with the version of its row and returns the focus to the heading", async () => {
    let restored = false;
    const sent: unknown[] = [];
    serveRemoved(() => (restored ? [] : [bank]));
    server.use(
      http.post("/accounts/{id}/restore", async ({ params, request, response }) => {
        sent.push([params.id, await request.json()]);
        restored = true;
        return response(200).json({ data: anAccount({ balance: 0 }) });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<RemovedAccountsPage />);

    const dialog = await openDialog("Sicredi Principal");
    expect(
      within(dialog).getByText(
        "Ela volta para a lista de contas, com os lançamentos que já tinha, e pode ser usada de novo.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Restaurar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Conta restaurada."));
    expect(sent).toEqual([[bank.id, { version: 4 }]]);
    expect(await screen.findByRole("heading", { name: "Nenhuma conta removida" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar às contas" })).toHaveAttribute("href", "/financeiro/contas");
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });

  it("says that a balance other than zero counts again", async () => {
    serveRemoved(() => [cash]);
    renderPage(<RemovedAccountsPage />);
    const dialog = await openDialog("Caixa da balança");
    expect(within(dialog).getByText(/O saldo dela, .*4\.800,00, volta a contar no saldo total\./)).toBeInTheDocument();
  });

  it("explains a name already in use inside the dialog", async () => {
    serveRemoved(() => [bank]);
    server.use(
      http.post("/accounts/{id}/restore", ({ response }) =>
        response(409).json(
          errorBody("account_name_in_use", "Já existe uma conta com este nome nesta companhia."),
        ),
      ),
    );
    renderPage(<RemovedAccountsPage />);
    const dialog = await openDialog("Sicredi Principal");
    await userEvent.click(within(dialog).getByRole("button", { name: "Restaurar" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Já existe uma conta com este nome nesta companhia.");
    expect(alert).toHaveTextContent("Mude o nome da outra conta e tente de novo.");
  });

  it("reads the list again after a conflict and sends the new version", async () => {
    let version = 4;
    const sent: unknown[] = [];
    const queries = serveRemoved(() => [{ ...bank, version }]);
    server.use(
      http.post("/accounts/{id}/restore", async ({ request, response }) => {
        sent.push(await request.json());
        if (sent.length > 1) return response(200).json({ data: anAccount() });
        version = 6;
        return response(409).json(errorBody("conflict", "O registro mudou. Tente de novo."));
      }),
    );
    const failure = vi.spyOn(notify, "error");
    renderPage(<RemovedAccountsPage />);
    const dialog = await openDialog("Sicredi Principal");
    await userEvent.click(within(dialog).getByRole("button", { name: "Restaurar" }));
    await waitFor(() => expect(failure).toHaveBeenCalledWith("O registro mudou. Tente de novo."));
    await waitFor(() => expect(queries).toHaveLength(2));
    await userEvent.click(within(dialog).getByRole("button", { name: "Restaurar" }));
    await waitFor(() => expect(sent).toEqual([{ version: 4 }, { version: 6 }]));
  });

  it("closes the page to a member without account:delete", () => {
    renderPage(<RemovedAccountsPage />, { membership: restrictedTo("account:read", "account:update") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("lists each account as a row on a phone", async () => {
    setViewportWidth(360);
    serveRemoved(() => [bank]);
    renderPage(<RemovedAccountsPage />);
    const list = await screen.findByRole("list", { name: "Lista de contas removidas" });
    const item = within(list).getByRole("listitem");
    expect(within(item).getByText("Banco 748 · Ag. 0101 · 12345-6")).toBeInTheDocument();
    expect(within(item).getByText("Removida em 20/12/2026")).toBeInTheDocument();
    expect(within(item).getByRole("button", { name: "Restaurar a conta Sicredi Principal" })).toBeInTheDocument();
  });
});
