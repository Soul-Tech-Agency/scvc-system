import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { servePurgeApi } from "@/test/msw/party-purge";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { OWNER_MEMBERSHIP, aRemovedCompany, aScheduledPurge } from "@/test/party-factories";
import { renderInCompany, renderWithProviders } from "@/test/render";

import { ActiveCompanyPurgePage, RemovedCompanyPurgePage } from "./company-purge-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const ACTIVE = aCompany({ id: "c1", purge: aScheduledPurge() });
const NOT_CANCELABLE = "A exportação da companhia já começou e o pedido não pode mais ser cancelado.";

function renderActive() {
  return renderInCompany(
    <NuqsTestingAdapter hasMemory>
      <ActiveCompanyPurgePage />
    </NuqsTestingAdapter>,
    { company: ACTIVE, membership: OWNER_MEMBERSHIP },
  );
}

function renderRemoved() {
  return renderWithProviders(
    <NuqsTestingAdapter hasMemory>
      <RemovedCompanyPurgePage id="c9" />
    </NuqsTestingAdapter>,
  );
}

async function openActiveDialog() {
  const opener = await screen.findByRole("button", { name: "Cancelar o pedido" });
  await userEvent.click(opener);
  const dialog = screen.getByRole("alertdialog", { name: "Cancelar o pedido para apagar a companhia?" });
  return { opener, dialog };
}

async function openRemovedDialog() {
  const opener = await screen.findByRole("button", { name: "Cancelar o pedido" });
  await userEvent.click(opener);
  const dialog = screen.getByRole("alertdialog", { name: "Cancelar o pedido para apagar Fazenda Antiga?" });
  return { opener, dialog };
}

const confirm = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

describe("the scheduled view of the active company, canceling", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());

  it("cancels in the company shown, also after another one became the active one", async () => {
    const companies: (string | null)[] = [];
    servePurgeApi({ company: ACTIVE });
    server.use(
      http.post("/company/purge/cancel", ({ request, response }) => {
        companies.push(request.headers.get("X-Company-Id"));
        return response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );
    renderActive();

    const { dialog } = await openActiveDialog();
    setActiveCompanyId("another-company");
    await confirm(dialog);

    await waitFor(() => expect(companies).toEqual([ACTIVE.id]));
  });

  it("says the request was already canceled on a 404, reads the company again, and returns to the explanation", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    const state = servePurgeApi({ company: ACTIVE });
    server.use(
      http.post("/company/purge/cancel", ({ response }) => {
        state.company = { ...state.company, purge: null };
        return response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );
    renderActive();

    const { dialog } = await openActiveDialog();
    await confirm(dialog);

    await waitFor(() => expect(info).toHaveBeenCalledWith("Esse pedido já tinha sido cancelado."));
    expect(await screen.findByRole("button", { name: "Receber código" })).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    info.mockRestore();
  });

  it("keeps the dialog open with the connection message and lets the person go back to the button", async () => {
    servePurgeApi({ company: ACTIVE });
    server.use(http.post("/company/purge/cancel", () => HttpResponse.error()));
    renderActive();

    const { opener, dialog } = await openActiveDialog();
    await confirm(dialog);

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    expect(screen.getByRole("heading", { level: 2, name: "Pedido registrado", hidden: true })).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(opener).toHaveFocus();
  });

  it("shows the API's message in a toast and keeps the dialog open when the owner is refused", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePurgeApi({ company: ACTIVE });
    server.use(
      http.post("/company/purge/cancel", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderActive();

    const { dialog } = await openActiveDialog();
    await confirm(dialog);

    await waitFor(() => expect(toast).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    toast.mockRestore();
  });

  it("shows the API's message in a toast and keeps the dialog open when the server fails", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePurgeApi({ company: ACTIVE });
    server.use(
      http.post("/company/purge/cancel", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderActive();

    const { dialog } = await openActiveDialog();
    await confirm(dialog);

    await waitFor(() => expect(toast).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Pedido registrado", hidden: true })).toBeInTheDocument();
    toast.mockRestore();
  });

  it("disables both buttons and says it is canceling while the request runs", async () => {
    servePurgeApi({ company: ACTIVE });
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/company/purge/cancel", async ({ response }) => {
        await gate;
        return response(200).json({
          data: {
            id: "p1",
            company_id: "c1",
            requested_by: "u1",
            channel: "whatsapp",
            status: "canceled",
            purge_at: "2026-10-17T17:30:00Z",
            canceled_by: "u1",
            created_at: "2026-10-16T17:30:00Z",
          },
        });
      }),
    );
    renderActive();

    const { dialog } = await openActiveDialog();
    await confirm(dialog);

    expect(await within(dialog).findByRole("button", { name: "Cancelando…" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toBeDisabled();
    release();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("closes with Escape and returns the focus to the button that opened it", async () => {
    servePurgeApi({ company: ACTIVE });
    renderActive();

    const { opener } = await openActiveDialog();
    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(opener).toHaveFocus();
  });
});

describe("the scheduled view of a removed company, canceling", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());

  const SCHEDULED = aRemovedCompany({ purge: aScheduledPurge() });

  it("cancels, tells it in a toast, and returns to the explanation with the focus on the page heading", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const state = servePurgeApi({ removed: [SCHEDULED] });
    renderRemoved();

    const { dialog } = await openRemovedDialog();
    expect(dialog).toHaveTextContent(
      "Nada será apagado e a companhia continua removida, com os dados guardados. Os donos são avisados.",
    );
    await confirm(dialog);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Pedido cancelado."));
    expect(await screen.findByRole("button", { name: "Receber código" })).toBeInTheDocument();
    expect(state.cancels).toEqual([{ kind: "removed", id: "c9" }]);
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Apagar os dados de Fazenda Antiga" })).toHaveFocus(),
    );
    success.mockRestore();
  });

  it("keeps the dialog open with the API's message when the export began, and the page then says the file is being prepared", async () => {
    const state = servePurgeApi({ removed: [SCHEDULED] });
    server.use(
      http.post("/companies/{id}/purge/cancel", ({ response }) => {
        state.removed = [aRemovedCompany({ purge: aScheduledPurge({ status: "exporting" }) })];
        return response(422).json(errorBody("purge_not_cancelable", NOT_CANCELABLE));
      }),
    );
    renderRemoved();

    const { dialog } = await openRemovedDialog();
    await confirm(dialog);

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(NOT_CANCELABLE);
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Preparando o arquivo")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Dados exportados" })).toHaveAttribute(
      "href",
      "/companhias/exportacoes",
    );
    expect(screen.queryByRole("button", { name: "Cancelar o pedido" })).not.toBeInTheDocument();
  });

  it("says the request was already canceled on a 404, closes, and reads the list again", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    const state = servePurgeApi({ removed: [SCHEDULED] });
    server.use(
      http.post("/companies/{id}/purge/cancel", ({ response }) => {
        state.removed = [aRemovedCompany()];
        return response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );
    renderRemoved();

    const { dialog } = await openRemovedDialog();
    await confirm(dialog);

    await waitFor(() => expect(info).toHaveBeenCalledWith("Esse pedido já tinha sido cancelado."));
    expect(await screen.findByRole("button", { name: "Receber código" })).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    info.mockRestore();
  });

  it("keeps the connection message inside the dialog", async () => {
    servePurgeApi({ removed: [SCHEDULED] });
    server.use(http.post("/companies/{id}/purge/cancel", () => HttpResponse.error()));
    renderRemoved();

    const { dialog } = await openRemovedDialog();
    await confirm(dialog);

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
  });

  it("shows the API's message in a toast when the user is not an owner of the company anymore", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePurgeApi({ removed: [SCHEDULED] });
    server.use(
      http.post("/companies/{id}/purge/cancel", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderRemoved();

    const { dialog } = await openRemovedDialog();
    await confirm(dialog);

    await waitFor(() => expect(toast).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    toast.mockRestore();
  });
});
