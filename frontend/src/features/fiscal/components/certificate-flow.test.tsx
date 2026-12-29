import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { NoticeBell } from "@/components/shared/notice-bell";
import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { aFiscalProfile } from "../test/factories";
import { renderPage } from "../test/helpers";
import { serveProfile } from "../test/serve-profile";
import { ProfilePage } from "./profile-page";

vi.hoisted(async () => {
  const { installNodeMultipart } = await import("@/test/node-multipart");
  await installNodeMultipart();
});

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const pfx = () => new File(["certificado"], "certificado-boasafra.pfx", { type: "application/x-pkcs12" });

function gate() {
  let open: () => void = () => undefined;
  const promise = new Promise<void>((resolve) => {
    open = resolve;
  });
  return { promise, open };
}

function serveCertificate(reply: (form: FormData) => Response | Promise<Response>) {
  const forms: FormData[] = [];
  server.use(
    http.post("/fiscal-profile/certificate", async ({ request }) => {
      const form = await request.formData();
      forms.push(form);
      return reply(form);
    }),
  );
  return forms;
}

async function openReplacing() {
  const opener = await screen.findByRole("button", { name: "Trocar certificado" });
  await userEvent.click(opener);
  const dialog = await screen.findByRole("dialog", { name: "Trocar certificado digital" });
  return { opener, dialog };
}

async function fillAndSend(dialog: HTMLElement, password = "segredo") {
  await userEvent.upload(within(dialog).getByLabelText("Arquivo do certificado"), pfx());
  await userEvent.type(within(dialog).getByLabelText("Senha do certificado"), password);
  await userEvent.click(within(dialog).getByRole("button", { name: "Trocar certificado" }));
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
});

afterEach(() => vi.useRealTimers());

describe("CertificateDialog closing", () => {
  it("closes on Cancelar with no question, forgets both fields, and gives the focus back", async () => {
    serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    const { opener, dialog } = await openReplacing();
    await userEvent.upload(within(dialog).getByLabelText("Arquivo do certificado"), pfx());
    await userEvent.type(within(dialog).getByLabelText("Senha do certificado"), "segredo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await waitFor(() => expect(opener).toHaveFocus());
    await userEvent.click(opener);
    const again = await screen.findByRole("dialog", { name: "Trocar certificado digital" });
    expect(within(again).getByLabelText("Senha do certificado")).toHaveValue("");
    expect(within(again).getByText("Nenhum arquivo escolhido")).toBeInTheDocument();
  });

  it("closes on Escape and on the X with no question", async () => {
    serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await userEvent.type(within(dialog).getByLabelText("Senha do certificado"), "segredo");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    const { dialog: reopened } = await openReplacing();
    await userEvent.click(within(reopened).getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("starts the focus on the file field and keeps Tab inside the dialog", async () => {
    serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    expect(within(dialog).getByLabelText("Arquivo do certificado")).toHaveFocus();
    for (let step = 0; step < 8; step += 1) {
      await userEvent.tab();
      expect(dialog.contains(document.activeElement)).toBe(true);
    }
  });
});

describe("CertificateDialog file and password", () => {
  it("announces the chosen file politely with its size", async () => {
    serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await userEvent.upload(within(dialog).getByLabelText("Arquivo do certificado"), pfx());

    expect(await within(dialog).findByText("Arquivo escolhido: certificado-boasafra.pfx, 1 KB")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Remover o arquivo" })).toBeInTheDocument();
  });

  it("asks for both fields before sending anything", async () => {
    serveProfile(aFiscalProfile());
    const forms = serveCertificate(() => Response.json({ data: aFiscalProfile() }));
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await userEvent.click(within(dialog).getByRole("button", { name: "Trocar certificado" }));

    expect(await within(dialog).findByText("Escolha o arquivo do certificado (.pfx).")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe a senha do certificado.")).toBeInTheDocument();
    expect(forms).toHaveLength(0);
    expect(within(dialog).getByLabelText("Arquivo do certificado")).toHaveFocus();
  });

  it("refuses an empty file with the API's own message for a missing file", async () => {
    serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await userEvent.upload(within(dialog).getByLabelText("Arquivo do certificado"), new File([], "vazio.pfx"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Trocar certificado" }));

    expect(await within(dialog).findByText("Escolha o arquivo do certificado (.pfx).")).toBeInTheDocument();
  });

  it("accepts the .p12 ending and exactly 64 KB", async () => {
    serveProfile(aFiscalProfile());
    const forms = serveCertificate(() => Response.json({ data: aFiscalProfile() }));
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await userEvent.upload(within(dialog).getByLabelText("Arquivo do certificado"), new File([new Uint8Array(65_536)], "a1.P12"));
    await userEvent.type(within(dialog).getByLabelText("Senha do certificado"), "segredo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Trocar certificado" }));

    await waitFor(() => expect(forms).toHaveLength(1));
  });

  it("shows and hides the password with the toggle", async () => {
    serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    const password = within(dialog).getByLabelText("Senha do certificado");
    expect(password).toHaveAttribute("type", "password");
    expect(password).toHaveAttribute("autocomplete", "off");
    const toggle = within(dialog).getByRole("button", { name: "Mostrar senha" });
    expect(toggle).toHaveAttribute("aria-pressed", "false");
    await userEvent.click(toggle);
    expect(password).toHaveAttribute("type", "text");
    await userEvent.click(within(dialog).getByRole("button", { name: "Ocultar senha" }));
    expect(password).toHaveAttribute("type", "password");
  });
});

describe("CertificateDialog while sending", () => {
  it("says Enviando…, disables both fields, and cannot be closed", async () => {
    serveProfile(aFiscalProfile());
    const hold = gate();
    serveCertificate(async () => {
      await hold.promise;
      return Response.json({ data: aFiscalProfile() });
    });
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await fillAndSend(dialog);

    const pending = await within(dialog).findByRole("button", { name: "Enviando…" });
    expect(pending).toBeDisabled();
    expect(within(dialog).getByLabelText("Arquivo do certificado")).toBeDisabled();
    expect(within(dialog).getByLabelText("Senha do certificado")).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    expect(within(dialog).queryByRole("button", { name: "Fechar" })).toBeNull();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    hold.open();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("moves the focus to the certificate section's heading after the toast", async () => {
    const success = vi.spyOn(notify, "success");
    const { set } = serveProfile(aFiscalProfile());
    serveCertificate(() => {
      const renewed = aFiscalProfile({ certificate: { owner: "NOVO TITULAR", expires_at: "2027-10-01T12:00:00Z" } });
      set(renewed);
      return Response.json({ data: renewed });
    });
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await fillAndSend(dialog);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Certificado enviado."));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Certificado digital" })).toHaveFocus());
    expect(screen.getByText("01/10/2027")).toBeInTheDocument();
  });

  it("clears the link of the banner and focuses the section when it was opened by it", async () => {
    const { set } = serveProfile(aFiscalProfile());
    serveCertificate(() => {
      const renewed = aFiscalProfile({ certificate: { owner: "NOVO TITULAR", expires_at: "2027-10-01T12:00:00Z" } });
      set(renewed);
      return Response.json({ data: renewed });
    });
    renderPage(<ProfilePage />, { searchParams: "?certificado=enviar" });

    const dialog = await screen.findByRole("dialog", { name: "Trocar certificado digital" });
    await fillAndSend(dialog);

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(screen.getByRole("heading", { name: "Certificado digital" })).toHaveFocus());
  });
});

describe("CertificateDialog refusals", () => {
  it("puts the CNPJ refusal under the file with the focus on it", async () => {
    serveProfile(aFiscalProfile());
    serveCertificate(() =>
      Response.json(errorBody("invalid", "Este certificado não é do CNPJ da companhia.", "file"), { status: 422 }),
    );
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await fillAndSend(dialog);

    const file = within(dialog).getByLabelText("Arquivo do certificado");
    expect(await within(dialog).findByText("Este certificado não é do CNPJ da companhia.")).toBeInTheDocument();
    await waitFor(() => expect(file).toHaveFocus());
    expect(file).toHaveAccessibleDescription(/Este certificado não é do CNPJ da companhia\./);
    expect(within(dialog).getByLabelText("Senha do certificado")).toHaveValue("");
  });

  it("shows the timeout refusal of opening the file under the file", async () => {
    serveProfile(aFiscalProfile());
    serveCertificate(() =>
      Response.json(
        errorBody(
          "invalid",
          "O certificado demorou demais para abrir. Exporte o arquivo (.pfx) de novo e envie-o.",
          "file",
        ),
        { status: 422 },
      ),
    );
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await fillAndSend(dialog);

    expect(
      await within(dialog).findByText(
        "O certificado demorou demais para abrir. Exporte o arquivo (.pfx) de novo e envie-o.",
      ),
    ).toBeInTheDocument();
  });

  it("shows a missing profile as an alert at the top", async () => {
    serveProfile(aFiscalProfile());
    serveCertificate(() => Response.json(errorBody("not_found", "O perfil fiscal ainda não foi salvo."), { status: 404 }));
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await fillAndSend(dialog);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("O perfil fiscal ainda não foi salvo.");
    expect(within(alert).queryByRole("button")).toBeNull();
  });

  it("shows the message in a toast and closes when the member is not allowed", async () => {
    const error = vi.spyOn(notify, "error");
    serveProfile(aFiscalProfile());
    serveCertificate(() =>
      Response.json(errorBody("forbidden", "Só um dono da companhia pode enviar o certificado."), { status: 403 }),
    );
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await fillAndSend(dialog);

    await waitFor(() => expect(error).toHaveBeenCalledWith("Só um dono da companhia pode enviar o certificado."));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("shows a toast for a body the API refuses and keeps the file", async () => {
    const error = vi.spyOn(notify, "error");
    serveProfile(aFiscalProfile());
    serveCertificate(() =>
      Response.json(errorBody("bad_request", "O corpo da requisição passa de 128 KB."), { status: 400 }),
    );
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await fillAndSend(dialog);

    await waitFor(() => expect(error).toHaveBeenCalledWith("O corpo da requisição passa de 128 KB."));
    expect(within(dialog).getByText("certificado-boasafra.pfx")).toBeInTheDocument();
  });

  it("shows a toast for the gateway failure, keeps the file, and clears the password", async () => {
    const error = vi.spyOn(notify, "error");
    serveProfile(aFiscalProfile());
    serveCertificate(() =>
      Response.json(errorBody("gateway_error", "Não foi possível guardar o certificado."), { status: 502 }),
    );
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await fillAndSend(dialog);

    await waitFor(() => expect(error).toHaveBeenCalledWith("Não foi possível guardar o certificado."));
    expect(within(dialog).getByText("certificado-boasafra.pfx")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Senha do certificado")).toHaveValue("");
  });

  it("keeps the file and the password after a network failure and says so in the dialog", async () => {
    serveProfile(aFiscalProfile());
    server.use(http.post("/fiscal-profile/certificate", () => Response.error()));
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await fillAndSend(dialog);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("O envio foi interrompido. Verifique a conexão e envie o arquivo de novo.");
    expect(within(dialog).getByText("certificado-boasafra.pfx")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Senha do certificado")).toHaveValue("segredo");
    expect(within(dialog).getByRole("button", { name: "Trocar certificado" })).toBeEnabled();
  });

  it("shows the busy answer of too many uploads as a toast and lets the person try again", async () => {
    const error = vi.spyOn(notify, "error");
    serveProfile(aFiscalProfile());
    serveCertificate(() =>
      Response.json(
        errorBody("busy", "Muitos arquivos sendo enviados agora. Tente novamente em instantes."),
        { status: 503 },
      ),
    );
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await fillAndSend(dialog);

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Muitos arquivos sendo enviados agora. Tente novamente em instantes."),
    );
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(within(dialog).getByText("certificado-boasafra.pfx")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Trocar certificado" })).toBeEnabled();
  });

  it("shows the timeout answer as a toast and keeps the dialog", async () => {
    const error = vi.spyOn(notify, "error");
    serveProfile(aFiscalProfile());
    serveCertificate(() =>
      Response.json(
        errorBody("timeout", "A requisição demorou demais. Tente novamente em instantes."),
        { status: 503 },
      ),
    );
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await fillAndSend(dialog);

    await waitFor(() => expect(error).toHaveBeenCalledWith("A requisição demorou demais. Tente novamente em instantes."));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("never puts the password in a toast, whatever the refusal", async () => {
    const error = vi.spyOn(notify, "error");
    serveProfile(aFiscalProfile());
    serveCertificate(() =>
      Response.json(errorBody("too_many_requests", "Muitas tentativas. Tente novamente mais tarde."), { status: 429 }),
    );
    renderPage(<ProfilePage />);

    const { dialog } = await openReplacing();
    await fillAndSend(dialog, "senha-muito-secreta");

    await waitFor(() => expect(error).toHaveBeenCalledWith("Muitas tentativas. Tente novamente mais tarde."));
    for (const call of error.mock.calls) expect(String(call[0])).not.toContain("senha-muito-secreta");
  });
});

describe("the expiry notice of the bell after a certificate change", () => {
  it("warns before and disappears as soon as a certificate with more than 30 days is sent", async () => {
    const { set } = serveProfile(
      aFiscalProfile({ certificate: { owner: "BOA SAFRA", expires_at: "2026-10-26T20:00:00Z" } }),
    );
    serveCertificate(() => {
      const renewed = aFiscalProfile({ certificate: { owner: "NOVO TITULAR", expires_at: "2027-10-01T12:00:00Z" } });
      set(renewed);
      return Response.json({ data: renewed });
    });
    renderPage(
      <>
        <NoticeBell kind="farm" membership={{ role: "owner", permissions: [] }} />
        <ProfilePage />
      </>,
    );

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));
    expect(screen.getByRole("link", { name: /Certificado digital vencendo.*Vence em 10 dias/ })).toHaveAttribute(
      "href",
      "/fiscal/perfil?certificado=enviar",
    );
    await userEvent.keyboard("{Escape}");
    const { dialog } = await openReplacing();
    await fillAndSend(dialog);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos" }));
    expect(screen.getByText("Nenhum aviso.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Certificado digital/ })).toBeNull();
  });

  it("keeps the destructive notice for an expired certificate and drops it after a new one", async () => {
    const { set } = serveProfile(
      aFiscalProfile({ certificate: { owner: "BOA SAFRA", expires_at: "2026-10-10T12:00:00Z" } }),
    );
    serveCertificate(() => {
      const renewed = aFiscalProfile({ certificate: { owner: "NOVO TITULAR", expires_at: "2027-10-01T12:00:00Z" } });
      set(renewed);
      return Response.json({ data: renewed });
    });
    renderPage(
      <>
        <NoticeBell kind="farm" membership={{ role: "owner", permissions: [] }} />
        <ProfilePage />
      </>,
    );

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));
    expect(
      screen.getByText("Venceu em 10/10/2026. A companhia não pode emitir notas fiscais."),
    ).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await userEvent.click(await screen.findByRole("button", { name: "Enviar novo certificado" }));
    const dialog = await screen.findByRole("dialog", { name: "Trocar certificado digital" });
    await fillAndSend(dialog);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos" }));
    expect(screen.getByText("Nenhum aviso.")).toBeInTheDocument();
  });

  it("keeps the notice when the new certificate still expires within 30 days", async () => {
    const { set } = serveProfile(
      aFiscalProfile({ certificate: { owner: "BOA SAFRA", expires_at: "2026-10-20T12:00:00Z" } }),
    );
    serveCertificate(() => {
      const renewed = aFiscalProfile({ certificate: { owner: "NOVO TITULAR", expires_at: "2026-11-05T12:00:00Z" } });
      set(renewed);
      return Response.json({ data: renewed });
    });
    renderPage(
      <>
        <NoticeBell kind="farm" membership={{ role: "owner", permissions: [] }} />
        <ProfilePage />
      </>,
    );

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));
    expect(screen.getByRole("link", { name: /Certificado digital vencendo.*Vence em 4 dias/ })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    const { dialog } = await openReplacing();
    await fillAndSend(dialog);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));
    expect(
      await screen.findByRole("link", { name: /Certificado digital vencendo.*Vence em 20 dias/ }),
    ).toBeInTheDocument();
  });
});
