import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Contract } from "../api/contracts";
import { aContract, aSaleContract } from "../test/factories";
import { lastQuery, renderPage, serveContracts } from "../test/helpers";
import { ContractsPage } from "./contracts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const REMOVED = { searchParams: "?situacao=removidos" };
const LIST = "Lista de contratos de compra e venda";
const NUMBER_TAKEN =
  "Já existe um contrato de venda com o número 902/2026. Mude o número dele antes de trazer este de volta.";
const twice = aSaleContract({
  id: "r1",
  number: "902/2026",
  deleted_at: "2027-01-10T15:00:00Z",
  removed_by_name: "Maria",
  removal_reason: "Digitado duas vezes.",
  version: 3,
});
const old = aContract({
  id: "r2",
  partner_name: "Produtor antigo",
  deleted_at: "2026-02-03T15:00:00Z",
  removed_by_name: null,
  removal_reason: null,
  version: 1,
});

const PARTNER_GONE =
  "O cadastro de um parceiro deste contrato foi removido, por isso o contrato não pode voltar. Cadastre o parceiro de novo, se precisar, e digite o contrato outra vez.";

const plain = (element: Element | null) => (element?.textContent ?? "").replace(/\s/g, " ");

beforeEach(() => resetNavigation());

async function openRestore() {
  await userEvent.click(await screen.findByRole("button", { name: "Ações do contrato 902/2026" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Trazer de volta" }));
  return screen.findByRole("alertdialog", { name: "Trazer de volta o contrato de venda 902/2026 com Empresa B?" });
}

describe("Contracts list, the removed ones", () => {
  it("says who removed each one, when and why, without totals, prices or margins", async () => {
    const lists = serveContracts(() => [twice, old]);
    renderPage(<ContractsPage />, REMOVED);
    const table = await screen.findByRole("table", { name: LIST });
    expect(lastQuery(lists).get("status")).toBe("removed");
    expect(within(table).getAllByRole("columnheader").map(plain)).toEqual([
      "Contrato",
      "Removido em",
      "Removido por",
      "Motivo",
      "Ações",
    ]);
    const [, first, second] = within(table).getAllByRole("row");
    expect(within(first).getAllByRole("cell").slice(1, 4).map(plain)).toEqual([
      "10/01/2027",
      "Maria",
      "Digitado duas vezes.",
    ]);
    expect(within(second).getAllByRole("cell").slice(1, 4).map(plain)).toEqual([
      "03/02/2026",
      "Usuário removido",
      "Sem motivo registrado",
    ]);
    expect(within(first).getByRole("link", { name: /902\/2026/ })).toHaveAttribute("href", "/comercial/contratos/r1");
    expect(within(first).queryByText("Aberto")).not.toBeInTheDocument();
    expect(within(first).queryByText("Sem via assinada")).not.toBeInTheDocument();
    expect(screen.queryByText(/^Margem bruta/)).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Totais dos contratos" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("says the same on a phone", async () => {
    setViewportWidth(320);
    serveContracts(() => [twice, old]);
    renderPage(<ContractsPage />, REMOVED);
    const [first, second] = within(await screen.findByRole("list", { name: LIST })).getAllByRole("listitem");
    expect(plain(first)).toContain("Removido por Maria em 10/01/2027");
    expect(plain(first)).toContain("Motivo: Digitado duas vezes.");
    expect(plain(second)).toContain("Removido em 03/02/2026");
    expect(plain(second)).toContain("Sem motivo registrado");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("says when nothing was removed, and goes back to the open ones", async () => {
    const lists = serveContracts(() => []);
    renderPage(<ContractsPage />, REMOVED);
    expect(await screen.findByRole("heading", { name: "Nenhum contrato removido" })).toBeInTheDocument();
    expect(
      screen.getByText("Os contratos que você remover aparecem aqui, caso precise deles de novo."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Voltar aos contratos" }));
    await waitFor(() => expect(lists.queries.map((query) => query.get("status"))).toContain("open"));
  });

  it("blames the other filters when they are what finds nothing", async () => {
    serveContracts(() => []);
    renderPage(<ContractsPage />, { searchParams: "?situacao=removidos&tipo=sale" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
  });

  it("never shows the contracts of one view under the columns of the other", async () => {
    let answer = () => {};
    const held = new Promise<void>((resolve) => {
      answer = resolve;
    });
    server.use(
      http.get("/contracts", async ({ request, response }) => {
        const removedOnes = new URL(request.url).searchParams.get("status") === "removed";
        if (removedOnes) await held;
        const data: Contract[] = removedOnes ? [twice] : [aContract({ partner_name: "Produtor aberto" })];
        return response(200).json({ data, meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    renderPage(<ContractsPage />, { searchParams: "?situacao=todos" });
    await screen.findByRole("link", { name: "Produtor aberto" });

    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "Removidos" }));

    await waitFor(() => expect(screen.queryByRole("link", { name: "Produtor aberto" })).not.toBeInTheDocument());
    expect(screen.queryByRole("heading", { name: "Nenhum contrato removido" })).not.toBeInTheDocument();
    answer();
    expect(await screen.findByRole("columnheader", { name: "Removido por" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /902\/2026/ })).toBeInTheDocument();
  });

  it.each([
    ["who may remove", restrictedTo("contract:read", "contract:delete"), ["Ver contrato", "Trazer de volta"]],
    ["who only reads", restrictedTo("contract:read"), ["Ver contrato"]],
  ])("offers %s only what they can do", async (_, membership, items) => {
    serveContracts(() => [twice]);
    renderPage(<ContractsPage />, { ...REMOVED, membership });
    await userEvent.click(await screen.findByRole("button", { name: "Ações do contrato 902/2026" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(items);
  });
});

describe("Bringing a contract back from the list", () => {
  it("sends the version it read, takes the contract off the list, and focuses the heading", async () => {
    const success = vi.spyOn(notify, "success");
    const sent: unknown[] = [];
    let rows = [twice];
    serveContracts(() => rows);
    server.use(
      http.post("/contracts/{id}/restore", async ({ params, request, response }) => {
        sent.push([params.id, await request.json()]);
        rows = [];
        return response(200).json({ data: { ...twice, deleted_at: null, version: 4 } });
      }),
    );
    renderPage(<ContractsPage />, REMOVED);
    const dialog = await openRestore();
    expect(dialog).toHaveAccessibleDescription(
      "Ele volta como estava, sem as ligações com outros contratos, sem a troca e sem o corretor. Cadastre de novo o que precisar. As vias assinadas voltam junto.",
    );
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Trazer de volta" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Contrato de volta."));
    expect(sent).toEqual([["r1", { version: 3 }]]);
    expect(await screen.findByRole("heading", { name: "Nenhum contrato removido" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Contratos" })).toHaveFocus());
  });

  it("says at once that it can't come back when the partner is gone", async () => {
    serveContracts(() => [{ ...twice, partner_name: null }]);
    renderPage(<ContractsPage />, REMOVED);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do contrato 902/2026" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Trazer de volta" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveAccessibleDescription(PARTNER_GONE);
    expect(within(dialog).getAllByRole("button").map((button) => button.textContent)).toEqual(["Fechar"]);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("says inside the window when the server refuses because another buyer is gone", async () => {
    const failure = vi.spyOn(notify, "error");
    serveContracts(() => [twice]);
    server.use(
      http.post("/contracts/{id}/restore", ({ response }) =>
        response(422).json(errorBody("contract_partner_removed", PARTNER_GONE)),
      ),
    );
    renderPage(<ContractsPage />, REMOVED);
    const dialog = await openRestore();
    await userEvent.click(within(dialog).getByRole("button", { name: "Trazer de volta" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(PARTNER_GONE);
    expect(within(dialog).getAllByRole("button").map((button) => button.textContent)).toEqual(["Fechar"]);
    expect(failure).not.toHaveBeenCalled();
  });

  it("stays open and leads to the contract that took the number", async () => {
    serveContracts(() => [twice]);
    server.use(
      http.post("/contracts/{id}/restore", ({ response }) =>
        response(409).json(errorBody("contract_number_in_use", NUMBER_TAKEN)),
      ),
    );
    renderPage(<ContractsPage />, REMOVED);
    const dialog = await openRestore();
    await userEvent.click(within(dialog).getByRole("button", { name: "Trazer de volta" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(NUMBER_TAKEN);
    const other = within(dialog).getByRole("link", { name: "Ver o outro contrato" });
    expect(other).toHaveAttribute("href", "/comercial/contratos?numero=902%2F2026&situacao=todos");
    await userEvent.click(other);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("closes, says why and reads the list again when the contract changed meanwhile", async () => {
    const failure = vi.spyOn(notify, "error");
    let rows = [twice];
    serveContracts(() => rows);
    server.use(
      http.post("/contracts/{id}/restore", ({ response }) => {
        rows = [];
        return response(409).json(errorBody("conflict", "O contrato mudou. Confira e tente de novo."));
      }),
    );
    renderPage(<ContractsPage />, REMOVED);
    const dialog = await openRestore();
    await userEvent.click(within(dialog).getByRole("button", { name: "Trazer de volta" }));
    await waitFor(() => expect(failure).toHaveBeenCalledWith("O contrato mudou. Confira e tente de novo."));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(await screen.findByRole("heading", { name: "Nenhum contrato removido" })).toBeInTheDocument();
  });
});
