import { configure, screen, waitFor } from "@testing-library/react";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { movementKeys } from "@/lib/records/movements";
import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { aMovement, aStockBalance } from "@/test/factories";
import { resetNavigation, router } from "@/test/navigation";
import {
  choose,
  describeConfirmedRetries,
  describeRegisterRetries,
  finished,
  hold,
  lose,
  open,
  press,
  serveRegister,
  type,
  type RegisterCase,
} from "@/test/register-retries";

import { harvestCostKeys } from "../api/harvests";
import { freezeClock, serveMovementForm, stepHeading } from "../test/movement-form-harness";
import { MovementFormPage } from "./movement-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const page = (
  <NuqsTestingAdapter hasMemory searchParams="?tipo=exit">
    <MovementFormPage />
  </NuqsTestingAdapter>
);

const movement: RegisterCase = {
  path: "/movements",
  data: { negative_balances: [], data: aMovement() },
  page,
  submit: "Registrar saída",
  done: "Saída registrada.",
  link: { name: "Ver movimentos (abre em outra aba)", href: "/estoque/movimentos" },
  detail: "/estoque/movimentos",
  list: "/estoque/movimentos",
  another: "Registrar e adicionar outro",
  steps: true,
  confirmation: { flag: "confirm_negative_balance", code: "negative_balance_unconfirmed", button: "Lançar assim" },
  refreshed: [movementKeys.lists(), stockBalanceKeys.all, harvestCostKeys.all],
  serve: () => serveMovementForm(),
  fill: async () => {
    const step = await screen.findByRole("heading", { level: 2 });
    if (step.textContent !== "Produto e quantidade") await press("Continuar");
    await stepHeading("Produto e quantidade");
    await choose("Produto", "Diesel S10");
    await type("Quantidade", "10");
  },
  edit: () => type("Quantidade", "11"),
};

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
  freezeClock();
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describeRegisterRetries([movement]);
describeConfirmedRetries(movement);

it("keeps the suggested harvest when the balances change after a lost answer", async () => {
  let newest = 2_000_000;
  serveMovementForm({
    balances: () => [
      aStockBalance({ harvest_id: "h1", harvest_name: "Soja 2025/26", quantity: 8_000_000 }),
      aStockBalance({ harvest_id: "h2", harvest_name: "Soja 2026/27", quantity: newest }),
    ],
  });
  const world = serveRegister(movement.path, movement.data);
  open(page);
  await stepHeading("Produto e quantidade");
  await choose("Produto", "Soja");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
  await type("Quantidade", "10");
  newest = 0;
  await lose(world, movement.submit);
  await screen.findByText(/^Disponível: 0/);
  await press(movement.submit);
  await finished(movement);
  expect(world.sent[1]).toEqual(world.sent[0]);
});

it("tells the refusal in a toast when the form was left before the confirmation was asked", async () => {
  movement.serve();
  const world = serveRegister(movement.path, movement.data, movement.confirmation);
  world.needsConfirmation = true;
  const error = vi.spyOn(notify, "error");
  const release = hold(world);
  const view = open(page);
  await movement.fill();
  await press(movement.submit);
  await waitFor(() => expect(world.sent).toHaveLength(1));
  view.unmount();
  release();
  await waitFor(() => expect(error).toHaveBeenCalledWith("Confirme para registrar."));
  expect(world.saved.size).toBe(0);
  expect(router.push).not.toHaveBeenCalled();
});
