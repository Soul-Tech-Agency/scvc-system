import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { server } from "@/test/msw/server";

import { renderPage } from "../../test/helpers";
import { aPartnerContractItem } from "../test/factories";
import { partnerHttp } from "../test/serve";
import { RemovePartnerContractDialog, ReopenPartnerContractDialog } from "./partner-contract-dialogs";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const target = aPartnerContractItem({ delivered: 0, to_deliver: 0 });

describe("partner contract dialogs", () => {
  it("shows the API message and stays open when the contract has loads", async () => {
    server.use(
      partnerHttp.delete("/partner-contracts/{id}", ({ response }) =>
        response(422 as never).json(
          errorBody("partner_contract_has_loads", "Este contrato tem cargas ligadas. Encerre o contrato em vez de remover.") as never,
        ),
      ),
    );
    const user = userEvent.setup();
    const onDone = vi.fn();
    renderPage(
      <RemovePartnerContractDialog target={target} open onOpenChange={() => {}} onDone={onDone} onGone={() => {}} />,
    );
    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByText(/Este contrato tem cargas ligadas/)).toBeInTheDocument();
    expect(onDone).not.toHaveBeenCalled();
  });

  it("reopens with the version", async () => {
    let body: unknown = null;
    server.use(
      partnerHttp.post("/partner-contracts/{id}/reopen", async ({ request, response }) => {
        body = await request.json();
        return response(200).json({ data: aPartnerContractItem() as never });
      }),
    );
    const user = userEvent.setup();
    const onDone = vi.fn();
    renderPage(
      <ReopenPartnerContractDialog target={target} open onOpenChange={() => {}} onDone={onDone} onGone={() => {}} />,
    );
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText("Ele volta a receber cargas e pode ser alterado.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Reabrir contrato" }));
    await waitFor(() => expect(onDone).toHaveBeenCalled());
    expect(body).toEqual({ version: 1 });
  });
});
