import { waitFor } from "@testing-library/react";
import { House, ListTodo, Wheat } from "lucide-react";
import { http as mswHttp, HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { EMPLOYEE_ONLY, NAV_ITEMS, type NavItem } from "@/lib/navigation";
import { aCompany } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";

import { ActiveCompanyHome, HomeRedirect } from "./home-redirect";

const { replace } = vi.hoisted(() => ({ replace: vi.fn() }));

vi.mock("next/navigation", () => ({
  useRouter: () => ({ replace }),
}));

const EVERY: NavItem["kinds"] = ["farm", "grain_merchant"];

const ITEMS: readonly NavItem[] = [
  { group: "my_work", label: "Início", href: "/inicio", icon: House, kinds: EVERY, requires: EMPLOYEE_ONLY },
  { group: "farming", label: "Aplicações", href: "/lavoura/aplicacoes", icon: Wheat, kinds: ["farm"], requires: "field_application:read" },
  { group: "tasks", label: "Hoje", href: "/tarefas/hoje", icon: ListTodo, kinds: EVERY },
  ...NAV_ITEMS,
];

function serveOwnEmployee(status: 200 | 404) {
  const seen: string[] = [];
  server.use(
    mswHttp.get(`${API_URL}/employees/me`, ({ request }) => {
      seen.push(request.headers.get("X-Company-Id") ?? "");
      return status === 200
        ? HttpResponse.json({ data: { id: "e1", name: "Ana" } })
        : HttpResponse.json(
            { error: { code: "not_found", message: "Registro não encontrado.", field: null } },
            { status: 404 },
          );
    }),
  );
  return seen;
}

describe("HomeRedirect", () => {
  it("goes to the first menu item the member sees", () => {
    replace.mockClear();
    renderWithProviders(
      <HomeRedirect kind="farm" membership={{ role: "restricted", permissions: ["partner:read"] }} />,
    );

    expect(replace).toHaveBeenCalledWith("/parceiros");
  });

  it("goes to Dados da companhia when nothing else is visible", () => {
    replace.mockClear();
    renderWithProviders(<HomeRedirect kind="farm" membership={{ role: "restricted", permissions: [] }} />);

    expect(replace).toHaveBeenCalledWith("/companhia");
  });

  it("never asks whether the member is an employee while no menu entry needs it", () => {
    replace.mockClear();
    const seen = serveOwnEmployee(200);
    renderWithProviders(<HomeRedirect kind="farm" membership={{ role: "owner", permissions: [] }} />);

    expect(replace).toHaveBeenCalledWith("/estoque/saldos");
    expect(seen).toEqual([]);
  });

  it("sends an employee with nothing else to read to Início, once the shell knows he is one", async () => {
    replace.mockClear();
    serveOwnEmployee(200);
    renderWithProviders(
      <HomeRedirect kind="farm" membership={{ role: "restricted", permissions: [] }} items={ITEMS} />,
    );

    expect(replace).not.toHaveBeenCalled();
    await waitFor(() => expect(replace).toHaveBeenCalledWith("/inicio"));
    expect(replace).toHaveBeenCalledTimes(1);
  });

  it("keeps a manager who is also an employee on his own work", async () => {
    replace.mockClear();
    serveOwnEmployee(200);
    renderWithProviders(
      <HomeRedirect
        kind="farm"
        membership={{ role: "restricted", permissions: ["field_application:read", "stock_balance:read"] }}
        items={ITEMS}
      />,
    );

    await waitFor(() => expect(replace).toHaveBeenCalledWith("/lavoura/aplicacoes"));
  });

  it("sends a member who is not an employee and reads nothing to Hoje", async () => {
    replace.mockClear();
    serveOwnEmployee(404);
    renderWithProviders(
      <HomeRedirect kind="grain_merchant" membership={{ role: "restricted", permissions: [] }} items={ITEMS} />,
    );

    await waitFor(() => expect(replace).toHaveBeenCalledWith("/tarefas/hoje"));
  });
});

describe("ActiveCompanyHome", () => {
  it("redirects by the active company's kind and membership", () => {
    replace.mockClear();
    renderWithProviders(
      <ActiveCompanyProvider
        value={{
          company: aCompany({ kind: "farm" }),
          membership: { member_id: "m1", role: "restricted", permissions: [] },
        }}
      >
        <ActiveCompanyHome />
      </ActiveCompanyProvider>,
    );

    expect(replace).toHaveBeenCalledWith("/companhia");
  });

  it("does nothing without an active company", () => {
    replace.mockClear();
    renderWithProviders(<ActiveCompanyHome />);

    expect(replace).not.toHaveBeenCalled();
  });
});
