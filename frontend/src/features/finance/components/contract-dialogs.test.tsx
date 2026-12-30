import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { Contract } from "../api/contracts";
import { WITHOUT_QUANTITY, aBrokerage, aContract, aSaleContract, sacks } from "../test/factories";
import { renderPage, serveContract } from "../test/helpers";
import { CloseContractDialog } from "./contract-dialogs";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

async function openDialog(target: Contract): Promise<HTMLElement> {
  serveContract(() => target);
  renderPage(<CloseContractDialog target={target} open onOpenChange={vi.fn()} onDone={vi.fn()} onGone={vi.fn()} />);
  return screen.findByRole("alertdialog");
}

describe("CloseContractDialog", () => {
  it.each([
    ["purchase", aContract({ missing: sacks(300) })],
    ["sale", aSaleContract({ missing: sacks(300) })],
  ])("says how much is missing from a %s contract and offers no charge", async (_kind, target) => {
    const dialog = await openDialog(target);

    expect(dialog).toHaveTextContent("Faltaram 300,00 sc.");
    expect(dialog).toHaveTextContent("O dono pode reabrir o contrato depois, com motivo.");
    expect(dialog).toHaveAccessibleDescription(/Faltaram 300,00/);
    expect(within(dialog).getAllByRole("button").map((button) => button.textContent)).toEqual([
      "Cancelar",
      "Encerrar contrato",
    ]);
    expect(within(dialog).queryByRole("checkbox")).not.toBeInTheDocument();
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
