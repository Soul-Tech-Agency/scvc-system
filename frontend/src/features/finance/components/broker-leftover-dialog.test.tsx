import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { aBrokerage, aTitle, anInstallment } from "../test/factories";
import { renderPage } from "../test/helpers";
import { BrokerLeftoverDialog } from "./broker-leftover-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

it("passes what is left to the new broker, with a reason", async () => {
  const bill = aTitle({ installments: [anInstallment({ open: 70_000 })] });
  server.use(
    http.get("/titles/{id}", ({ response }) =>
      response(200).json({ data: { ...bill, partner_payment_account: null, shareholder_mark: null } }),
    ),
  );
  const answer = vi.fn();
  renderPage(
    <BrokerLeftoverDialog
      brokerage={aBrokerage({ rate: { kind: "fixed", value: 100_000 }, title_has_settlements: true })}
      name="Valdemar"
      replacing
      onAnswer={answer}
    />,
  );

  await userEvent.click(await screen.findByRole("radio", { name: "Passar para o novo corretor" }));
  await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Saiu");
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

  expect(answer).toHaveBeenCalledWith({ keeps: 30_000, reason: "Saiu", passes: 70_000 });
});

it("sends the choice to pay the current broker too", async () => {
  const bill = aTitle({ installments: [anInstallment({ open: 70_000 })] });
  server.use(
    http.get("/titles/{id}", ({ response }) =>
      response(200).json({ data: { ...bill, partner_payment_account: null, shareholder_mark: null } }),
    ),
  );
  const answer = vi.fn();
  renderPage(
    <BrokerLeftoverDialog
      brokerage={aBrokerage({ rate: { kind: "fixed", value: 100_000 }, title_has_settlements: true })}
      name="Valdemar"
      replacing={false}
      onAnswer={answer}
    />,
  );

  await screen.findByRole("radio", { name: "Pagar ao corretor atual" });
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

  expect(answer).toHaveBeenCalledWith({ keeps: 100_000, reason: "Pagar ao corretor atual", passes: null });
});
