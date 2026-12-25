import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { AccountShell } from "@/components/shared/account-shell";
import { accountKeys } from "@/lib/account/keys";
import { setActiveCompanyId } from "@/lib/active-company";
import { aCompany, aUser, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { createTestQueryClient, renderWithProviders } from "@/test/render";

import { aBuildingExport, aReadyExport, anExpiredExport, EXPORTS_NOW, exportsPage } from "../test/factories";
import { serveExports } from "../test/helpers";
import { CompanyExportsPage } from "./company-exports-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const PATH = "/companhias/exportacoes";

function serveAccount() {
  server.use(
    http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
    http.get("/companies", ({ request, response }) =>
      new URL(request.url).searchParams.get("removed") === "true"
        ? response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } })
        : response(200).json(pageOf([aCompany({ id: "c1" })])),
    ),
  );
}

function visit(presence?: boolean) {
  setLocation(PATH);
  const queryClient = createTestQueryClient();
  if (presence !== undefined) queryClient.setQueryData(accountKeys.companyExportsPresence(), presence);
  return renderWithProviders(
    <NuqsTestingAdapter hasMemory>
      <AccountShell>
        <CompanyExportsPage />
      </AccountShell>
    </NuqsTestingAdapter>,
    { queryClient },
  );
}

async function openUserMenu() {
  await userEvent.click(await screen.findByRole("button", { name: "Lauro" }));
  return screen.findByRole("menuitem", { name: "Meu perfil" });
}

describe("CompanyExportsPage inside the shell", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"], now: EXPORTS_NOW });
    resetNavigation();
    serveAccount();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("keeps the Bare layout and offers the way back to the active company", async () => {
    setActiveCompanyId("c1");
    serveExports([exportsPage([aReadyExport()])]);
    visit();

    expect(await screen.findByRole("heading", { level: 1, name: "Dados exportados" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para Cerealista Boa Safra" })).toHaveAttribute("href", "/");
    expect(screen.queryByRole("navigation", { name: "Menu principal" })).not.toBeInTheDocument();
    expect(await screen.findByRole("table")).toHaveTextContent("Cerealista Antiga");
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("opens without an active company, with no way back and no redirect to the picker", async () => {
    serveExports([exportsPage([aReadyExport()])]);
    visit();

    expect(await screen.findByRole("heading", { level: 1, name: "Dados exportados" })).toBeInTheDocument();
    expect(await screen.findByRole("table")).toHaveTextContent("Cerealista Antiga");
    expect(screen.queryByRole("link", { name: /^Voltar para / })).not.toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("opens with a stale active company that the user no longer belongs to, without being sent to the picker", async () => {
    setActiveCompanyId("c-gone");
    serveExports([exportsPage([aReadyExport()])]);
    visit();

    expect(await screen.findByRole("table")).toHaveTextContent("Cerealista Antiga");
    expect(screen.queryByRole("link", { name: /^Voltar para / })).not.toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("takes the entry out of the user menu when the list shows nothing building or ready", async () => {
    setActiveCompanyId("c1");
    serveExports([exportsPage([anExpiredExport()])]);
    visit(true);

    await screen.findByRole("table");
    await openUserMenu();

    expect(screen.queryByRole("menuitem", { name: "Dados exportados" })).not.toBeInTheDocument();
  });

  it("puts the entry in the user menu when the list shows a file being built or ready", async () => {
    setActiveCompanyId("c1");
    serveExports([exportsPage([aBuildingExport()])]);
    const { queryClient } = visit(false);
    await screen.findByRole("table");
    await waitFor(() => expect(queryClient.getQueryData(accountKeys.companyExportsPresence())).toBe(true));

    await openUserMenu();

    expect(screen.getByRole("menuitem", { name: "Dados exportados" })).toHaveAttribute("href", PATH);
  });

  it("follows the list when a file expires while the page is open", async () => {
    setActiveCompanyId("c1");
    serveExports([
      exportsPage([aReadyExport()]),
      exportsPage([anExpiredExport({ id: aReadyExport().id, company_name: "Cerealista Antiga" })]),
    ]);
    const { queryClient } = visit(true);
    await screen.findByRole("link", { name: /Baixar \.zip de Cerealista Antiga/ });
    expect(queryClient.getQueryData(accountKeys.companyExportsPresence())).toBe(true);

    await queryClient.refetchQueries({ queryKey: accountKeys.companyExports(), type: "active" });

    await waitFor(() => expect(screen.getByText("Expirado")).toBeInTheDocument());
    await waitFor(() => expect(queryClient.getQueryData(accountKeys.companyExportsPresence())).toBe(false));
  });

  it("has the user menu's own entry pointing at this page", async () => {
    setActiveCompanyId("c1");
    serveExports([exportsPage([aReadyExport()])]);
    visit(true);
    await screen.findByRole("table");

    await openUserMenu();

    const menu = screen.getByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Dados exportados" })).toHaveAttribute("href", PATH);
  });
});
