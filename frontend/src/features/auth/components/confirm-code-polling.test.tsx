import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { getActiveCompanyId } from "@/lib/active-company";
import { PublicFlowProvider, type PublicFlow } from "@/lib/public-flow";
import { aCompany, aSession, aUser, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { ConfirmCodeForm } from "./confirm-code-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const signUp: PublicFlow = {
  contact: "ana@fazenda.com.br",
  purpose: "sign_up",
  alternate: "+5514999991111",
  codeRequestedAt: 0,
};

describe("ConfirmCodeForm when the new account takes long to show as confirmed", () => {
  beforeEach(() => resetNavigation());
  afterEach(() => vi.useRealTimers());

  it("asks about the account at most about five seconds, then goes on with the companies it has", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let asked = 0;
    server.use(
      http.post("/auth/sessions", ({ response }) => response(201).json({ data: aSession() })),
      http.get("/me", ({ response }) => {
        asked += 1;
        return response(200).json({ data: aUser({ confirmed_at: null }) });
      }),
      http.get("/companies", ({ response }) => response(200).json(pageOf([aCompany()]))),
    );
    renderWithProviders(
      <PublicFlowProvider initialFlow={signUp}>
        <ConfirmCodeForm returnPath={null} />
      </PublicFlowProvider>,
    );
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });

    await user.type(screen.getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
    expect(await screen.findByRole("button", { name: "Entrando…" })).toBeDisabled();
    await vi.advanceTimersByTimeAsync(2_000);
    expect(router.replace).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(4_000);

    await vi.waitFor(() => expect(router.replace).toHaveBeenCalledWith("/"));
    expect(asked).toBeGreaterThanOrEqual(15);
    expect(asked).toBeLessThanOrEqual(21);
    expect(getActiveCompanyId()).toBe(aCompany().id);
  });
});
