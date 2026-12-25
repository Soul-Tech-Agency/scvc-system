import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { DRAFT_PREFIX, DRAFT_TTL_MS, draftKey } from "@/lib/drafts";
import { rememberedFiltersKey } from "@/lib/remembered-filters";
import { aCompany, aUser, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";
import { StepFormHarness, relaxTimeouts } from "@/test/step-form-harness";

import { AccountShell } from "./account-shell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

relaxTimeouts();

const USER = aUser();
const merchant = aCompany({ id: "c1" });
const farm = aCompany({
  id: "c2",
  name: "Fazenda Santa Luzia",
  kind: "farm",
  document: "52998224725",
  membership: { member_id: "m2", role: "owner", permissions: [], effective_permissions: [] },
});

function signOutAnswer() {
  return http.delete("/auth/sessions/current", ({ response }) =>
    response(200).json({
      data: {
        id: "s1",
        current: true,
        ip: null,
        user_agent: null,
        created_at: "2026-10-10T11:00:00Z",
        expires_at: "2026-11-09T11:00:00Z",
        ended_at: "2026-10-15T11:00:00Z",
      },
    }),
  );
}

function api() {
  server.use(
    http.get("/me", ({ response }) => response(200).json({ data: USER })),
    http.get("/companies", ({ response }) => response(200).json(pageOf([merchant, farm]))),
    http.get("/company", ({ request, response }) => {
      const id = request.headers.get("X-Company-Id");
      const company = [merchant, farm].find((item) => item.id === id);
      return company
        ? response(200).json({ data: company })
        : response(404).json(errorBody("not_found", "Registro não encontrado."));
    }),
  );
}

function visit(path: string, page: ReactNode = <h1>Página</h1>) {
  setLocation(path);
  window.history.pushState({}, "", path);
  return renderWithProviders(
    <NuqsTestingAdapter hasMemory>
      <AccountShell>{page}</AccountShell>
    </NuqsTestingAdapter>,
  );
}

function draftAt(savedAt: Date) {
  return JSON.stringify({
    version: 1,
    savedAt: savedAt.toISOString(),
    step: "parceiro",
    furthest: "parceiro",
    values: { name: "Pedro" },
    omitted: [],
  });
}

function draftKeysInTab(): string[] {
  const keys: string[] = [];
  for (let index = 0; index < window.sessionStorage.length; index += 1) {
    const key = window.sessionStorage.key(index);
    if (key?.startsWith(DRAFT_PREFIX)) keys.push(key);
  }
  return keys.sort();
}

const keyOf = (companyId: string, formId = "parceiro") => draftKey(USER.id, companyId, formId);

describe("the drafts of the tab and the shell", () => {
  beforeEach(() => resetNavigation());
  afterEach(() => window.history.pushState({}, "", "/"));

  it("deletes the expired drafts of the tab when the app starts, and keeps the others", async () => {
    api();
    setActiveCompanyId("c1");
    const now = Date.now();
    window.sessionStorage.setItem(keyOf("c1", "velho"), draftAt(new Date(now - DRAFT_TTL_MS - 60_000)));
    window.sessionStorage.setItem(keyOf("c1", "novo"), draftAt(new Date(now - 60_000)));
    window.sessionStorage.setItem(keyOf("c2", "ilegivel"), "not json");

    visit("/companhia");

    await screen.findByRole("heading", { name: "Página" });
    expect(draftKeysInTab()).toEqual([keyOf("c1", "novo")]);
  });

  it("clears the drafts of the company that was left when the person switches, and keeps the other's", async () => {
    api();
    setActiveCompanyId("c1");
    window.sessionStorage.setItem(keyOf("c1"), draftAt(new Date()));
    window.sessionStorage.setItem(keyOf("c2"), draftAt(new Date()));
    visit("/companhia");
    await screen.findByRole("heading", { name: "Página" });

    await userEvent.click(within(screen.getByRole("banner")).getByRole("button", { name: /Cerealista Boa Safra/ }));
    await userEvent.click(screen.getByRole("button", { name: /^Fazenda Santa Luzia Fazenda ·/ }));

    expect(draftKeysInTab()).toEqual([keyOf("c2")]);
    expect(router.push).toHaveBeenCalledWith("/");
  });

  it("clears every draft of the tab on Sair, whichever company it belongs to", async () => {
    api();
    server.use(signOutAnswer());
    setActiveCompanyId("c1");
    window.sessionStorage.setItem(keyOf("c1"), draftAt(new Date()));
    window.sessionStorage.setItem(keyOf("c2", "outro"), draftAt(new Date()));
    visit("/companhia");
    await screen.findByRole("heading", { name: "Página" });

    await userEvent.click(within(screen.getByRole("banner")).getByRole("button", { name: USER.name.split(" ")[0] }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Sair" }));

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/entrar"));
    expect(draftKeysInTab()).toEqual([]);
  });

  it("clears the remembered filters of the browser on Sair", async () => {
    api();
    server.use(signOutAnswer());
    setActiveCompanyId("c1");
    const key = rememberedFiltersKey({ userId: USER.id, companyId: "c2", screen: "/estoque/saldos" });
    window.localStorage.setItem(key, JSON.stringify({ categoria: "grain" }));
    visit("/companhia");
    await screen.findByRole("heading", { name: "Página" });
    expect(window.localStorage.getItem(key)).not.toBeNull();

    await userEvent.click(within(screen.getByRole("banner")).getByRole("button", { name: USER.name.split(" ")[0] }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Sair" }));

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/entrar"));
    expect(window.localStorage.getItem(key)).toBeNull();
  });

  it("leaves no draft for the new company when the company is switched from a page that has the form open", async () => {
    api();
    setActiveCompanyId("c1");
    const { unmount } = visit("/parceiros/novo", <StepFormHarness />);
    await screen.findByRole("heading", { level: 2, name: "O parceiro" });
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Pedro");

    await userEvent.click(within(screen.getByRole("banner")).getByRole("button", { name: /Cerealista Boa Safra/ }));
    await userEvent.click(screen.getByRole("button", { name: /^Fazenda Santa Luzia Fazenda ·/ }));
    unmount();

    expect(draftKeysInTab()).toEqual([]);
  });

  it("leaves no draft behind on Sair from a page that has the form open", async () => {
    api();
    server.use(signOutAnswer());
    setActiveCompanyId("c1");
    const { unmount } = visit("/parceiros/novo", <StepFormHarness />);
    await screen.findByRole("heading", { level: 2, name: "O parceiro" });
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Pedro");

    await userEvent.click(within(screen.getByRole("banner")).getByRole("button", { name: USER.name.split(" ")[0] }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Sair" }));
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/entrar"));
    unmount();

    expect(draftKeysInTab()).toEqual([]);
  });
});
