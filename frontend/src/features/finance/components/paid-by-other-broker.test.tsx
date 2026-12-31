import { screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";

import { aTitle } from "../test/factories";
import { renderPage } from "../test/helpers";
import { PaidByOtherDialog } from "./paid-by-other-dialogs";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

it("warns that the buyer has not paid when someone else's card pays the broker", async () => {
  const title = { ...aTitle({ kind: "payable", origin: "brokerage" }), contract_sales_open_amount: 123_456 };
  renderPage(<PaidByOtherDialog open onOpenChange={vi.fn()} onDone={vi.fn()} title={title} companyId={undefined} />);

  expect(await screen.findByText(/O comprador ainda não pagou: R\$\s1\.234,56/)).toBeInTheDocument();
});
