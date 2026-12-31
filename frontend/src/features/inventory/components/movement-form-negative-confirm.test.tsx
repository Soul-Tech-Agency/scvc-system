import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aMovement, aMovementLine, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import { freezeClock, quantityBox, serveMovementForm, stepHeading } from "../test/movement-form-harness";
import type { ErrorBalance } from "../lib/error-balance";
import { MovementFormPage } from "./movement-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const TITLE = "O saldo do produtor vai ficar negativo";
const NON_GRAIN =
  "O produtor não tem essa quantidade deste produto no estoque. Se lançar assim, o saldo dele fica negativo.";
const GRAIN =
  "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";
const GRAIN_QUESTION = "Lançar assim? Depois, transfira grão para ele.";
const PRODUCT_QUESTION = "Lançar assim? Depois, transfira o produto para ele.";

type Sent = Record<string, unknown>;

function refuseUnconfirmed(
  message: string,
  confirmed: (sent: Sent) => Promise<Response> | Response = () =>
    HttpResponse.json({ negative_balances: [], data: aMovement() }, { status: 201 }),
  balance?: ErrorBalance,
) {
  const sent: Sent[] = [];
  server.use(
    http.post("/movements", async ({ request }) => {
      const body = (await request.json()) as Sent;
      sent.push(body);
      if (body.confirm_negative_balance === true) return confirmed(body);
      const { error } = errorBody("negative_balance_unconfirmed", message);
      return HttpResponse.json({ error: balance ? { ...error, balance } : error }, { status: 422 });
    }),
  );
  return sent;
}

async function sendExit(quantity = "1", button = "Registrar saída") {
  await stepHeading("Produto e quantidade");
  await userEvent.type(quantityBox(), quantity);
  await userEvent.click(screen.getAllByRole("button", { name: button })[0]!);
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
    expect(within(confirm).getByText(PRODUCT_QUESTION)).toBeInTheDocument();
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

const GRAIN_EXIT = "?tipo=exit&produto=p1&dono=pj&safra=h1";
const JOAO = { owner_id: "pj", owner_name: "João da Silva" };
const COMPANY = { owner_id: null, owner_name: null };

const soybean: ErrorBalance = {
  index: 0,
  line: 0,
  product_id: "p1",
  owner_id: "pj",
  harvest_id: "h1",
  unit: "kilogram",
  current: 8_000_000,
  resulting: -2_000_000,
};

function leaves(owner: typeof JOAO | typeof COMPANY, quantity: number | null) {
  return () =>
    HttpResponse.json(
      {
        negative_balances: [{ product_id: "p1", owner_id: owner.owner_id, harvest_id: "h1", quantity }],
        data: aMovement({
          kind: "exit",
          origin: "manual",
          origin_id: null,
          transfer_purpose: null,
          lines: [aMovementLine({ line: 0, product_id: "p1", ...owner, harvest_id: "h1", quantity: -10_000_000 })],
        }),
      },
      { status: 201 },
    );
}

async function ownerNamed() {
  await waitFor(() =>
    expect(screen.getByRole("combobox", { name: "De quem é o estoque" })).toHaveTextContent("João da Silva"),
  );
}

async function confirmIt() {
  await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Lançar assim" }));
}

describe("MovementFormPage — the balance an exit leaves, before and after it is registered", () => {
  beforeEach(() => {
    resetNavigation();
    serveMovementForm();
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it.each([
    [
      "grain in sacas and quilos, with its harvest",
      GRAIN_EXIT,
      "10000",
      soybean,
      "O saldo de João da Silva em Soja na safra Soja 2025/26 vai ficar em −33,33 sc (−2.000 kg).",
    ],
    [
      "grain without a harvest",
      "?tipo=exit&produto=p1&dono=pj&safra=sem-safra",
      "1000",
      { ...soybean, harvest_id: null, current: 500_000, resulting: -500_000 },
      "O saldo de João da Silva em Soja sem safra vai ficar em −8,33 sc (−500 kg).",
    ],
    [
      "another product in its own unit",
      "?tipo=exit&produto=d1&dono=pj",
      "5000",
      { ...soybean, product_id: "d1", harvest_id: null, unit: "liter" as const, current: 3_000_000 },
      "O saldo de João da Silva em Diesel S10 vai ficar em −2.000 L.",
    ],
  ])("asks with the balance the API says it will leave: %s", async (_, searchParams, quantity, balance, text) => {
    const sent = refuseUnconfirmed(GRAIN, undefined, balance);
    renderPage(<MovementFormPage />, { searchParams });
    await stepHeading("Produto e quantidade");
    await ownerNamed();

    await sendExit(quantity);

    const confirm = await dialog();
    expect(within(confirm).getByText(text)).toBeInTheDocument();
    expect(
      within(confirm).getByText(balance.product_id === "d1" ? PRODUCT_QUESTION : GRAIN_QUESTION),
    ).toBeInTheDocument();
    expect(within(confirm).queryByText(GRAIN)).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    expect(sent).toHaveLength(1);
  });

  it("asks with the API's message when it doesn't say the balance", async () => {
    refuseUnconfirmed(GRAIN, leaves(JOAO, null), { ...soybean, current: null, resulting: null });
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementFormPage />, {
      searchParams: GRAIN_EXIT,
      membership: restrictedTo("stock_entry_exit:create", "product:read", "harvest:read", "partner:read"),
    });

    await sendExit("10000");

    expect(within(await dialog()).getByText(GRAIN)).toBeInTheDocument();
    await confirmIt();
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Movimento registrado. O saldo de João da Silva ficou negativo."),
    );
  });

  it("says the balance the API left, also in the form cleared for another", async () => {
    refuseUnconfirmed(GRAIN, leaves(JOAO, -2_000_000), soybean);
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementFormPage />, { searchParams: GRAIN_EXIT });

    await sendExit("10000", "Registrar e adicionar outro");
    await confirmIt();

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        "Movimento registrado. O saldo de João da Silva ficou em −33,33\u00a0sc.",
      ),
    );
    expect(
      await screen.findByText(
        /^Movimento registrado\. O saldo de João da Silva ficou em −33,33 sc\. Formulário limpo\./,
      ),
    ).toBeInTheDocument();
  });

  it("says it of the company's own grain", async () => {
    refuseUnconfirmed("", leaves(COMPANY, -2_000_000), { ...soybean, owner_id: null });
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1&safra=h1" });

    await sendExit("10000");
    await confirmIt();

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        "Movimento registrado. O estoque da companhia ficou em −33,33\u00a0sc.",
      ),
    );
  });
});
