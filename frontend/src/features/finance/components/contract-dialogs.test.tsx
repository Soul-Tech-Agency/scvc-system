import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { Contract } from "../api/contracts";
import {
  CORN_ID,
  TITLE_ID,
  WITHOUT_QUANTITY,
  aBoardPrice,
  aBrokerage,
  aContract,
  aSaleContract,
  sacks,
} from "../test/factories";
import { renderPage, serveBoardPrices, serveContract } from "../test/helpers";
import { CloseContractDialog } from "./contract-dialogs";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

async function openDialog(target: Contract): Promise<HTMLElement> {
  serveContract(() => target);
  serveBoardPrices(() => []);
  renderPage(<CloseContractDialog target={target} open onOpenChange={vi.fn()} onDone={vi.fn()} onGone={vi.fn()} />);
  return screen.findByRole("alertdialog");
}

describe("CloseContractDialog", () => {
  it.each([
    ["purchase", aContract({ missing: sacks(300) })],
    ["sale", aSaleContract({ missing: sacks(300) })],
  ])("says how much is missing from a %s contract", async (_kind, target) => {
    const dialog = await openDialog(target);

    expect(dialog).toHaveTextContent("Faltaram 300,00 sc.");
    expect(dialog).toHaveTextContent("O dono pode reabrir o contrato depois, com motivo.");
    expect(dialog).toHaveAccessibleDescription(/Faltaram 300,00/);
    expect(within(dialog).getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Cancelar",
      "Encerrar contrato",
    ]);
  });

  it("uses the singular for exactly one saca", async () => {
    const dialog = await openDialog(aContract({ missing: sacks(1) }));

    expect(dialog).toHaveTextContent("Faltou 1,00 sc.");
    expect(dialog).not.toHaveTextContent("Faltaram");
  });

  it.each([
    ["with a rest that rounds to 0,00 sc", aContract({ missing: 299 })],
    ["with nothing missing", aContract({ missing: 0 })],
    ["without a quantity", aContract(WITHOUT_QUANTITY)],
  ])("says nothing about a contract %s", async (_case, target) => {
    const dialog = await openDialog(target);

    expect(dialog).toHaveTextContent("Ele não recebe mais entregas");
    expect(dialog).not.toHaveTextContent("Faltaram");
  });
});

describe("CloseContractDialog with a percentage commission", () => {
  const target = aSaleContract({
    brokerage: aBrokerage({ rate: { kind: "percentage", value: "0.50" }, due_on: null, title_id: null }),
  });

  it.each([
    ["saves the typed date before closing", "30062026", [{ brokerage: { due_on: "2026-06-30" } }]],
    ["closes without a date", "", []],
  ])("%s", async (_case, typed, expected) => {
    const patches: unknown[] = [];
    let closed = false;
    const dialog = await openDialog(target);
    server.use(
      http.patch("/contracts/{id}", async ({ request, response }) => {
        patches.push(await request.json());
        return response(200).json({ data: target });
      }),
      http.post("/contracts/{id}/close", ({ response }) => {
        closed = true;
        return response(200).json({ data: target });
      }),
    );
    if (typed) await userEvent.type(within(dialog).getByRole("textbox", { name: /Data de pagamento ao corretor/ }), typed);
    await userEvent.click(within(dialog).getByRole("button", { name: "Encerrar contrato" }));

    await waitFor(() => expect(closed).toBe(true));
    expect(patches).toEqual(expected);
  });
});

describe("CloseContractDialog charging the difference (CON-32)", () => {
  const short = aContract({
    number: "004/2026",
    quantity: sacks(1_000),
    delivered: sacks(700),
    missing: sacks(300),
    price_per_sack: 11_000,
  });
  const lousa = aBoardPrice({ price_per_sack: 12_500 });

  function closedWith(amount: number | null): Contract {
    return {
      ...short,
      status: "closed",
      closed_at: "2026-04-02T13:00:00Z",
      shortfall:
        amount === null
          ? null
          : {
              owed_by: "partner",
              quantity: sacks(300),
              contract_price: 11_000,
              board_price: 12_500,
              suggested_amount: 450_000,
              amount,
              title_id: TITLE_ID,
            },
    };
  }

  function serveClose(...answers: (() => Response)[]): unknown[] {
    const bodies: unknown[] = [];
    server.use(
      http.post("/contracts/{id}/close", async ({ request, response }) => {
        const text = await request.text();
        bodies.push(text === "" ? null : JSON.parse(text));
        return response.untyped(answers[Math.min(bodies.length, answers.length) - 1]());
      }),
    );
    return bodies;
  }

  function Harness({ target, onDone }: { target: Contract; onDone: () => void }) {
    const [open, setOpen] = useState(true);
    return (
      <>
        <button type="button" onClick={() => setOpen(true)}>
          Abrir
        </button>
        <CloseContractDialog target={target} open={open} onOpenChange={setOpen} onDone={onDone} onGone={vi.fn()} />
      </>
    );
  }

  async function openShort({
    target = short,
    boardPrices = [lousa],
    membership,
  }: { target?: Contract; boardPrices?: (typeof lousa)[]; membership?: ReturnType<typeof restrictedTo> } = {}) {
    serveContract(() => target);
    const prices = serveBoardPrices(() => boardPrices);
    const onDone = vi.fn();
    const { queryClient } = renderPage(<Harness target={target} onDone={onDone} />, { membership });
    const dialog = await screen.findByRole("alertdialog");
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    return { dialog, prices, onDone };
  }

  const option = (dialog: HTMLElement) => within(dialog).getByRole("checkbox", { name: "Cobrar a diferença" });
  const amountOf = (dialog: HTMLElement) => within(dialog).getByRole("textbox", { name: "Valor da diferença" });
  const dueOf = (dialog: HTMLElement) => within(dialog).getByRole("textbox", { name: "Vencimento" });
  const confirmOf = (dialog: HTMLElement) => within(dialog).findByRole("button", { name: "Encerrar contrato" });
  const plain = (element: HTMLElement) => (element.textContent ?? "").replace(/\u00a0/g, " ");

  async function retype(field: HTMLElement, text: string) {
    await userEvent.clear(field);
    await userEvent.type(field, text);
  }

  it("comes unmarked, says what it creates, and closes without a charge", async () => {
    const success = vi.spyOn(notify, "success");
    const { dialog, onDone } = await openShort();
    const bodies = serveClose(() => Response.json({ data: closedWith(null) }));

    expect(option(dialog)).not.toBeChecked();
    expect(option(dialog)).toHaveAccessibleDescription("Cria uma conta a receber de Produtor A.");
    expect(within(dialog).queryByRole("textbox")).not.toBeInTheDocument();
    await userEvent.click(await confirmOf(dialog));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Contrato encerrado."));
    expect(bodies).toEqual([null]);
    expect(onDone).toHaveBeenCalledTimes(1);
  });

  it("suggests the missing sacas times the lousa less the price, and sends what was typed", async () => {
    const success = vi.spyOn(notify, "success");
    const { dialog } = await openShort();
    const bodies = serveClose(() => Response.json({ data: closedWith(400_000) }));
    await userEvent.click(option(dialog));

    expect(amountOf(dialog)).toHaveValue("4.500,00");
    expect(plain(dialog)).toContain("300,00 sc × (R$ 125,00 da lousa − R$ 110,00 do contrato)");
    expect(dialog).toHaveTextContent("Adiantamentos já pagos não são descontados aqui.");
    expect(dueOf(dialog)).toHaveValue(formatCalendarDate(todayInBrasilia()));
    await retype(amountOf(dialog), "400000");
    await retype(dueOf(dialog), "31122099");
    await userEvent.click(await confirmOf(dialog));

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        expect.stringMatching(/^Contrato encerrado\. Cobrança de R\$\s4\.000,00 criada\.$/),
      ),
    );
    expect(bodies).toEqual([{ charge: { amount: 400_000, due_on: "2099-12-31" } }]);
  });

  it.each([
    ["the lousa isn't above the price", { boardPrices: [aBoardPrice({ price_per_sack: 11_000 })] }],
    ["the lousa is below the price", { boardPrices: [aBoardPrice({ price_per_sack: 9_000 })] }],
    ["only another product has a lousa", { boardPrices: [aBoardPrice({ product_id: CORN_ID, price_per_sack: 12_500 })] }],
    ["the price is still to be fixed", { target: { ...short, pricing: "to_be_fixed", price_per_sack: null, premium: 100 } }],
    ["the person can't read the lousa", { membership: restrictedTo("contract:read", "contract:update", "title:create") }],
  ])("suggests no value when %s: it is typed", async (_case, options) => {
    const { dialog } = await openShort(options);
    const bodies = serveClose(() => Response.json({ data: closedWith(10_000) }));
    await userEvent.click(option(dialog));

    expect(amountOf(dialog)).toHaveValue("");
    expect(amountOf(dialog)).toBeValid();
    expect(amountOf(dialog)).toHaveAccessibleDescription("Informe um valor maior que zero.");
    expect(dialog).not.toHaveTextContent("da lousa");
    expect(await confirmOf(dialog)).toBeDisabled();
    await userEvent.type(amountOf(dialog), "10000");
    await userEvent.click(await confirmOf(dialog));

    await waitFor(() => expect(bodies).toEqual([{ charge: { amount: 10_000, due_on: todayInBrasilia() } }]));
  });

  it("asks for a value above zero and a due date from today on, only while it is marked", async () => {
    const { dialog } = await openShort();
    await userEvent.click(option(dialog));

    await userEvent.clear(amountOf(dialog));
    expect(amountOf(dialog)).toBeInvalid();
    expect(within(dialog).getByRole("alert")).toHaveTextContent("Informe um valor maior que zero.");
    expect(await confirmOf(dialog)).toBeDisabled();
    await userEvent.type(amountOf(dialog), "100000");
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
    expect(await confirmOf(dialog)).toBeEnabled();

    await retype(dueOf(dialog), "01012020");
    expect(dueOf(dialog)).toBeInvalid();
    expect(dueOf(dialog)).toHaveAccessibleDescription("O vencimento não pode ser antes de hoje.");
    expect(await confirmOf(dialog)).toBeDisabled();

    await userEvent.click(option(dialog));
    expect(within(dialog).queryByRole("textbox")).not.toBeInTheDocument();
    expect(await confirmOf(dialog)).toBeEnabled();
  });

  it.each([
    ["a sale contract", { target: aSaleContract({ missing: sacks(300) }) }],
    ["a difference already tolerated", { target: { ...short, tolerated: { at: "2026-04-01T12:00:00Z", by: { user_id: "u1", name: "Ana" } } } }],
    ["a difference inside the tolerance", { target: { ...short, within_tolerance: true, tolerance_percent: "30.00" } }],
    ["a contract with nothing missing", { target: { ...short, delivered: sacks(1_000), missing: 0 } }],
    ["who can't create bills", { membership: restrictedTo("contract:read", "contract:update", "board_price:read") }],
  ])("isn't offered for %s", async (_case, options) => {
    const { dialog, prices } = await openShort(options);

    expect(within(dialog).queryByRole("checkbox")).not.toBeInTheDocument();
    expect(prices.queries).toEqual([]);
  });

  it.each([
    [422, "invalid", "O vencimento não pode ser antes de hoje.", "charge.due_on"],
    [422, "invalid", "O contrato não tem diferença a cobrar.", "charge"],
    [422, "period_closed", "O mês do vencimento está fechado.", undefined],
    [409, "conflict", "O registro mudou. Atualize a página.", undefined],
  ])("keeps the dialog and what was typed when the server answers %i %s", async (status, code, message, field) => {
    const { dialog, onDone } = await openShort();
    serveClose(() => Response.json(errorBody(code, message, field), { status }));
    await userEvent.click(option(dialog));
    await retype(amountOf(dialog), "400000");
    await userEvent.click(await confirmOf(dialog));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(amountOf(dialog)).toHaveValue("4.000,00");
    expect(onDone).not.toHaveBeenCalled();
  });

  it("sends the same charge again after a lost answer and confirms the one that was saved", async () => {
    const success = vi.spyOn(notify, "success");
    const { dialog } = await openShort();
    const bodies = serveClose(
      () => HttpResponse.error(),
      () => Response.json({ data: closedWith(450_000) }),
    );
    await userEvent.click(option(dialog));
    await userEvent.click(await confirmOf(dialog));
    await waitFor(() => expect(bodies).toHaveLength(1));
    await userEvent.click(await confirmOf(dialog));

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(expect.stringMatching(/Cobrança de R\$\s4\.500,00 criada\.$/)),
    );
    expect(bodies).toHaveLength(2);
    expect(bodies[1]).toEqual(bodies[0]);
  });

  it("says that no charge was created when the contract had already been closed without one", async () => {
    const success = vi.spyOn(notify, "success");
    const error = vi.spyOn(notify, "error");
    const { dialog } = await openShort();
    serveClose(() => Response.json({ data: closedWith(null) }));
    await userEvent.click(option(dialog));
    await userEvent.click(await confirmOf(dialog));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith(
        "O contrato já estava encerrado e a cobrança não foi criada. Para cobrar, registre uma conta a receber.",
      ),
    );
    expect(success).not.toHaveBeenCalled();
  });

  it.each([
    ["typed another amount", "400000", { charge: { amount: 400_000, due_on: todayInBrasilia() } }],
    ["didn't mark the charge", null, null],
  ])("says there is already a charge when another person's stands and this one %s", async (_case, typed, sent) => {
    const success = vi.spyOn(notify, "success");
    const { dialog, onDone } = await openShort();
    const bodies = serveClose(() => Response.json({ data: closedWith(450_000) }));
    if (typed) {
      await userEvent.click(option(dialog));
      await retype(amountOf(dialog), typed);
    }
    await userEvent.click(await confirmOf(dialog));

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        expect.stringMatching(/^Contrato encerrado\. Já há uma cobrança de R\$\s4\.500,00\.$/),
      ),
    );
    expect(success).toHaveBeenCalledTimes(1);
    expect(bodies).toEqual([sent]);
    expect(onDone).toHaveBeenCalledTimes(1);
  });

  it.each([
    ["is loading", () => new Promise<never>(() => undefined), "Carregando a lousa…"],
    [
      "can't be read",
      async () => Response.json(errorBody("internal", "Erro."), { status: 500 }),
      "Não foi possível ler a lousa. Digite o valor.",
    ],
  ])("says why no value is suggested while the lousa %s", async (_case, answer, text) => {
    serveContract(() => short);
    serveBoardPrices(() => []);
    server.use(http.get("/board-prices", async ({ response }) => response.untyped(await answer())));
    renderPage(<Harness target={short} onDone={vi.fn()} />);
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(option(dialog));

    expect(await within(dialog).findByText(text)).toBeInTheDocument();
    expect(amountOf(dialog)).toHaveValue("");
    expect(amountOf(dialog)).toHaveAccessibleDescription(expect.stringContaining(text));
    await userEvent.type(amountOf(dialog), "10000");
    expect(await confirmOf(dialog)).toBeEnabled();
  });

  it("comes unmarked again, with nothing typed, each time it opens", async () => {
    const { dialog } = await openShort();
    await userEvent.click(option(dialog));
    await retype(amountOf(dialog), "400000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Abrir" }));

    const again = await screen.findByRole("alertdialog");
    expect(option(again)).not.toBeChecked();
    await userEvent.click(option(again));
    expect(amountOf(again)).toHaveValue("4.500,00");
  });

  it("is accessible on a phone with the fields open", async () => {
    setViewportWidth(320);
    const { dialog } = await openShort();
    await userEvent.click(option(dialog));

    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });
});
