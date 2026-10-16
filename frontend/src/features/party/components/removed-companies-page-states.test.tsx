import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Company } from "@/lib/account/queries";
import { notify } from "@/lib/notify";
import { aCompany, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { aCanceledRequest, aScheduledPurge } from "@/test/party-factories";
import { renderWithProviders } from "@/test/render";

import { RemovedCompaniesPage } from "./removed-companies-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const antiga = aCompany({
  id: "c2",
  name: "Cerealista Antiga",
  document: "98765432000198",
  deleted_at: "2026-09-02T12:00:00Z",
  purge: aScheduledPurge(),
});
const santaLuzia = aCompany({
  id: "c1",
  name: "Fazenda Santa Luzia",
  kind: "farm",
  document: "52998224725",
  deleted_at: "2026-10-10T12:00:00Z",
});
const velha = aCompany({
  id: "c3",
  name: "Cerealista Velha",
  deleted_at: "2026-08-01T12:00:00Z",
  purge: aScheduledPurge({ status: "exporting", requested_by_name: null }),
});

function companies(count: number, offset = 0): Company[] {
  return Array.from({ length: count }, (_, index) =>
    aCompany({
      id: `c${offset + index}`,
      name: `Companhia ${offset + index + 1}`,
      deleted_at: "2026-10-10T12:00:00Z",
    }),
  );
}

function serveList(rows: Company[]) {
  const state = { rows, queries: [] as URLSearchParams[] };
  server.use(
    http.get("/companies", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      state.queries.push(query);
      return response(200).json({
        data: state.rows,
        meta: { page: Number(query.get("page") ?? 1), per_page: 100, total: state.rows.length },
      });
    }),
  );
  return state;
}

function renderPage(searchParams = "", onUrlUpdate?: OnUrlUpdateFunction) {
  return renderWithProviders(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      <RemovedCompaniesPage />
    </NuqsTestingAdapter>,
  );
}

const rowOf = (name: string) => screen.getByRole("row", { name: new RegExp(name) });

describe("RemovedCompaniesPage, the list", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    setViewportWidth(1280);
  });

  it("shows the pager from 101 companies, with the range, and goes to the next page through the URL", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const queries: URLSearchParams[] = [];
    server.use(
      http.get("/companies", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        queries.push(query);
        const page = Number(query.get("page") ?? 1);
        return response(200).json({
          data: page === 1 ? companies(100) : companies(1, 100),
          meta: { page, per_page: 100, total: 101 },
        });
      }),
    );
    renderPage("", onUrlUpdate);

    expect(await screen.findByText("1–100 de 101")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ir para a página anterior" })).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Ir para a próxima página" }));

    expect(await screen.findByText("101–101 de 101")).toBeInTheDocument();
    expect(onUrlUpdate.mock.calls.at(-1)?.[0].searchParams.get("pagina")).toBe("2");
    expect(queries.at(-1)?.get("page")).toBe("2");
    expect(queries.at(-1)?.get("per_page")).toBe("100");
    expect(screen.getByRole("button", { name: "Ir para a próxima página" })).toBeDisabled();

    await userEvent.click(screen.getByRole("button", { name: "Ir para a página anterior" }));

    await waitFor(() =>
      expect(onUrlUpdate.mock.calls.at(-1)?.[0].searchParams.get("pagina")).toBeNull(),
    );
    expect(await screen.findByText("1–100 de 101")).toBeInTheDocument();
  });

  it("shows no pager with exactly 100 companies", async () => {
    serveList(companies(100));
    renderPage();

    expect(await screen.findByText("100 companhias")).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Paginação" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ir para a próxima página" })).not.toBeInTheDocument();
  });

  it("shows the pager as page of pages on a phone", async () => {
    setViewportWidth(360);
    server.use(
      http.get("/companies", ({ response }) =>
        response(200).json({ data: companies(100), meta: { page: 1, per_page: 100, total: 250 } }),
      ),
    );
    renderPage();

    expect(await screen.findByText("Página 1 de 3")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ir para a próxima página" })).toBeEnabled();
  });

  it("shows the document of a legal entity with an alphanumeric CNPJ in its mask", async () => {
    serveList([aCompany({ id: "c7", name: "Cerealista Nova", document: "12ABC34501DE35", deleted_at: "2026-10-10T12:00:00Z" })]);
    renderPage();

    expect(await screen.findByText("CNPJ 12.ABC.345/01DE-35")).toBeInTheDocument();
  });

  it("offers nothing to do for a file already being prepared", async () => {
    serveList([velha]);
    renderPage();

    const row = await screen.findByRole("row", { name: /Cerealista Velha/ });
    expect(within(row).getByText("Preparando o arquivo")).toBeInTheDocument();
    expect(within(row).queryByRole("link", { name: /Apagar os dados/ })).not.toBeInTheDocument();
    expect(within(row).queryByText("Sem pedido")).not.toBeInTheDocument();
  });

  it("keeps the order of the API, the newest removal first", async () => {
    serveList([santaLuzia, antiga, velha]);
    renderPage();

    await screen.findByText("3 companhias");
    const names = screen
      .getAllByRole("row")
      .slice(1)
      .map((row) => within(row).getAllByText(/^(Fazenda|Cerealista) /)[0].textContent);
    expect(names).toEqual(["Fazenda Santa Luzia", "Cerealista Antiga", "Cerealista Velha"]);
  });

  it("shows the three loading rows on a phone while the list is read", async () => {
    setViewportWidth(360);
    serveList([santaLuzia]);
    renderPage();

    expect(screen.getAllByTestId("loading-row")).toHaveLength(3);
    expect(await screen.findByRole("list", { name: "Lista de companhias removidas" })).toBeInTheDocument();
  });

  it("shows the real title and the count only after the list is read", async () => {
    serveList([santaLuzia, antiga]);
    renderPage();

    expect(screen.getByRole("heading", { level: 1, name: "Companhias removidas" })).toBeInTheDocument();
    expect(screen.queryByText("2 companhias")).not.toBeInTheDocument();
    expect(await screen.findByText("2 companhias")).toBeInTheDocument();
  });
});

describe("RemovedCompaniesPage, canceling a request", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    setViewportWidth(1280);
  });

  async function openCancel(name = "Cerealista Antiga") {
    const trigger = await screen.findByRole("button", { name: `Ações de ${name}` });
    await userEvent.click(trigger);
    await userEvent.click(screen.getByRole("menuitem", { name: "Cancelar o pedido" }));
    const dialog = screen.getByRole("alertdialog", { name: `Cancelar o pedido para apagar ${name}?` });
    return { trigger, dialog };
  }

  it("keeps the dialog open with the connection message, and Voltar returns the focus to the row's menu", async () => {
    serveList([santaLuzia, antiga]);
    server.use(http.post("/companies/{id}/purge/cancel", () => HttpResponse.error()));
    renderPage();

    const { trigger, dialog } = await openCancel();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(trigger).toHaveFocus();
  });

  it("shows the API's message in a toast and keeps the dialog open when the owner is refused", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveList([antiga]);
    server.use(
      http.post("/companies/{id}/purge/cancel", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage();

    const { dialog } = await openCancel();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    await waitFor(() => expect(toast).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    toast.mockRestore();
  });

  it("takes the focus to the page heading after a 404, since the row changed", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    const state = serveList([antiga]);
    server.use(
      http.post("/companies/{id}/purge/cancel", ({ response }) => {
        state.rows = [{ ...antiga, purge: null }];
        return response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );
    renderPage();

    const { dialog } = await openCancel();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    await waitFor(() => expect(info).toHaveBeenCalledWith("Esse pedido já tinha sido cancelado."));
    await waitFor(() => expect(within(rowOf("Cerealista Antiga")).getByText("Sem pedido")).toBeInTheDocument());
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Companhias removidas" })).toHaveFocus(),
    );
    info.mockRestore();
  });

  it("is done by keyboard alone: menu, item, dialog, and back with Escape", async () => {
    serveList([antiga]);
    renderPage();

    const trigger = await screen.findByRole("button", { name: "Ações de Cerealista Antiga" });
    trigger.focus();
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByRole("menuitem", { name: "Ver o pedido" })).toHaveFocus();
    await userEvent.keyboard("{ArrowDown}");
    expect(screen.getByRole("menuitem", { name: "Cancelar o pedido" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");

    const dialog = await screen.findByRole("alertdialog", {
      name: "Cancelar o pedido para apagar Cerealista Antiga?",
    });
    await waitFor(() => expect(dialog.contains(document.activeElement)).toBe(true));
    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(trigger).toHaveFocus();
  });

  it("cancels from the list on a phone and shows the row without a request", async () => {
    setViewportWidth(360);
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const state = serveList([antiga]);
    server.use(
      http.post("/companies/{id}/purge/cancel", ({ params, response }) => {
        state.rows = [{ ...antiga, purge: null }];
        return response(200).json({ data: aCanceledRequest({ company_id: params.id }) });
      }),
    );
    renderPage();

    const list = await screen.findByRole("list", { name: "Lista de companhias removidas" });
    expect(within(list).getByText("Será apagada em 17/10/2026 14:30")).toBeInTheDocument();
    const { dialog } = await openCancel();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Pedido cancelado."));
    const item = await within(list).findByRole("link", { name: "Apagar os dados de Cerealista Antiga" });
    expect(item).toHaveClass("w-full");
    success.mockRestore();
  });
});
