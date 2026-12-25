import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aUser } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import { POLL_INTERVAL_MS, POLL_TRIES } from "./contact-change-status";
import { ProfilePage } from "./profile-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

type Profile = { email: string; phone: string };

const PROFILE: Profile = { email: "lauro@fazenda.com.br", phone: "+5514999991111" };

function serveAccount(profile: Profile, onMe?: () => Response | undefined) {
  const reads = { me: 0 };
  server.use(
    http.get("/me", ({ response }) => {
      reads.me += 1;
      const custom = onMe?.();
      if (custom) return custom;
      return response(200).json({ data: aUser(profile) });
    }),
    http.post("/me/contact-changes", async ({ request, response }) => {
      const body = await request.json();
      return response(202).json({
        data: {
          id: "cc1",
          channel: "email" in body ? "email" : "whatsapp",
          destination: "email" in body ? body.email : body.phone,
          created_at: "2026-10-15T10:00:00Z",
        },
      });
    }),
    http.post("/auth/contact-changes", async ({ request, response }) => {
      const body = await request.json();
      return response(200).json({
        data:
          "email" in body
            ? { channel: "email", destination: body.email }
            : { channel: "whatsapp", destination: "+5514977776666" },
      });
    }),
  );
  return reads;
}

function setupUser() {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  return userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
}

type User = ReturnType<typeof userEvent.setup>;

async function confirmNewEmail(user: User) {
  await user.click(await screen.findByRole("button", { name: "Alterar e-mail" }));
  await user.type(screen.getByRole("textbox", { name: "Novo e-mail" }), "nova@fazenda.com.br");
  await user.click(screen.getByRole("button", { name: "Receber código" }));
  await screen.findByRole("dialog", { name: "Confirme o novo e-mail" });
  await user.type(screen.getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
}

async function confirmNewPhone(user: User) {
  await user.click(await screen.findByRole("button", { name: "Alterar celular" }));
  await user.type(screen.getByRole("textbox", { name: "Novo celular" }), "14977776666");
  await user.click(screen.getByRole("button", { name: "Receber código" }));
  await screen.findByRole("dialog", { name: "Confirme o novo celular" });
  await user.type(screen.getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
}

describe("ProfilePage, following a contact change", { timeout: 30_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/perfil");
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("asks the profile ten times after the confirmation and then stops", async () => {
    const user = setupUser();
    const reads = serveAccount(PROFILE);
    renderWithProviders(<ProfilePage />);

    await confirmNewEmail(user);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * POLL_TRIES);
    });
    await screen.findByText("Seu e-mail ainda não mudou");
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * POLL_TRIES);
    });

    expect(reads.me).toBe(1 + POLL_TRIES);
  });

  it("goes on asking when one of the readings fails", async () => {
    const user = setupUser();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    let attempt = 0;
    const reads = serveAccount(PROFILE, () => {
      if (reads.me <= 1) return undefined;
      attempt += 1;
      if (attempt === 1) return HttpResponse.error();
      if (attempt === 2) {
        return HttpResponse.json(
          { error: { code: "internal", message: "Erro interno. Tente novamente.", field: null } },
          { status: 500 },
        );
      }
      return HttpResponse.json({ data: aUser({ ...PROFILE, email: "nova@fazenda.com.br" }) });
    });
    renderWithProviders(<ProfilePage />);

    await confirmNewEmail(user);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * 6);
    });

    await waitFor(() => expect(success).toHaveBeenCalledWith("E-mail alterado."));
    expect(screen.getByText("nova@fazenda.com.br")).toBeInTheDocument();
    expect(screen.queryByText("Seu e-mail ainda não mudou")).not.toBeInTheDocument();
  });

  it("explains the celular that did not change, with the full text and both buttons", async () => {
    const user = setupUser();
    serveAccount(PROFILE);
    renderWithProviders(<ProfilePage />);

    await confirmNewPhone(user);
    expect(screen.getByText("Código confirmado. Estamos atualizando seu celular.")).toBeInTheDocument();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * POLL_TRIES);
    });

    const title = await screen.findByText("Seu celular ainda não mudou");
    const warning = title.closest("[role='status']") as HTMLElement;
    expect(warning).toHaveTextContent(
      "Confirmamos o código, mas o celular continua (14) 99999-1111. Pode ser só uma demora. Se não mudar, outra conta pode ter ficado com o novo celular no meio do caminho, ou você pediu outra troca depois desta: peça a troca de novo.",
    );
    expect(within(warning).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    expect(within(warning).getByRole("button", { name: "Alterar celular" })).toBeInTheDocument();
  });

  it("keeps the other row free while one contact is being applied", async () => {
    const user = setupUser();
    serveAccount(PROFILE);
    renderWithProviders(<ProfilePage />);

    await confirmNewEmail(user);

    expect(screen.getByRole("button", { name: "Alterar e-mail" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    expect(screen.getByRole("button", { name: "Alterar celular" })).not.toHaveAttribute(
      "aria-disabled",
    );
    await user.click(screen.getByRole("button", { name: "Alterar celular" }));
    expect(screen.getByRole("dialog", { name: "Alterar celular" })).toBeInTheDocument();
  });

  it("lets the person start a new change from the warning and applies it", async () => {
    const user = setupUser();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveAccount(PROFILE);
    renderWithProviders(<ProfilePage />);

    await confirmNewEmail(user);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * POLL_TRIES);
    });
    const title = await screen.findByText("Seu e-mail ainda não mudou");
    const warning = title.closest("[role='status']") as HTMLElement;

    await user.click(within(warning).getByRole("button", { name: "Alterar e-mail" }));
    await user.type(screen.getByRole("textbox", { name: "Novo e-mail" }), "outra@fazenda.com.br");
    await user.click(screen.getByRole("button", { name: "Receber código" }));
    await screen.findByRole("dialog", { name: "Confirme o novo e-mail" });
    await user.type(screen.getByRole("textbox", { name: "Código de 6 dígitos" }), "654321");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    expect(screen.queryByText("Seu e-mail ainda não mudou")).not.toBeInTheDocument();
    expect(screen.getByText("Código confirmado. Estamos atualizando seu e-mail.")).toBeInTheDocument();

    serveAccount({ ...PROFILE, email: "outra@fazenda.com.br" });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS);
    });
    await waitFor(() => expect(success).toHaveBeenCalledWith("E-mail alterado."));
    expect(screen.getByText("outra@fazenda.com.br")).toBeInTheDocument();
  });

  it("shows the old contact on the row while the dialog is open", async () => {
    const user = setupUser();
    serveAccount(PROFILE);
    renderWithProviders(<ProfilePage />);

    await user.click(await screen.findByRole("button", { name: "Alterar e-mail" }));
    await user.type(screen.getByRole("textbox", { name: "Novo e-mail" }), "nova@fazenda.com.br");
    await user.click(screen.getByRole("button", { name: "Receber código" }));
    await screen.findByRole("dialog", { name: "Confirme o novo e-mail" });

    expect(screen.getAllByText("lauro@fazenda.com.br").length).toBeGreaterThan(0);
    expect(screen.queryByText("Código confirmado. Estamos atualizando seu e-mail.")).not.toBeInTheDocument();
  });

  it("names the rows and keeps the sentence about the other devices", async () => {
    serveAccount(PROFILE);
    renderWithProviders(<ProfilePage />);

    expect(await screen.findByRole("button", { name: "Alterar e-mail" })).toHaveTextContent("Alterar");
    expect(screen.getByRole("button", { name: "Alterar celular" })).toHaveTextContent("Alterar");
    expect(
      screen.getByText(
        "Ao trocar o e-mail ou o celular, enviamos um código para o novo contato. Você sai dos outros aparelhos.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("(14) 99999-1111")).toBeInTheDocument();
  });
});
