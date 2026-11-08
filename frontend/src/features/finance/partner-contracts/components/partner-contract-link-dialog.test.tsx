import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { SACK, WITHDRAWAL_ID, aLinkable, aLinkableContract } from "../test/factories";
import { partnerHttp, serveLinkable } from "../test/serve";
import { PartnerContractLinkDialog, UnlinkPartnerContractDialog } from "./partner-contract-link-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function open(onDone = vi.fn()) {
  renderInCompany(<PartnerContractLinkDialog open onOpenChange={vi.fn()} withdrawalId={WITHDRAWAL_ID} onDone={onDone} />);
  return onDone;
}

describe("PartnerContractLinkDialog", () => {
  it("links the only option and states that nothing else changes", async () => {
    serveLinkable(aLinkable());
    const bodies: unknown[] = [];
    server.use(
      partnerHttp.put("/withdrawals/{id}/partner-contract", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: {} });
      }),
    );
    const onDone = open();
    expect(await screen.findByText("Ligar não muda o estoque, a taxa da retirada nem as contas.")).toBeVisible();
    expect(screen.getByRole("radio", { name: /Contrato de sócio 004\/2026 · Trading Y/ })).toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: "Ligar" }));
    await waitFor(() => expect(onDone).toHaveBeenCalled());
    expect(bodies).toEqual([{ partner_contract_id: aLinkableContract().id, version: 1 }]);
  });

  it("does not warn about going above the contract when re-picking the current one", async () => {
    const base = aLinkable();
    serveLinkable(
      aLinkable({
        withdrawal: {
          ...base.withdrawal,
          partner_contract: { id: aLinkableContract().id, number: "004/2026" } as never,
        },
        contracts: [aLinkableContract({ to_deliver: 100 * SACK })],
      }),
    );
    open();
    expect(await screen.findByRole("radio", { name: /004\/2026/ })).toBeChecked();
    expect(screen.queryByText(/acima do combinado/)).toBeNull();
  });

  it("asks for a choice when there are several", async () => {
    serveLinkable(aLinkable({ contracts: [aLinkableContract(), aLinkableContract({ id: "other", number: "006/2026" })] }));
    open();
    await screen.findByRole("radio", { name: /006\/2026/ });
    await userEvent.click(screen.getByRole("button", { name: "Ligar" }));
    expect(await screen.findByText("Escolha o contrato.")).toBeVisible();
  });

  it("warns about a different harvest and about going above the contract", async () => {
    serveLinkable(
      aLinkable({
        contracts: [aLinkableContract({ harvest_name: "Soja 2024/25", to_deliver: 100 * SACK })],
      }),
    );
    open();
    expect(await screen.findByText(/lançada na safra Soja 2025\/26. O contrato é da safra Soja 2024\/25/)).toBeVisible();
    expect(screen.getByText(/o contrato fica 500,00 sc acima do combinado/)).toBeVisible();
  });

  it("shows the API refusal and keeps the dialog open", async () => {
    serveLinkable(aLinkable());
    server.use(
      partnerHttp.put("/withdrawals/{id}/partner-contract", ({ response }) =>
        response(422).json(errorBody("partner_contract_closed", "O contrato está encerrado.")),
      ),
    );
    open();
    await userEvent.click(await screen.findByRole("button", { name: "Ligar" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("O contrato está encerrado.");
  });

  it("explains a reversed load with only a close button", async () => {
    serveLinkable(aLinkable({ contracts: [], reversed: true }));
    open();
    expect(await screen.findByText("Esta carga foi estornada e não pode ser ligada.")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Ligar" })).toBeNull();
  });

  it("says when the sócio has no open contract", async () => {
    serveLinkable(aLinkable({ contracts: [] }));
    open();
    expect(await screen.findByText(/não tem contrato de sócio aberto de Soja/)).toBeVisible();
  });
});

describe("UnlinkPartnerContractDialog", () => {
  it("unlinks with the version", async () => {
    const versions: (string | null)[] = [];
    server.use(
      partnerHttp.delete("/withdrawals/{id}/partner-contract", ({ request, response }) => {
        versions.push(new URL(request.url).searchParams.get("version"));
        return response(200).json({ data: {} });
      }),
    );
    const onDone = vi.fn();
    renderInCompany(
      <UnlinkPartnerContractDialog
        open
        onOpenChange={vi.fn()}
        withdrawalId={WITHDRAWAL_ID}
        number="004/2026"
        sellerName="Marco"
        version={3}
        onDone={onDone}
      />,
    );
    expect(await screen.findByText("Desligar a carga do contrato de sócio 004/2026?")).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Desligar" }));
    await waitFor(() => expect(onDone).toHaveBeenCalled());
    expect(versions).toEqual(["3"]);
  });
});
