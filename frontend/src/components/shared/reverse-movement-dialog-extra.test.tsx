import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import { renderInCompany } from "@/test/render";

import { ReverseMovementDialog } from "./reverse-movement-dialog";

function Harness({ extra }: { extra?: string }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Abrir
      </button>
      <ReverseMovementDialog
        open={open}
        onOpenChange={setOpen}
        movementId="01960000-0000-7000-8000-000000000999"
        record="input_purchase"
        productName={null}
        extra={extra}
      />
    </>
  );
}

describe("ReverseMovementDialog extra line", () => {
  it("adds the page's line after what the financeiro does", async () => {
    renderInCompany(<Harness extra="O pedido 012/2026 volta para «Falta lançar»." />);

    await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
    const dialog = screen.getByRole("alertdialog");

    const description = within(dialog).getByText(/Todas as entradas desta compra/).parentElement;
    expect(description?.lastElementChild).toHaveTextContent("O pedido 012/2026 volta para «Falta lançar».");
  });

  it("has no extra line by default", async () => {
    renderInCompany(<Harness />);

    await userEvent.click(screen.getByRole("button", { name: "Abrir" }));

    expect(screen.queryByText(/Falta lançar/)).not.toBeInTheDocument();
  });
});
