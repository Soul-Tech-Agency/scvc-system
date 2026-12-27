import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { SACK, WITHDRAWAL_ID, aLinkable, aLinkableContract } from "../test/factories";
import { partnerHttp, serveLinkable } from "../test/serve";
import { type CreatePrefill, PartnerContractLinkDialog, UnlinkPartnerContractDialog } from "./partner-contract-link-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function open(prefill?: CreatePrefill, onDone = vi.fn()) {
  const { queryClient } = renderInCompany(
    <PartnerContractLinkDialog open onOpenChange={vi.fn()} withdrawalId={WITHDRAWAL_ID} onDone={onDone} prefill={prefill} />,
  );
  return Object.assign(onDone, { queryClient });
}

describe("PartnerContractLinkDialog", () => {
  it("never prints null when the contract has no harvest or product name", async () => {
    serveLinkable(aLinkable({ contracts: [aLinkableContract({ harvest_name: null, product_name: null })] }));
    open();
    expect(await screen.findByText(/\(sem safra\) · a entregar/)).toBeVisible();
    expect(document.body.textContent).not.toMatch(/null/);
  });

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
    expect(bodies).toEqual([{ partner_contract_id: aLinkableContract().id, current_partner_contract_id: null }]);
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

  it("sends the shown link and reads again on a 409", async () => {
    let reads = 0;
    const bodies: unknown[] = [];
    server.use(
      partnerHttp.get("/partner-contracts/linkable", ({ response }) => {
        reads += 1;
        return response(200).json({ data: aLinkable() });
      }),
      partnerHttp.put("/withdrawals/{id}/partner-contract", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(409).json(errorBody("conflict", "Registro alterado."));
      }),
    );
    const onDone = open();
    await userEvent.click(await screen.findByRole("button", { name: "Ligar" }));
    await waitFor(() => expect(reads).toBeGreaterThan(1));
    expect(bodies).toEqual([{ partner_contract_id: aLinkableContract().id, current_partner_contract_id: null }]);
    expect(onDone).not.toHaveBeenCalled();
  });

  it("asks for a choice when there are several", async () => {
    serveLinkable(aLinkable({ contracts: [aLinkableContract(), aLinkableContract({ id: "other", number: "006/2026" })] }));
    open();
    await screen.findByRole("radio", { name: /006\/2026/ });
    await userEvent.click(screen.getByRole("button", { name: "Ligar" }));
    expect(await screen.findByText("Escolha o contrato.")).toBeVisible();
  });

  it("keeps the choice when the contracts are read again", async () => {
    serveLinkable(aLinkable({ contracts: [aLinkableContract(), aLinkableContract({ id: "other", number: "006/2026" })] }));
    const { queryClient } = open();
    await userEvent.click(await screen.findByRole("radio", { name: /006\/2026/ }));
    serveLinkable(aLinkable({ contracts: [aLinkableContract({ number: "007/2026" }), aLinkableContract({ id: "other", number: "006/2026" })] }));
    await act(async () => {
      await queryClient.refetchQueries({ type: "active" });
    });
    expect(await screen.findByRole("radio", { name: /007\/2026/ })).not.toBeChecked();
    expect(screen.getByRole("radio", { name: /006\/2026/ })).toBeChecked();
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

  it("says when the sócio has no open contract and carries the harvest to the register link", async () => {
    serveLinkable(aLinkable({ contracts: [] }));
    open();
    expect(await screen.findByText(/não tem contrato de sócio aberto de Soja/)).toBeVisible();
    const link = screen.getByRole("link", { name: "Cadastrar contrato de sócio" });
    expect(link.getAttribute("href")).toContain(`safra=${aLinkable().withdrawal.harvest_id}`);
  });

  it("carries sócio, product and harvest from the caller to the register link and names the sócio", async () => {
    serveLinkable(aLinkable({ contracts: [] }));
    open({ socio: "seller-1", produto: "product-1", sellerName: "Magno", productName: "Milho" });
    expect(await screen.findByText(/Magno não tem contrato de sócio aberto de Milho/)).toBeVisible();
    const href = screen.getByRole("link", { name: "Cadastrar contrato de sócio" }).getAttribute("href") ?? "";
    expect(href).toContain("socio=seller-1");
    expect(href).toContain("produto=product-1");
    expect(href).toContain(`safra=${aLinkable().withdrawal.harvest_id}`);
  });
});

describe("UnlinkPartnerContractDialog", () => {
  const onOpenChange = vi.fn();
  function renderUnlink(onDone = vi.fn()) {
    renderInCompany(
      <UnlinkPartnerContractDialog
        open
        onOpenChange={onOpenChange}
        withdrawalId={WITHDRAWAL_ID}
        number="004/2026"
        sellerName="Magno"
        partnerContractId="pc-1"
        onDone={onDone}
      />,
    );
    return onDone;
  }

  it("unlinks naming the contract it is linked to", async () => {
    const ids: (string | null)[] = [];
    server.use(
      partnerHttp.delete("/withdrawals/{id}/partner-contract", ({ request, response }) => {
        ids.push(new URL(request.url).searchParams.get("partner_contract_id"));
        return response(200).json({ data: {} });
      }),
    );
    const onDone = renderUnlink();
    expect(await screen.findByText("Desligar a carga do contrato de sócio 004/2026?")).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Desligar" }));
    await waitFor(() => expect(onDone).toHaveBeenCalled());
    expect(ids).toEqual(["pc-1"]);
  });

  it("says the link changed on a 409 and does not finish", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => undefined as never);
    server.use(
      partnerHttp.delete("/withdrawals/{id}/partner-contract", ({ response }) =>
        response(409).json(errorBody("conflict", "Registro alterado.")),
      ),
    );
    const onDone = renderUnlink();
    await userEvent.click(await screen.findByRole("button", { name: "Desligar" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith(expect.stringMatching(/O vínculo desta carga mudou/)));
    expect(screen.queryByText(/erro interno|Algo deu errado/i)).toBeNull();
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(onDone).not.toHaveBeenCalled();
  });
});
