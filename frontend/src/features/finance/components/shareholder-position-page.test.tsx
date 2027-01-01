import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Activity, useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { saveBlob } from "@/lib/files";
import { notify } from "@/lib/notify";
import { setViewportWidth } from "@/test/match-media";
import { server } from "@/test/msw/server";
import { aCompany } from "@/test/factories";
import { renderInCompany, restrictedTo } from "@/test/render";

import type { ShareholderPosition } from "../api/shareholder-positions";
import {
  MILHO_ID,
  PARTNER_ID,
  aGrainLine,
  aPosition,
  aPositionWithAdvances,
  aPositionWithReturns,
  aZeroPosition,
  failure,
  shareholderHttp,
} from "../test/shareholder";
import { ShareholderPositionPage } from "./shareholder-position-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("@/lib/files", async (original) => ({
  ...(await original<typeof import("@/lib/files")>()),
  saveBlob: vi.fn(),
}));
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const READER = restrictedTo("shareholder_account:read", "title:read");
const MARKER = restrictedTo("shareholder_account:read", "shareholder_account:post", "title:read");

function serve(read: () => Response | ShareholderPosition) {
  const calls: string[] = [];
  server.use(
    shareholderHttp.get("/shareholder-positions/{partner_id}", ({ params, response }) => {
      calls.push(params.partner_id);
      const result = read();
      return result instanceof Response ? response.untyped(result) : response(200).json({ data: result });
    }),
  );
  return calls;
}

function noPrice(): ShareholderPosition {
  const base = aPosition();
  return aPosition({
    shareholder_owes: {
      ...base.shareholder_owes,
      total: 4000000,
      grain_debts: {
        total_value: 0,
        truncated: false,
        items: [aGrainLine({ reference_price: null, reference_value: null })],
      },
    },
    net: { amount: 11000000, grain_value_missing: true },
  });
}

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

function KeptPage() {
  const [shown, setShown] = useState(true);
  return (
    <>
      <button type="button" onClick={() => setShown((visible) => !visible)}>
        Trocar de página
      </button>
      <Activity mode={shown ? "visible" : "hidden"}>
        <ShareholderPositionPage partnerId={PARTNER_ID} />
      </Activity>
    </>
  );
}

describe("Posição do sócio (detail)", () => {
  beforeEach(() => {
    vi.mocked(saveBlob).mockReset();
  });

  it("leads a member without partner:read back to the list of sócios, never to Parceiros", async () => {
    serve(() => aPosition());
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER });

    const links = await screen.findAllByRole("link", { name: "Posição dos sócios" });
    expect(links).toHaveLength(2);
    for (const link of links) expect(link).toHaveAttribute("href", "/financeiro/posicao-de-socios");
    expect(screen.queryByRole("link", { name: "Parceiros" })).not.toBeInTheDocument();
  });

  it("shows what his farm owes on its own, outside the total, and the farm that is nobody's by CPF", async () => {
    serve(() =>
      aPosition({
        farm_debts: [{ farm_name: "Fazenda Exemplo", open_amount: 1250000 }],
        farms_not_linked: [
          { farm_name: "Sítio Exemplo", reason: "other_cpf" },
          { farm_name: "Estância Exemplo", reason: "several_partners" },
          { farm_name: "Granja Exemplo", reason: "other_partner" },
        ],
      }),
    );
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER });

    const farms = await screen.findByRole("region", { name: "Fazendas do sócio (fora do total)" });
    expect(within(farms).getAllByRole("listitem").map(plain)).toEqual([
      "Fazenda Exemplo deve à Cerealista: R$ 12.500,00. Fora do total.",
      "Não ligada a nenhum sócio pelo CPF: Sítio Exemplo.",
      "Não ligada: Estância Exemplo tem o CPF de um sócio, mas tem mais de um sócio nas Configurações dela.",
      "Não ligada: Granja Exemplo tem o CPF de um sócio, mas o sócio nas Configurações dela não tem esse CPF no cadastro.",
    ]);
    const [his, ...others] = within(farms).getAllByRole("listitem");
    expect(farms).not.toHaveClass("print:hidden");
    expect(his).not.toHaveClass("print:hidden");
    for (const other of others) expect(other).toHaveClass("print:hidden");
    expect(
      within(farms).getByText(
        "A fazenda é do sócio que o dono escolheu em Configurações. Sem escolha, é de quem tem o CPF dela, a não ser que as Configurações dela digam outro sócio ou mais de um. Só contas entram aqui: nada muda no saldo.",
      ),
    ).not.toHaveClass("print:hidden");
    expect(within(farms).queryByRole("link")).not.toBeInTheDocument();
    expect(plain(screen.getByRole("region", { name: "Saldo após o encontro" }))).toContain(
      "A favor da Cerealista: R$ 84.059,80",
    );
  });

  it("shows what is left of his advances, with the contracts, inside the total and on the paper", async () => {
    serve(() => aPositionWithAdvances());
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER });

    const block = await screen.findByRole("region", { name: "Adiantamentos a abater" });
    expect(plain(block)).toContain("Adiantamentos a abaterR$ 25.000,00");
    expect(within(block).getAllByRole("listitem").map(plain)).toEqual([
      "Compra 012/2027 (aberto)R$ 20.000,00",
      "Compra 009/2027 (encerrado)R$ 5.000,00",
    ]);
    expect(within(block).getByRole("link", { name: "Compra 012/2027 (aberto)" })).toHaveAttribute(
      "href",
      "/comercial/contratos/0c000000-0000-4000-8000-000000000041",
    );
    expect(plain(block)).toContain("Pago antes do grão. Sai daqui quando é abatido em uma carga ou devolvido.");
    expect(block.closest("[class*='print:hidden']")).toBeNull();
    expect(plain(screen.getByRole("region", { name: "O sócio deve à Cerealista" }))).toContain("R$ 259.059,80");
  });

  it.each([
    ["on a computer", 1280],
    ["on a phone", 360],
  ])("shows the money to return on each side, so that the parts add up to the totals, %s", async (_, width) => {
    setViewportWidth(width);
    serve(() => aPositionWithReturns());
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER });

    const toHim = await screen.findByRole("region", { name: "Dinheiro a devolver ao sócio" });
    const fromHim = screen.getByRole("region", { name: "Dinheiro que o sócio tem a devolver" });
    expect(within(toHim).getAllByRole("listitem").map(plain)).toEqual([
      "Venda de milhoÚltimo pagamento: 20/11/2026R$ 400,00",
    ]);
    expect(within(fromHim).getAllByRole("listitem").map(plain)).toEqual([
      "Compra de sojaÚltimo pagamento: 20/11/2026R$ 600,00",
    ]);
    expect(within(toHim).getByRole("link", { name: "Venda de milho" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-receber/0c000000-0000-4000-8000-000000000051",
    );
    expect(within(fromHim).getByRole("link", { name: "Compra de soja" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar/0c000000-0000-4000-8000-000000000052",
    );
    const company = plain(screen.getByRole("region", { name: "A Cerealista deve ao sócio" }));
    expect(company).toContain("A Cerealista deve ao sócioR$ 150.400,00");
    expect(company).toContain("TotalR$ 150.000,00");
    expect(plain(screen.getByRole("region", { name: "O sócio deve à Cerealista" }))).toContain("R$ 234.659,80");
    for (const block of [toHim, fromHim]) expect(block.closest("[class*='print:hidden']")).toBeNull();
  });

  it.each([
    ["absent", undefined],
    ["zero", { total: 0, truncated: false, items: [] }],
  ])("draws nothing about money to return when it is %s", async (_, to_return) => {
    const base = aPosition();
    serve(() =>
      aPosition({
        company_owes: { ...base.company_owes, to_return },
        shareholder_owes: { ...base.shareholder_owes, to_return },
      }),
    );
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER });
    await screen.findByRole("region", { name: "O sócio deve à Cerealista" });
    expect(screen.queryByRole("region", { name: /^Dinheiro/ })).not.toBeInTheDocument();
  });

  it("keeps the values without the contracts for who can't see them", async () => {
    serve(() => aPositionWithAdvances(false));
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER });

    const block = await screen.findByRole("region", { name: "Adiantamentos a abater" });
    expect(within(block).getAllByRole("listitem").map(plain)).toEqual([
      "Contrato de compra (aberto)R$ 20.000,00",
      "Contrato de compra (encerrado)R$ 5.000,00",
    ]);
    expect(within(block).queryByRole("link")).not.toBeInTheDocument();
  });

  it("draws nothing of the advances while there is none", async () => {
    const base = aPosition();
    serve(() =>
      aPosition({
        shareholder_owes: { ...base.shareholder_owes, advances: { total: 0, truncated: false, items: [] } },
      }),
    );
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER });

    await screen.findByRole("region", { name: "Grão devido" });
    expect(screen.queryByText("Adiantamentos a abater")).not.toBeInTheDocument();
  });

  it("leads an owner to where the sócio of each farm is chosen, on the screen only", async () => {
    serve(() => aPosition({ farm_debts: [{ farm_name: "Fazenda Exemplo", open_amount: 1250000 }] }));
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);

    const link = await screen.findByRole("link", { name: "Escolher o sócio de cada fazenda" });
    expect(link).toHaveAttribute("href", "/financeiro/configuracoes#fazendas-dos-socios");
    expect(link).toHaveClass("print:hidden");
  });

  it("prints no farms block when the only ones to name are not his", async () => {
    serve(() => aPosition({ farm_debts: [], farms_not_linked: [{ farm_name: "Sítio Exemplo", reason: "other_cpf" }] }));
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER });

    expect(await screen.findByRole("region", { name: "Fazendas do sócio (fora do total)" })).toHaveClass("print:hidden");
  });

  it("has no farms block when none is to show", async () => {
    serve(() => aPosition({ farm_debts: [], farms_not_linked: [] }));
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER });

    await screen.findByRole("region", { name: "Saldo após o encontro" });
    expect(screen.queryByRole("region", { name: /Fazendas do sócio/ })).not.toBeInTheDocument();
  });

  it("shows the net in words with its equation, the notice, and both sides line by line (AC-26, AC-27, AC-28, AC-29)", async () => {
    serve(() => aPosition());
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER });

    expect(
      await screen.findByRole("heading", { level: 1, name: "Posição de Magno Antônio Moreira Lemos" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Posição em 11/12/2026")).toBeInTheDocument();
    expect(screen.getAllByText("Posição para conferência: nada foi lançado.").length).toBeGreaterThan(0);
    const net = screen.getByRole("region", { name: "Saldo após o encontro" });
    expect(plain(within(net).getByText(/A favor da Cerealista/))).toBe("A favor da Cerealista: R$ 84.059,80");
    expect(plain(net)).toContain("A Cerealista deve R$ 150.000,00− o sócio deve R$ 234.059,80");
    expect(net.querySelector(".text-destructive")).toBeNull();

    const payables = screen.getByRole("table", { name: "Contas a pagar em aberto ao sócio" });
    expect(within(payables).getByRole("link", { name: "Compra de milho 16/09/2026" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar/0c000000-0000-4000-8000-000000000010",
    );
    expect(plain(payables)).toContain("Compra de 16/09/2026");
    expect(plain(payables)).toContain("BrutoR$ 152.485,50");
    expect(plain(payables)).toContain("RetidoR$ 2.485,50");
    expect(plain(payables)).toContain("LíquidoR$ 150.000,00");
    expect(screen.getByText("Não entram: salários e o que já foi pago ao sócio.")).toBeInTheDocument();

    const paid = screen.getByRole("table", { name: "Contas pagas em nome do sócio" });
    expect(plain(paid)).toContain("Copel");
    expect(plain(paid)).toContain("Lauro, 11/12/2026");
    expect(within(paid).queryByRole("button", { name: /Desmarcar/ })).not.toBeInTheDocument();
    expect(screen.getByText("Nenhuma conta a receber em aberto.")).toBeInTheDocument();
    expect(screen.getByText(/Grão devido: Milho safrinha 2026: 3\.234,33/)).toBeInTheDocument();
    expect(screen.getByText("Valor de referência: R$ 194.059,80 (R$ 60,00/sc)")).toBeInTheDocument();
    expect(screen.getByText(`Preço definido por Magno Antônio Moreira Lemos em 11/12/2026`)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Alterar preço|Definir preço/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Lançar|Acertar|Cobrar/ })).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "A Cerealista deve ao sócio" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 3, name: "Grão devido" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Não cobrado (fora das somas)" })).not.toBeInTheDocument();
  });

  it("reads Zerado and the empty lines when nothing is owed", async () => {
    serve(() => aZeroPosition());
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    expect(await screen.findByText("Zerado")).toBeInTheDocument();
    expect(screen.getByText("Nenhuma conta a pagar em aberto ao sócio.")).toBeInTheDocument();
    expect(screen.getByText("Nenhuma conta marcada como paga em nome do sócio.")).toBeInTheDocument();
    expect(screen.getByText("O sócio não deve grão.")).toBeInTheDocument();
  });

  it("warns about a missing reference price and lets the owner jump to it (AC-25)", async () => {
    serve(noPrice);
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);

    const net = await screen.findByRole("region", { name: "Saldo sem o valor do grão" });
    expect(plain(net)).toContain("A favor de Magno Antônio Moreira Lemos: R$ 110.000,00");
    expect(screen.getByText("Falta o preço de referência")).toBeInTheDocument();
    expect(
      screen.getByText("O saldo não conta o grão de Milho. Defina o preço para incluir o valor dele."),
    ).toBeInTheDocument();
    expect(screen.getByText("Sem preço de referência")).toBeInTheDocument();
    await userEvent.click(within(net).getByRole("button", { name: "Definir preço" }));
    expect(screen.getByRole("button", { name: "Definir preço de referência do Milho" })).toHaveFocus();
  });

  it("tells a non-owner to ask an owner, with no price button (AC-25a)", async () => {
    serve(noPrice);
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: MARKER });
    await screen.findByText("Falta o preço de referência");
    expect(screen.getAllByText("Peça a um dono para definir o preço.").length).toBe(2);
    expect(screen.queryByRole("button", { name: /preço/ })).not.toBeInTheDocument();
  });

  it("lets the owner set a price: empty by default, validated, previewed and saved (AC-25a)", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    let position = noPrice();
    serve(() => position);
    let sent: unknown = null;
    server.use(
      shareholderHttp.post("/shareholder-reference-prices", async ({ request, response }) => {
        sent = await request.json();
        position = aPosition();
        return response(201).json({
          data: {
            id: "r1",
            partner_id: PARTNER_ID,
            product_id: MILHO_ID,
            price_per_sack: 6000,
            set_by_name: "Lauro",
            set_at: "2026-12-11T15:00:00Z",
          },
        });
      }),
    );
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);

    await userEvent.click(
      await screen.findByRole("button", { name: "Definir preço de referência do Milho" }),
    );
    const dialog = await screen.findByRole("dialog", { name: "Preço de referência do Milho" });
    expect(within(dialog).getByText(/O preço vale para todas as safras de Milho deste sócio\./)).toBeInTheDocument();
    const field = within(dialog).getByRole("textbox", { name: "Preço de referência" });
    expect(field).toHaveValue("");
    expect(within(dialog).getByText("Digite o preço para ver o valor.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar preço" }));
    expect(await within(dialog).findByText("Informe um valor.")).toBeInTheDocument();
    expect(sent).toBeNull();

    await userEvent.type(field, "6000");
    expect(await within(dialog).findByText("Valor de referência: R$ 194.059,80")).toBeInTheDocument();
    expect(within(dialog).getByText(/Grão devido: 3\.234,33/)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar preço" }));

    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Preço de referência salvo."));
    expect(sent).toEqual({ partner_id: PARTNER_ID, product_id: MILHO_ID, price_per_sack: 6000 });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText("Valor de referência: R$ 194.059,80 (R$ 60,00/sc)")).toBeInTheDocument();
  });

  it("starts from the current price and shows the API's errors where they belong", async () => {
    serve(() => aPosition());
    let answer = failure(422, "invalid", "Informe um valor de até R$ 100.000.000.000,00.", "price_per_sack");
    server.use(
      shareholderHttp.post("/shareholder-reference-prices", ({ response }) => response.untyped(answer)),
    );
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);

    await userEvent.click(
      await screen.findByRole("button", { name: "Alterar preço de referência do Milho" }),
    );
    const dialog = await screen.findByRole("dialog");
    const field = within(dialog).getByRole("textbox", { name: "Preço de referência" });
    expect(field).toHaveValue("60,00");
    expect(field).toHaveAccessibleDescription(
      /^Preço atual: R\$\s60,00\/sc, definido em 11\/12\/2026 por Magno Antônio Moreira Lemos\.$/,
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar preço" }));
    expect(await within(dialog).findByText("Informe um valor de até R$ 100.000.000.000,00.")).toBeInTheDocument();
    expect(field).toHaveAttribute("aria-invalid", "true");

    answer = failure(422, "not_a_shareholder", "Só sócios cadastrados nas configurações têm conta corrente.");
    await userEvent.type(field, "1");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar preço" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Só sócios cadastrados nas configurações têm conta corrente.",
    );

    answer = failure(404, "not_found", "Registro não encontrado.");
    await userEvent.type(field, "2");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar preço" }));
    expect(await within(dialog).findByText("Este produto não existe mais.")).toBeInTheDocument();
  });

  it("unmarks a paid bill with a reason (AC-26a)", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    let position = aPosition();
    serve(() => position);
    let sent: unknown = null;
    server.use(
      shareholderHttp.post("/shareholder-bill-marks/{id}/unmark", async ({ params, request, response }) => {
        sent = { id: params.id, body: await request.json() };
        position = aPosition({
          shareholder_owes: { ...position.shareholder_owes, paid_bills: { total: 0, truncated: false, items: [] } },
        });
        return response(200).json({
          data: {
            id: params.id,
            title_id: "t",
            partner_id: PARTNER_ID,
            partner_name: null,
            marked_by_name: null,
            marked_at: "2026-12-11T14:00:00Z",
            unmarked_by_name: "Lauro",
            unmarked_at: "2026-12-11T16:00:00Z",
            unmark_reason: "engano",
          },
        });
      }),
    );
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: MARKER });

    await userEvent.click(await screen.findByRole("button", { name: "Desmarcar Energia fazenda" }));
    const dialog = await screen.findByRole("dialog", { name: "Desmarcar a conta?" });
    expect(plain(dialog)).toContain("Energia fazenda · R$ 40.000,00");
    expect(plain(dialog)).toContain("A conta sai da dívida de Magno Antônio Moreira Lemos na posição.");
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    expect(reason).toHaveFocus();
    expect(reason).toHaveAccessibleDescription("0/200");
    await userEvent.type(reason, "   ");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desmarcar" }));
    expect(await within(dialog).findByText("Informe o motivo para desmarcar.")).toBeInTheDocument();

    await userEvent.clear(reason);
    await userEvent.type(reason, "Conta era da empresa{Enter}");
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Conta desmarcada."));
    expect(sent).toEqual({ id: "0c000000-0000-4000-8000-000000000020", body: { reason: "Conta era da empresa" } });
    expect(await screen.findByText("Nenhuma conta marcada como paga em nome do sócio.")).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("heading", { name: "Contas pagas pela Cerealista em nome do sócio" })).toHaveFocus(),
    );
  });

  it("closes the unmark dialog with a toast when the mark is already gone", async () => {
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    serve(() => aPosition());
    server.use(
      shareholderHttp.post("/shareholder-bill-marks/{id}/unmark", ({ response }) =>
        response.untyped(failure(404, "not_found", "Registro não encontrado.")),
      ),
    );
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Desmarcar Energia fazenda" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "x{Enter}");
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith("Essa marca já foi desfeita."));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("warns when a list was cut at 500 lines and says the totals count every line", async () => {
    const base = aPosition();
    serve(() => aPosition({ company_owes: { ...base.company_owes, open_payables_truncated: true } }));
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER });
    expect(await screen.findByText("Lista cortada")).toBeInTheDocument();
    expect(screen.getByText("Mostrando só as primeiras 500 linhas. Os totais contam todas.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver todas em Contas a pagar" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar",
    );
    expect(screen.getByText("Total (todas as linhas)")).toBeInTheDocument();
  });

  it("shows the not charged block only when it has items", async () => {
    serve(() =>
      aPosition({
        not_charged: [
          {
            kind: "title",
            amount: 12345,
            quantity_grams: null,
            reason: "Acordo entre sócios",
            decided_by_name: "Lauro",
            decided_at: "2026-12-10T12:00:00Z",
          },
        ],
      }),
    );
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Não cobrado (fora das somas)" })).toBeInTheDocument();
    expect(screen.getByText("Motivo: Acordo entre sócios")).toBeInTheDocument();
    expect(screen.getByText("Decidido por Lauro em 10/12/2026")).toBeInTheDocument();
  });

  it("sets the paper only while it is the page on the screen", async () => {
    serve(() => aPosition());
    renderInCompany(<KeptPage />);
    await screen.findByRole("button", { name: "Imprimir ou salvar PDF" });
    const rules = [...document.querySelectorAll("style")].find((style) => style.textContent?.includes("@page"));
    expect(rules?.media).toBe("");
    await userEvent.click(screen.getByRole("button", { name: "Trocar de página" }));
    expect(rules?.isConnected).toBe(true);
    expect(rules?.media).toBe("not all");
    await userEvent.click(screen.getByRole("button", { name: "Trocar de página" }));
    expect(rules?.media).toBe("");
  });

  it("downloads the CSV built in the browser and prints the page (AC-29a)", async () => {
    serve(() => aPosition());
    const print = vi.spyOn(window, "print").mockImplementation(() => undefined);
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Baixar CSV" }));
    expect(saveBlob).toHaveBeenCalledTimes(1);
    const [blob, name] = vi.mocked(saveBlob).mock.calls[0];
    expect(name).toBe("posicao-magno-antonio-moreira-lemos-2026-12-11.csv");
    expect(blob.type).toBe("text/csv;charset=utf-8");
    expect(await screen.findByText("Arquivo baixado.")).toBeInTheDocument();
    expect(
      screen.getByText("Na janela de impressão, escolha papel A4 e desmarque “Cabeçalhos e rodapés”."),
    ).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Imprimir ou salvar PDF" }));
    expect(print).toHaveBeenCalledTimes(1);
  });

  it("shows a toast when the CSV can not be built", async () => {
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    vi.mocked(saveBlob).mockImplementation(() => {
      throw new Error("no");
    });
    serve(() => aPosition());
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Baixar CSV" }));
    expect(notify.error).toHaveBeenCalledWith("Não foi possível gerar o arquivo. Tente de novo.");
  });

  it("refreshes only this position and says so", async () => {
    const calls = serve(() => aPosition());
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Atualizar a posição" }));
    expect(await screen.findByText("Posição atualizada.")).toBeInTheDocument();
    expect(calls).toHaveLength(2);
  });

  it("shows not found for someone who is not a current sócio", async () => {
    serve(() => failure(404, "not_found", "Registro não encontrado."));
    renderInCompany(<ShareholderPositionPage partnerId="x" />);
    expect(await screen.findByRole("heading", { level: 1, name: "Sócio não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para o cadastro" })).toHaveAttribute("href", "/parceiros/x");
  });

  it("keeps the header and shows the API's message on error, such as an overflow", async () => {
    let fail = true;
    serve(() => (fail ? failure(422, "invalid", "Os valores da posição passam do limite de cálculo.", "position") : aPosition()));
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    expect(await screen.findByText("Os valores da posição passam do limite de cálculo.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Posição do sócio" })).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { level: 1, name: /Posição de Magno/ })).toBeInTheDocument();
  });

  it("is forbidden on a 403 and without the read permission, and not available on a farm", async () => {
    serve(() => failure(403, "forbidden", "Sem permissão."));
    const first = renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    first.unmount();

    const calls = serve(() => aPosition());
    const second = renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, {
      membership: restrictedTo("shareholder_account:post", "title:read"),
    });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    second.unmount();

    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { company: aCompany({ kind: "farm" }) });
    expect(screen.getByText("Esta área não existe para a sua companhia")).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(calls).toHaveLength(0);
  });

  it("turns every table into list rows on a phone, with a full-width Desmarcar", async () => {
    setViewportWidth(360);
    serve(() => aPosition());
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    const unmark = await screen.findByRole("button", { name: "Desmarcar Energia fazenda" });
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(unmark).toHaveClass("w-full");
    expect(screen.getAllByText("Em aberto").length).toBeGreaterThan(0);
    expect(screen.getByText("Último pagamento")).toBeInTheDocument();
  });
});
