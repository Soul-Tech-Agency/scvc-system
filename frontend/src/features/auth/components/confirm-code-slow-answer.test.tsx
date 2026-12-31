import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { PublicFlowProvider, type PublicFlow } from "@/lib/public-flow";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aSession, aUser, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { ConfirmCodeForm } from "./confirm-code-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const HELPER = "Ao digitar o último número, entramos sozinhos.";
const CHECKING = "Conferindo o código. Isso pode levar até 30 segundos.";
const WRONG = "Código incorreto ou vencido. Confira os números ou peça um novo código.";
const SLOW_REFUSAL =
  "A resposta demora quando há muitas tentativas com código errado. Se o seu código está certo, espere 1 hora ou tente por outra internet, como a do celular.";

const login: PublicFlow = {
  contact: "+5514999991111",
  purpose: "login",
  codeRequestedAt: 0,
};

const code = () => screen.getByRole("textbox", { name: "Código de 6 dígitos" });
const advance = (milliseconds: number) => act(() => vi.advanceTimersByTimeAsync(milliseconds));

function renderForm() {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  renderWithProviders(
    <PublicFlowProvider initialFlow={login}>
      <ConfirmCodeForm returnPath={null} />
    </PublicFlowProvider>,
  );
  return userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
}

function refuseWhenTold() {
  let received = 0;
  let answer = Promise.withResolvers<void>();
  server.use(
    http.post("/auth/sessions", async ({ response }) => {
      received += 1;
      await answer.promise;
      answer = Promise.withResolvers<void>();
      return response(422).json(errorBody("invalid_code", WRONG));
    }),
  );
  return {
    send: async (user: ReturnType<typeof userEvent.setup>, digits: string) => {
      const before = received;
      await user.type(code(), digits);
      await waitFor(() => expect(received).toBe(before + 1));
      await advance(100);
    },
    refuse: () => answer.resolve(),
  };
}

describe("ConfirmCodeForm when the answer takes long", () => {
  beforeEach(() => resetNavigation());
  afterEach(() => vi.useRealTimers());

  it("says that the code is being checked and, after a refusal of 30 seconds, why it took long", async () => {
    const { send, refuse } = refuseWhenTold();
    const user = renderForm();

    await send(user, "000000");
    expect(code()).toHaveAccessibleDescription(HELPER);
    await advance(4_000);
    expect(screen.getByText(CHECKING)).toHaveAttribute("role", "status");
    expect(await seriousAxeViolations()).toEqual([]);

    await advance(26_000);
    refuse();

    await waitFor(() => expect(code()).toHaveAccessibleDescription(`${WRONG} ${SLOW_REFUSAL}`));
    await waitFor(() => expect(code()).toHaveFocus());
    expect(code()).toHaveValue("");
    expect(screen.queryByText(CHECKING)).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("starts the clock again at each try, so a quick refusal shows only its error", async () => {
    const { send, refuse } = refuseWhenTold();
    const user = renderForm();
    await send(user, "000000");
    await advance(30_000);
    refuse();
    await waitFor(() => expect(code()).toHaveAccessibleDescription(`${WRONG} ${SLOW_REFUSAL}`));
    await waitFor(() => expect(code()).toHaveFocus());

    await send(user, "111111");
    expect(code()).toHaveAccessibleDescription(HELPER);
    refuse();

    await waitFor(() => expect(code()).toHaveAccessibleDescription(WRONG));
  });

  it("does not explain a wait beside an incomplete code", async () => {
    const { send, refuse } = refuseWhenTold();
    const user = renderForm();
    await send(user, "000000");
    await advance(30_000);
    refuse();
    await waitFor(() => expect(code()).toHaveFocus());

    await user.type(code(), "12");
    await user.click(screen.getByRole("button", { name: "Entrar" }));

    await waitFor(() => expect(code()).toHaveAccessibleDescription("Digite os 6 números do código."));
  });

  it("says nothing of the code while the account of a right one loads", async () => {
    let account = aUser({ confirmed_at: null });
    let accountReads = 0;
    server.use(
      http.post("/auth/sessions", ({ response }) => response(201).json({ data: aSession() })),
      http.get("/me", ({ response }) => {
        accountReads += 1;
        return response(200).json({ data: account });
      }),
      http.get("/companies", ({ response }) => response(200).json(pageOf([aCompany()]))),
    );
    const user = renderForm();

    await user.type(code(), "012345");
    await waitFor(() => expect(accountReads).toBeGreaterThan(0));
    await advance(100);
    await advance(3_500);

    expect(screen.getByRole("button", { name: "Entrando…" })).toBeDisabled();
    expect(screen.queryByText(CHECKING)).not.toBeInTheDocument();
    account = aUser();
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/"));
  });
});
