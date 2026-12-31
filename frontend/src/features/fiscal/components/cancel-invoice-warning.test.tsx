import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { renderInCompany } from "@/test/render";

import { CANCEL_TEXTS, CancelInvoiceDialog } from "./cancel-invoice-dialog";

const props = { invoiceId: "i1", number: "12", open: true, onOpenChange: () => {}, onChanged: () => {}, onCanceled: () => {} };

describe("CancelInvoiceDialog warning", () => {
  it("says the sale stays and links to it", () => {
    renderInCompany(<CancelInvoiceDialog {...props} sale={{ href: "/financeiro/vendas/s1" }} />);
    expect(screen.getByRole("dialog")).toHaveAccessibleDescription(expect.stringContaining(CANCEL_TEXTS.keepsSale));
    expect(screen.getByRole("link", { name: CANCEL_TEXTS.seeSale })).toHaveAttribute("href", "/financeiro/vendas/s1");
  });

  it("says nothing about a sale for a note that has none", () => {
    renderInCompany(<CancelInvoiceDialog {...props} sale={null} />);
    expect(screen.queryByText(CANCEL_TEXTS.keepsSale)).not.toBeInTheDocument();
  });
});
