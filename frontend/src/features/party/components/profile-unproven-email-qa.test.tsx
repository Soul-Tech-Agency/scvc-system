import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aUser } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { POLL_INTERVAL_MS, POLL_TRIES } from "./contact-change-status";
import { ProfilePage, UNPROVEN_EMAIL_BADGE } from "./profile-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const EMAIL = "jose@exemplo.com";
const CONFIRMED = "E-mail confirmado. Agora você também pode entrar com ele.";

function serveAccount() {
  const state = { proven: false, reads: 0 };
  server.use(
    http.get("/me", ({ response }) => {
      state.reads += 1;
      return response(200).json({ data: aUser({ email: EMAIL, email_proven: state.proven }) });
    }),
    http.post("/me/contact-changes", ({ response }) =>
      response(202).json({
        data: { id: "cc1", channel: "email", destination: EMAIL, created_at: "2026-10-27T10:00:00Z" },
      }),
    ),
    http.post("/auth/contact-changes", ({ response }) =>
      response(200).json({ data: { channel: "email", destination: EMAIL } }),
    ),
  );
  return state;
}

function setupUser() {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  return userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
}

async function confirmCode(user: ReturnType<typeof setupUser>) {
  await user.click(await screen.findByRole("button", { name: "Confirmar e-mail" }));
  await user.click(screen.getByRole("button", { name: "Receber código" }));
  const dialog = await screen.findByRole("dialog", { name: "Confirme o e-mail" });
  await user.type(within(dialog).getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
}

describe("ProfilePage confirming an unproven e-mail (QA)", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/perfil");
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("stops polling GET /me after the last try while the e-mail stays unproven", async () => {
    const user = setupUser();
    const state = serveAccount();
    renderWithProviders(<ProfilePage />);

    await confirmCode(user);
    const before = state.reads;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * POLL_TRIES);
    });
    await screen.findByText("Seu e-mail ainda não foi confirmado");
    const afterTries = state.reads;
    expect(afterTries - before).toBeLessThanOrEqual(POLL_TRIES + 1);

    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * POLL_TRIES * 3);
    });
    expect(state.reads).toBe(afterTries);
  });

  it("stops polling GET /me when the page is left", async () => {
    const user = setupUser();
    const state = serveAccount();
    const { unmount } = renderWithProviders(<ProfilePage />);

    await confirmCode(user);
    unmount();
    const atUnmount = state.reads;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * (POLL_TRIES + 2));
    });

    expect(state.reads).toBe(atUnmount);
  });

  it("confirms the e-mail with Atualizar once the stalled warning shows", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const user = setupUser();
    const state = serveAccount();
    renderWithProviders(<ProfilePage />);

    await confirmCode(user);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * POLL_TRIES);
    });
    const warning = (await screen.findByText("Seu e-mail ainda não foi confirmado")).closest("[role=status]");
    expect(warning).toHaveTextContent(
      "Confirmamos o código, mas o e-mail continua sem confirmação. Pode ser só uma demora. Se não mudar, você pode ter pedido outra troca de e-mail depois desta: peça a confirmação de novo.",
    );
    expect(await seriousAxeViolations()).toEqual([]);

    state.proven = true;
    await user.click(within(warning as HTMLElement).getByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith(CONFIRMED));
    expect(screen.queryByText("Seu e-mail ainda não foi confirmado")).not.toBeInTheDocument();
    expect(screen.queryByText(UNPROVEN_EMAIL_BADGE)).not.toBeInTheDocument();
  });

  it("disables both e-mail buttons while the confirmation is applied, keeping the celular's", async () => {
    const user = setupUser();
    serveAccount();
    renderWithProviders(<ProfilePage />);

    await confirmCode(user);

    expect(screen.getByRole("button", { name: "Confirmar e-mail" })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("button", { name: "Alterar e-mail" })).toHaveAttribute("aria-disabled", "true");
    await user.click(screen.getByRole("button", { name: "Confirmar e-mail" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Alterar celular" })).toBeEnabled();
  });

  it("opens the confirm dialog with the keyboard and returns the focus on Escape", async () => {
    const state = serveAccount();
    renderWithProviders(<ProfilePage />);

    const confirm = await screen.findByRole("button", { name: "Confirmar e-mail" });
    confirm.focus();
    await userEvent.keyboard("{Enter}");
    const dialog = screen.getByRole("dialog", { name: "Confirmar e-mail" });
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Receber código" })).toHaveFocus());

    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(confirm).toHaveFocus());
    expect(state.proven).toBe(false);
  });

  it("opens the usual change, with the new e-mail field, from Alterar e-mail", async () => {
    serveAccount();
    renderWithProviders(<ProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Alterar e-mail" }));

    const dialog = screen.getByRole("dialog", { name: "Alterar e-mail" });
    expect(within(dialog).getByRole("textbox", { name: "Novo e-mail" })).toBeInTheDocument();
    expect(within(dialog).getByText(EMAIL)).toBeInTheDocument();
  });
});
