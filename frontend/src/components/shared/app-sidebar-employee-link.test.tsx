import { screen, waitFor } from "@testing-library/react";
import { Boxes, Clock, House } from "lucide-react";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { SidebarProvider } from "@/components/ui/sidebar";
import { EMPLOYEE_ONLY, type NavItem } from "@/lib/navigation";
import { aCompany } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { AppSidebar } from "./app-sidebar";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const EVERY: NavItem["kinds"] = ["farm", "grain_merchant"];

const WITH_EMPLOYEE_ROWS: readonly NavItem[] = [
  { group: "my_work", label: "Início", href: "/inicio", icon: House, kinds: EVERY, requires: EMPLOYEE_ONLY },
  { group: "my_work", label: "Meu ponto", href: "/meu-ponto", icon: Clock, kinds: EVERY, requires: EMPLOYEE_ONLY },
  { group: "inventory", label: "Saldos", href: "/estoque/saldos", icon: Boxes, kinds: EVERY, requires: "stock_balance:read" },
];

function countOwnEmployeeCalls(respond: () => Response) {
  let calls = 0;
  server.use(
    mswHttp.get(`${API_URL}/employees/me`, () => {
      calls += 1;
      return respond();
    }),
  );
  return () => calls;
}

function renderSidebar(items?: readonly NavItem[]) {
  return renderInCompany(
    <SidebarProvider>
      <AppSidebar kind="farm" membership={{ role: "owner", permissions: [] }} items={items} />
    </SidebarProvider>,
    { company: aCompany({ kind: "farm" }) },
  );
}

describe("AppSidebar and the employee's link", () => {
  beforeEach(() => resetNavigation());

  it("does not ask who the employee is when the menu has no row for employees", async () => {
    const calls = countOwnEmployeeCalls(() => HttpResponse.json({ data: { id: "e1", name: "Ana" } }));

    renderSidebar(WITH_EMPLOYEE_ROWS.filter((item) => item.requires !== EMPLOYEE_ONLY));

    expect(await screen.findByRole("link", { name: "Saldos" })).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(calls()).toBe(0);
  });

  it("puts Meu trabalho before every other group once the member is a linked employee", async () => {
    countOwnEmployeeCalls(() => HttpResponse.json({ data: { id: "e1", name: "Ana" } }));

    renderSidebar(WITH_EMPLOYEE_ROWS);

    await screen.findByRole("link", { name: "Início" });
    const groups = screen.getAllByRole("list", { hidden: false }).map((list) => list.getAttribute("aria-labelledby"));
    expect(groups.slice(0, 2)).toEqual(["menu-my_work", "menu-inventory"]);
  });

  it("draws the rest of the menu and no Meu trabalho when the answer is a server error", async () => {
    const calls = countOwnEmployeeCalls(() =>
      HttpResponse.json({ error: { code: "internal", message: "Erro interno. Tente novamente.", field: null } }, { status: 500 }),
    );

    renderSidebar(WITH_EMPLOYEE_ROWS);

    expect(await screen.findByRole("link", { name: "Saldos" })).toBeInTheDocument();
    await waitFor(() => expect(calls()).toBe(1));
    expect(screen.queryByRole("link", { name: "Início" })).not.toBeInTheDocument();
    expect(screen.queryByText("Meu trabalho")).not.toBeInTheDocument();
  });

  it("asks only once for the menu, however often it draws again", async () => {
    const calls = countOwnEmployeeCalls(() => HttpResponse.json({ data: { id: "e1", name: "Ana" } }));

    const { rerender } = renderSidebar(WITH_EMPLOYEE_ROWS);
    await screen.findByRole("link", { name: "Início" });
    rerender(
      <SidebarProvider>
        <AppSidebar kind="farm" membership={{ role: "owner", permissions: [] }} items={WITH_EMPLOYEE_ROWS} />
      </SidebarProvider>,
    );

    expect(calls()).toBe(1);
  });
});
