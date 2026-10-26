import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { resetNavigation } from "@/test/navigation";

import { CONTRACT_ID, SALE_CONTRACT_ID, aContract, aSaleContract } from "../test/factories";
import { setupContractForm } from "../test/contract-form";
import { renderPage, serveContract } from "../test/helpers";
import { BrokerDueDateDialog } from "./broker-due-date-dialog";
import { ContractEditPage } from "./contract-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => resetNavigation());

describe("Known defects of the finance screens (each test passes while the defect exists; remove `.fails` when it is fixed)", () => {
  it.fails("DEFECT: the edit page of a contract shows the summary 'Corrija os campos marcados para continuar.' after a failed save (contract-form.md, States; 6.3)", async () => {
    setupContractForm();
    serveContract(() => aContract({ number: "012/2026" }));
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    const number = await screen.findByRole("textbox", { name: "Número do contrato" });
    await userEvent.clear(number);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Informe o número do contrato.")).toBeInTheDocument();
    expect(screen.getByText("Corrija os campos marcados para continuar.")).toBeInTheDocument();
  });

  it("closes the date dialog instead of loading forever when the contract has no broker (anymore)", async () => {
    serveContract(() => aSaleContract({ brokerage: null }));
    const onOpenChange = vi.fn();
    renderPage(
      <BrokerDueDateDialog open onOpenChange={onOpenChange} contractId={SALE_CONTRACT_ID} onGone={() => undefined} />,
    );
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(document.querySelector("[aria-busy='true']")).toBeNull();
  });
});
