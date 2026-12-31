import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { aBrokerage, aCommission, aTitle, anInstallment } from "../test/factories";
import { renderPage, serveCommissions, serveTitle } from "../test/helpers";
import { BrokerLeftoverDialog, type Leftover } from "./broker-leftover-dialog";

const byRate = vi.hoisted((): { offered: boolean | null } => ({ offered: null }));

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("../lib/brokerage", async (importOriginal) => {
  const original = await importOriginal<typeof import("../lib/brokerage")>();
  return {
    ...original,
    get LEFTOVER_BY_RATE_OFFERED() {
      return byRate.offered ?? original.LEFTOVER_BY_RATE_OFFERED;
    },
  };
});

beforeEach(() => {
  byRate.offered = null;
});

const fixed = { kind: "fixed", value: 100_000 };
const perSack = { kind: "per_sack", value: 10 };
const percentage = { kind: "percentage", value: "0.50" };

function aBill(amount: number, open: number) {
  return aTitle({ amount, installments: [anInstallment({ amount, settled: amount - open, open })] });
}

function ask(rate: { kind: string; value: number | string }, newCommission: string | null = null) {
  const answer = vi.fn<(answer: Leftover) => void>();
  renderPage(
    <BrokerLeftoverDialog
      brokerage={aBrokerage({ rate, title_has_settlements: true })}
      name="Valdemar"
      newCommission={newCommission}
      onAnswer={answer}
    />,
  );
  return answer;
}

it("passes what is left to the new broker, beside his own commission, with a reason", async () => {
  serveTitle(() => aBill(100_000, 70_000));
  const answer = ask(fixed, "R$ 1.000,00 por este contrato");

  await userEvent.click(await screen.findByRole("radio", { name: "Passar para o novo corretor" }));
  expect(
    screen.getByText("O corretor novo recebe R$ 700,00 além da comissão dele: R$ 1.000,00 por este contrato."),
  ).toBeInTheDocument();
  await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Saiu");
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

  await waitFor(() => expect(answer).toHaveBeenCalledWith({ keeps: 30_000, reason: "Saiu", passes: 70_000 }));
});

it("sends the choice to pay the current broker too, with what an earlier one passed to him", async () => {
  serveTitle(() => aBill(104_000, 70_000));
  const answer = ask(fixed);

  await screen.findByRole("radio", { name: "Pagar ao corretor atual" });
  expect(screen.queryByRole("radio", { name: "Passar para o novo corretor" })).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

  expect(answer).toHaveBeenCalledWith({ keeps: 104_000, reason: "Pagar ao corretor atual", passes: null });
});

it.each([
  ["per saca", perSack],
  ["a percentage", percentage],
])("asks the same of a commission %s, from the total of the bill", async (_, rate) => {
  serveTitle(() => aBill(9_575, 4_575));
  serveCommissions(() => []);
  const answer = ask(rate, "R$ 0,12 por saca de cada venda");

  expect(await screen.findByText("Valdemar ainda tem R$ 45,75 a receber neste contrato.")).toBeInTheDocument();
  expect(
    screen.getByText(
      "Vale só para o que já foi ganho. O corretor novo recebe a comissão dele nas cargas com data a partir de hoje.",
    ),
  ).toBeInTheDocument();
  await userEvent.click(screen.getByRole("radio", { name: "Não pagar" }));
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  expect(screen.getByText("Informe o motivo.")).toBeInTheDocument();
  expect(answer).not.toHaveBeenCalled();

  await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Combinado");
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await waitFor(() => expect(answer).toHaveBeenCalledWith({ keeps: 5_000, reason: "Combinado", passes: null }));
});

it.each([
  ["per saca", perSack],
  ["a percentage", percentage],
])("sends no amount to pay the current broker of a commission %s, so a load that enters meanwhile stays his", async (_, rate) => {
  serveTitle(() => aBill(10_000, 6_000));
  serveCommissions(() => []);
  const answer = ask(rate, "R$ 0,12 por saca de cada venda");

  expect(await screen.findByRole("radio", { name: "Pagar ao corretor atual" })).toBeChecked();
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

  expect(answer).toHaveBeenCalledWith("keep");
});

it("shows what is left now when a load enters while the window is open, and passes that amount", async () => {
  let bill = aBill(10_000, 6_000);
  serveTitle(() => bill);
  const answer = ask(perSack, "R$ 0,12 por saca de cada venda");

  await userEvent.click(await screen.findByRole("radio", { name: "Passar para o novo corretor" }));
  await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Saiu");
  bill = aBill(15_000, 11_000);
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

  expect(
    await screen.findByText("O valor que falta mudou enquanto você escolhia. Confira e continue."),
  ).toBeInTheDocument();
  expect(await screen.findByText("Valdemar ainda tem R$ 110,00 a receber neste contrato.")).toBeInTheDocument();
  expect(answer).not.toHaveBeenCalled();

  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await waitFor(() => expect(answer).toHaveBeenCalledWith({ keeps: 4_000, reason: "Saiu", passes: 11_000 }));
});

it("sends nothing when the bill can't be read again", async () => {
  serveTitle(() => aBill(10_000, 6_000));
  const answer = ask(perSack);

  await userEvent.click(await screen.findByRole("radio", { name: "Não pagar" }));
  await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Saiu");
  server.use(
    http.get("/titles/{id}", ({ response }) => response(500).json(errorBody("internal", "Erro inesperado."))),
  );
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

  expect(await screen.findByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  expect(answer).not.toHaveBeenCalled();
});

it.each([
  ["per saca", perSack],
  ["a percentage", percentage],
])("only says what is left of a commission %s while the choice is not offered", async (_, rate) => {
  byRate.offered = false;
  serveTitle(() => aBill(9_575, 4_575));
  serveCommissions(() => []);
  const answer = ask(rate, "R$ 0,12 por saca de cada venda");

  expect(
    await screen.findByText("Valdemar ainda tem R$ 45,75 a receber neste contrato. Ele continua com esse valor."),
  ).toBeInTheDocument();
  expect(screen.queryByRole("radio")).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  expect(answer).toHaveBeenCalledWith("keep");
});

it.each([
  [false, "Ele continua com esse valor. As entregas que esperam preço não estão nesse valor e continuam com Valdemar."],
  [true, "As entregas que esperam preço não estão nesse valor, e a escolha vale também para elas."],
])("says that the loads waiting for a price are not in the amount (choice offered: %s)", async (offered, text) => {
  byRate.offered = offered;
  serveTitle(() => aBill(9_575, 4_575));
  const commissions = serveCommissions(() => [aCommission({ status: "pending", value: null })]);
  ask(percentage);

  expect(
    await screen.findByText(`Valdemar ainda tem R$ 45,75 a receber neste contrato. ${text}`),
  ).toBeInTheDocument();
  expect(screen.queryAllByText("Vale só para o que já foi ganho.")).toHaveLength(offered ? 1 : 0);
  expect(commissions.queries[0]?.get("status")).toBe("pending");
  expect(commissions.queries[0]?.get("brokerage_id")).toBe(aBrokerage().id);
});

it("has nothing to choose when he received everything", async () => {
  serveTitle(() => aBill(9_575, 0));
  const answer = ask(perSack);

  await screen.findByText("Valdemar ainda tem R$ 0,00 a receber neste contrato.");
  expect(screen.queryByRole("radio")).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  expect(answer).toHaveBeenCalledWith("keep");
});

it("says that the bill could not be read, and reads it again", async () => {
  let fails = true;
  server.use(
    http.get("/titles/{id}", ({ response }) =>
      fails
        ? response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação."))
        : response(200).json({ data: aBill(9_575, 4_575) }),
    ),
  );
  ask(fixed);

  expect(await screen.findByText("Você não tem permissão para esta ação.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Continuar" })).toBeDisabled();
  fails = false;
  await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
  await waitFor(() => expect(screen.getAllByRole("radio")).toHaveLength(2));
});
