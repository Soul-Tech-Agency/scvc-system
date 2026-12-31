import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";

import type { ContactChannel } from "../api/contact-changes";
import { ContactChangeDialog } from "./contact-change-dialog";

configure({ asyncUtilTimeout: 5_000 });

const CURRENT = { email: "lauro@fazenda.com.br", phone: "+5514999991111" } as const;

function Harness({
  channel,
  onConfirmed,
}: {
  channel: ContactChannel;
  onConfirmed: (destination: string) => void;
}) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Abrir
      </button>
      <ContactChangeDialog
        channel={channel}
        current={CURRENT[channel]}
        open={open}
        onOpenChange={setOpen}
        onConfirmed={onConfirmed}
      />
    </>
  );
}

async function openDialog(channel: ContactChannel = "email") {
  const onConfirmed = vi.fn();
  renderWithProviders(<Harness channel={channel} onConfirmed={onConfirmed} />);
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  return onConfirmed;
}

function serveRequest() {
  const bodies: unknown[] = [];
  server.use(
    http.post("/me/contact-changes", async ({ request, response }) => {
      const body = await request.json();
      bodies.push(body);
      return response(202).json({
        data: {
          id: "cc1",
          channel: "email" in body ? "email" : "whatsapp",
          destination: "email" in body ? body.email : body.phone,
          created_at: "2026-10-15T10:00:00Z",
        },
      });
    }),
  );
  return bodies;
}

const newEmail = () => screen.getByRole("textbox", { name: "Novo e-mail" });
const newPhone = () => screen.getByRole("textbox", { name: "Novo celular" });
const codeInput = () => screen.getByRole("textbox", { name: "Código de 6 dígitos" });

async function askEmailCode(email = "nova@fazenda.com.br") {
  await userEvent.type(newEmail(), email);
  await userEvent.click(screen.getByRole("button", { name: "Receber código" }));
  return screen.findByRole("dialog", { name: "Confirme o novo e-mail" });
}

describe("ContactChangeDialog, step 1", { timeout: 30_000 }, () => {
  it("refuses the current celular typed with its mask before asking the API", async () => {
    const bodies = serveRequest();
    await openDialog("phone");

    await userEvent.type(newPhone(), "14999991111");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    expect(await screen.findByText("Este já é o seu contato atual.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("asks for the celular with DDD, and to check one that cannot exist", async () => {
    await openDialog("phone");

    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));
    expect(await screen.findByText("Informe o celular com DDD.")).toBeInTheDocument();
    await userEvent.type(newPhone(), "0499999999");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));
    expect(
      await screen.findByText("Confira o telefone. Exemplo: (14) 99999-9999."),
    ).toBeInTheDocument();
  });

  it("asks to check an e-mail without a domain", async () => {
    await openDialog();

    await userEvent.type(newEmail(), "nova@");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    expect(
      await screen.findByText("Confira o e-mail. Exemplo: nome@empresa.com.br."),
    ).toBeInTheDocument();
  });

  it("shows the API's refusal of the current contact under the field", async () => {
    server.use(
      http.post("/me/contact-changes", ({ response }) =>
        response(422).json(errorBody("contact_unchanged", "Este já é o seu contato atual.")),
      ),
    );
    await openDialog();

    await userEvent.type(newEmail(), "outro@fazenda.com.br");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    await waitFor(() =>
      expect(newEmail()).toHaveAccessibleDescription("Este já é o seu contato atual."),
    );
    await waitFor(() => expect(newEmail()).toHaveFocus());
  });

  it("puts a 422 invalid of the e-mail under the field", async () => {
    server.use(
      http.post("/me/contact-changes", ({ response }) =>
        response(422).json(errorBody("invalid", "E-mail inválido.", "email")),
      ),
    );
    await openDialog();

    await userEvent.type(newEmail(), "nova@fazenda.com.br");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    await waitFor(() => expect(newEmail()).toHaveAccessibleDescription("E-mail inválido."));
  });

  it("puts a 422 invalid of the phone under the field", async () => {
    server.use(
      http.post("/me/contact-changes", ({ response }) =>
        response(422).json(errorBody("invalid", "Telefone inválido.", "phone")),
      ),
    );
    await openDialog("phone");

    await userEvent.type(newPhone(), "14977776666");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    await waitFor(() => expect(newPhone()).toHaveAccessibleDescription("Telefone inválido."));
  });

  it("shows a network failure in an alert and keeps what was typed", async () => {
    server.use(http.post("/me/contact-changes", () => HttpResponse.error()));
    await openDialog();

    await userEvent.type(newEmail(), "nova@fazenda.com.br");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    expect(newEmail()).toHaveValue("nova@fazenda.com.br");
    expect(screen.getByRole("dialog", { name: "Alterar e-mail" })).toBeInTheDocument();
  });

  it("shows a server failure in a toast and keeps the step", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    server.use(
      http.post("/me/contact-changes", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    await openDialog();

    await userEvent.type(newEmail(), "nova@fazenda.com.br");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(newEmail()).toHaveValue("nova@fazenda.com.br");
  });

  it("leaves an ended session to the shell, with no alert and no toast", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    server.use(
      http.post("/me/contact-changes", ({ response }) =>
        response(401).json(
          errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
        ),
      ),
    );
    await openDialog();

    await userEvent.type(newEmail(), "nova@fazenda.com.br");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    await waitFor(() => expect(screen.getByRole("button", { name: "Receber código" })).toBeEnabled());
    expect(error).not.toHaveBeenCalled();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(newEmail()).toHaveValue("nova@fazenda.com.br");
  });

  it("names the pending state and blocks a second request", async () => {
    let calls = 0;
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/me/contact-changes", async ({ response }) => {
        calls += 1;
        await gate;
        return response(202).json({
          data: {
            id: "cc1",
            channel: "email",
            destination: "nova@fazenda.com.br",
            created_at: "2026-10-15T10:00:00Z",
          },
        });
      }),
    );
    await openDialog();

    await userEvent.type(newEmail(), "nova@fazenda.com.br{Enter}");
    expect(await screen.findByRole("button", { name: "Pedindo código…" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Cancelar" })).toBeDisabled();
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Alterar e-mail" })).toBeInTheDocument();
    release();

    await screen.findByRole("dialog", { name: "Confirme o novo e-mail" });
    expect(calls).toBe(1);
  });

  it("closes with Esc and with Cancelar, without asking the API", async () => {
    const bodies = serveRequest();
    await openDialog();

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    expect(bodies).toEqual([]);
  });

  it("takes the focus to the opener when the dialog closes", async () => {
    await openDialog();

    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.getByRole("button", { name: "Abrir" })).toHaveFocus());
  });
});

describe("ContactChangeDialog, step 2", { timeout: 30_000 }, () => {
  it("shows too many requests while confirming in an alert and keeps the dialog", async () => {
    serveRequest();
    server.use(
      http.post("/auth/contact-changes", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    await openDialog();
    await askEmailCode();

    await userEvent.type(codeInput(), "012345");

    expect(await screen.findByRole("alert")).toHaveTextContent("Muitas tentativas. Aguarde um minuto.");
    expect(screen.getByRole("dialog", { name: "Confirme o novo e-mail" })).toBeInTheDocument();
  });

  it("keeps too many attempts (429) in the step's alert, not in a toast", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveRequest();
    server.use(
      http.post("/auth/contact-changes", ({ response }) =>
        response(429).json(
          errorBody("too_many_attempts", "Muitas tentativas. Tente de novo mais tarde."),
        ),
      ),
    );
    await openDialog();
    await askEmailCode();

    await userEvent.type(codeInput(), "012345");

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Muitas tentativas. Tente de novo mais tarde.",
    );
    expect(screen.getByRole("dialog", { name: "Confirme o novo e-mail" })).toBeInTheDocument();
    expect(toast).not.toHaveBeenCalled();
    toast.mockRestore();
  });

  it("shows a network failure while confirming and lets the person try again", async () => {
    serveRequest();
    let fail = true;
    server.use(
      http.post("/auth/contact-changes", ({ response }) =>
        fail
          ? HttpResponse.error()
          : response(200).json({ data: { channel: "email", destination: "nova@fazenda.com.br" } }),
      ),
    );
    const onConfirmed = await openDialog();
    await askEmailCode();

    await userEvent.type(codeInput(), "012345");
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    expect(codeInput()).toHaveValue("012345");
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Confirmar e-mail" }));

    await waitFor(() => expect(onConfirmed).toHaveBeenCalledWith("nova@fazenda.com.br"));
  });

  it("blocks the incomplete code with the message of the code field", async () => {
    serveRequest();
    await openDialog();
    await askEmailCode();

    await userEvent.type(codeInput(), "012");
    await userEvent.click(screen.getByRole("button", { name: "Confirmar e-mail" }));

    expect(await screen.findByText("Digite os 6 números do código.")).toBeInTheDocument();
  });

  it("names the pending state while the code is checked", async () => {
    serveRequest();
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/auth/contact-changes", async ({ response }) => {
        await gate;
        return response(200).json({ data: { channel: "email", destination: "nova@fazenda.com.br" } });
      }),
    );
    await openDialog();
    await askEmailCode();

    await userEvent.type(codeInput(), "012345");

    expect(await screen.findByRole("button", { name: "Confirmando…" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Cancelar" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Confirme o novo e-mail" })).toBeInTheDocument();
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("goes back to step 1 for the celular and keeps the typed number", async () => {
    serveRequest();
    await openDialog("phone");

    await userEvent.type(newPhone(), "14977776666");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));
    await screen.findByRole("dialog", { name: "Confirme o novo celular" });
    await userEvent.click(screen.getByRole("button", { name: "Corrigir o celular" }));

    expect(screen.getByRole("dialog", { name: "Alterar celular" })).toBeInTheDocument();
    expect(newPhone()).toHaveValue("(14) 97777-6666");
    expect(screen.getByText("O código enviado antes deixa de valer.")).toBeInTheDocument();
  });

  it("asks a new code for the corrected e-mail, not the old one", async () => {
    const bodies = serveRequest();
    await openDialog();
    await askEmailCode("errada@fazenda.com.br");

    await userEvent.click(screen.getByRole("button", { name: "Corrigir o e-mail" }));
    await userEvent.clear(newEmail());
    await userEvent.type(newEmail(), "certa@fazenda.com.br");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    const dialog = await screen.findByRole("dialog", { name: "Confirme o novo e-mail" });
    expect(dialog).toHaveAccessibleDescription(
      "Enviamos um código de 6 dígitos para certa@fazenda.com.br. O código vale por 10 minutos.",
    );
    expect(bodies).toEqual([{ email: "errada@fazenda.com.br" }, { email: "certa@fazenda.com.br" }]);
  });
});

describe("ContactChangeDialog, a code the person already has", { timeout: 30_000 }, () => {
  async function haveCode(channel: ContactChannel = "email") {
    const onConfirmed = await openDialog(channel);
    await userEvent.click(screen.getByRole("button", { name: "Já tenho um código" }));
    return onConfirmed;
  }

  it("asks for the contact before sending the code", async () => {
    const confirms: unknown[] = [];
    server.use(
      http.post("/auth/contact-changes", async ({ request, response }) => {
        confirms.push(await request.json());
        return response(200).json({ data: { channel: "email", destination: "x@fazenda.com.br" } });
      }),
    );
    await haveCode();

    await userEvent.type(codeInput(), "012345");

    expect(await screen.findByText("Informe o novo e-mail.")).toBeInTheDocument();
    expect(confirms).toEqual([]);
    expect(screen.getByRole("dialog", { name: "Confirme o novo e-mail" })).toBeInTheDocument();
  });

  it("refuses the current e-mail in this variant too", async () => {
    await haveCode();

    await userEvent.type(newEmail(), "lauro@fazenda.com.br");
    await userEvent.type(codeInput(), "012345");

    expect(await screen.findByText("Este já é o seu contato atual.")).toBeInTheDocument();
  });

  it("clears a wrong code and keeps the contact typed", async () => {
    server.use(
      http.post("/auth/contact-changes", ({ response }) =>
        response(422).json(
          errorBody(
            "invalid_code",
            "Código incorreto ou vencido. Confira os números ou peça um novo código.",
          ),
        ),
      ),
    );
    await haveCode();

    await userEvent.type(newEmail(), "nova@fazenda.com.br");
    await userEvent.type(codeInput(), "111111");

    await waitFor(() => expect(codeInput()).toHaveValue(""));
    expect(newEmail()).toHaveValue("nova@fazenda.com.br");
    expect(
      screen.getByText("Código incorreto ou vencido. Confira os números ou peça um novo código."),
    ).toBeInTheDocument();
  });

  it("confirms a celular code with the contact masked and sends it with +55", async () => {
    const confirms: unknown[] = [];
    server.use(
      http.post("/auth/contact-changes", async ({ request, response }) => {
        confirms.push(await request.json());
        return response(200).json({ data: { channel: "whatsapp", destination: "+5514977776666" } });
      }),
    );
    const onConfirmed = await haveCode("phone");

    const dialog = screen.getByRole("dialog", { name: "Confirme o novo celular" });
    expect(dialog).toHaveAccessibleDescription(
      "Enviamos um código de 6 dígitos por WhatsApp para o novo celular. O código vale por 10 minutos.",
    );
    expect(newPhone()).toHaveAccessibleDescription(
      "Digite o mesmo celular para o qual pedimos o código.",
    );
    await userEvent.type(newPhone(), "14977776666");
    expect(newPhone()).toHaveValue("(14) 97777-6666");
    await userEvent.type(codeInput(), "654321");

    await waitFor(() => expect(onConfirmed).toHaveBeenCalledWith("+5514977776666"));
    expect(confirms).toEqual([{ phone: "+5514977776666", code: "654321" }]);
  });

  it("focuses the contact when a new code is asked without it", async () => {
    const bodies = serveRequest();
    await haveCode();

    await userEvent.click(screen.getByRole("button", { name: "Pedir novo código" }));

    expect(await screen.findByText("Informe o novo e-mail.")).toBeInTheDocument();
    await waitFor(() => expect(newEmail()).toHaveFocus());
    expect(bodies).toEqual([]);
  });

  it("asks a new code for the contact typed", async () => {
    const bodies = serveRequest();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    await haveCode();

    await userEvent.type(newEmail(), "nova@fazenda.com.br");
    await userEvent.click(screen.getByRole("button", { name: "Pedir novo código" }));

    await waitFor(() => expect(bodies).toEqual([{ email: "nova@fazenda.com.br" }]));
    expect(success).toHaveBeenCalled();
  });

  it("stays open while a new code is asked", async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.post("/me/contact-changes", async ({ response }) => {
        await gate;
        return response(202).json({
          data: { id: "cc1", channel: "email", destination: "nova@fazenda.com.br", created_at: "2026-10-15T10:00:00Z" },
        });
      }),
    );
    await haveCode();

    await userEvent.type(newEmail(), "nova@fazenda.com.br");
    await userEvent.click(screen.getByRole("button", { name: "Pedir novo código" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Cancelar" })).toBeDisabled());
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Confirme o novo e-mail" })).toBeInTheDocument();
    release();

    await waitFor(() => expect(screen.getByRole("button", { name: "Cancelar" })).toBeEnabled());
  });

  it("shows the API's refusal of an e-mail in use when a new code is asked", async () => {
    server.use(
      http.post("/me/contact-changes", ({ response }) =>
        response(422).json(
          errorBody("contact_in_use", "Este e-mail ou telefone já está em uso por outra conta."),
        ),
      ),
    );
    await haveCode();

    await userEvent.type(newEmail(), "ana@fazenda.com.br");
    await userEvent.click(screen.getByRole("button", { name: "Pedir novo código" }));

    await waitFor(() =>
      expect(newEmail()).toHaveAccessibleDescription(
        "Este e-mail ou telefone já está em uso por outra conta.",
      ),
    );
  });

  it("has no link to correct the contact, since the field is already there", async () => {
    await haveCode();

    const dialog = screen.getByRole("dialog", { name: "Confirme o novo e-mail" });
    expect(within(dialog).queryByRole("button", { name: "Corrigir o e-mail" })).not.toBeInTheDocument();
    expect(newEmail()).toBeVisible();
  });
});
