import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { aContract, aSaleContract, aWithdrawal, sacks, someSettings } from "../test/factories";
import { renderPage, serveContractLinks, serveContracts } from "../test/helpers";
import { ContractLinkDialog } from "./contract-link-dialog";
import { WithdrawalFeeDialog } from "./withdrawal-fee-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const pending = aWithdrawal({ status: "pending", charge: null, title_id: null });

beforeEach(() => resetNavigation());

describe("the fee of a withdrawal", () => {
  function openFee(withdrawal = pending) {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.get("/finance/settings", async ({ response }) => {
        await gate;
        return response(200).json({ data: someSettings({ drying_cleaning_fee_per_sack: 80 }) });
      }),
    );
    renderPage(<WithdrawalFeeDialog open onOpenChange={() => undefined} withdrawal={withdrawal} />, {
      company: aCompany({ kind: "grain_merchant" }),
    });
    return release;
  }

  const feeField = () => screen.findByRole("textbox", { name: "Taxa de secagem e limpeza" });

  it("is replaced by what is typed when the default fills the field in focus", async () => {
    const release = openFee();
    const fee = await feeField();
    await waitFor(() => expect(fee).toHaveFocus());
    release();
    await waitFor(() => expect(fee).toHaveValue("0,80"));
    await userEvent.keyboard("1");
    expect(fee).toHaveValue("0,01");
  });

  it("is replaced by what is typed after a click on the default", async () => {
    openFee()();
    const fee = await feeField();
    await waitFor(() => expect(fee).toHaveValue("0,80"));
    await userEvent.click(fee);
    await userEvent.keyboard("125");
    expect(fee).toHaveValue("1,25");
  });

  it("is replaced by what is typed when the withdrawal already has one", async () => {
    openFee(aWithdrawal({ status: "priced", charge: { fee_per_sack: 300, value: 90_000 } }))();
    const fee = await feeField();
    await waitFor(() => expect(fee).toHaveFocus());
    expect(fee).toHaveValue("3,00");
    await userEvent.keyboard("1");
    expect(fee).toHaveValue("0,01");
  });

  it("stays as typed, or cleared, when the default arrives later", async () => {
    const release = openFee();
    const fee = await feeField();
    await waitFor(() => expect(fee).toHaveFocus());
    await userEvent.keyboard("5{Backspace}{Backspace}{Backspace}{Backspace}");
    expect(fee).toHaveValue("");
    release();
    await screen.findByText(/R\$\s0,80/);
    expect(fee).toHaveValue("");
    await userEvent.keyboard("125");
    expect(fee).toHaveValue("1,25");
  });
});

describe("the quantity of a link between contracts", () => {
  it("is replaced by what is typed, after the dialog opens and after a click", async () => {
    serveContracts(() => [aContract()]);
    serveContractLinks(() => []);
    renderPage(<ContractLinkDialog open onOpenChange={() => undefined} contract={aSaleContract({ uncovered: sacks(9_500), covered: sacks(500) })} />);
    const dialog = await screen.findByRole("dialog", { name: "Ligar a contrato de compra" });
    const quantity = within(dialog).getByRole("textbox", { name: "Quantidade ligada" });
    await waitFor(() => expect(quantity).toHaveValue("500,00"));
    await waitFor(() => expect(quantity).toHaveFocus());
    await userEvent.click(quantity);
    await userEvent.keyboard("120");
    expect(quantity).toHaveValue("120");
  });
});
