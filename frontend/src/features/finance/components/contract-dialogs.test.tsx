import { screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import type { Contract } from "../api/contracts";
import { WITHOUT_QUANTITY, aContract, aSaleContract, sacks } from "../test/factories";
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
    expect(dialog).toHaveTextContent("Esta ação não pode ser desfeita.");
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
