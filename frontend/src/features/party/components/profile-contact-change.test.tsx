import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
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

type Profile = { email: string | null; phone: string };

function serveAccount(profile: Profile) {
  server.use(
    http.get("/me", ({ response }) => response(200).json({ data: aUser(profile) })),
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
}

function setupUser() {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  return userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
}

async function confirmNewEmail(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "Alterar e-mail" }));
  await user.type(screen.getByRole("textbox", { name: "Novo e-mail" }), "nova@fazenda.com.br");
  await user.click(screen.getByRole("button", { name: "Receber código" }));
  await screen.findByRole("dialog", { name: "Confirme o novo e-mail" });
  await user.type(screen.getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
}

describe("ProfilePage, changing the e-mail or the celular", { timeout: 20_000 }, () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/perfil");
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("keeps the old e-mail while the change is applied, then shows the new one with a toast", async () => {
    const user = setupUser();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const profile = { email: "lauro@fazenda.com.br", phone: "+5514999991111" };
    serveAccount(profile);
    renderWithProviders(<ProfilePage />);

    await confirmNewEmail(user);

    const progress = screen.getByText("Código confirmado. Estamos atualizando seu e-mail.");
    expect(progress.closest("[role='status']")).not.toBeNull();
    expect(screen.getByText("lauro@fazenda.com.br")).toBeInTheDocument();
    const change = screen.getByRole("button", { name: "Alterar e-mail" });
    expect(change).toHaveAttribute("aria-disabled", "true");
    await waitFor(() => expect(change).toHaveFocus());

    await user.click(change);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    serveAccount({ ...profile, email: "nova@fazenda.com.br" });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS);
    });

    await waitFor(() => expect(success).toHaveBeenCalledWith("E-mail alterado."));
    expect(screen.getByText("nova@fazenda.com.br")).toBeInTheDocument();
    expect(
      screen.queryByText("Código confirmado. Estamos atualizando seu e-mail."),
    ).not.toBeInTheDocument();
    expect(screen.getByText("E-mail atualizado para nova@fazenda.com.br")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Alterar e-mail" })).not.toHaveAttribute(
      "aria-disabled",
    );
  });

  it("warns when the change does not show after the tries, and checks again on Atualizar", async () => {
    const user = setupUser();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const profile = { email: "lauro@fazenda.com.br", phone: "+5514999991111" };
    serveAccount(profile);
    renderWithProviders(<ProfilePage />);

    await confirmNewEmail(user);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * POLL_TRIES);
    });

    const title = await screen.findByText("Seu e-mail ainda não mudou");
    const warning = title.closest("[role='status']");
    expect(warning).not.toBeNull();
    expect(warning).toHaveTextContent(
      "Confirmamos o código, mas o e-mail continua lauro@fazenda.com.br. Pode ser só uma demora.",
    );
    expect(success).not.toHaveBeenCalled();

    await user.click(within(warning as HTMLElement).getByRole("button", { name: "Alterar e-mail" }));
    expect(screen.getByRole("dialog", { name: "Alterar e-mail" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    serveAccount({ ...profile, email: "nova@fazenda.com.br" });
    await user.click(within(warning as HTMLElement).getByRole("button", { name: "Atualizar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("E-mail alterado."));
    expect(screen.queryByText("Seu e-mail ainda não mudou")).not.toBeInTheDocument();
  });

  it("shows an account without e-mail as 'Sem e-mail' and adds one through the add mode of the dialog", async () => {
    const user = setupUser();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const profile = { email: null, phone: "+5514999991111" };
    serveAccount(profile);
    renderWithProviders(<ProfilePage />);

    expect(await screen.findByText("Sem e-mail")).toBeInTheDocument();
    expect(screen.getByText("Com um e-mail você também recebe códigos e avisos por ele.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Alterar e-mail" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Adicionar e-mail" }));
    const dialog = screen.getByRole("dialog", { name: "Adicionar e-mail" });
    expect(dialog).toHaveTextContent("Enviaremos um código de 6 dígitos para o e-mail. Ele só vale depois que você digitar o código.");
    expect(dialog).not.toHaveTextContent("E-mail atual");
    await user.type(within(dialog).getByRole("textbox", { name: "E-mail" }), "jose@fazenda.com.br");
    await user.click(screen.getByRole("button", { name: "Receber código" }));
    await screen.findByRole("dialog", { name: "Confirme o e-mail" });
    await user.type(screen.getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    expect(screen.getByText("Código confirmado. Estamos adicionando seu e-mail.")).toBeInTheDocument();
    serveAccount({ ...profile, email: "jose@fazenda.com.br" });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS);
    });

    await waitFor(() => expect(success).toHaveBeenCalledWith("E-mail adicionado."));
    expect(screen.getByText("E-mail adicionado: jose@fazenda.com.br")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Alterar e-mail" })).toBeInTheDocument();
    expect(screen.queryByText("Sem e-mail")).not.toBeInTheDocument();
  });

  it("warns when an added e-mail does not show after the tries", async () => {
    const user = setupUser();
    serveAccount({ email: null, phone: "+5514999991111" });
    renderWithProviders(<ProfilePage />);

    await user.click(await screen.findByRole("button", { name: "Adicionar e-mail" }));
    await user.type(screen.getByRole("textbox", { name: "E-mail" }), "jose@fazenda.com.br");
    await user.click(screen.getByRole("button", { name: "Receber código" }));
    await screen.findByRole("dialog", { name: "Confirme o e-mail" });
    await user.type(screen.getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * POLL_TRIES);
    });

    const warning = (await screen.findByText("Seu e-mail ainda não foi adicionado")).closest("[role='status']");
    expect(warning).toHaveTextContent("Confirmamos o código, mas a conta continua sem e-mail.");
    expect(within(warning as HTMLElement).getByRole("button", { name: "Adicionar e-mail" })).toBeInTheDocument();
  });

  it("applies a new celular the same way", async () => {
    const user = setupUser();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const profile = { email: "lauro@fazenda.com.br", phone: "+5514999991111" };
    serveAccount(profile);
    renderWithProviders(<ProfilePage />);

    await user.click(await screen.findByRole("button", { name: "Alterar celular" }));
    await user.type(screen.getByRole("textbox", { name: "Novo celular" }), "14977776666");
    await user.click(screen.getByRole("button", { name: "Receber código" }));
    await screen.findByRole("dialog", { name: "Confirme o novo celular" });
    await user.type(screen.getByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    expect(screen.getByText("Código confirmado. Estamos atualizando seu celular.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Alterar e-mail" })).not.toHaveAttribute(
      "aria-disabled",
    );

    serveAccount({ ...profile, phone: "+5514977776666" });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS);
    });

    await waitFor(() => expect(success).toHaveBeenCalledWith("Celular alterado."));
    expect(screen.getByText("(14) 97777-6666")).toBeInTheDocument();
  });
});
