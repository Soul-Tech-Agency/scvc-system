import { act, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactElement } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { PartnerContractNewPage } from "../partner-contracts/components/partner-contract-form";
import { SELLER_ID } from "../partner-contracts/test/factories";
import * as partnerServe from "../partner-contracts/test/serve";
import { ServiceContractNewPage } from "../service-contracts/components/service-contract-form";
import * as serviceServe from "../service-contracts/test/serve";
import { setupContractForm } from "../test/contract-form";
import { renderPage } from "../test/helpers";
import { ContractCreatePage } from "./contract-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Case = { name: string; page: ReactElement; serve: () => void; path: string; prepare?: () => Promise<void> };

const CASES: Case[] = [
  {
    name: "a purchase or sale contract",
    page: <ContractCreatePage />,
    serve: () => void setupContractForm(),
    path: "*/contracts/next-number",
    prepare: async () => userEvent.click(await screen.findByRole("radio", { name: "Venda" })),
  },
  {
    name: "a service contract",
    page: <ServiceContractNewPage />,
    serve: () => serviceServe.serveNextNumber("004/2026"),
    path: "*/service-contracts/next-number",
  },
  {
    name: "a partner contract",
    page: <PartnerContractNewPage />,
    serve: () => {
      partnerServe.serveEligibleSellers([{ partner_id: SELLER_ID, name: "Marco" }]);
      partnerServe.serveNextNumber("004/2026");
    },
    path: "*/partner-contracts/next-number",
  },
];

function holdSuggestion(path: string) {
  let release: () => void = () => undefined;
  let answered = false;
  const hold = new Promise<void>((resolve) => {
    release = resolve;
  });
  server.use(
    http.untyped.get(path, async () => {
      await hold;
      answered = true;
      return Response.json({ data: { number: "004/2026" } });
    }),
  );
  return async () => {
    release();
    await waitFor(() => expect(answered).toBe(true));
    await new Promise((resolve) => setTimeout(resolve, 100));
  };
}

describe.each(CASES)("the suggested number of $name", ({ page, serve, path, prepare }) => {
  beforeEach(() => resetNavigation());

  async function openForm() {
    serve();
    const arrive = holdSuggestion(path);
    renderPage(page);
    await prepare?.();
    const number = await screen.findByRole("textbox", { name: /Número do contrato/ });
    return { number, arrive };
  }

  it("never joins what is typed when it arrives with the field in focus", async () => {
    const { number, arrive } = await openForm();
    await userEvent.click(number);
    await arrive();
    expect(number).toHaveValue("004/2026");
    await userEvent.keyboard("CT-7781");
    expect(number).toHaveValue("CT-7781");
    await userEvent.tab();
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

  it("replaces the suggestion when the focus reaches the field after it arrives", async () => {
    const { number, arrive } = await openForm();
    await arrive();
    await waitFor(() => expect(number).toHaveValue("004/2026"));
    act(() => number.blur());
    act(() => number.focus());
    await userEvent.keyboard("CT-7781");
    expect(number).toHaveValue("CT-7781");
  });
});
