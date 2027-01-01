import { screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { resetNavigation } from "@/test/navigation";

import { aLoadBill } from "../test/contract-advances";
import { TITLE_ID, aPurchase, aSale, aSaleAllocation } from "../test/factories";
import { renderPage, serveTitle } from "../test/helpers";
import { OperationReverse, reverseTargetOf } from "./operation-reverse";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const MOVEMENT_ID = "01960000-0000-7000-8000-0000000004a1";
const settled = { title_id: TITLE_ID, title_has_settlements: true };

beforeEach(() => resetNavigation());

async function openFor(target: ReturnType<typeof reverseTargetOf>) {
  const { queries } = serveTitle(() => aLoadBill({ settled_amount: 4_800_000, advance_amount: 2_000_000 }));
  renderPage(<OperationReverse target={target} onClose={() => undefined} />);
  return { dialog: await screen.findByRole("alertdialog"), queries };
}

describe("undoing a load whose bill had an advance deducted", () => {
  it("says what goes back to the contract, and asks for nothing first", async () => {
    const purchase = aPurchase({ ...settled, title_settled_amount: 2_000_000, title_advance_amount: 2_000_000 });
    const { dialog, queries } = await openFor(reverseTargetOf("purchase", purchase, MOVEMENT_ID));
    expect(within(dialog).getByRole("status")).toHaveTextContent(
      "R$ 20.000,00 voltam para o adiantamento do contrato.",
    );
    expect(dialog).not.toHaveTextContent("Estorne a baixa antes");
    expect(queries).toHaveLength(0);
  });

  it("asks to undo first what was paid, without counting the deducted part", async () => {
    const purchase = aPurchase({ ...settled, title_settled_amount: 4_800_000, title_advance_amount: 2_000_000 });
    const { dialog } = await openFor(reverseTargetOf("purchase", purchase, MOVEMENT_ID));
    expect(
      await within(dialog).findByText(/^A conta a pagar desta compra tem baixa de R\$\s28\.000,00\. Estorne a baixa antes/),
    ).toBeInTheDocument();
    expect(dialog).not.toHaveTextContent("voltam para o adiantamento");
  });

  it("adds up the parts of a divided sale", async () => {
    const part = { title_settled_amount: 300_000, title_advance_amount: 300_000 };
    const sale = aSale({
      contract_id: null,
      title_id: null,
      allocations: [
        aSaleAllocation({ id: "p1", title_id: "t1", ...part }),
        aSaleAllocation({ id: "p2", title_id: "t2", ...part }),
      ],
    });
    const { dialog } = await openFor(reverseTargetOf("sale", sale, MOVEMENT_ID));
    expect(within(dialog).getByRole("status")).toHaveTextContent("R$ 6.000,00 voltam para o adiantamento do contrato.");
  });
});
