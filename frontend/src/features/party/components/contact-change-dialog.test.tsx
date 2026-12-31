import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";

import type { ContactChannel } from "../api/contact-changes";
import { ContactChangeDialog } from "./contact-change-dialog";

function Harness({
  channel,
  current,
  onConfirmed,
}: {
  channel: ContactChannel;
  current: string;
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
        current={current}
        open={open}
        onOpenChange={setOpen}
        onConfirmed={onConfirmed}
      />
    </>
  );
}

async function openDialog(channel: ContactChannel = "email") {
  const onConfirmed = vi.fn();
  renderWithProviders(
    <Harness
      channel={channel}
      current={channel === "email" ? "lauro@fazenda.com.br" : "+5514999991111"}
      onConfirmed={onConfirmed}
    />,
  );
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

function serveConfirm(destination = "nova@fazenda.com.br") {
  const bodies: unknown[] = [];
  server.use(
    http.post("/auth/contact-changes", async ({ request, response }) => {
      const body = await request.json();
      bodies.push(body);
      return response(200).json({
        data: { channel: "phone" in body ? "whatsapp" : "email", destination },
      });
    }),
  );
  return bodies;
}

const newEmail = () => screen.getByRole("textbox", { name: "Novo e-mail" });
const codeInput = () => screen.getByRole("textbox", { name: "Código de 6 dígitos" });

async function askCode(email = "nova@fazenda.com.br") {
  await userEvent.type(newEmail(), email);
  await userEvent.click(screen.getByRole("button", { name: "Receber código" }));
  return screen.findByRole("dialog", { name: "Confirme o novo e-mail" });
}

describe("ContactChangeDialog", { timeout: 20_000 }, () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("opens step 1 for the e-mail with the current one and the field focused", async () => {
    await openDialog();

    const dialog = screen.getByRole("dialog", { name: "Alterar e-mail" });
    expect(dialog).toHaveAccessibleDescription(
      "Enviaremos um código de 6 dígitos para o novo e-mail. O e-mail só muda depois que você digitar o código.",
    );
    expect(within(dialog).getByText("E-mail atual")).toBeInTheDocument();
    expect(within(dialog).getByText("lauro@fazenda.com.br")).toBeInTheDocument();
    expect(newEmail()).toHaveFocus();
    expect(newEmail()).toHaveAttribute("autocomplete", "off");
    expect(newEmail()).toHaveAccessibleDescription("O código será enviado por e-mail.");
    expect(
      within(dialog).getByText(
        "Ao confirmar, você sai dos outros aparelhos em que está conectado. Neste você continua.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Já tenho um código" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeInTheDocument();
  });

  it("asks for the new e-mail and refuses the current one before asking the API", async () => {
    const bodies = serveRequest();
    await openDialog();

    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));
    expect(await screen.findByText("Informe o novo e-mail.")).toBeInTheDocument();
    await userEvent.type(newEmail(), "LAURO@fazenda.com.br");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    expect(await screen.findByText("Este já é o seu contato atual.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("asks the code and moves to step 2 with the new address, the code focused", async () => {
    const bodies = serveRequest();
    await openDialog();

    const dialog = await askCode("Nova@Fazenda.com.br");

    expect(bodies).toEqual([{ email: "nova@fazenda.com.br" }]);
    expect(dialog).toHaveAccessibleDescription(
      "Enviamos um código de 6 dígitos para nova@fazenda.com.br. O código vale por 10 minutos.",
    );
    await waitFor(() => expect(codeInput()).toHaveFocus());
    expect(within(dialog).getByText("Passo 2 de 2")).toBeInTheDocument();
    expect(await within(dialog).findByText("Código pedido para nova@fazenda.com.br")).toBeInTheDocument();
    expect(within(dialog).getAllByText(/Pedir novo código em/).length).toBeGreaterThan(0);
    expect(within(dialog).getByRole("button", { name: "Corrigir o e-mail" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Confirmar e-mail" })).toBeInTheDocument();
  });

  it("shows contact_in_use under the field", async () => {
    server.use(
      http.post("/me/contact-changes", ({ response }) =>
        response(422).json(
          errorBody("contact_in_use", "Este e-mail ou telefone já está em uso por outra conta."),
        ),
      ),
    );
    await openDialog();

    await userEvent.type(newEmail(), "ana@fazenda.com.br");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    await waitFor(() =>
      expect(newEmail()).toHaveAccessibleDescription(
        "Este e-mail ou telefone já está em uso por outra conta.",
      ),
    );
    await waitFor(() => expect(newEmail()).toHaveFocus());
  });

  it("shows too many requests in an alert inside the step", async () => {
    server.use(
      http.post("/me/contact-changes", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    await openDialog();

    await userEvent.type(newEmail(), "nova@fazenda.com.br");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Muitas tentativas. Aguarde um minuto.");
    expect(newEmail()).toHaveValue("nova@fazenda.com.br");
  });

  it("confirms on the sixth digit, closes, and hands the new contact over", async () => {
    serveRequest();
    const bodies = serveConfirm();
    const onConfirmed = await openDialog();

    await askCode();
    await userEvent.type(codeInput(), "012345");

    await waitFor(() => expect(onConfirmed).toHaveBeenCalledWith("nova@fazenda.com.br"));
    expect(bodies).toEqual([{ email: "nova@fazenda.com.br", code: "012345" }]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: "Abrir" })).toHaveFocus());
  });

  it("clears a wrong code, keeps the step, and warns after the third error", async () => {
    serveRequest();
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
    await openDialog();
    await askCode();

    for (let attempt = 0; attempt < 3; attempt += 1) {
      await userEvent.type(codeInput(), "111111");
      await waitFor(() => expect(codeInput()).toHaveValue(""));
    }

    expect(
      screen.getByText("Código incorreto ou vencido. Confira os números ou peça um novo código."),
    ).toBeInTheDocument();
    expect(
      await screen.findByText("Depois de 5 erros o código deixa de valer. Peça um novo código."),
    ).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Confirme o novo e-mail" })).toBeInTheDocument();
  });

  it("says that a slow check goes on, and why the refusal took long", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const answer = Promise.withResolvers<void>();
    let received = false;
    serveRequest();
    server.use(
      http.post("/auth/contact-changes", async ({ response }) => {
        received = true;
        await answer.promise;
        return response(422).json(
          errorBody(
            "invalid_code",
            "Código incorreto ou vencido. Confira os números ou peça um novo código.",
          ),
        );
      }),
    );
    renderWithProviders(
      <Harness channel="email" current="ana@fazenda.com.br" onConfirmed={vi.fn()} />,
    );
    await user.click(screen.getByRole("button", { name: "Abrir" }));
    await user.type(newEmail(), "nova@fazenda.com.br");
    await user.click(screen.getByRole("button", { name: "Receber código" }));
    await screen.findByRole("dialog", { name: "Confirme o novo e-mail" });

    await user.type(codeInput(), "111111");
    await waitFor(() => expect(received).toBe(true));
    await act(() => vi.advanceTimersByTimeAsync(100));
    await act(() => vi.advanceTimersByTimeAsync(10_000));
    expect(codeInput()).toHaveAccessibleDescription(
      "Conferindo o código. Isso pode levar até 30 segundos.",
    );
    answer.resolve();

    await waitFor(() =>
      expect(codeInput()).toHaveAccessibleDescription(
        expect.stringContaining("A resposta demora quando há muitas tentativas com código errado."),
      ),
    );
    await waitFor(() => expect(codeInput()).toHaveFocus());
  });

  it("goes back to correct the e-mail, keeping what was typed", async () => {
    serveRequest();
    await openDialog();
    await askCode();

    await userEvent.click(screen.getByRole("button", { name: "Corrigir o e-mail" }));

    expect(screen.getByRole("dialog", { name: "Alterar e-mail" })).toBeInTheDocument();
    expect(newEmail()).toHaveValue("nova@fazenda.com.br");
    expect(screen.getByText("O código enviado antes deixa de valer.")).toBeInTheDocument();
    await waitFor(() => expect(newEmail()).toHaveFocus());
  });

  it("confirms a code the person already has, with the contact typed again", async () => {
    const requests = serveRequest();
    const bodies = serveConfirm("outra@fazenda.com.br");
    const onConfirmed = await openDialog();

    await userEvent.click(screen.getByRole("button", { name: "Já tenho um código" }));

    const dialog = screen.getByRole("dialog", { name: "Confirme o novo e-mail" });
    expect(dialog).toHaveAccessibleDescription(
      "Enviamos um código de 6 dígitos para o novo e-mail. O código vale por 10 minutos.",
    );
    expect(newEmail()).toHaveAccessibleDescription(
      "Digite o mesmo e-mail para o qual pedimos o código.",
    );
    expect(within(dialog).queryByRole("button", { name: "Corrigir o e-mail" })).not.toBeInTheDocument();
    await userEvent.type(newEmail(), "outra@fazenda.com.br");
    await userEvent.type(codeInput(), "654321");

    await waitFor(() => expect(onConfirmed).toHaveBeenCalledWith("outra@fazenda.com.br"));
    expect(bodies).toEqual([{ email: "outra@fazenda.com.br", code: "654321" }]);
    expect(requests).toEqual([]);
  });

  it("asks a new code after the wait, with the toast and the hourly limit", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const bodies = serveRequest();
    renderWithProviders(
      <Harness channel="email" current="lauro@fazenda.com.br" onConfirmed={vi.fn()} />,
    );
    await user.click(screen.getByRole("button", { name: "Abrir" }));
    await user.type(newEmail(), "nova@fazenda.com.br");
    await user.click(screen.getByRole("button", { name: "Receber código" }));
    await screen.findByRole("dialog", { name: "Confirme o novo e-mail" });

    await act(async () => {
      vi.advanceTimersByTime(61_000);
    });
    await user.click(await screen.findByRole("button", { name: "Pedir novo código" }));

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        "Pedimos um novo código. Ele pode levar alguns instantes para chegar.",
      ),
    );
    expect(bodies).toEqual([{ email: "nova@fazenda.com.br" }, { email: "nova@fazenda.com.br" }]);
    expect(
      screen.getByText("Por segurança, enviamos no máximo 5 códigos por hora para o mesmo contato e 20 por dia no mesmo aparelho ou na mesma internet."),
    ).toBeInTheDocument();
  });

  it("changes the celular with a masked phone and its own texts", async () => {
    const requests = serveRequest();
    const bodies = serveConfirm("+5514977776666");
    const onConfirmed = await openDialog("phone");

    const dialog = screen.getByRole("dialog", { name: "Alterar celular" });
    expect(dialog).toHaveAccessibleDescription(
      "Enviaremos um código de 6 dígitos por WhatsApp para o novo celular. O celular só muda depois que você digitar o código.",
    );
    expect(within(dialog).getByText("Celular atual")).toBeInTheDocument();
    expect(within(dialog).getByText("(14) 99999-1111")).toBeInTheDocument();
    const phone = screen.getByRole("textbox", { name: "Novo celular" });
    expect(phone).toHaveAccessibleDescription("O código será enviado por WhatsApp.");
    expect(phone).toHaveAttribute("autocomplete", "off");
    await userEvent.type(phone, "14977776666");
    expect(phone).toHaveValue("(14) 97777-6666");
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    const second = await screen.findByRole("dialog", { name: "Confirme o novo celular" });
    expect(second).toHaveAccessibleDescription(
      "Enviamos um código de 6 dígitos por WhatsApp para (14) 97777-6666. O código vale por 10 minutos.",
    );
    expect(within(second).getByRole("button", { name: "Corrigir o celular" })).toBeInTheDocument();
    await userEvent.type(codeInput(), "012345");

    await waitFor(() => expect(onConfirmed).toHaveBeenCalledWith("+5514977776666"));
    expect(requests).toEqual([{ phone: "+5514977776666" }]);
    expect(bodies).toEqual([{ phone: "+5514977776666", code: "012345" }]);
  });

  it("starts again from step 1 when reopened", async () => {
    serveRequest();
    await openDialog();
    await askCode();

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: "Abrir" })).toHaveFocus());
    await userEvent.click(screen.getByRole("button", { name: "Abrir" }));

    expect(screen.getByRole("dialog", { name: "Alterar e-mail" })).toBeInTheDocument();
    expect(newEmail()).toHaveValue("");
  });
});
