import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { Contract } from "../api/contracts";
import { advancesOf, anAdvance } from "../test/contract-advances";
import { aContract } from "../test/factories";
import { renderPage, serveBoardPrices, serveContract } from "../test/helpers";
import { CloseContractDialog } from "./contract-dialogs";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const offered = vi.hoisted(() => ({ value: true }));
vi.mock("../lib/contract-advances", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/contract-advances")>()),
  get CONTRACT_ADVANCES_OFFERED() {
    return offered.value;
  },
}));

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const NOT_READ = "Não foi possível conferir o adiantamento.";
const CLOSE = "Encerrar contrato";

async function openDialog(target: Contract, options?: Parameters<typeof renderPage>[1]) {
  serveBoardPrices(() => []);
  renderPage(
    <CloseContractDialog target={target} open onOpenChange={vi.fn()} onDone={vi.fn()} onGone={vi.fn()} />,
    options,
  );
  return screen.findByRole("alertdialog");
}

function failToRead() {
  const world = { fails: true };
  server.use(
    http.get("/contracts/{id}", ({ response }) =>
      world.fails
        ? response.untyped(Response.json(errorBody("internal", "Erro interno."), { status: 500 }))
        : response(200).json({
            data: aContract({ advances: advancesOf(anAdvance({ amount: 800_000, balance: 800_000 })) }),
          }),
    ),
  );
  return world;
}

beforeEach(() => {
  offered.value = true;
});

describe("closing a contract with an advance", () => {
  it("says what is left and where it stays, and never blocks", async () => {
    const contract = aContract({ advances: advancesOf(anAdvance({ amount: 800_000, balance: 800_000 })) });
    serveContract(() => contract);
    const dialog = await openDialog(contract);
    expect(dialog).toHaveTextContent("Sobram R$ 8.000,00 de adiantamento.");
    expect(dialog).toHaveTextContent(
      "O saldo fica no contrato até ser devolvido. Não vira conta nem passa para outro contrato.",
    );
    expect(within(dialog).getByRole("button", { name: CLOSE })).toBeEnabled();
  });

  it("says nothing without a balance", async () => {
    const contract = aContract({ advances: advancesOf() });
    serveContract(() => contract);
    expect(await openDialog(contract)).not.toHaveTextContent("adiantamento");
  });

  it("waits while the balance can't be read, and reads it again", async () => {
    const world = failToRead();
    const dialog = await openDialog(aContract());
    expect(await within(dialog).findByText(NOT_READ)).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: CLOSE })).toBeDisabled();
    world.fails = false;
    await userEvent.click(within(dialog).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(within(dialog).getByRole("button", { name: CLOSE })).toBeEnabled());
    expect(dialog).toHaveTextContent("Sobram R$ 8.000,00 de adiantamento.");
  });

  it.each([
    ["with the switch off", false, undefined],
    ["for who can't see the bills", true, restrictedTo("contract:read", "contract:update")],
  ] as const)("doesn't wait %s", async (_, on, membership) => {
    offered.value = on;
    failToRead();
    const dialog = await openDialog(aContract(), { membership });
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(within(dialog).queryByText(NOT_READ)).not.toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: CLOSE })).toBeEnabled();
  });
});
