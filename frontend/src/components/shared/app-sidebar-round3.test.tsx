import { screen } from "@testing-library/react";
import { ClipboardList, Clock, House } from "lucide-react";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { SidebarProvider } from "@/components/ui/sidebar";
import { EMPLOYEE_ONLY, type NavItem } from "@/lib/navigation";
import { resetNavigation, setLocation } from "@/test/navigation";
import { aCompany } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { AppSidebar } from "./app-sidebar";
import { KindGate } from "./kind-gate";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const EVERY: NavItem["kinds"] = ["farm", "grain_merchant"];

const ITEMS: readonly NavItem[] = [
  { group: "my_work", label: "Início", href: "/inicio", icon: House, kinds: EVERY, requires: EMPLOYEE_ONLY },
  { group: "my_work", label: "Meu ponto", href: "/meu-ponto", icon: Clock, kinds: EVERY, requires: EMPLOYEE_ONLY },
  {
    group: "commercial",
    label: "Capacidade de recebimento",
    href: "/comercial/capacidade-de-recebimento",
    icon: ClipboardList,
    kinds: ["grain_merchant"],
    requires: "receiving_capacity:read",
  },
  {
    group: "commercial",
    label: "Posição da safra",
    href: "/comercial/posicao-da-safra",
    icon: ClipboardList,
    kinds: EVERY,
    requires: "finance_report:read",
    alsoActiveFor: ["/comercial/fechamentos-de-safra"],
  },
];

function serveOwnEmployee(status: 200 | 404) {
  let calls = 0;
  server.use(
    mswHttp.get(`${API_URL}/employees/me`, () => {
      calls += 1;
      return status === 200
        ? HttpResponse.json({ data: { id: "e1", name: "Ana" } })
        : HttpResponse.json(
            { error: { code: "not_found", message: "Registro não encontrado.", field: null } },
            { status: 404 },
          );
    }),
  );
  return () => calls;
}

function renderSidebar(kind: "farm" | "grain_merchant" = "grain_merchant") {
  return renderInCompany(
    <SidebarProvider>
      <AppSidebar kind={kind} membership={{ role: "owner", permissions: [] }} items={ITEMS} />
    </SidebarProvider>,
    { company: aCompany({ kind }) },
  );
}

describe("AppSidebar with the third round's mechanisms", () => {
  beforeEach(() => resetNavigation());

  it("draws Meu trabalho once GET /employees/me says the member is a current employee", async () => {
    const calls = serveOwnEmployee(200);
    renderSidebar();

    expect(await screen.findByRole("link", { name: "Início" })).toHaveAttribute("href", "/inicio");
    expect(screen.getByText("Meu trabalho")).toBeInTheDocument();
    expect(calls()).toBe(1);
  });

  it("does not draw Meu trabalho on a 404", async () => {
    const calls = serveOwnEmployee(404);
    renderSidebar();

    expect(await screen.findByRole("link", { name: "Posição da safra" })).toBeInTheDocument();
    await vi.waitFor(() => expect(calls()).toBe(1));
    expect(screen.queryByRole("link", { name: "Início" })).not.toBeInTheDocument();
  });

  it("hides a row a farm is not served by, though its group serves both kinds", () => {
    serveOwnEmployee(404);
    renderSidebar("farm");

    expect(screen.queryByRole("link", { name: "Capacidade de recebimento" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Posição da safra" })).toBeInTheDocument();
  });

  it("keeps Posição da safra active on the closing pages", () => {
    serveOwnEmployee(404);
    setLocation("/comercial/fechamentos-de-safra/novo");
    renderSidebar();

    expect(screen.getByRole("link", { name: "Posição da safra" })).toHaveAttribute("aria-current", "page");
  });
});

describe("KindGate by a row's address", () => {
  it("shows the not available state without rendering the page", () => {
    const Page = vi.fn(() => <h1>Capacidade de recebimento</h1>);
    renderInCompany(
      <KindGate href="/comercial/capacidade-de-recebimento" items={ITEMS}>
        <Page />
      </KindGate>,
      { company: aCompany({ kind: "farm" }) },
    );

    expect(
      screen.getByRole("heading", { level: 1, name: "Esta área não existe para a sua companhia" }),
    ).toBeInTheDocument();
    expect(Page).not.toHaveBeenCalled();
  });

  it("shows the page to the kind the row serves", () => {
    renderInCompany(
      <KindGate href="/comercial/capacidade-de-recebimento" items={ITEMS}>
        <h1>Capacidade de recebimento</h1>
      </KindGate>,
      { company: aCompany({ kind: "grain_merchant" }) },
    );

    expect(screen.getByRole("heading", { level: 1, name: "Capacidade de recebimento" })).toBeInTheDocument();
  });
});
