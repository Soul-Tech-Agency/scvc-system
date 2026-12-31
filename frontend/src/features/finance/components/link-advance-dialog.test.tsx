import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import {
  describeRegisterRetries,
  finished,
  formAlert,
  open,
  press,
  serveRegister,
  type RegisterCase,
} from "@/test/register-retries";

import type { Contract } from "../api/contracts";
import { contractKeys, financeAccountKeys, linkableTransactionKeys, transactionKeys } from "../api/keys";
import { ADVANCE_ID, ENTRY_ID, aLinkable, serveLinkable } from "../test/contract-advances";
import { CONTRACT_ID, aContract, aSaleContract } from "../test/factories";
import { serveContract } from "../test/helpers";
import { LinkAdvanceDialog } from "./link-advance-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const TITLE = "Ligar lançamento que já existe";
const SUBMIT = "Ligar ao contrato";
const SEARCH = "Buscar por descrição ou valor";
const OTHER = aLinkable({ id: "pix", occurred_on: "2026-01-04", description: "Pix Produtor", amount: 500_000 });

function Harness({ contract = aContract() }: { contract?: Contract }) {
  const [visible, setVisible] = useState(true);
  return <LinkAdvanceDialog contract={contract} open={visible} onOpenChange={setVisible} onLinked={() => undefined} />;
}

const choose = async (name: RegExp) => userEvent.click(await screen.findByRole("radio", { name }));

const link: RegisterCase = {
  path: "/contracts/{id}/advances/link",
  data: {
    data: { id: ADVANCE_ID, contract_id: CONTRACT_ID, amount: 2_000_000, paid_on: "2026-01-10", balance: 2_000_000 },
  },
  page: <Harness />,
  submit: SUBMIT,
  done: "Lançamento ligado ao contrato.",
  link: { name: "Ver o contrato (abre em outra aba)", href: `/comercial/contratos/${CONTRACT_ID}` },
  detail: null,
  list: null,
  another: null,
  refreshed: [contractKeys.all, transactionKeys.all, financeAccountKeys.all],
  serve: () => void serveLinkable(() => [aLinkable(), OTHER]),
  fill: () => choose(/Adiantamento safra/),
  edit: () => choose(/Pix Produtor/),
};

function refuse(status: number, code: string, message: string) {
  server.use(
    http.post("/contracts/{id}/advances/link", ({ response }) => response(status as 422).json(errorBody(code, message))),
  );
}

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
});

afterEach(() => vi.restoreAllMocks());

describeRegisterRetries([link]);

describe("LinkAdvanceDialog", () => {
  it("shows date, value, description, account and category, says which one was chosen, and links it", async () => {
    link.serve();
    const world = serveRegister(link.path, link.data);
    open(link.page);
    const dialog = await screen.findByRole("dialog", { name: TITLE });
    expect(dialog).toHaveAccessibleDescription("Contrato de compra · Produtor A");
    expect(within(dialog).getByText("O dinheiro já saiu da conta. Ligar não mexe no banco.")).toBeInTheDocument();

    const entry = await within(dialog).findByRole("radio", {
      name: /^10\/01\/2026 · R\$\s20\.000,00 · Adiantamento safra$/,
    });
    expect(entry).toHaveAccessibleDescription(
      "Sicredi Principal · Compra de grão Confira se o lançamento é deste produtor: ele não tem o nome do parceiro.",
    );
    await userEvent.click(entry);
    expect(within(dialog).getAllByText("Lançamento escolhido: 10/01/2026, R$ 20.000,00")[0]).toBeVisible();
    await press(SUBMIT);
    await finished(link);
    expect(world.sent.map((each) => each.body)).toEqual([{ transaction_id: ENTRY_ID }]);
    expect(world.sent[0].key).toMatch(/^[0-9a-f-]{36}$/);
  });

  it("speaks of the buyer on a sale, and leaves out the account the member can't read", async () => {
    serveLinkable(() => [aLinkable({ account_name: undefined, category_name: undefined })]);
    open(<Harness contract={aSaleContract()} />);
    expect(await screen.findByText("O dinheiro já entrou na conta. Ligar não mexe no banco.")).toBeInTheDocument();
    expect(await screen.findByRole("radio")).toHaveAccessibleDescription(
      "Confira se o lançamento é deste comprador: ele não tem o nome do parceiro.",
    );
  });

  it("asks for the entry and sends nothing without one", async () => {
    link.serve();
    const world = serveRegister(link.path, link.data);
    open(link.page);
    await screen.findAllByRole("radio");
    await press(SUBMIT);
    expect(await screen.findByText("Escolha o lançamento.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getAllByRole("radio")[0]).toHaveFocus());
    expect(world.sent).toEqual([]);
  });

  it("searches in the server, forgets the choice, and says when nothing is found", async () => {
    const asked = serveLinkable((query) => (query.get("search") ? [] : [aLinkable()]));
    open(link.page);
    await link.fill();
    await userEvent.type(screen.getByRole("textbox", { name: SEARCH }), "Pix 5.000,00");
    await waitFor(() => expect(asked.at(-1)?.get("search")).toBe("Pix 5.000,00"));
    expect(await screen.findByText("Nenhum lançamento encontrado.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: SUBMIT })).toBeDisabled();

    await userEvent.click(screen.getByRole("button", { name: "Limpar busca" }));
    expect(await screen.findByRole("radio")).not.toBeChecked();
    await waitFor(() => expect(screen.queryByText(/^Lançamento escolhido/)).not.toBeInTheDocument());
  });

  it("says when there is nothing to link", async () => {
    serveLinkable(() => []);
    open(link.page);
    expect(
      await screen.findByText(
        "Nenhum lançamento para ligar. Só aparecem os digitados à mão, que ainda não estão ligados a um contrato.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: SUBMIT })).toBeDisabled();
  });

  it("loads more, keeps the choice, and puts the focus on the first new one", async () => {
    const asked = serveLinkable(() => [aLinkable(), OTHER], 1);
    open(link.page);
    await link.fill();
    await userEvent.click(screen.getByRole("button", { name: "Carregar mais" }));
    await waitFor(() => expect(screen.getByRole("radio", { name: /Pix Produtor/ })).toHaveFocus());
    expect(screen.getByRole("radio", { name: /Adiantamento safra/ })).toBeChecked();
    expect(screen.queryByRole("button", { name: "Carregar mais" })).not.toBeInTheDocument();
    expect(asked.map((query) => query.get("page"))).toEqual(["1", "2"]);
  });

  it("reads aloud how many were loaded, not all there are as if they were on screen", async () => {
    serveLinkable(() => [aLinkable(), OTHER], 1);
    open(link.page);
    expect(await screen.findByText("1 de 2 lançamentos carregados")).toHaveAttribute("role", "status");
    await userEvent.click(screen.getByRole("button", { name: "Carregar mais" }));
    expect(await screen.findByText("2 lançamentos carregados")).toBeInTheDocument();
  });

  it("puts the focus on Tentar de novo when loading more fails, and then on the first new one", async () => {
    serveLinkable(() => [aLinkable(), OTHER], 1);
    open(link.page);
    const more = await screen.findByRole("button", { name: "Carregar mais" });
    server.use(
      http.get("/contracts/{id}/advances/linkable-transactions", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno.")),
      ),
    );
    await userEvent.click(more);
    const retry = await screen.findByRole("button", { name: "Tentar de novo" });
    await waitFor(() => expect(retry).toHaveFocus());
    expect(screen.getAllByRole("radio")).toHaveLength(1);

    serveLinkable(() => [aLinkable(), OTHER], 1);
    await userEvent.click(retry);
    await waitFor(() => expect(screen.getByRole("radio", { name: /Pix Produtor/ })).toHaveFocus());
  });

  it("keeps showing the date and the amount of a choice that left the list", async () => {
    let rows = [aLinkable()];
    serveLinkable(() => rows);
    const world = serveRegister(link.path, link.data);
    const { queryClient } = open(link.page);
    await link.fill();
    rows = [OTHER];
    await act(() => queryClient.refetchQueries({ queryKey: linkableTransactionKeys.of(CONTRACT_ID, "") }));
    expect(await screen.findByRole("radio", { name: /Pix Produtor/ })).not.toBeChecked();
    expect(screen.getAllByText("Lançamento escolhido: 10/01/2026, R$ 20.000,00")[0]).toBeVisible();
    await press(SUBMIT);
    await finished(link);
    expect(world.sent[0].body).toEqual({ transaction_id: ENTRY_ID });
  });

  it("offers to read the list again when it fails", async () => {
    server.use(
      http.get("/contracts/{id}/advances/linkable-transactions", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno.")),
      ),
    );
    open(link.page);
    expect(await screen.findByText("Não foi possível carregar os lançamentos.")).toBeInTheDocument();
    link.serve();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findAllByRole("radio")).toHaveLength(2);
  });

  it.each([
    [422, "transaction_not_linkable", "Este lançamento não pode ser ligado."],
    [409, "conflict", "O registro foi alterado por outra pessoa."],
    [404, "not_found", "Registro não encontrado."],
  ] as const)("reads the list again and clears the choice on a %i %s", async (status, code, message) => {
    let rows = [aLinkable(), OTHER];
    serveLinkable(() => rows);
    serveContract(() => aContract());
    refuse(status, code, message);
    open(link.page);
    await link.fill();
    rows = [OTHER];
    await press(SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveTextContent(message));
    await waitFor(() => expect(formAlert()).toHaveFocus());
    expect(screen.getAllByRole("radio")).toHaveLength(1);
    expect(screen.getByRole("radio", { name: /Pix Produtor/ })).not.toBeChecked();
  });

  it.each([
    [422, "contract_closed", "O contrato está encerrado."],
    [404, "not_found", "Registro não encontrado."],
  ] as const)("leaves only Fechar when the contract can't take it anymore (%i %s)", async (status, code, message) => {
    link.serve();
    serveContract(() => null);
    refuse(status, code, message);
    open(link.page);
    await link.fill();
    await press(SUBMIT);
    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: SUBMIT })).not.toBeInTheDocument();
  });

  it.each([
    [403, "forbidden", "Você não tem permissão para esta ação."],
    [422, "contract_advance_unavailable", "O adiantamento de contrato ainda não está disponível."],
  ] as const)("shows a %i %s at the top and keeps the choice", async (status, code, message) => {
    link.serve();
    refuse(status, code, message);
    open(link.page);
    await link.fill();
    await press(SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveTextContent(message));
    expect(screen.getByRole("radio", { name: /Adiantamento safra/ })).toBeChecked();
  });

  it("asks before passing what the contract is worth: Cancelar keeps the choice, Ligar assim confirms", async () => {
    const confirmation = { flag: "confirm_above_contract", code: "advance_above_contract", button: "Ligar assim" };
    link.serve();
    const world = serveRegister(link.path, link.data, confirmation);
    world.needsConfirmation = true;
    open(link.page);
    await link.fill();
    const answer = async (button: string) => {
      const question = await screen.findByRole("alertdialog", { name: "Adiantamento acima do contrato" });
      await userEvent.click(within(question).getByRole("button", { name: button }));
    };
    await press(SUBMIT);
    await answer("Cancelar");
    await screen.findByRole("dialog", { name: TITLE });
    expect(screen.getByRole("radio", { name: /Adiantamento safra/ })).toBeChecked();
    expect(world.saved.size).toBe(0);

    await press(SUBMIT);
    await answer("Ligar assim");
    await finished(link);
    expect(world.sent.at(-1)?.body).toEqual({ transaction_id: ENTRY_ID, confirm_above_contract: true });
    expect(world.saved.size).toBe(1);
  });

  it("has no serious axe violation on a phone, with its error on screen", async () => {
    setViewportWidth(320);
    link.serve();
    open(link.page);
    await screen.findAllByRole("radio");
    await press(SUBMIT);
    await screen.findByText("Escolha o lançamento.");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });
});
