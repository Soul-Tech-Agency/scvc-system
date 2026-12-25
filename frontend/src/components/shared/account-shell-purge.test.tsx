import type { QueryClient } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay } from "msw";
import { Toaster } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import { getActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import type { components } from "@/lib/api/schema";
import { aCompany, aUser, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { AccountShell } from "./account-shell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

type Company = components["schemas"]["CompanyData"];

const PURGE_AT = "2026-10-15T17:30:00Z";
const SENTENCE = "Esta companhia será apagada em 15/10/2026 às 14:30.";

function scheduled(purgeAt = PURGE_AT): Company["purge"] {
  return { status: "scheduled", purge_at: purgeAt, requested_by: "u1", requested_by_name: "Lauro Tavares" };
}

const member = { member_id: "m2", role: "restricted" as const, permissions: [], effective_permissions: [] };

function api(companyAnswers: Array<Company | 404>, { removed = 0 } = {}) {
  const first = companyAnswers.find((answer): answer is Company => answer !== 404) ?? aCompany();
  const answers = [...companyAnswers];
  const reads = { company: 0 };
  server.use(
    http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
    http.get("/companies", ({ request, response }) => {
      if (new URL(request.url).searchParams.get("removed") === "true") {
        return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: removed } });
      }
      return response(200).json(pageOf([first]));
    }),
    http.get("/company", ({ response }) => {
      reads.company += 1;
      const answer = answers.length > 1 ? answers.shift() : answers[0];
      return answer === 404 || answer === undefined
        ? response(404).json(errorBody("not_found", "Registro não encontrado."))
        : response(200).json({ data: answer });
    }),
  );
  return reads;
}

let rendered: QueryClient | null = null;

afterEach(async () => {
  const client = rendered;
  rendered = null;
  if (client) await waitFor(() => expect(client.isFetching()).toBe(0));
});

function visit(path: string) {
  setLocation(path);
  const view = renderWithProviders(
    <>
      <AccountShell>
        <h1>Página</h1>
      </AccountShell>
      <Toaster />
    </>,
  );
  rendered = view.queryClient;
  return view;
}

describe("the purge banner in the shell", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ shouldAdvanceTime: true, now: new Date("2026-10-14T17:30:00Z") });
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows every member the date and time, without a button", async () => {
    api([aCompany({ id: "c1", membership: member, purge: scheduled() })]);
    setActiveCompanyId("c1");
    visit("/companhia");

    const banner = await screen.findByText(SENTENCE);
    expect(banner.closest("[role='status']")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Cancelar o pedido/ })).not.toBeInTheDocument();
  });

  it("draws nothing in the slot when no purge is scheduled", async () => {
    api([aCompany({ id: "c1" })]);
    setActiveCompanyId("c1");
    visit("/companhia");

    await screen.findByRole("heading", { name: "Página" });
    expect(screen.queryByText(/será apagada/)).not.toBeInTheDocument();
  });

  it("lets an owner cancel it, with Voltar as the dismiss, and only toasts", async () => {
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    api([aCompany({ id: "c1", purge: scheduled() }), aCompany({ id: "c1", purge: null })]);
    let canceled = 0;
    server.use(
      http.post("/company/purge/cancel", ({ response }) => {
        canceled += 1;
        return response(200).json({
          data: {
            id: "p1",
            company_id: "c1",
            requested_by: "u1",
            channel: "whatsapp",
            status: "canceled",
            purge_at: PURGE_AT,
            canceled_by: "u1",
            created_at: "2026-10-14T17:00:00Z",
          },
        });
      }),
    );
    setActiveCompanyId("c1");
    visit("/companhia");

    await user.click(
      await screen.findByRole("button", { name: "Cancelar o pedido para apagar a companhia" }),
    );
    const dialog = screen.getByRole("alertdialog", {
      name: "Cancelar o pedido para apagar a companhia?",
    });
    expect(dialog).toHaveTextContent(
      "Nada será apagado e a companhia continua como está. Os donos são avisados do cancelamento.",
    );
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    expect(await screen.findByText("Pedido cancelado.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(SENTENCE)).not.toBeInTheDocument());
    expect(canceled).toBe(1);
    expect(screen.queryByText("O pedido para apagar a companhia foi cancelado.")).not.toBeInTheDocument();
  });

  it("asks again when the time comes and opens the dialog when the company is gone", async () => {
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const reads = api([aCompany({ id: "c1", purge: scheduled("2026-10-14T17:31:00Z") }), 404]);
    setActiveCompanyId("c1");
    const view = visit("/companhia");
    await screen.findByText("Esta companhia será apagada em 14/10/2026 às 14:31.");
    const before = reads.company;

    await act(() => vi.advanceTimersByTimeAsync(61_000));

    const dialog = await screen.findByRole("alertdialog", { name: "A companhia saiu do ar" });
    expect(reads.company).toBeGreaterThan(before);
    expect(dialog).toHaveTextContent(
      "O prazo de 24 horas terminou. Ninguém mais abre esta companhia. Os dados vão para o dono que pediu, em um arquivo .zip.",
    );
    const choose = within(dialog).getByRole("button", { name: "Escolher outra companhia" });
    expect(choose).toHaveFocus();

    await user.click(choose);

    expect(router.replace).toHaveBeenCalledWith("/companhias");
    view.unmount();
    expect(getActiveCompanyId()).toBeNull();
  });

});

describe("a company whose purge changes while the page is open", () => {
  beforeEach(() => resetNavigation());

  it("says politely that the request was canceled when another owner did it", async () => {
    api([aCompany({ id: "c1", purge: scheduled("2099-01-10T12:00:00Z") })]);
    setActiveCompanyId("c1");
    const { queryClient } = visit("/companhia");
    await screen.findByText("Esta companhia será apagada em 10/01/2099 às 09:00.");
    server.use(
      http.get("/company", ({ response }) => response(200).json({ data: aCompany({ id: "c1" }) })),
    );

    await act(() => queryClient.invalidateQueries({ queryKey: companyKeys.detail("c1") }));

    await waitFor(() => expect(screen.queryByText(/será apagada/)).not.toBeInTheDocument());
    expect(screen.getByText("O pedido para apagar a companhia foi cancelado.")).toHaveClass("sr-only");
  });


  it("keeps the usual handling of a company that goes away without a banner", async () => {
    api([aCompany({ id: "c1" })]);
    setActiveCompanyId("c1");
    const { queryClient } = visit("/companhia");
    await screen.findByRole("heading", { name: "Página" });
    server.use(
      http.get("/company", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );

    await act(() => queryClient.invalidateQueries({ queryKey: companyKeys.detail("c1") }));

    await waitFor(() => expect(getActiveCompanyId()).toBeNull());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });
});

describe("pages about companies that are not in use", () => {
  beforeEach(() => resetNavigation());

  it("always use the Bare layout, with the way back to the active company", async () => {
    api([aCompany({ id: "c1" })]);
    setActiveCompanyId("c1");
    visit("/companhias/removidas/c9/apagar");

    expect(await screen.findByRole("heading", { name: "Página" })).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Menu principal" })).not.toBeInTheDocument();
    expect(
      await screen.findByRole("link", { name: "Voltar para Cerealista Boa Safra" }),
    ).toHaveAttribute("href", "/");
  });

  it("open without an active company and without sending the person to the picker", async () => {
    api([aCompany({ id: "c1" })]);
    visit("/companhias/exportacoes");

    expect(await screen.findByRole("heading", { name: "Página" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Voltar para/ })).not.toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
  });
});

describe("the shell's entries for removed companies and exports", () => {
  beforeEach(() => resetNavigation());

  it("offers Companhias removidas in the switcher when the user owns one", async () => {
    const user = userEvent.setup();
    api([aCompany({ id: "c1" })], { removed: 1 });
    setActiveCompanyId("c1");
    visit("/companhia");

    await user.click(await screen.findByRole("button", { name: /Cerealista Boa Safra/ }));

    await user.click(await screen.findByRole("button", { name: "Companhias removidas" }));
    expect(router.push).toHaveBeenCalledWith("/companhias/removidas");
  });

  it("offers Dados exportados in the user menu while an export is being built", async () => {
    const user = userEvent.setup();
    api([aCompany({ id: "c1" })]);
    server.use(
      http.get("/company-exports", async ({ response }) => {
        await delay(1_100);
        return response(200).json(
          pageOf([{ id: "e1", company_name: "Fazenda Antiga", status: "building" as const }]),
        );
      }),
    );
    setActiveCompanyId("c1");
    visit("/companhia");
    await screen.findByRole("heading", { name: "Página" });

    await user.click(screen.getByRole("button", { name: "Lauro" }));

    expect(
      await screen.findByRole("menuitem", { name: "Dados exportados" }, { timeout: 5_000 }),
    ).toHaveAttribute("href", "/companhias/exportacoes");
  });

  it("hides both entries when there is nothing to show", async () => {
    const user = userEvent.setup();
    api([aCompany({ id: "c1" })]);
    setActiveCompanyId("c1");
    visit("/companhia");

    await user.click(await screen.findByRole("button", { name: /Cerealista Boa Safra/ }));
    expect(await screen.findByRole("button", { name: "Criar companhia" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Companhias removidas" })).not.toBeInTheDocument();
    await user.keyboard("{Escape}");

    await user.click(screen.getByRole("button", { name: "Lauro" }));
    expect(await screen.findByRole("menuitem", { name: "Meu perfil" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Dados exportados" })).not.toBeInTheDocument();
  });
});
