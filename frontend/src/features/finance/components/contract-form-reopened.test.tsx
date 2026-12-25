import { act, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { FreshPage } from "@/components/shared/fresh-page";
import { DRAFT_RESTORED_TITLE } from "@/components/shared/step-form";
import { accountKeys } from "@/lib/account/keys";
import { DRAFT_PREFIX } from "@/lib/drafts";
import { aUser } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { createTestQueryClient, renderInCompany } from "@/test/render";

import { CONTRACT_ID, aContract } from "../test/factories";
import { STEP_NAMES, reachExtras, setupContractForm, stepHeading } from "../test/contract-form";
import { activeCompany } from "../test/helpers";
import { ContractCreatePage } from "./contract-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const USER = aUser();
const drafts = () => Object.keys(window.sessionStorage).filter((key) => key.startsWith(DRAFT_PREFIX));

function open() {
  const queryClient = createTestQueryClient();
  queryClient.setQueryData(accountKeys.me(), USER);
  return renderInCompany(
    <NuqsTestingAdapter hasMemory>
      <FreshPage>
        <ContractCreatePage />
      </FreshPage>
    </NuqsTestingAdapter>,
    { company: activeCompany, userId: USER.id, queryClient },
  );
}

describe("a new contract opened again before the answer of its first save", () => {
  beforeEach(() => {
    window.sessionStorage.clear();
    resetNavigation();
  });

  it("is emptied when only the next number moved on", async () => {
    const numbers = { sale: "004/2026" };
    setupContractForm({ numbers });
    let release = () => {};
    const answered = new Promise<void>((resolve) => (release = resolve));
    const sent = vi.fn();
    server.use(
      http.post("/contracts", async ({ response }) => {
        sent();
        await answered;
        return response(201).json({ data: aContract({ id: CONTRACT_ID, number: "004/2026" }) });
      }),
    );
    const first = open();
    await reachExtras("Venda");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(sent).toHaveBeenCalledTimes(1));
    first.unmount();
    expect(drafts()).toHaveLength(1);

    numbers.sale = "005/2026";
    open();
    await screen.findByText(DRAFT_RESTORED_TITLE);
    for (const name of [STEP_NAMES.delivery, STEP_NAMES.barter, STEP_NAMES.payment, STEP_NAMES.price]) {
      await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
      await stepHeading(name);
    }
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await stepHeading(STEP_NAMES.about);
    await waitFor(() => expect(screen.getByRole("textbox", { name: /Número do contrato/ })).toHaveValue("005/2026"));
    expect(screen.getByRole("radio", { name: "Venda" })).toBeChecked();

    await act(async () => release());

    await waitFor(() => expect(screen.getByRole("radio", { name: "Venda" })).not.toBeChecked());
    expect(drafts()).toEqual([]);
    expect(sent).toHaveBeenCalledTimes(1);
  });
});
