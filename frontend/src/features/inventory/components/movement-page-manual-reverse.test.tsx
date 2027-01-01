import { configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { plantingCostKeys } from "@/lib/records/farming-keys";
import { harvestClosingKeys } from "@/lib/records/finance-keys";
import { WAITING_LOADS_KEY } from "@/lib/records/waiting-loads";
import { aCompany, aMovement, aMovementLine, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { createTestQueryClient, restrictedTo } from "@/test/render";

import { harvestCostKeys } from "../api/harvests";
import { renderPage } from "../test/helpers";
import { MovementPage } from "./movement-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const nb = (text: string) => text.replace(/ (sc|kg|L)\b/g, "\u00a0$1");

const HARVEST = "01960000-0000-7000-8000-0000000000f1";
const OTHER_HARVEST = "01960000-0000-7000-8000-0000000000f9";
const PARTNER = "01960000-0000-7000-8000-0000000000b1";

const scoreExit = aMovement({
  id: "m1",
  kind: "exit",
  origin: "manual",
  origin_id: null,
  transfer_purpose: null,
  used_in_harvest_id: HARVEST,
  used_in_harvest_name: "Soja 2026/27",
  reason: "Uso na Soja 2026/27",
  lines: [
    aMovementLine({
      product_name: "Score Flexi",
      category: "agrochemical",
      subcategory: "fungicide",
      unit: "liter",
      harvest_id: null,
      harvest_name: null,
      quantity: -10_000,
      cost: -261_543,
    }),
  ],
});

const partnerIncrease = aMovement({
  id: "m2",
  kind: "adjustment",
  origin: "manual",
  origin_id: null,
  transfer_purpose: null,
  lines: [
    aMovementLine({
      owner_id: PARTNER,
      owner_name: "Magno Filho",
      harvest_id: HARVEST,
      harvest_name: "Soja 2025/26",
      quantity: 48_315_620,
    }),
  ],
});

const companyIncrease = aMovement({
  ...partnerIncrease,
  id: "m3",
  lines: [aMovementLine({ owner_id: null, owner_name: null, harvest_id: HARVEST, quantity: 10_000_000 })],
});

const withdrawal = aMovement({
  ...scoreExit,
  id: "m4",
  used_in_harvest_id: null,
  used_in_harvest_name: null,
  lines: [aMovementLine({ owner_id: PARTNER, owner_name: "Magno Filho", quantity: -6_000_000 })],
});

const loss = aMovement({ ...scoreExit, id: "m5", kind: "loss" });

function serveMovement(movement = scoreExit) {
  server.use(http.get("/movements/{id}", ({ response }) => response(200).json({ data: movement })));
}

type Sent = { bodies: string[] };

function serveReverse(answer: (body: string, count: number) => Response | Promise<Response>): Sent {
  const sent: Sent = { bodies: [] };
  server.use(
    http.post("/movements/{id}/reverse", async ({ request }) => {
      const body = await request.text();
      sent.bodies.push(body);
      return answer(body, sent.bodies.length);
    }),
  );
  return sent;
}

function ok(movement = scoreExit, negative_balances: unknown[] = []) {
  return HttpResponse.json({ data: { ...movement, reversed_by_id: "r1" }, negative_balances });
}

function refusal(status: number, error: Record<string, unknown>) {
  return HttpResponse.json({ error: { field: null, ...error } }, { status });
}

function negativeRefusal() {
  return refusal(422, {
    code: "negative_balance_unconfirmed",
    field: "lines.0.quantity",
    message: "O saldo de Magno Filho fica negativo.",
    balance: {
      index: 0,
      line: 0,
      product_id: "p",
      owner_id: PARTNER,
      harvest_id: HARVEST,
      unit: "kilogram",
      current: 21_902_960,
      resulting: -26_412_660,
    },
  });
}

async function openDialog(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: "Estornar" }));
  return screen.findByRole("dialog", { name });
}

describe("MovementPage, estorno of a manual movement", () => {
  beforeEach(() => resetNavigation());

  it("shows what is undone, starts in Motivo, and sends no body without a reason", async () => {
    serveMovement();
    const sent = serveReverse(() => ok());
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    expect(dialog).toHaveAccessibleDescription(
      "O estoque volta ao que era antes. O movimento original continua no histórico e um movimento de estorno é criado. O custo sai da safra Soja 2026/27.",
    );
    const summary = within(dialog).getByRole("region", { name: "O que é desfeito" });
    expect(within(summary).getByText("Produto").nextSibling).toHaveTextContent("Score Flexi");
    expect(within(summary).getByText("Dono").nextSibling).toHaveTextContent("Estoque da companhia");
    expect(within(summary).getByText("Quantidade").nextSibling).toHaveTextContent("10 L voltam ao estoque");
    expect(within(summary).getByText("Custo").nextSibling).toHaveTextContent("R$ 2.615,43");
    expect(within(summary).getByText("Usado na safra").nextSibling).toHaveTextContent("Soja 2026/27");
    const reason = within(dialog).getByRole("textbox", { name: /Motivo do estorno/ });
    await waitFor(() => expect(reason).toHaveFocus());
    expect(within(dialog).getByText("0/200")).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Saída estornada."));
    expect(sent.bodies).toEqual([""]);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(await screen.findByRole("link", { name: "Ver o estorno" })).toHaveAttribute(
      "href",
      "/estoque/movimentos/r1",
    );
    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });

  it("sends the trimmed reason, keeps Enter from sending, and turns pasted line breaks into spaces", async () => {
    serveMovement();
    const sent = serveReverse(() => ok());
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    const reason = within(dialog).getByRole("textbox", { name: /Motivo do estorno/ });
    await userEvent.type(reason, "  Saída lançada por engano{Enter}");
    expect(sent.bodies).toEqual([]);
    reason.focus();
    await userEvent.paste("\nvai\tpelas aplicações");
    expect(reason).toHaveValue("  Saída lançada por engano vai pelas aplicações");

    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(sent.bodies).toHaveLength(1));
    expect(JSON.parse(sent.bodies[0] ?? "")).toEqual({ reason: "Saída lançada por engano vai pelas aplicações" });
  });

  it("refuses a reason over 200 characters before sending, and shows the API's reason error under the field", async () => {
    serveMovement();
    const sent = serveReverse(() =>
      refusal(422, { code: "invalid", field: "reason", message: "O motivo tem caracteres inválidos." }),
    );
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    const reason = within(dialog).getByRole("textbox", { name: /Motivo do estorno/ });
    fireEvent.change(reason, { target: { value: "a".repeat(201) } });
    expect(within(dialog).getByText("201/200")).toHaveClass("text-destructive");
    expect(within(dialog).getByText("Limite de 200 caracteres atingido.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByText("Use no máximo 200 caracteres.")).toBeInTheDocument();
    expect(sent.bodies).toEqual([]);

    fireEvent.change(reason, { target: { value: "ok" } });
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByText("O motivo tem caracteres inválidos.")).toBeInTheDocument();
    expect(reason).toHaveAttribute("aria-invalid", "true");
    await waitFor(() => expect(reason).toHaveFocus());
  });

  it("names a loss and an increase adjustment in the title and the body", async () => {
    serveMovement(loss);
    const first = renderPage(<MovementPage id="m5" />);
    await openDialog("Estornar a perda de Score Flexi?");
    first.unmount();

    serveMovement(companyIncrease);
    renderPage(<MovementPage id="m3" />);
    const dialog = await openDialog("Estornar o ajuste de Soja?");
    expect(dialog).toHaveAccessibleDescription(
      "O ajuste tinha aumentado o saldo: ao estornar, essa quantidade sai do estoque. O movimento original continua no histórico e um movimento de estorno é criado.",
    );
    const summary = within(dialog).getByRole("region", { name: "O que é desfeito" });
    expect(within(summary).getByText("Quantidade").nextSibling).toHaveTextContent("10.000 kg");
    expect(within(summary).getByText("Quantidade").nextSibling).toHaveTextContent("saem do estoque");
    expect(within(summary).queryByText("Custo")).toBeNull();
    expect(within(summary).getByText("Safra").nextSibling).toHaveTextContent("Soja 2025/26");
  });

  it("tells that finance undoes a withdrawal of a producer", async () => {
    serveMovement(withdrawal);
    renderPage(<MovementPage id="m4" />);

    const dialog = await openDialog("Estornar a saída de Soja?");
    expect(dialog).toHaveAccessibleDescription(
      expect.stringContaining("O financeiro cancela a retirada e a conta a receber da taxa dela."),
    );
  });

  it("says nothing of a fee on a farm, which charges none", async () => {
    serveMovement(withdrawal);
    renderPage(<MovementPage id="m4" />, { company: aCompany({ kind: "farm" }) });

    const dialog = await openDialog("Estornar a saída de Soja?");
    expect(dialog).toHaveAccessibleDescription(expect.stringMatching(/O financeiro cancela a retirada\.$/));
    expect(dialog).not.toHaveTextContent("taxa");
  });

  it("confirms a partner's negative balance, resends with the flag and the same reason, and toasts the balance", async () => {
    serveMovement(partnerIncrease);
    const sent = serveReverse((body) =>
      !body.includes("confirm_negative_balance")
        ? refusal(422, {
            code: "negative_balance_unconfirmed",
            field: "lines.0.quantity",
            message: "O saldo de Magno Filho em Soja, safra Soja 2025/26, fica negativo: −26.412,66 kg. Confirme para estornar assim.",
            balance: {
              index: 0,
              line: 0,
              product_id: partnerIncrease.lines[0]?.product_id,
              owner_id: PARTNER,
              harvest_id: HARVEST,
              unit: "kilogram",
              current: 21_902_960,
              resulting: -26_412_660,
            },
          })
        : ok(partnerIncrease, [
            { product_id: "p", owner_id: PARTNER, harvest_id: HARVEST, quantity: -26_412_660 },
          ]),
    );
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="m2" />);

    const dialog = await openDialog("Estornar o ajuste de Soja?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Motivo do estorno/ }), "Desfaz o ajuste");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    const step = await screen.findByRole("dialog", { name: "O saldo do produtor vai ficar negativo" });
    expect(step).toHaveAccessibleDescription(
      nb(
        "O saldo de Magno Filho em Soja na safra Soja 2025/26 vai ficar em −440,21 sc (−26.412,66 kg). Estornar assim? Depois, transfira grão para ele.",
      ),
    );
    await waitFor(() => expect(within(step).getByRole("button", { name: "Voltar" })).toHaveFocus());

    await userEvent.click(within(step).getByRole("button", { name: "Voltar" }));
    const back = await screen.findByRole("dialog", { name: "Estornar o ajuste de Soja?" });
    expect(within(back).getByRole("textbox", { name: /Motivo do estorno/ })).toHaveValue("Desfaz o ajuste");
    await waitFor(() => expect(within(back).getByRole("button", { name: "Estornar" })).toHaveFocus());

    await userEvent.click(within(back).getByRole("button", { name: "Estornar" }));
    const again = await screen.findByRole("dialog", { name: "O saldo do produtor vai ficar negativo" });
    expect(sent.bodies).toHaveLength(2);
    await userEvent.click(within(again).getByRole("button", { name: "Estornar assim" }));

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(nb("Ajuste estornado. O saldo de Magno Filho ficou em −440,21 sc.")),
    );
    expect(JSON.parse(sent.bodies[2] ?? "")).toEqual({ reason: "Desfaz o ajuste", confirm_negative_balance: true });
    expect(JSON.parse(sent.bodies[0] ?? "")).toEqual({ reason: "Desfaz o ajuste" });
  });

  it("asks with the API's message when the balance numbers are hidden, and says only that it went negative", async () => {
    serveMovement(partnerIncrease);
    serveReverse((_, count) =>
      count === 1
        ? refusal(422, {
            code: "negative_balance_unconfirmed",
            message: "O saldo de Magno Filho fica negativo.",
            balance: {
              index: 0,
              line: 0,
              product_id: "p",
              owner_id: PARTNER,
              harvest_id: HARVEST,
              unit: "kilogram",
              current: null,
              resulting: null,
            },
          })
        : ok(partnerIncrease, [{ product_id: "p", owner_id: PARTNER, harvest_id: HARVEST, quantity: null }]),
    );
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="m2" />, { membership: restrictedTo("movement:read", "movement:create") });

    const dialog = await openDialog("Estornar o ajuste de Soja?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    const step = await screen.findByRole("dialog", { name: "O saldo do produtor vai ficar negativo" });
    expect(step).toHaveAccessibleDescription(
      "O saldo de Magno Filho fica negativo. Estornar assim? Depois, transfira grão para ele.",
    );
    await userEvent.click(within(step).getByRole("button", { name: "Estornar assim" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Ajuste estornado. O saldo de Magno Filho ficou negativo."));
  });

  it("goes back to the first step with the closing refusal when Estornar assim is refused", async () => {
    serveMovement(partnerIncrease);
    const sent = serveReverse((body) =>
      body.includes("confirm_negative_balance")
        ? refusal(422, {
            code: "harvest_closing_in_force",
            harvest_id: OTHER_HARVEST,
            message: "A safra Soja 2025/26 está fechada. Reabra o fechamento da safra antes de estornar este movimento.",
          })
        : negativeRefusal(),
    );
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    renderPage(<MovementPage id="m2" />);

    const dialog = await openDialog("Estornar o ajuste de Soja?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Motivo do estorno/ }), "Desfaz o ajuste");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    const step = await screen.findByRole("dialog", { name: "O saldo do produtor vai ficar negativo" });
    await userEvent.click(within(step).getByRole("button", { name: "Estornar assim" }));

    const back = await screen.findByRole("dialog", { name: "Estornar o ajuste de Soja?" });
    const alert = await within(back).findByRole("alert");
    expect(alert).toHaveTextContent("A safra Soja 2025/26 está fechada.");
    expect(within(alert).getByRole("link", { name: "Ver a safra" })).toHaveAttribute(
      "href",
      `/estoque/safras/${OTHER_HARVEST}`,
    );
    expect(within(back).getByRole("textbox", { name: /Motivo do estorno/ })).toHaveValue("Desfaz o ajuste");
    await waitFor(() => expect(within(back).getByRole("button", { name: "Estornar" })).toHaveFocus());
    expect(error).not.toHaveBeenCalled();
    expect(JSON.parse(sent.bodies[1] ?? "")).toEqual({ reason: "Desfaz o ajuste", confirm_negative_balance: true });
  });

  it("goes back to the first step on Escape in the negative step, with the reason kept", async () => {
    serveMovement(partnerIncrease);
    const sent = serveReverse(() => negativeRefusal());
    renderPage(<MovementPage id="m2" />);

    const dialog = await openDialog("Estornar o ajuste de Soja?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Motivo do estorno/ }), "Desfaz o ajuste");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    const step = await screen.findByRole("dialog", { name: "O saldo do produtor vai ficar negativo" });
    await waitFor(() => expect(within(step).getByRole("button", { name: "Voltar" })).toHaveFocus());

    await userEvent.keyboard("{Escape}");

    const back = await screen.findByRole("dialog", { name: "Estornar o ajuste de Soja?" });
    expect(within(back).getByRole("textbox", { name: /Motivo do estorno/ })).toHaveValue("Desfaz o ajuste");
    await waitFor(() => expect(within(back).getByRole("button", { name: "Estornar" })).toHaveFocus());
    expect(sent.bodies).toHaveLength(1);
  });

  it("shows the company stock refusal with today's and the resulting balance, and no confirmation", async () => {
    serveMovement(companyIncrease);
    serveReverse(() =>
      refusal(422, {
        code: "insufficient_stock",
        field: "lines.0.quantity",
        message: "Saldo insuficiente no estoque da companhia.",
        balance: {
          index: 0,
          line: 0,
          product_id: "p",
          owner_id: null,
          harvest_id: HARVEST,
          unit: "kilogram",
          current: 4_000_000,
          resulting: -6_000_000,
        },
      }),
    );
    const scroll = vi.spyOn(Element.prototype, "scrollIntoView");
    renderPage(<MovementPage id="m3" />);

    const dialog = await openDialog("Estornar o ajuste de Soja?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Saldo insuficiente no estoque da companhia.");
    expect(alert).toHaveTextContent("O estoque já não tem a quantidade que este ajuste adicionou.");
    expect(alert).toHaveTextContent(
      "Hoje: 66,67 sc (4.000 kg). Depois do estorno ficaria em −100,00 sc (−6.000 kg).",
    );
    expect(screen.queryByRole("button", { name: "Estornar assim" })).toBeNull();
    expect(within(dialog).getByRole("button", { name: "Estornar" })).toBeEnabled();
    expect(scroll.mock.contexts).toContain(alert.parentElement);
  });

  it("keeps a closing in force inside the dialog with the harvest link from error.harvest_id", async () => {
    serveMovement();
    serveReverse(() =>
      refusal(422, {
        code: "harvest_closing_in_force",
        harvest_id: OTHER_HARVEST,
        message: "A safra Soja 2026/27 está fechada. Reabra o fechamento da safra antes de estornar este movimento.",
      }),
    );
    renderPage(<MovementPage id="m1" />, {
      membership: restrictedTo("movement:read", "movement:create", "finance_report:read", "harvest:read"),
    });

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A safra Soja 2026/27 está fechada.");
    expect(alert).toHaveTextContent("Só o dono da companhia pode reabrir o fechamento.");
    expect(within(alert).getByRole("link", { name: "Ver a safra" })).toHaveAttribute(
      "href",
      `/estoque/safras/${OTHER_HARVEST}`,
    );
    expect(within(dialog).getByRole("button", { name: "Estornar" })).toBeEnabled();
  });

  it("falls back to the movement's harvest for the link, and hides it without harvest:read and finance_report:read", async () => {
    serveMovement();
    serveReverse(() =>
      refusal(422, { code: "harvest_closing_in_force", message: "A safra Soja 2026/27 está fechada." }),
    );
    const first = renderPage(<MovementPage id="m1" />);
    let dialog = await openDialog("Estornar a saída de Score Flexi?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    let alert = await within(dialog).findByRole("alert");
    expect(within(alert).getByRole("link", { name: "Ver a safra" })).toHaveAttribute(
      "href",
      `/estoque/safras/${HARVEST}`,
    );
    expect(alert).not.toHaveTextContent("Só o dono");
    first.unmount();

    for (const permission of ["harvest:read", "finance_report:read"]) {
      const view = renderPage(<MovementPage id="m1" />, {
        membership: restrictedTo("movement:read", "movement:create", permission),
      });
      dialog = await openDialog("Estornar a saída de Score Flexi?");
      await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
      alert = await within(dialog).findByRole("alert");
      expect(within(alert).queryByRole("link")).toBeNull();
      view.unmount();
    }
  });

  it.each([
    ["already_reversed", "Este movimento já foi estornado."],
    ["is_reversal", "Um estorno não pode ser estornado."],
    ["not_reversible", "Este movimento não pode ser estornado."],
  ])("shows %s, reads the movement again, and leaves only Fechar", async (reason, message) => {
    let reads = 0;
    let reversedElsewhere = false;
    server.use(
      http.get("/movements/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: reversedElsewhere ? { ...scoreExit, reversed_by_id: "r1" } : scoreExit });
      }),
    );
    serveReverse(() => {
      reversedElsewhere = reason === "already_reversed";
      return refusal(422, { code: "movement_not_reversible", reason, message });
    });
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    await waitFor(() => expect(reads).toBeGreaterThan(1));
    expect(within(dialog).queryByRole("button", { name: "Estornar" })).toBeNull();
    await userEvent.click(within(dialog).getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    if (reversedElsewhere) {
      expect(await screen.findByText("Estornado")).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "Ver o estorno" })).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
    }
  });

  it("links to the ticket that the exit covers, and leaves only Fechar", async () => {
    const message = "Esta saída cobre o ticket 1234. Desfaça o “Não lançar” do ticket antes.";
    serveMovement();
    serveReverse(() =>
      refusal(422, {
        code: "exit_covers_ticket",
        message,
        details: [
          { path: "ticket_id", message: "t1" },
          { path: "scale_code", message: "1234" },
        ],
      }),
    );
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).getByRole("link", { name: "Ver o ticket 1234" })).toHaveAttribute("href", "/balanca/tickets/t1");
    expect(within(dialog).queryByRole("button", { name: "Estornar" })).toBeNull();
  });

  it("names the conta that still has a baixa, links to it, and leaves only Fechar", async () => {
    const message = "Conta \"Retirada\": A conta já tem baixas. Estorne as baixas antes.";
    serveMovement();
    serveReverse(() =>
      refusal(422, {
        code: "title_has_settlements",
        message,
        details: [
          { path: "title_id", message: "c1" },
          { path: "title_kind", message: "receivable" },
        ],
      }),
    );
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).getByRole("link", { name: "Ver a conta a receber" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-receber/c1",
    );
    expect(within(dialog).queryByRole("button", { name: "Estornar" })).toBeNull();
  });

  it("says that the sale of the exit has a note, links to it, and leaves only Fechar", async () => {
    const message = "A nota fiscal 1203 desta venda está autorizada. Cancele a nota antes de desfazer a venda.";
    serveMovement();
    serveReverse(() =>
      refusal(422, {
        code: "sale_invoiced",
        message,
        details: [
          { path: "invoice_id", message: "n1" },
          { path: "invoice_number", message: "1203" },
        ],
      }),
    );
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).getByRole("link", { name: "Ver a nota 1203" })).toHaveAttribute("href", "/fiscal/notas/n1");
    expect(within(dialog).queryByRole("button", { name: "Estornar" })).toBeNull();
  });

  it("keeps the reason on a lost connection and lets the person try again", async () => {
    serveMovement();
    serveReverse(() => HttpResponse.error());
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    const reason = within(dialog).getByRole("textbox", { name: /Motivo do estorno/ });
    await userEvent.type(reason, "Engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    expect(reason).toHaveValue("Engano");
    expect(within(dialog).getByRole("button", { name: "Estornar" })).toBeEnabled();
  });

  it("closes on a conflict with a toast and reads the movement again", async () => {
    let reads = 0;
    server.use(
      http.get("/movements/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: scoreExit });
      }),
    );
    serveReverse(() => HttpResponse.json(errorBody("conflict", "O movimento foi estornado ao mesmo tempo."), { status: 409 }));
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("O movimento foi estornado ao mesmo tempo."));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(reads).toBeGreaterThan(1));
  });

  it("shows Estornando… and disables the field and both buttons while the API works", async () => {
    serveMovement();
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    serveReverse(async () => {
      await gate;
      return ok();
    });
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="m1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    expect(await within(dialog).findByRole("button", { name: "Estornando…" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    expect(within(dialog).getByRole("textbox", { name: /Motivo do estorno/ })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("invalidates the harvest costs, the planting costs, the harvest closings and the waiting loads after an estorno", async () => {
    serveMovement();
    serveReverse(() => ok());
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const queryClient = createTestQueryClient();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    renderPage(<MovementPage id="m1" />, { queryClient });

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    const keys = invalidate.mock.calls.map(([filters]) => filters?.queryKey);
    expect(keys).toContainEqual(harvestCostKeys.all);
    expect(keys).toContainEqual(plantingCostKeys.all);
    expect(keys).toContainEqual(harvestClosingKeys.all);
    expect(keys).toContainEqual(WAITING_LOADS_KEY);
  });

  it("shows no Estornar without movement:create and says who can", async () => {
    serveMovement();
    renderPage(<MovementPage id="m1" />, { membership: restrictedTo("movement:read") });

    expect(
      await screen.findByText(
        "Quem pode registrar movimentos pode estornar este movimento. O estoque volta ao que era e o movimento original continua no histórico.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
  });

  it.each([
    ["ticket", "exit"],
    ["field_application", "exit"],
    ["harvest_closing", "adjustment"],
  ] as const)("offers no estorno for origin %s", async (origin, kind) => {
    serveMovement({ ...scoreExit, origin, origin_id: "o1", kind });
    renderPage(<MovementPage id="m1" />);

    expect(await screen.findByRole("heading", { level: 1 })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
  });
});
