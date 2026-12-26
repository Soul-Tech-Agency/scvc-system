import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactNode } from "react";
import { Toaster } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { AccountShell } from "@/components/shared/account-shell";
import { getActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { servePurgeApi } from "@/test/msw/party-purge";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import {
  SCHEDULED_AT_TEXT,
  aCanceledRequest,
  aRemovedCompany,
  aScheduledPurge,
} from "@/test/party-factories";
import { renderWithProviders } from "@/test/render";

import { useRemoveCompany } from "../api/companies";
import { useRequestCompanyPurge } from "../api/company-purge";
import { ActiveCompanyPurgePage } from "./company-purge-page";
import { RemovedCompaniesPage } from "./removed-companies-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 8_000 });

const SENTENCE = `Esta companhia será apagada em ${SCHEDULED_AT_TEXT}.`;
const SCHEDULED_COMPANY = aCompany({ id: "c1", purge: aScheduledPurge() });

function visit(path: string, page: ReactNode, searchParams = "") {
  setLocation(path, searchParams);
  return renderWithProviders(
    <>
      <NuqsTestingAdapter searchParams={searchParams} hasMemory>
        <AccountShell>{page}</AccountShell>
      </NuqsTestingAdapter>
      <Toaster />
    </>,
  );
}

const codeInput = () => screen.findByRole("textbox", { name: "Código de 6 dígitos" });

describe("the purge page inside the shell", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    setActiveCompanyId("c1");
  });

  it("lets an owner cancel from the banner and returns the page to the explanation, from the same read", async () => {
    servePurgeApi({ company: SCHEDULED_COMPANY });
    visit("/companhia/apagar", <ActiveCompanyPurgePage />);

    expect(await screen.findByRole("heading", { level: 2, name: "Pedido registrado" })).toBeInTheDocument();
    const banner = screen.getByText(SENTENCE);
    expect(banner.closest("[role='status']")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Cancelar o pedido para apagar a companhia" }));
    const dialog = screen.getByRole("alertdialog", { name: "Cancelar o pedido para apagar a companhia?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    expect(await screen.findByText("Pedido cancelado.")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Receber código" })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(SENTENCE)).not.toBeInTheDocument());
  });

  it("lets an owner cancel from the page and takes the banner away", async () => {
    servePurgeApi({ company: SCHEDULED_COMPANY });
    visit("/companhia/apagar", <ActiveCompanyPurgePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Cancelar o pedido" }));
    const dialog = screen.getByRole("alertdialog", { name: "Cancelar o pedido para apagar a companhia?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    expect(await screen.findByRole("button", { name: "Receber código" })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(SENTENCE)).not.toBeInTheDocument());
    expect(screen.queryByText("O pedido para apagar a companhia foi cancelado.")).not.toBeInTheDocument();
  });

  it("shows a member who is not an owner the banner without a button, and no permission on the page", async () => {
    const member = aCompany({
      id: "c1",
      purge: aScheduledPurge(),
      membership: { member_id: "m2", role: "restricted", permissions: ["company:update"], effective_permissions: ["company:update"] },
    });
    servePurgeApi({ company: member });
    visit("/companhia/apagar", <ActiveCompanyPurgePage />);

    expect(await screen.findByText(SENTENCE)).toBeInTheDocument();
    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Cancelar o pedido/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Receber código" })).not.toBeInTheDocument();
  });

  it("shows the banner as soon as the page reads the scheduled request after the code", async () => {
    servePurgeApi();
    visit("/companhia/apagar", <ActiveCompanyPurgePage />, "?pedido=p1&canal=whatsapp");

    await userEvent.type(await codeInput(), "012345");

    expect(await screen.findByText("Código confirmado. Estamos registrando o pedido.")).toBeInTheDocument();
    expect(screen.queryByText(SENTENCE)).not.toBeInTheDocument();
    expect(await screen.findByRole("heading", { level: 2, name: "Pedido registrado" })).toBeInTheDocument();
    expect(screen.getByText(SENTENCE)).toBeInTheDocument();
    expect(screen.getAllByText(`A companhia será apagada em ${SCHEDULED_AT_TEXT}.`)).toHaveLength(1);
  });

  it("returns to the picker, clearing the active company, when asking finds the company already gone", async () => {
    servePurgeApi();
    server.use(
      http.post("/company/purge", ({ response }) => {
        server.use(
          http.get("/company", ({ response: gone }) =>
            gone(404).json(errorBody("not_found", "Registro não encontrado.")),
          ),
        );
        return response(422).json(
          errorBody("purge_already_scheduled", "Já existe um pedido para apagar esta companhia."),
        );
      }),
    );
    visit("/companhia/apagar", <ActiveCompanyPurgePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Receber código" }));

    await waitFor(() => expect(getActiveCompanyId()).toBeNull());
    await waitFor(() =>
      expect(router.replace).toHaveBeenCalledWith(expect.stringMatching(/^\/companhias(\?|$)/)),
    );
    expect(screen.queryByRole("alertdialog", { name: "A companhia saiu do ar" })).not.toBeInTheDocument();
  });
});

describe("the shell's entries for the pages about companies that are not in use", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    setActiveCompanyId("c1");
  });

  function Remover() {
    const remove = useRemoveCompany("c1");
    return (
      <button type="button" onClick={() => remove.mutate()}>
        Remover agora
      </button>
    );
  }

  function Asker() {
    const request = useRequestCompanyPurge({ kind: "active", companyId: "c1" });
    return (
      <button type="button" onClick={() => request.mutate("whatsapp")}>
        Pedir agora
      </button>
    );
  }

  async function openSwitcher() {
    await userEvent.click(await screen.findByRole("button", { name: /Cerealista Boa Safra/ }));
    await screen.findByRole("button", { name: "Criar companhia" });
  }

  it("offers Companhias removidas in the switcher after the person removes a company", async () => {
    const state = servePurgeApi();
    server.use(
      http.delete("/company", ({ response }) => {
        state.removed = [aRemovedCompany()];
        return response(200).json({ data: aRemovedCompany({ id: "c1" }) });
      }),
    );
    visit("/companhia", <Remover />);

    await openSwitcher();
    expect(screen.queryByRole("button", { name: "Companhias removidas" })).not.toBeInTheDocument();
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Remover agora" }));
    await waitFor(() => expect(state.reads.removed).toBeGreaterThanOrEqual(2));

    await openSwitcher();
    expect(await screen.findByRole("button", { name: "Companhias removidas" })).toBeInTheDocument();
  });

  it("asks again for the removed companies after the person asks for a purge", async () => {
    const state = servePurgeApi();
    visit("/companhia", <Asker />);
    await screen.findByRole("button", { name: "Pedir agora" });
    await waitFor(() => expect(state.reads.removed).toBe(1));

    await userEvent.click(screen.getByRole("button", { name: "Pedir agora" }));

    await waitFor(() => expect(state.reads.removed).toBe(2));
  });

  it("offers Dados exportados in the user menu after a request is canceled", async () => {
    const state = servePurgeApi({ removed: [aRemovedCompany({ purge: aScheduledPurge() })] });
    let building = false;
    server.use(
      http.get("/company-exports", ({ response }) =>
        response(200).json({
          data: building ? [{ id: "e1", company_name: "Fazenda Antiga", status: "building" as const }] : [],
          meta: { page: 1, per_page: 100, total: building ? 1 : 0 },
        }),
      ),
      http.post("/companies/{id}/purge/cancel", ({ params, response }) => {
        building = true;
        state.removed = [aRemovedCompany()];
        return response(200).json({ data: aCanceledRequest({ company_id: params.id }) });
      }),
    );
    visit("/companhias/removidas", <RemovedCompaniesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Fazenda Antiga" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Cancelar o pedido" }));
    const dialog = screen.getByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));
    await screen.findByText("Pedido cancelado.");

    await waitFor(async () => {
      await userEvent.click(screen.getByRole("button", { name: "Lauro" }));
      expect(await screen.findByRole("menuitem", { name: "Dados exportados" })).toHaveAttribute(
        "href",
        "/companhias/exportacoes",
      );
    });
  });

  it("hides both entries, with no error on the screen, when the reads that decide them fail", async () => {
    servePurgeApi();
    server.use(
      http.get("/companies", ({ request, response }) =>
        new URL(request.url).searchParams.get("removed") === "true"
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: [aCompany({ id: "c1" })], meta: { page: 1, per_page: 100, total: 1 } }),
      ),
      http.get("/company-exports", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    visit("/companhia", <h1>Página</h1>);

    await openSwitcher();
    expect(screen.queryByRole("button", { name: "Companhias removidas" })).not.toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(screen.getByRole("button", { name: "Lauro" }));
    expect(await screen.findByRole("menuitem", { name: "Meu perfil" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Dados exportados" })).not.toBeInTheDocument();
    expect(screen.queryByText("Erro interno. Tente novamente.")).not.toBeInTheDocument();
  });

  it("keeps the page in the Bare layout with the way back to the active company", async () => {
    servePurgeApi({ removed: [aRemovedCompany()] });
    visit("/companhias/removidas/c9/apagar", <RemovedCompaniesPage />);

    expect(await screen.findByRole("link", { name: "Voltar para Cerealista Boa Safra" })).toHaveAttribute(
      "href",
      "/",
    );
    expect(screen.queryByRole("navigation", { name: "Menu principal" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Cerealista Boa Safra/ })).not.toBeInTheDocument();
  });
});
