import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { describe, expect, it, onTestFinished, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { formAlert } from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import { shareholderKeys, type ShareholderFarm, type ShareholderFarmInput } from "../api/shareholder-positions";
import { someSettings } from "../test/factories";
import { renderPage, serveSettings } from "../test/helpers";
import { FARM_ID, JOAO, MARIA, aFarm, aFarmChoice, aPosition } from "../test/shareholder";
import { FinanceSettingsPage } from "./settings-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const TITLE = "Fazendas dos sócios";
const NOT_ON_THE_LIST = "Escolha alguém que está na lista de sócios.";
const CONFLICT = "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.";

function serveFarms(farms: ShareholderFarm[]) {
  const world = { farms, shareholders: [JOAO, MARIA], reads: 0, bodies: [] as ShareholderFarmInput[] };
  server.use(
    http.get("/shareholder-farms", ({ response }) => {
      world.reads += 1;
      return response(200).json({ data: world.farms });
    }),
    http.put("/shareholder-farms", async ({ request, response }) => {
      const body = (await request.json()) as ShareholderFarmInput;
      world.bodies.push(body);
      const farm = world.farms.find((each) => each.farm_company_id === body.farm_company_id)!;
      const partner = world.shareholders.find((each) => each.partner_id === body.partner_id);
      if (body.partner_id !== null && !partner) {
        return response(422).json(errorBody("not_a_shareholder", NOT_ON_THE_LIST));
      }
      const stored = farm.choice?.partner_id ?? null;
      if (stored !== body.partner_id && stored !== body.current_partner_id) {
        return response(409).json(errorBody("conflict", CONFLICT));
      }
      const saved = { ...farm, choice: partner ? aFarmChoice(partner) : null };
      world.farms = world.farms.map((each) => (each === farm ? saved : each));
      return response(200).json({ data: saved });
    }),
  );
  return world;
}

function open(farms: ShareholderFarm[], options?: Parameters<typeof renderPage>[1]) {
  serveSettings(someSettings({ shareholders: [JOAO, MARIA] }));
  const world = serveFarms(farms);
  return { world, ...renderPage(<FinanceSettingsPage />, options) };
}

async function openDialog() {
  await userEvent.click(await screen.findByRole("button", { name: "Escolher sócio de Fazenda Exemplo" }));
  return screen.findByRole("dialog", { name: "De quem é esta fazenda?" });
}

async function pick(dialog: HTMLElement, name: string) {
  await userEvent.click(within(dialog).getByRole("combobox", { name: "Sócio" }));
  await userEvent.click(await screen.findByRole("option", { name }));
}

function save(dialog: HTMLElement) {
  return userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
}

describe("Configurações: the sócio of each farm", () => {
  it("says of each farm whose it is, and why", async () => {
    const names = ["A", "B", "C", "D", "E", "F", "G", "H", "I"];
    const rows: Partial<ShareholderFarm>[] = [
      {},
      { by_cpf: null, by_cpf_reason: "other_cpf" },
      { by_cpf: null, by_cpf_reason: "several_partners" },
      { by_cpf: null, by_cpf_reason: "other_partner" },
      { choice: aFarmChoice() },
      { by_cpf: null, by_cpf_reason: "other_cpf", choice: aFarmChoice({ linked_by_name: null }) },
      { by_cpf: MARIA, choice: aFarmChoice() },
      { choice: aFarmChoice({ in_force: false }) },
      { by_cpf: null, by_cpf_reason: "other_cpf", choice: aFarmChoice({ in_force: false, partner_name: null }) },
    ];
    open(rows.map((row, index) => aFarm({ farm_company_id: `farm-${index}`, farm_name: `Fazenda ${names[index]}`, ...row })));

    const first = await screen.findByText("Fazenda A");
    const lines = within(first.closest("ul")!).getAllByRole("listitem");
    expect(lines.map((line) => [...line.querySelectorAll("span")].slice(1).map((text) => text.textContent))).toEqual([
      ["De João, pelo CPF."],
      ["Não ligada a nenhum sócio pelo CPF."],
      ["Não ligada: tem o CPF de um sócio, mas tem mais de um sócio nas Configurações dela."],
      ["Não ligada: tem o CPF de um sócio, mas o sócio nas Configurações dela não tem esse CPF no cadastro."],
      ["De Maria. Escolha de Ana em 30/12/2026.", "Pelo CPF seria de João."],
      ["De Maria. Escolha feita em 30/12/2026."],
      ["De Maria. Escolha de Ana em 30/12/2026."],
      ["A escolha não vale: Maria não está mais na lista de sócios.", "De João, pelo CPF."],
      ["A escolha não vale: o cadastro do sócio escolhido foi removido.", "Não ligada a nenhum sócio pelo CPF."],
    ]);
  });

  it("is only for an owner, and only while there is a sócio to choose", async () => {
    const { world, unmount } = open([aFarm()], { membership: restrictedTo("title:read", "shareholder_account:read") });
    expect(await screen.findByRole("heading", { level: 2, name: "Prazos de pagamento" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: TITLE })).not.toBeInTheDocument();
    unmount();

    serveSettings(someSettings());
    renderPage(<FinanceSettingsPage />);
    expect(await screen.findByRole("heading", { level: 2, name: "Prazos de pagamento" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: TITLE })).not.toBeInTheDocument();
    expect(world.reads).toBe(0);
  });

  it("says that the owner opens no farm", async () => {
    open([]);
    expect(await screen.findByText("Você não vê as contas de nenhuma fazenda.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Escolher sócio/ })).not.toBeInTheDocument();
  });

  it("chooses a sócio, shows it, reads the positions again, and gives the focus back", async () => {
    const success = vi.spyOn(notify, "success");
    const { world, queryClient } = open([aFarm()]);
    queryClient.setQueryData(shareholderKeys.detail(MARIA.partner_id), aPosition());
    const dialog = await openDialog();
    expect(dialog).toHaveAccessibleDescription("Fazenda Exemplo. De João, pelo CPF.");
    const field = within(dialog).getByRole("combobox", { name: "Sócio" });
    expect(field).toHaveTextContent("Pelo CPF (João)");
    expect(field).toHaveAccessibleDescription(
      "Vale para tudo o que a fazenda deve hoje, também o que é antigo. Não muda saldo, taxa de retirada nem fechamento de safra.",
    );
    expect(await seriousAxeViolations(undefined, { modalOpen: true })).toEqual([]);

    await pick(dialog, "Maria");
    await save(dialog);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(world.bodies).toEqual([{ farm_company_id: FARM_ID, partner_id: MARIA.partner_id, current_partner_id: null }]);
    expect(success).toHaveBeenCalledWith("Alterações salvas.");
    expect(screen.getByText("De Maria. Escolha de Ana em 30/12/2026.")).toBeInTheDocument();
    expect(queryClient.getQueryState(shareholderKeys.detail(MARIA.partner_id))?.isInvalidated).toBe(true);
    await waitFor(() => expect(screen.getByRole("button", { name: "Escolher sócio de Fazenda Exemplo" })).toHaveFocus());
  });

  it("goes back to the CPF", async () => {
    const { world } = open([aFarm({ choice: aFarmChoice() })]);
    const dialog = await openDialog();
    expect(within(dialog).getByRole("combobox", { name: "Sócio" })).toHaveTextContent("Maria");
    await pick(dialog, "Pelo CPF (João)");
    await save(dialog);
    expect(await screen.findByText("De João, pelo CPF.")).toBeInTheDocument();
    expect(world.bodies).toEqual([{ farm_company_id: FARM_ID, partner_id: null, current_partner_id: MARIA.partner_id }]);
  });

  it("starts on the CPF, and takes the old choice off, when it no longer counts", async () => {
    const { world } = open([
      aFarm({ by_cpf: null, by_cpf_reason: "other_cpf", choice: aFarmChoice({ in_force: false }) }),
    ]);
    const dialog = await openDialog();
    expect(within(dialog).getByRole("combobox", { name: "Sócio" })).toHaveTextContent("Pelo CPF (nenhum sócio)");
    await save(dialog);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(world.bodies).toEqual([{ farm_company_id: FARM_ID, partner_id: null, current_partner_id: MARIA.partner_id }]);
    expect(screen.queryByText(/^A escolha não vale/)).not.toBeInTheDocument();
  });

  it("shows what another person chose meanwhile, and only then replaces it", async () => {
    const { world } = open([aFarm()]);
    const dialog = await openDialog();
    world.farms = [aFarm({ choice: aFarmChoice({ ...JOAO, linked_by_name: "Carlos" }) })];
    await pick(dialog, "Maria");
    await save(dialog);
    await waitFor(() =>
      expect(formAlert()).toHaveTextContent("Outra pessoa mudou esta escolha. Veja como ficou e salve de novo."),
    );
    expect(dialog).toHaveAccessibleDescription("Fazenda Exemplo. De João. Escolha de Carlos em 30/12/2026.");
    expect(within(dialog).getByRole("combobox", { name: "Sócio" })).toHaveTextContent("Maria");

    await save(dialog);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(world.bodies.map((body) => body.current_partner_id)).toEqual([null, JOAO.partner_id]);
    expect(screen.getByText("De Maria. Escolha de Ana em 30/12/2026.")).toBeInTheDocument();
  });

  it("asks for another sócio when the chosen one has just left the list", async () => {
    const { world } = open([aFarm()]);
    const dialog = await openDialog();
    await pick(dialog, "Maria");
    world.shareholders = [JOAO];
    serveSettings(someSettings({ shareholders: [JOAO] }));
    await save(dialog);

    const field = within(dialog).getByRole("combobox", { name: "Sócio" });
    await waitFor(() => expect(field).toHaveAccessibleDescription(expect.stringContaining(NOT_ON_THE_LIST)));
    expect(field).toHaveTextContent("Escolha o sócio");
    await userEvent.click(field);
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual(["Pelo CPF (João)", "João"]);
  });

  it("sends the same choice again after a lost answer", async () => {
    const { world } = open([aFarm()]);
    const dialog = await openDialog();
    await pick(dialog, "Maria");
    server.use(
      http.put(
        "/shareholder-farms",
        ({ response }) => {
          world.farms = [aFarm({ choice: aFarmChoice() })];
          return response.untyped(HttpResponse.error());
        },
        { once: true },
      ),
    );
    await save(dialog);
    await waitFor(() => expect(formAlert()).toHaveTextContent(/^Sem conexão com o servidor/));
    await save(dialog);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(world.bodies).toEqual([{ farm_company_id: FARM_ID, partner_id: MARIA.partner_id, current_partner_id: null }]);
  });

  it("replaces a choice saved without an answer whose sócio has left the list since", async () => {
    const { world } = open([aFarm()]);
    const dialog = await openDialog();
    await pick(dialog, "Maria");
    server.use(
      http.put("/shareholder-farms", ({ response }) => response.untyped(HttpResponse.error()), { once: true }),
    );
    await save(dialog);
    await waitFor(() => expect(formAlert()).toHaveTextContent(/^Sem conexão com o servidor/));

    world.farms = [aFarm({ choice: aFarmChoice({ in_force: false }) })];
    world.shareholders = [JOAO];
    serveSettings(someSettings({ shareholders: [JOAO] }));
    await save(dialog);
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Sócio" })).toHaveAccessibleDescription(
        expect.stringContaining(NOT_ON_THE_LIST),
      ),
    );
    expect(dialog).toHaveAccessibleDescription(
      "Fazenda Exemplo. A escolha não vale: Maria não está mais na lista de sócios. De João, pelo CPF.",
    );

    await pick(dialog, "João");
    await save(dialog);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(world.bodies).toEqual([
      { farm_company_id: FARM_ID, partner_id: MARIA.partner_id, current_partner_id: null },
      { farm_company_id: FARM_ID, partner_id: JOAO.partner_id, current_partner_id: MARIA.partner_id },
    ]);
  });

  it("keeps the choice typed when the access to the farm was lost", async () => {
    open([aFarm()]);
    const dialog = await openDialog();
    await pick(dialog, "Maria");
    server.use(
      http.put("/shareholder-farms", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    await save(dialog);
    await waitFor(() => expect(formAlert()).toHaveTextContent("Você não tem permissão para esta ação."));
    expect(within(dialog).getByRole("combobox", { name: "Sócio" })).toHaveTextContent("Maria");
  });

  it("keeps the other sections when the farms can't be read, and reads them again when asked", async () => {
    serveSettings(someSettings({ shareholders: [JOAO] }));
    server.use(
      http.get("/shareholder-farms", ({ response }) => response(500).json(errorBody("internal", "Erro interno."))),
    );
    renderPage(<FinanceSettingsPage />);
    expect(await screen.findByText("Erro interno.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Salvar prazos" })).toBeEnabled();
    serveFarms([aFarm()]);
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText("De João, pelo CPF.")).toBeInTheDocument();
  });

  it("reads the farms again once the list of sócios is saved", async () => {
    const { world } = open([aFarm({ choice: aFarmChoice() })]);
    server.use(
      http.patch("/finance/settings", ({ response }) =>
        response(200).json({ data: someSettings({ shareholders: [JOAO] }), meta: { withdrawals_in_closed_months: 0 } }),
      ),
    );
    expect(await screen.findByText("De Maria. Escolha de Ana em 30/12/2026.")).toBeInTheDocument();
    world.farms = [aFarm({ choice: aFarmChoice({ in_force: false }) })];
    await userEvent.click(screen.getByRole("button", { name: "Remover o sócio Maria" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar sócios" }));
    await userEvent.click(await screen.findByRole("button", { name: "Mudar sócios" }));
    expect(await screen.findByText("A escolha não vale: Maria não está mais na lista de sócios.")).toBeInTheDocument();
  });

  it("is where its address leads", async () => {
    window.location.hash = "#fazendas-dos-socios";
    onTestFinished(() => {
      window.location.hash = "";
    });
    open([aFarm()]);
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: TITLE })).toHaveFocus());
  });
});
