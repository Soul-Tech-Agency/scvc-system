import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { saveBlob } from "@/lib/files";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import type { ShareholderPosition } from "../api/shareholder-positions";
import { positionCsv } from "../lib/shareholder-csv";
import {
  PARTNER_ID,
  aGrainLine,
  aPaidBill,
  aPayable,
  aPosition,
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

const READER = restrictedTo("shareholder_account:read");
const READER_TITLES = restrictedTo("shareholder_account:read", "title:read");
const MARKER = restrictedTo("shareholder_account:read", "shareholder_account:post", "title:read");
const POST_NO_TITLES = restrictedTo("shareholder_account:read", "shareholder_account:post");

function serve(read: () => Response | ShareholderPosition) {
  let calls = 0;
  server.use(
    shareholderHttp.get("/shareholder-positions/{partner_id}", ({ response }) => {
      calls += 1;
      const result = read();
      return result instanceof Response ? response.untyped(result) : response(200).json({ data: result });
    }),
  );
  return () => calls;
}

function fullPosition(): ShareholderPosition {
  const base = aPosition();
  return aPosition({
    company_owes: { ...base.company_owes, open_payables_truncated: true },
    shareholder_owes: {
      ...base.shareholder_owes,
      grain_debts: {
        total_value: 18037980,
        truncated: true,
        items: [
          aGrainLine(),
          aGrainLine({
            product_id: "0c000000-0000-4000-8000-000000000040",
            product_name: "Soja",
            harvest_id: null,
            harvest_name: null,
            reference_price: null,
            reference_value: null,
          }),
        ],
      },
    },
    net: { amount: -7037980, grain_value_missing: true },
    not_charged: [
      {
        kind: "grain_debt",
        amount: null,
        quantity_grams: 6000000,
        reason: "Acordo",
        decided_by_name: null,
        decided_at: "2026-12-10T12:00:00Z",
      },
    ],
    not_charged_truncated: true,
  });
}

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/\u00a0/g, " ");
}

beforeEach(() => {
  vi.mocked(saveBlob).mockReset();
  setViewportWidth(1280);
});

describe("Posição do sócio: permissions matrix (spec section 10)", () => {
  it("read only: sees everything, has no Desmarcar, no price button, and is told to ask an owner", async () => {
    serve(fullPosition);
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER_TITLES });

    expect(await screen.findByRole("heading", { level: 1, name: /Posição de Marco/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Desmarcar/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /preço/i })).not.toBeInTheDocument();
    expect(screen.getAllByText("Peça a um dono para definir o preço.").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Baixar CSV" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Imprimir ou salvar PDF" })).toBeEnabled();
  });

  it("read + post + title:read: can unmark but never sets a price", async () => {
    serve(fullPosition);
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: MARKER });

    expect(await screen.findByRole("button", { name: "Desmarcar Energia fazenda" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /preço/i })).not.toBeInTheDocument();
  });

  it("read + post without title:read: cannot unmark and sees no link to a conta", async () => {
    serve(fullPosition);
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: POST_NO_TITLES });

    await screen.findByRole("heading", { level: 1, name: /Posição de Marco/ });
    expect(screen.queryByRole("button", { name: /Desmarcar/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Energia fazenda" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Compra de milho 23/09/2026" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ir para Contas a pagar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver todas em Contas a pagar" })).not.toBeInTheDocument();
    expect(screen.getByText("Energia fazenda")).toBeInTheDocument();
  });

  it("read only without title:read: the truncated notice carries no link", async () => {
    serve(fullPosition);
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, { membership: READER });
    await screen.findByRole("heading", { level: 1, name: /Posição de Marco/ });
    expect(screen.getAllByText("Lista cortada").length).toBe(3);
    expect(screen.queryByRole("link", { name: /Ver todas/ })).not.toBeInTheDocument();
  });

  it("owner: has every action and links to the contas", async () => {
    serve(fullPosition);
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);

    expect(await screen.findByRole("button", { name: "Desmarcar Energia fazenda" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Alterar preço de referência do Milho safrinha 2026" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Definir preço de referência do Soja (sem safra)" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Energia fazenda" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar/0c000000-0000-4000-8000-000000000021",
    );
    expect(screen.getByRole("link", { name: "Ver todas em Contas a pagar" })).toBeInTheDocument();
  });

  it("post without read is forbidden and calls nothing", async () => {
    const calls = serve(() => aPosition());
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />, {
      membership: restrictedTo("shareholder_account:post", "title:read"),
    });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(calls()).toBe(0);
  });
});

describe("Posição do sócio: states and texts", () => {
  it("names the grain line of a harvest-less product and prints the running line and the notice as plain text", async () => {
    serve(fullPosition);
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Posição de Marco/ });

    expect(screen.getByText(/^Grão devido: Soja \(sem safra\): /)).toBeInTheDocument();
    expect(screen.getByText("Grão devido: Milho safrinha 2026: 3.006,33 sc")).toBeInTheDocument();
    expect(screen.getAllByText("180.379,8 kg").length).toBeGreaterThan(0);
    const running = screen.getAllByText(/Posição de Marco Antônio Martins Ramos em 11\/12\/2026 · /);
    expect(running.length).toBeGreaterThan(0);
    expect(screen.getAllByText("Posição para conferência: nada foi lançado.")).toHaveLength(2);
    expect(screen.getByText("Preço definido por Marco Antônio Martins Ramos em 11/12/2026")).toBeInTheDocument();
    expect(
      screen.getByText("O valor de referência é só para conferir. O grão continua devido em sacas e nada foi cobrado."),
    ).toBeInTheDocument();
    expect(screen.getByText("Não entram: salários e o que já foi pago ao sócio.")).toBeInTheDocument();
    expect(
      screen.getByText("Armazenagem, limpeza e secagem não são cobradas de sócios e não aparecem aqui."),
    ).toBeInTheDocument();
    expect(screen.getByText("Nenhuma conta a receber em aberto.")).toBeInTheDocument();
    expect(screen.getByText("A conta é pelo líquido. Impostos retidos como registrados na compra.")).toBeInTheDocument();
    expect(screen.getByText("Bruto")).toBeInTheDocument();
    expect(screen.getByText("Retido")).toBeInTheDocument();
    expect(screen.getByText("Líquido")).toBeInTheDocument();
  });

  it("posts nothing: has no Lançar, Acertar or Cobrar action", async () => {
    serve(fullPosition);
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Posição de Marco/ });
    for (const word of [/lançar/i, /acertar/i, /cobrar/i]) {
      expect(screen.queryByRole("button", { name: word })).not.toBeInTheDocument();
      expect(screen.queryByRole("link", { name: word })).not.toBeInTheDocument();
    }
  });

  it("shows the empty line of each section and R$ 0,00 when the sócio owes nothing", async () => {
    const base = aPosition();
    serve(() =>
      aPosition({
        company_owes: { ...base.company_owes, total: 0, open_payables: [] },
        shareholder_owes: {
          total: 0,
          paid_bills: { total: 0, truncated: false, items: [] },
          open_receivables: { total: 0, truncated: false, items: [] },
          grain_debts: { total_value: 0, truncated: false, items: [] },
        },
        net: { amount: 0, grain_value_missing: false },
      }),
    );
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    expect(await screen.findByText("Nenhuma conta a pagar em aberto ao sócio.")).toBeInTheDocument();
    expect(screen.getByText("Nenhuma conta marcada como paga em nome do sócio.")).toBeInTheDocument();
    expect(screen.getByText("O sócio não deve grão.")).toBeInTheDocument();
    expect(plain(screen.getByRole("region", { name: "Saldo após o encontro" }))).toContain("Zerado");
  });

  it("does not claim the position was updated when the refresh fails", async () => {
    let fail = false;
    serve(() => (fail ? failure(500, "internal", "Erro interno.") : aPosition()));
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Posição de Marco/ });

    fail = true;
    await userEvent.click(screen.getByRole("button", { name: "Atualizar a posição" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Atualizar a posição" })).toBeEnabled());
    expect(screen.queryByText("Posição atualizada.")).not.toBeInTheDocument();
  });

  it("keeps the numbers on screen and tells the user when the refresh fails", async () => {
    let fail = false;
    serve(() => (fail ? failure(500, "internal", "Erro interno.") : aPosition()));
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Posição de Marco/ });

    fail = true;
    await userEvent.click(screen.getByRole("button", { name: "Atualizar a posição" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Atualizar a posição" })).toBeEnabled());
    expect(screen.getByText("Compra de milho 23/09/2026")).toBeInTheDocument();
    expect(screen.getByText(/Erro interno\.|Sem conexão|Não foi possível/)).toBeInTheDocument();
  });
});

describe("Posição do sócio: refresh failure retry", () => {
  it("offers a retry in the error alert that recovers the position", async () => {
    let fail = false;
    serve(() => (fail ? failure(500, "internal", "Erro interno.") : aPosition()));
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Posição de Marco/ });
    fail = true;
    await userEvent.click(screen.getByRole("button", { name: "Atualizar a posição" }));
    expect(await screen.findByText("Erro interno.")).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: /Tentar de novo/ }));
    await waitFor(() => expect(screen.queryByText("Erro interno.")).not.toBeInTheDocument());
    expect(screen.getByText("Compra de milho 23/09/2026")).toBeInTheDocument();
  });
});

describe("Posição do sócio: the price dialog", () => {
  async function openPriceDialog() {
    serve(() => aPosition());
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    const opener = await screen.findByRole("button", { name: "Alterar preço de referência do Milho safrinha 2026" });
    await userEvent.click(opener);
    return { opener, dialog: await screen.findByRole("dialog", { name: "Preço de referência do Milho" }) };
  }

  it("announces the preview in a polite status region and refuses zero", async () => {
    const { dialog } = await openPriceDialog();
    const field = within(dialog).getByRole("textbox", { name: "Preço de referência" });
    expect(field).toHaveFocus();
    await userEvent.clear(field);
    await userEvent.type(field, "0");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar preço" }));
    expect(await within(dialog).findByText("Informe um valor maior que zero.")).toBeInTheDocument();
    const status = within(dialog).getByRole("status");
    await waitFor(() => expect(status).toHaveTextContent("Digite o preço para ver o valor."));
    await userEvent.clear(field);
    await userEvent.type(field, "6150");
    await waitFor(() => expect(status).toHaveTextContent("Valor de referência: R$ 184.889,30"));
  });

  it("refuses a value above the cap with the project's message", async () => {
    const { dialog } = await openPriceDialog();
    const field = within(dialog).getByRole("textbox", { name: "Preço de referência" });
    await userEvent.clear(field);
    await userEvent.type(field, "99999999999999");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar preço" }));
    expect(await within(dialog).findByText(/Informe um valor de até R\$\s100\.000\.000\.000,00\./)).toBeInTheDocument();
  });

  it("lists each safra of the product in the preview when there are several", async () => {
    const base = aPosition();
    serve(() =>
      aPosition({
        shareholder_owes: {
          ...base.shareholder_owes,
          grain_debts: {
            total_value: 0,
            truncated: false,
            items: [
              aGrainLine(),
              aGrainLine({ harvest_id: "0c000000-0000-4000-8000-000000000032", harvest_name: "Milho verão 2026", quantity_grams: 60000000 }),
            ],
          },
        },
      }),
    );
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    await userEvent.click(
      await screen.findByRole("button", { name: "Alterar preço de referência do Milho safrinha 2026" }),
    );
    const dialog = await screen.findByRole("dialog");
    const field = within(dialog).getByRole("textbox", { name: "Preço de referência" });
    await userEvent.clear(field);
    await userEvent.type(field, "6000");
    expect(await within(dialog).findByText("Milho safrinha 2026: 3.006,33 sc → R$ 180.379,80")).toBeInTheDocument();
    expect(within(dialog).getByText("Milho verão 2026: 1.000,00 sc → R$ 60.000,00")).toBeInTheDocument();
  });

  it("keeps what was typed and shows a toast on a 500", async () => {
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    const { dialog } = await openPriceDialog();
    server.use(
      shareholderHttp.post("/shareholder-reference-prices", ({ response }) =>
        response.untyped(failure(500, "internal", "Erro interno. Tente de novo.")),
      ),
    );
    const field = within(dialog).getByRole("textbox", { name: "Preço de referência" });
    await userEvent.clear(field);
    await userEvent.type(field, "7000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar preço" }));
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith("Erro interno. Tente de novo."));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(field).toHaveValue("70,00");
    expect(within(dialog).getByRole("button", { name: "Salvar preço" })).toBeEnabled();
  });

  it("keeps what was typed and shows an alert when the network fails", async () => {
    const { dialog } = await openPriceDialog();
    server.use(shareholderHttp.post("/shareholder-reference-prices", ({ response }) => response.untyped(Response.error())));
    const field = within(dialog).getByRole("textbox", { name: "Preço de referência" });
    await userEvent.clear(field);
    await userEvent.type(field, "7000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar preço" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    expect(field).toHaveValue("70,00");
  });

  it("shows a toast on a 403 and keeps the dialog", async () => {
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    const { dialog } = await openPriceDialog();
    server.use(
      shareholderHttp.post("/shareholder-reference-prices", ({ response }) =>
        response.untyped(failure(403, "forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar preço" }));
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
  });

  it("shows the API's message in the dialog for product_not_grain", async () => {
    const { dialog } = await openPriceDialog();
    server.use(
      shareholderHttp.post("/shareholder-reference-prices", ({ response }) =>
        response.untyped(failure(422, "product_not_grain", "Só um grão tem preço de referência.")),
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar preço" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Só um grão tem preço de referência.");
  });

  it("returns focus to the opener after saving and after Esc, and works with the keyboard alone", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const { opener } = await openPriceDialog();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(opener).toHaveFocus();

    server.use(
      shareholderHttp.post("/shareholder-reference-prices", ({ response }) =>
        response(201).json({
          data: {
            id: "r2",
            partner_id: PARTNER_ID,
            product_id: aGrainLine().product_id,
            price_per_sack: 6100,
            set_by_name: "Luan",
            set_at: "2026-12-11T15:00:00Z",
          },
        }),
      ),
    );
    await userEvent.keyboard("{Enter}");
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("textbox", { name: "Preço de referência" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Preço de referência salvo."));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Alterar preço de referência do Milho safrinha 2026" })).toHaveFocus();
  });
});

describe("Posição do sócio: the unmark dialog", () => {
  async function openUnmark() {
    serve(() => aPosition());
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    const opener = await screen.findByRole("button", { name: "Desmarcar Energia fazenda" });
    await userEvent.click(opener);
    return { opener, dialog: await screen.findByRole("dialog", { name: "Desmarcar a conta?" }) };
  }

  it("keeps the typed reason and shows a toast on a 500, an alert on network, a toast on 403", async () => {
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    const { dialog } = await openUnmark();
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    await userEvent.type(reason, "engano");
    server.use(
      shareholderHttp.post("/shareholder-bill-marks/{id}/unmark", ({ response }) =>
        response.untyped(failure(500, "internal", "Erro interno.")),
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Desmarcar" }));
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith("Erro interno."));
    expect(reason).toHaveValue("engano");

    server.use(shareholderHttp.post("/shareholder-bill-marks/{id}/unmark", ({ response }) => response.untyped(Response.error())));
    await userEvent.click(within(dialog).getByRole("button", { name: "Desmarcar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Sem conexão com o servidor.");
    expect(reason).toHaveValue("engano");

    server.use(
      shareholderHttp.post("/shareholder-bill-marks/{id}/unmark", ({ response }) =>
        response.untyped(failure(403, "forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Desmarcar" }));
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
  });

  it("puts a 422 invalid under Motivo with the API's message", async () => {
    const { dialog } = await openUnmark();
    server.use(
      shareholderHttp.post("/shareholder-bill-marks/{id}/unmark", ({ response }) =>
        response.untyped(failure(422, "invalid", "O motivo não pode ter quebra de linha.", "reason")),
      ),
    );
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    await userEvent.type(reason, "x{Enter}");
    expect(await within(dialog).findByText("O motivo não pode ter quebra de linha.")).toBeInTheDocument();
    expect(reason).toHaveAttribute("aria-invalid", "true");
  });

  it("limits the reason to 200 characters and counts them", async () => {
    const { dialog } = await openUnmark();
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    expect(reason).toHaveAttribute("maxlength", "200");
    await userEvent.type(reason, "abc");
    expect(reason).toHaveAccessibleDescription("3/200");
  });

  it("returns focus to the opener when cancelled with Cancelar", async () => {
    const { opener, dialog } = await openUnmark();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(opener).toHaveFocus();
  });
});

describe("Posição do sócio: accessibility", () => {
  it("has no serious axe violation on the full page (owner), on a phone and with the dialogs open", async () => {
    serve(fullPosition);
    const { container } = renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Posição de Marco/ });
    expect(await seriousAxeViolations(container)).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Alterar preço de referência do Milho safrinha 2026" }));
    const price = await screen.findByRole("dialog");
    await userEvent.type(within(price).getByRole("textbox", { name: "Preço de referência" }), "1");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(price).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await userEvent.click(screen.getByRole("button", { name: "Desmarcar Energia fazenda" }));
    const unmark = await screen.findByRole("dialog");
    await userEvent.click(within(unmark).getByRole("button", { name: "Desmarcar" }));
    await within(unmark).findByText("Informe o motivo para desmarcar.");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violation in the phone layout", async () => {
    setViewportWidth(360);
    serve(fullPosition);
    const { container } = renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Posição de Marco/ });
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("has named tables with column headers on a desktop and one h1, h2 and h3 structure", async () => {
    serve(fullPosition);
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    await screen.findByRole("heading", { level: 1, name: /Posição de Marco/ });
    expect(screen.getByRole("table", { name: "Contas a pagar em aberto ao sócio" })).toBeInTheDocument();
    expect(screen.getByRole("table", { name: "Contas pagas em nome do sócio" })).toBeInTheDocument();
    const h2 = screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent);
    expect(h2).toEqual(["A Cerealista deve ao sócio", "O sócio deve à Cerealista", "Não cobrado (fora das somas)"]);
    const h3 = screen.getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent);
    expect(h3).toEqual([
      "Contas pagas pela Cerealista em nome do sócio",
      "Contas a receber do sócio em aberto",
      "Grão devido",
    ]);
  });

  it("reads the net as one sentence in a named region", async () => {
    serve(() => aPosition());
    renderInCompany(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    const net = await screen.findByRole("region", { name: "Saldo após o encontro" });
    expect(plain(net)).toContain("A favor da empresa: R$ 70.379,80");
    expect(plain(net)).toContain("A Cerealista deve R$ 150.000,00− o sócio deve R$ 220.379,80");
  });
});

describe("the position CSV: escaping and time zone", () => {
  function cells(csv: string): string[][] {
    return csv
      .replace("﻿", "")
      .split("\r\n")
      .filter(Boolean)
      .map((line) => line.split(";"));
  }

  it("neutralises formulas in every user-typed text: description, payee, category, reason, names", () => {
    const evil = "=HYPERLINK(\"http://x\")";
    const base = aPosition();
    const csv = positionCsv(
      aPosition({
        partner_name: "+cmd",
        company_owes: {
          ...base.company_owes,
          open_payables: [aPayable({ description: evil, category_name: "@SUM(1)", purchase: null })],
        },
        shareholder_owes: {
          ...base.shareholder_owes,
          paid_bills: {
            total: 1,
            truncated: false,
            items: [aPaidBill({ description: "-1+1", payee_name: "\t=x" })],
          },
          grain_debts: {
            total_value: 0,
            truncated: false,
            items: [aGrainLine({ product_name: "=Milho", harvest_name: null, reference_price: null, reference_value: null })],
          },
        },
        not_charged: [
          {
            kind: "title",
            amount: 100,
            quantity_grams: null,
            reason: "=1+1",
            decided_by_name: "=nome",
            decided_at: "2026-12-10T12:00:00Z",
          },
        ],
      }),
    );
    const rows = cells(csv);
    for (const row of rows.slice(1)) {
      for (const cell of row.slice(0, 3)) {
        expect(cell.replace(/^"/, "")).not.toMatch(/^[=+\-@\t\r]/);
      }
    }
    expect(csv).toContain("'+cmd");
    expect(csv).toContain("'@SUM(1)");
    expect(csv).toContain("'-1+1");
    expect(csv).toContain("'=Milho");
    expect(csv).not.toContain("decided_by_name");
  });

  it("dates a decision made late in Brasília time on the right day", () => {
    const csv = positionCsv(
      aPosition({
        not_charged: [
          {
            kind: "title",
            amount: 100,
            quantity_grams: null,
            reason: "x",
            decided_by_name: "Luan",
            decided_at: "2026-12-12T01:30:00Z",
          },
        ],
      }),
    );
    expect(csv).toContain(";11/12/2026;;1,00");
  });

  it("keeps the amount cells numeric: a plain comma decimal, no R$, no thousands dot", () => {
    const csv = positionCsv(aPosition());
    expect(csv).toContain(";150000,00");
    expect(csv).toContain(";180379,80");
    expect(csv).toContain(";3006,33;");
    expect(csv).not.toMatch(/;R\$/);
  });
});
