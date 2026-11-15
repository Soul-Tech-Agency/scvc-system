import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aMovement, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { renderPage } from "../test/helpers";
import { freezeClock, quantityBox, serveMovementForm, stepHeading } from "../test/movement-form-harness";
import { MovementFormPage } from "./movement-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const TITLE = "O saldo do produtor vai ficar negativo";
const NON_GRAIN =
  "O produtor não tem essa quantidade deste produto no estoque. Se lançar assim, o saldo dele fica negativo.";
const GRAIN =
  "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";

type Sent = Record<string, unknown>;

function refuseUnconfirmed(
  message: string,
  confirmed: (sent: Sent) => Promise<Response> | Response = () =>
    HttpResponse.json({ negative_balances: [], data: aMovement() }, { status: 201 }),
) {
  const sent: Sent[] = [];
  server.use(
    http.post("/movements", async ({ request }) => {
      const body = (await request.json()) as Sent;
      sent.push(body);
      if (body.confirm_negative_balance === true) return confirmed(body);
      return HttpResponse.json(errorBody("negative_balance_unconfirmed", message), { status: 422 });
    }),
  );
  return sent;
}

async function sendExit() {
  await stepHeading("Produto e quantidade");
  await userEvent.type(quantityBox(), "1");
  await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
}

const dialog = () => screen.findByRole("alertdialog", { name: TITLE });

describe("MovementFormPage — confirm before a partner's balance goes negative (AC-4a)", () => {
  beforeEach(() => {
    resetNavigation();
    serveMovementForm();
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it("asks with the API's message, focuses Voltar, and resends the same body confirmed", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = refuseUnconfirmed(NON_GRAIN);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1&dono=pj" });

    await sendExit();

    const confirm = await dialog();
    expect(within(confirm).getByText(NON_GRAIN)).toBeInTheDocument();
    expect(
      within(confirm).getByText("Lançar assim? Depois, faça uma transferência para ele."),
    ).toBeInTheDocument();
    await waitFor(() => expect(within(confirm).getByRole("button", { name: "Voltar" })).toHaveFocus());
    expect(sent).toHaveLength(1);
    expect(sent[0]).not.toHaveProperty("confirm_negative_balance");

    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/movimentos"));
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual({ ...sent[0], confirm_negative_balance: true });
    expect(success).toHaveBeenCalledWith("Saída registrada.");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("shows the grain wording the API sends", async () => {
    refuseUnconfirmed(GRAIN);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1&dono=pj" });

    await sendExit();

    expect(within(await dialog()).getByText(GRAIN)).toBeInTheDocument();
  });

  it.each([
    ["Voltar", () => userEvent.click(screen.getByRole("button", { name: "Voltar" }))],
    ["Esc", () => userEvent.keyboard("{Escape}")],
  ])("%s closes, keeps the form as typed, sends nothing, and focuses Quantidade", async (_, close) => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const sent = refuseUnconfirmed(NON_GRAIN);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1&dono=pj" });

    await sendExit();
    await dialog();
    await close();

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(quantityBox()).toHaveFocus());
    expect(quantityBox()).toHaveValue("1");
    expect(quantityBox()).not.toHaveAttribute("aria-invalid", "true");
    expect(screen.queryByText(NON_GRAIN)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Registrar saída" })).toBeEnabled();
    expect(sent).toHaveLength(1);
    expect(error).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows Lançando… with both buttons disabled while the confirmed request runs, and sends it once", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    const sent = refuseUnconfirmed(NON_GRAIN, async () => {
      await held;
      return HttpResponse.json({ negative_balances: [], data: aMovement() }, { status: 201 });
    });
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1&dono=pj" });

    await sendExit();
    const confirm = await dialog();
    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim" }));

    expect(await within(confirm).findByRole("button", { name: /Lançando…/ })).toBeDisabled();
    expect(within(confirm).getByRole("button", { name: "Voltar" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("alertdialog", { name: TITLE })).toBeInTheDocument();
    release();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/movimentos"));
    expect(sent).toHaveLength(2);
  });

  it("closes the dialog on another error of the confirmed request and shows it where the form does", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    refuseUnconfirmed(NON_GRAIN, () =>
      HttpResponse.json(errorBody("conflict", "Dois registros ao mesmo tempo. Tente de novo."), {
        status: 409,
      }),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1&dono=pj" });

    await sendExit();
    await userEvent.click(within(await dialog()).getByRole("button", { name: "Lançar assim" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Dois registros ao mesmo tempo. Tente de novo."));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(quantityBox()).toHaveValue("1");
    expect(screen.getByRole("button", { name: "Registrar saída" })).toBeEnabled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("puts a confirmed request's insufficient_stock under Quantidade", async () => {
    refuseUnconfirmed(NON_GRAIN, () =>
      HttpResponse.json(errorBody("insufficient_stock", "Saldo insuficiente."), { status: 422 }),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1&dono=pj" });

    await sendExit();
    await userEvent.click(within(await dialog()).getByRole("button", { name: "Lançar assim" }));

    expect(await screen.findByText("Saldo insuficiente.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(quantityBox()).toHaveFocus());
  });

  it("leaves other 422s as they were, with no dialog", async () => {
    server.use(
      http.post("/movements", () =>
        HttpResponse.json(errorBody("insufficient_stock", "Saldo insuficiente."), { status: 422 }),
      ),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=d1&dono=pj" });

    await sendExit();

    expect(await screen.findByText("Saldo insuficiente.")).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });
});
