import { configure, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";

import { ContactChangeDialog } from "./contact-change-dialog";

configure({ asyncUtilTimeout: 5_000 });

const TOO_MANY_ATTEMPTS = "Muitas tentativas. Tente de novo mais tarde.";

function Harness() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Abrir
      </button>
      <ContactChangeDialog
        channel="email"
        current="lauro@fazenda.com.br"
        open={open}
        onOpenChange={setOpen}
        onConfirmed={vi.fn()}
      />
    </>
  );
}

const newEmail = () => screen.getByRole("textbox", { name: "Novo e-mail" });
const codeInput = () => screen.getByRole("textbox", { name: "Código de 6 dígitos" });

async function haveCode() {
  renderWithProviders(<Harness />);
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  await userEvent.click(screen.getByRole("button", { name: "Já tenho um código" }));
}

describe("ContactChangeDialog, too many attempts", { timeout: 30_000 }, () => {
  it("keeps a 429 on the code of a person who already has one in the step's alert, with the contact typed", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    server.use(
      http.post("/auth/contact-changes", ({ response }) =>
        response(429).json(errorBody("too_many_attempts", TOO_MANY_ATTEMPTS)),
      ),
    );
    await haveCode();

    await userEvent.type(newEmail(), "nova@fazenda.com.br");
    await userEvent.type(codeInput(), "012345");

    expect(await screen.findByRole("alert")).toHaveTextContent(TOO_MANY_ATTEMPTS);
    expect(newEmail()).toHaveValue("nova@fazenda.com.br");
    expect(codeInput()).toHaveValue("012345");
    expect(screen.getByRole("dialog", { name: "Confirme o novo e-mail" })).toBeInTheDocument();
    expect(toast).not.toHaveBeenCalled();
    toast.mockRestore();
  });

  it("still keeps the old 422 of the same code in the step's alert", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    server.use(
      http.post("/auth/contact-changes", ({ response }) =>
        response(422).json(errorBody("too_many_attempts", TOO_MANY_ATTEMPTS)),
      ),
    );
    await haveCode();

    await userEvent.type(newEmail(), "nova@fazenda.com.br");
    await userEvent.type(codeInput(), "012345");

    expect(await screen.findByRole("alert")).toHaveTextContent(TOO_MANY_ATTEMPTS);
    expect(toast).not.toHaveBeenCalled();
    toast.mockRestore();
  });

  it("keeps the refusal of a new code in the step's alert as well", async () => {
    server.use(
      http.post("/me/contact-changes", ({ response }) =>
        response(429).json(errorBody("too_many_attempts", TOO_MANY_ATTEMPTS)),
      ),
    );
    await haveCode();

    await userEvent.type(newEmail(), "nova@fazenda.com.br");
    await userEvent.click(screen.getByRole("button", { name: "Pedir novo código" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(TOO_MANY_ATTEMPTS);
    expect(newEmail()).toHaveValue("nova@fazenda.com.br");
  });
});
