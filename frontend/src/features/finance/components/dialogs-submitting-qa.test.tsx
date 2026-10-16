import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { aProduct } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import {
  LINK_ID,
  SALE_CONTRACT_ID,
  SOY_ID,
  aBoardPrice,
  aContract,
  aContractLink,
  aFixation,
  aSaleContract,
  sacks,
} from "../test/factories";
import { renderPage, serveBoardPrices, serveContractLinks, serveContracts, serveProducts } from "../test/helpers";
import { BoardPriceDialog } from "./board-price-dialog";
import { ContractLinkDialog } from "./contract-link-dialog";
import { FixationDialog } from "./fixation-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

function gate() {
  let release: () => void = () => undefined;
  const promise = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { promise, release };
}

function Harness({ children }: { children: (open: boolean, setOpen: (open: boolean) => void) => React.ReactNode }) {
  const [open, setOpen] = useState(true);
  return <>{children(open, setOpen)}</>;
}

describe("the dialogs while the API has not answered", () => {
  it("keeps the lousa dialog open, disabled and saying Lançando… until the answer comes", async () => {
    serveProducts([aProduct({ id: SOY_ID })]);
    serveBoardPrices(() => [aBoardPrice({ effective_at: new Date(Date.now() - 3_600_000).toISOString() })]);
    const wait = gate();
    server.use(
      http.post("/board-prices", async ({ response }) => {
        await wait.promise;
        return response(201).json({ data: aBoardPrice() });
      }),
    );
    renderPage(<Harness>{(open, setOpen) => <BoardPriceDialog open={open} onOpenChange={setOpen} productId={SOY_ID} />}</Harness>);
    const dialog = await screen.findByRole("dialog", { name: "Lançar lousa" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "12300");
    await userEvent.click(within(dialog).getByRole("button", { name: "Lançar lousa" }));

    const pending = await within(dialog).findByRole("button", { name: /Lançando…/ });
    expect(pending).toBeDisabled();
    expect(within(dialog).getByRole("textbox", { name: "Preço por saca" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Lançar e adicionar outra" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Lançar lousa" })).toBeInTheDocument();

    wait.release();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("keeps the fixation dialog open and saying Registrando… until the answer comes", async () => {
    const wait = gate();
    server.use(
      http.post("/fixations", async ({ response }) => {
        await wait.promise;
        return response(201).json({ data: aFixation() });
      }),
    );
    const contract = aSaleContract({ fixed: sacks(1_000), unpriced_delivered: sacks(600) });
    renderPage(<Harness>{(open, setOpen) => <FixationDialog open={open} onOpenChange={setOpen} contract={contract} />}</Harness>);
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca (do comprador)" }), "13000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar fixação" }));

    const pending = await within(dialog).findByRole("button", { name: /Registrando…/ });
    expect(pending).toBeDisabled();
    expect(within(dialog).getByRole("textbox", { name: "Quantidade fixada" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Registrar fixação" })).toBeInTheDocument();

    wait.release();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("keeps the link dialog open and saying Ligando… until the answer comes", async () => {
    const wait = gate();
    const sale = aSaleContract({ pricing: "fixed", price_per_sack: 6_500, uncovered: sacks(9_500) });
    serveContracts(() => [aContract()]);
    serveContractLinks(() => []);
    server.use(
      http.post("/contract-links", async ({ response }) => {
        await wait.promise;
        return response(201).json({ data: aContractLink({ id: LINK_ID, sale_contract_id: SALE_CONTRACT_ID }) });
      }),
    );
    renderPage(<Harness>{(open, setOpen) => <ContractLinkDialog open={open} onOpenChange={setOpen} contract={sale} />}</Harness>);
    const dialog = await screen.findByRole("dialog", { name: "Ligar a contrato de compra" });
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Quantidade ligada" })).toHaveValue("500,00"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Ligar contratos" }));

    const pending = await within(dialog).findByRole("button", { name: /Ligando…/ });
    expect(pending).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Ligar a contrato de compra" })).toBeInTheDocument();

    wait.release();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });
});
