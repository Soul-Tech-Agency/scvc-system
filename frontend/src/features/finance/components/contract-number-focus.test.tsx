import { act, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactElement } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { contractNumberKeys } from "../api/keys";
import { partnerContractKeys } from "../partner-contracts/api/keys";
import { PartnerContractNewPage } from "../partner-contracts/components/partner-contract-form";
import { SELLER_ID } from "../partner-contracts/test/factories";
import * as partnerServe from "../partner-contracts/test/serve";
import { serviceContractKeys } from "../service-contracts/api/keys";
import { ServiceContractNewPage } from "../service-contracts/components/service-contract-form";
import * as serviceServe from "../service-contracts/test/serve";
import { setupContractForm } from "../test/contract-form";
import { renderPage } from "../test/helpers";
import { ContractCreatePage } from "./contract-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Case = {
  name: string;
  page: ReactElement;
  serve: () => void;
  path: string;
  queryKey: readonly unknown[];
  prepare?: () => Promise<void>;
};

const CASES: Case[] = [
  {
    name: "a purchase or sale contract",
    page: <ContractCreatePage />,
    serve: () => void setupContractForm(),
    path: "*/contracts/next-number",
    queryKey: contractNumberKeys.next("sale"),
    prepare: async () => userEvent.click(await screen.findByRole("radio", { name: "Venda" })),
  },
  {
    name: "a service contract",
    page: <ServiceContractNewPage />,
    serve: () => serviceServe.serveNextNumber("004/2026"),
    path: "*/service-contracts/next-number",
    queryKey: serviceContractKeys.nextNumber(),
  },
  {
    name: "a partner contract",
    page: <PartnerContractNewPage />,
    serve: () => {
      partnerServe.serveEligibleSellers([{ partner_id: SELLER_ID, name: "Marco" }]);
      partnerServe.serveNextNumber("004/2026");
    },
    path: "*/partner-contracts/next-number",
    queryKey: partnerContractKeys.nextNumber(),
  },
];

function holdSuggestion(path: string) {
  let release: () => void = () => undefined;
  const hold = new Promise<void>((resolve) => {
    release = resolve;
  });
  server.use(
    http.untyped.get(path, async () => {
      await hold;
      return Response.json({ data: { number: "004/2026" } });
    }),
  );
  return release;
}

describe.each(CASES)("the suggested number of $name", ({ page, serve, path, queryKey, prepare }) => {
  beforeEach(() => resetNavigation());

  async function openForm() {
    serve();
    const release = holdSuggestion(path);
    const { queryClient } = renderPage(page);
    await prepare?.();
    const number = await screen.findByRole("textbox", { name: /Número do contrato/ });
    const suggestAgain = (next: string) => act(() => void queryClient.setQueryData(queryKey, next));
    const arrive = async () => {
      release();
      await waitFor(() => expect(queryClient.getQueryData(queryKey)).toBe("004/2026"));
    };
    return { number, arrive, suggestAgain };
  }

  it("never joins what is typed when it arrives with the field in focus", async () => {
    const { number, arrive } = await openForm();
    await userEvent.click(number);
    await arrive();
    await waitFor(() => expect(number).toHaveValue("004/2026"));
    await userEvent.keyboard("CT-7781");
    expect(number).toHaveValue("CT-7781");
    await userEvent.tab();
    expect(number).toHaveValue("CT-7781");
  });

  it("never joins what is typed when a second suggestion replaces the first with the field in focus", async () => {
    const { number, arrive, suggestAgain } = await openForm();
    await userEvent.click(number);
    await arrive();
    await waitFor(() => expect(number).toHaveValue("004/2026"));
    suggestAgain("005/2026");
    await waitFor(() => expect(number).toHaveValue("005/2026"));
    await userEvent.keyboard("CT-7781");
    expect(number).toHaveValue("CT-7781");
  });

  it("keeps what was typed when it arrives in the middle of the typing", async () => {
    const { number, arrive } = await openForm();
    await userEvent.click(number);
    await userEvent.keyboard("CT-");
    await arrive();
    await userEvent.keyboard("7781");
    expect(number).toHaveValue("CT-7781");
  });

  it("leaves the field empty when it was typed and cleared before the suggestion arrives", async () => {
    const { number, arrive, suggestAgain } = await openForm();
    await userEvent.click(number);
    await userEvent.keyboard("C{Backspace}");
    await arrive();
    suggestAgain("005/2026");
    expect(number).toHaveValue("");
  });

  it("replaces the suggestion when the focus reaches the field after it arrives", async () => {
    const { number, arrive } = await openForm();
    await arrive();
    await waitFor(() => expect(number).toHaveValue("004/2026"));
    act(() => number.blur());
    act(() => number.focus());
    await userEvent.keyboard("CT-7781");
    expect(number).toHaveValue("CT-7781");
  });

  it("replaces the suggestion after the first click and lets the second one place the caret", async () => {
    const { number, arrive } = await openForm();
    await arrive();
    await waitFor(() => expect(number).toHaveValue("004/2026"));
    act(() => number.blur());
    const field = number as HTMLInputElement;
    await userEvent.click(field);
    expect([field.selectionStart, field.selectionEnd]).toEqual([0, 8]);
    await userEvent.click(field);
    expect(field.selectionStart).toBe(field.selectionEnd);
  });
});
