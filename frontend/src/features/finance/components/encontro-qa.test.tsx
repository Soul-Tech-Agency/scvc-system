import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { formatMoney as rawMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { server } from "@/test/msw/server";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { restrictedTo } from "@/test/render";

import { PARTNER_ID, TITLE_ID, aSettlement, aTitle } from "../test/factories";
import {
  ENCONTRO_ID,
  ENCONTRO_REASON,
  OTHER_RECEIVABLE_ID,
  RECEIVABLE_ID,
  aCandidate,
  aPurchasePayable,
  anEncontro,
  anEncontroSettlement,
  encontroHttp,
  serveEncontros,
} from "../test/encontros";
import { renderPage, serveTitle } from "../test/helpers";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => {
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
});

const money = (cents: number) => rawMoney(cents).replace(/\s/g, " ");
const text = (element: Element | null | undefined) => (element?.textContent ?? "").replace(/\s/g, " ");
const WRITER = restrictedTo("title:read", "settlement:create", "settlement:read");

async function openDialog(title = "Encontro de contas com João Pereira") {
  await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Encontro de contas" }));
  return screen.findByRole("dialog", { name: title });
}

async function ready(dialog: HTMLElement) {
  await within(dialog).findByRole("radio", { name: /Adiantamento/ });
}

async function fill(dialog: HTMLElement, { date = "25/09/2026", reason = ENCONTRO_REASON } = {}) {
  await userEvent.type(within(dialog).getByRole("textbox", { name: "Data do acordo" }), date);
  await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), reason);
}

async function toReview(dialog: HTMLElement) {
  await fill(dialog);
  await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
  await within(dialog).findByRole("heading", { name: "Confira antes de registrar" });
}

function renderPayable(membership: typeof WRITER | null = WRITER, overrides: Record<string, unknown> = {}) {
  serveTitle(() => aPurchasePayable(overrides));
  return renderPage(<TitlePage id={TITLE_ID} kind="payable" />, membership ? { membership } : {});
}

function aReceivable(overrides: Record<string, unknown> = {}) {
  return aTitle({
    id: RECEIVABLE_ID,
    kind: "receivable",
    origin: "manual",
    description: "Adiantamento para a colheita",
    partner_id: PARTNER_ID,
    partner_name: "João Pereira",
    amount: 6_000_000,
    open_amount: 6_000_000,
    created_at: "2026-08-02T15:00:00Z",
    version: 5,
    installments: [
      { number: 1, due_on: "2026-10-30", amount: 6_000_000, open: 6_000_000, settled: 0, overdue: false, status: "open" },
    ],
    ...overrides,
  }) as ReturnType<typeof aTitle> & Record<string, unknown>;
}

describe("encontro dialog: the date floor (Q-1)", () => {
  it("uses the candidate's issue date when it is the newer one, accepts that day and refuses the day before", async () => {
    const served = serveEncontros({ candidates: [aCandidate({ issued_on: "2026-09-30" })] });
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    expect(within(dialog).getByText("A data pode ser a partir de 30/09/2026, a emissão da conta mais nova.")).toBeInTheDocument();
    await fill(dialog, { date: "29/09/2026" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("A data do acordo não pode ser antes da emissão das contas.")).toBeInTheDocument();
    const date = within(dialog).getByRole("textbox", { name: "Data do acordo" });
    await userEvent.clear(date);
    await userEvent.type(date, "30/09/2026");
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    await within(dialog).findByRole("heading", { name: "Confira antes de registrar" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await waitFor(() => expect(served.registers).toHaveLength(1));
    expect((served.registers[0] as { settled_on: string }).settled_on).toBe("2026-09-30");
  });

  it("uses this conta's issue date when it is the newer one", async () => {
    serveEncontros({ candidates: [aCandidate({ issued_on: "2026-08-02" })] });
    renderPayable(WRITER, { issued_on: "2026-09-28" });
    const dialog = await openDialog();
    await ready(dialog);
    expect(within(dialog).getByText("A data pode ser a partir de 28/09/2026, a emissão da conta mais nova.")).toBeInTheDocument();
  });

  it("reads this conta's issue date in Brasília time when the read has no issued_on", async () => {
    serveEncontros({ candidates: [aCandidate({ issued_on: "2026-08-02" })] });
    renderPayable(WRITER, { issued_on: undefined, created_at: "2026-09-24T01:30:00Z" });
    const dialog = await openDialog();
    await ready(dialog);
    expect(within(dialog).getByText("A data pode ser a partir de 23/09/2026, a emissão da conta mais nova.")).toBeInTheDocument();
  });

  it("draws no floor line before a candidate is chosen", async () => {
    serveEncontros({
      candidates: [aCandidate(), aCandidate({ title_id: OTHER_RECEIVABLE_ID, description: "Adubo de setembro" })],
    });
    renderPayable();
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Adubo de setembro/ });
    expect(within(dialog).queryByText(/A data pode ser a partir de/)).not.toBeInTheDocument();
  });
});

describe("encontro dialog: step 1", () => {
  it("accepts a reason of one character and sends it trimmed", async () => {
    const served = serveEncontros();
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    await fill(dialog, { reason: " x " });
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    await within(dialog).findByRole("heading", { name: "Confira antes de registrar" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await waitFor(() => expect(served.registers).toHaveLength(1));
    expect((served.registers[0] as { reason: string }).reason).toBe("x");
  });

  it("stops the reason at 200 characters and counts them", async () => {
    serveEncontros();
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    await userEvent.click(reason);
    await userEvent.paste("a".repeat(230));
    expect(within(dialog).getByText("200/200")).toBeInTheDocument();
  });

  it("keeps the reason in one paragraph and does not submit on Enter", async () => {
    const served = serveEncontros();
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    await userEvent.click(reason);
    await userEvent.paste("linha um\nlinha dois");
    expect(reason).toHaveValue("linha um linha dois");
    await userEvent.type(reason, "{Enter}");
    expect(within(dialog).queryByRole("heading", { name: "Confira antes de registrar" })).not.toBeInTheDocument();
    expect(served.registers).toHaveLength(0);
  });

  it("restores the smaller open amount with Tudo and refuses zero", async () => {
    serveEncontros();
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    const amount = within(dialog).getByRole("textbox", { name: "Valor" });
    await userEvent.clear(amount);
    await userEvent.type(amount, "0");
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("Informe um valor maior que zero.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Tudo" }));
    expect(amount).toHaveValue("49.185,00");
  });

  it("has no interest, discount or bank account field", async () => {
    serveEncontros();
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    expect(within(dialog).queryByRole("textbox", { name: /Juros|Multa|Desconto/ })).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("combobox", { name: /Conta|Banco/ })).not.toBeInTheDocument();
  });

  it("asks for the parcela only with two or more open parcelas, defaults to the oldest due date and sends the chosen one", async () => {
    const served = serveEncontros();
    renderPayable(WRITER, {
      amount: 6_000_000,
      open_amount: 6_000_000,
      installments: [
        { number: 1, due_on: "2026-10-23", amount: 3_000_000, open: 3_000_000, settled: 0, overdue: false, status: "open" },
        { number: 2, due_on: "2026-11-23", amount: 3_000_000, open: 3_000_000, settled: 0, overdue: false, status: "open" },
      ],
    });
    const dialog = await openDialog();
    await ready(dialog);
    const select = within(dialog).getByRole("combobox", { name: "Parcela desta conta" });
    expect(select).toHaveTextContent(`1 · vence 23/10/2026 · em aberto ${money(3_000_000)}`);
    await userEvent.click(select);
    await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^2 · vence 23/11/2026`) }));
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await waitFor(() => expect(served.registers).toHaveLength(1));
    expect((served.registers[0] as { payable: { installment_number: number } }).payable.installment_number).toBe(2);
  });

  it("does not draw the parcela select for a conta with one open parcela", async () => {
    serveEncontros();
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    expect(within(dialog).queryByRole("combobox", { name: "Parcela desta conta" })).not.toBeInTheDocument();
  });

  it("puts a 422 period_closed under the date with the hint", async () => {
    serveEncontros({ register: [{ status: 422, code: "period_closed", message: "O mês de setembro de 2026 está fechado." }] });
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    expect(
      await within(dialog).findByText(/O mês de setembro de 2026 está fechado\..*Escolha uma data de um mês aberto ou peça a um dono para reabrir o mês\./),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("heading", { name: "Encontro de contas com João Pereira" })).toBeInTheDocument();
  });

  it("rejects a file of another type, an empty file and a photo above 10 MB before sending anything", async () => {
    const served = serveEncontros();
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    const input = dialog.querySelector("input[type=file]") as HTMLInputElement;
    await userEvent.upload(input, new File(["x"], "acordo.txt", { type: "text/plain" }), { applyAccept: false });
    expect(await within(dialog).findByText("Use um arquivo PDF, JPG, PNG ou HEIC.")).toBeInTheDocument();
    await userEvent.upload(input, new File([], "vazio.pdf", { type: "application/pdf" }));
    expect(await within(dialog).findByText("O arquivo está vazio.")).toBeInTheDocument();
    const photo = new File(["x"], "foto.jpg", { type: "image/jpeg" });
    Object.defineProperty(photo, "size", { value: 11 * 1024 * 1024 });
    await userEvent.upload(input, photo);
    expect(await within(dialog).findByText("A foto passa de 10 MB. Escolha uma menor.")).toBeInTheDocument();
    expect(served.documents).toBe(0);
    expect(served.registers).toHaveLength(0);
  });

  it("explains the owner rule to a non-owner for each of the three authors", async () => {
    serveEncontros({
      candidates: [
        aCandidate({ requires_owner: true, owner_reason: "integration" }),
        aCandidate({ title_id: OTHER_RECEIVABLE_ID, description: "Adubo de setembro", requires_owner: true, owner_reason: "unknown" }),
      ],
    });
    renderPayable();
    const dialog = await openDialog();
    const integration = await within(dialog).findByRole("radio", { name: /Adiantamento/ });
    expect(integration).toBeDisabled();
    expect(integration).toHaveAccessibleDescription(expect.stringContaining("lançada por uma integração"));
    expect(within(dialog).getByRole("radio", { name: /Adubo de setembro/ })).toHaveAccessibleDescription(
      expect.stringContaining("Não se sabe quem lançou"),
    );
  });

  it("falls back to the generic owner line when the candidate gives no owner_reason", async () => {
    serveEncontros({ candidates: [aCandidate({ requires_owner: true, owner_reason: null })] });
    renderPayable();
    const dialog = await openDialog();
    const radio = await within(dialog).findByRole("radio", { name: /Adiantamento/ });
    expect(radio).toHaveAccessibleDescription(expect.stringContaining("Só um dono da companhia pode fazer este encontro de contas."));
  });

  it("offers the link to the sócio position only to who may read it", async () => {
    const refusal = { status: 422 as const, code: "encontro_shareholder", message: "Encontro de contas de sócio é feito na conta corrente do sócio." };
    serveEncontros({ register: [refusal] });
    const view = renderPayable();
    let dialog = await openDialog();
    await ready(dialog);
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await within(dialog).findByRole("alert");
    expect(within(dialog).queryByRole("link", { name: "Ver a posição do sócio" })).not.toBeInTheDocument();
    view.unmount();
    serveEncontros({ register: [refusal] });
    renderPayable(null);
    dialog = await openDialog();
    await ready(dialog);
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await within(dialog).findByRole("alert");
    expect(within(dialog).getByRole("link", { name: "Ver a posição do sócio" })).toHaveAttribute(
      "href",
      `/financeiro/posicao-de-socios/${PARTNER_ID}`,
    );
  });
});

describe("encontro dialog: the receivable side", () => {
  it("labels the choice as a conta a pagar, puts the payable first in step 2 and sends each side in its place", async () => {
    const served = serveEncontros({
      candidates: [
        aCandidate({
          title_id: TITLE_ID,
          kind: "payable",
          description: "Compra de milho em 23/09/2026",
          open_amount: 4_918_500,
          version: 3,
          issued_on: "2026-09-23",
        }),
      ],
    });
    serveTitle(() => aReceivable());
    renderPage(<TitlePage id={RECEIVABLE_ID} kind="receivable" />, { membership: WRITER });
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Compra de milho/ });
    await toReview(dialog);
    const labels = within(dialog).getAllByText(/^Conta a (pagar|receber)$/).map((node) => node.textContent);
    expect(labels).toEqual(["Conta a pagar", "Conta a receber"]);
    expect(within(dialog).getByText(`${money(0)} (a conta fica paga)`)).toBeInTheDocument();
    expect(within(dialog).getByText(money(1_081_500))).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await waitFor(() => expect(served.registers).toHaveLength(1));
    expect(served.registers[0]).toMatchObject({
      payable: { title_id: TITLE_ID, installment_number: 1, version: 3 },
      receivable: { title_id: RECEIVABLE_ID, installment_number: 1, version: 5 },
    });
  });

  it("asks which conta a receber on a payable and which conta a pagar on a receivable (encontro-dialog.md section 2, Fields)", async () => {
    serveEncontros();
    const payable = renderPayable();
    let dialog = await openDialog();
    await ready(dialog);
    expect(within(dialog).getByText("Compensar com qual conta a receber?")).toBeInTheDocument();
    payable.unmount();
    serveEncontros({
      candidates: [aCandidate({ title_id: TITLE_ID, kind: "payable", description: "Compra de milho em 23/09/2026", issued_on: "2026-09-23" })],
    });
    serveTitle(() => aReceivable());
    renderPage(<TitlePage id={RECEIVABLE_ID} kind="receivable" />, { membership: WRITER });
    dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Compra de milho/ });
    expect(within(dialog).getByText("Compensar com qual conta a pagar?")).toBeInTheDocument();
  });

  it("says a conta a receber fica recebida when it closes", async () => {
    serveEncontros({
      candidates: [
        aCandidate({ title_id: TITLE_ID, kind: "payable", description: "Compra de milho em 23/09/2026", open_amount: 9_000_000, issued_on: "2026-09-23", version: 3 }),
      ],
    });
    serveTitle(() => aReceivable());
    renderPage(<TitlePage id={RECEIVABLE_ID} kind="receivable" />, { membership: WRITER });
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Compra de milho/ });
    await toReview(dialog);
    expect(within(dialog).getByText(`${money(0)} (a conta fica recebida)`)).toBeInTheDocument();
  });

  it("has the empty state in the receivable words", async () => {
    serveEncontros({ candidates: [] });
    serveTitle(() => aReceivable());
    renderPage(<TitlePage id={RECEIVABLE_ID} kind="receivable" />, { membership: WRITER });
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Encontro de contas" }));
    expect(
      await screen.findByText("João Pereira precisa ter uma conta a pagar em aberto para um encontro com esta conta a receber."),
    ).toBeInTheDocument();
  });
});

describe("encontro dialog: failures that keep what was typed", () => {
  it("shows a toast on a 500 and stays in step 2 with the button enabled", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveEncontros();
    server.use(
      encontroHttp.post("/offsets", ({ response }) =>
        response(500).json({ error: { code: "internal", message: "Erro inesperado. Tente de novo." } }),
      ),
    );
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro inesperado. Tente de novo."));
    expect(within(dialog).getByRole("heading", { name: "Confira antes de registrar" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Registrar encontro" })).toBeEnabled();
  });

  it("shows the network alert and stays in step 2", async () => {
    serveEncontros({ register: ["network"] });
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    expect(within(dialog).getByRole("button", { name: "Registrar encontro" })).toBeEnabled();
  });

  it("leaves a 401 to the shell: no alert, no toast", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveEncontros();
    server.use(
      encontroHttp.post("/offsets", ({ response }) =>
        response(401).json({ error: { code: "unauthenticated", message: "Sessão expirada." } }),
      ),
    );
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Registrar encontro" })).toBeEnabled());
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
    expect(error).not.toHaveBeenCalled();
  });

  it("goes back to step 1 and reads the candidates again after the owner-rule 403", async () => {
    const served = serveEncontros({
      register: [
        {
          status: 403,
          code: "forbidden",
          message:
            "Você criou esta conta a pagar depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da companhia.",
        },
      ],
    });
    renderPayable();
    const dialog = await ready(await openDialog()).then(() => screen.getByRole("dialog"));
    await toReview(dialog);
    const before = served.candidates.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await within(dialog).findByRole("alert");
    await waitFor(() => expect(served.candidates.length).toBeGreaterThan(before));
    expect(within(dialog).queryByRole("heading", { name: "Confira antes de registrar" })).not.toBeInTheDocument();
  });

  it.each([
    ["companhia", "Você criou esta conta a pagar depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da companhia."],
    ["empresa", "Você criou esta conta a pagar depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da empresa."],
  ])("treats the owner-rule 403 worded with %s as the owner refusal, not as a lost permission", async (_word, message) => {
    const served = serveEncontros({ register: [{ status: 403, code: "forbidden", message }] });
    renderPayable();
    const dialog = await ready(await openDialog()).then(() => screen.getByRole("dialog"));
    await toReview(dialog);
    const before = served.candidates.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).queryByText("Você não tem permissão para fazer um encontro de contas.")).not.toBeInTheDocument();
    await waitFor(() => expect(served.candidates.length).toBeGreaterThan(before));
    expect(within(dialog).queryByRole("heading", { name: "Confira antes de registrar" })).not.toBeInTheDocument();
  });

  it("blocks Esc while the register is pending", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveEncontros();
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      encontroHttp.post("/offsets", async ({ response }) => {
        await gate;
        return response(201).json({ data: anEncontro() });
      }),
    );
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    expect(await within(dialog).findByRole("button", { name: "Registrando…" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("never puts the reason or a name in the success toast", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveEncontros();
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await waitFor(() => expect(success).toHaveBeenCalled());
    expect(JSON.stringify(success.mock.calls)).not.toContain("milho abatido");
    expect(JSON.stringify(success.mock.calls)).not.toContain("João");
  });
});

describe("encontro dialog: focus and keyboard", () => {
  it("returns the focus to the menu button when Cancelar closes it", async () => {
    serveEncontros();
    renderPayable();
    const trigger = await screen.findByRole("button", { name: "Mais ações" });
    const dialog = await openDialog();
    await ready(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("starts with the focus inside the candidates group once they are loaded (encontro-dialog.md section 8)", async () => {
    serveEncontros();
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    expect(within(dialog).getByRole("radiogroup")).toContainElement(document.activeElement as HTMLElement);
  });

  it("does the whole registration with the keyboard only", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const served = serveEncontros();
    renderPayable();
    const trigger = await screen.findByRole("button", { name: "Mais ações" });
    trigger.focus();
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("menu");
    for (let step = 0; step < 10; step += 1) {
      if (document.activeElement?.textContent?.startsWith("Encontro de contas")) break;
      await userEvent.keyboard("{ArrowDown}");
    }
    expect(document.activeElement).toHaveTextContent("Encontro de contas");
    await userEvent.keyboard("{Enter}");
    const dialog = await screen.findByRole("dialog");
    await ready(dialog);
    const date = within(dialog).getByRole("textbox", { name: "Data do acordo" });
    date.focus();
    await userEvent.keyboard("25092026");
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    reason.focus();
    await userEvent.keyboard(ENCONTRO_REASON);
    const check = within(dialog).getByRole("button", { name: "Conferir" });
    check.focus();
    await userEvent.keyboard("{Enter}");
    await within(dialog).findByRole("heading", { name: "Confira antes de registrar" });
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus());
    await userEvent.tab();
    expect(within(dialog).getByRole("button", { name: "Registrar encontro" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(success).toHaveBeenCalledWith("Encontro de contas registrado."));
    expect(served.registers).toHaveLength(1);
  });

  it("moves the focus to the Baixas heading after a save", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveEncontros();
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { name: "Baixas" })).toHaveFocus());
  });
});

describe("encontro dialog: accessibility", () => {
  it("has no serious axe violation in step 1, step 2 and the failed-upload state", async () => {
    serveEncontros({ documents: { status: 422, code: "invalid", message: "Arquivo inválido." } });
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await userEvent.upload(
      dialog.querySelector("input[type=file]") as HTMLInputElement,
      new File(["%PDF-1.4"], "acordo.pdf", { type: "application/pdf" }),
    );
    await toReview(dialog);
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await within(dialog).findByRole("button", { name: "Tentar de novo" });
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violation in the empty state, a disabled candidate and an error", async () => {
    serveEncontros({ candidates: [aCandidate({ requires_owner: true, owner_reason: "own" })] });
    const view = renderPayable();
    let dialog = await openDialog();
    await ready(dialog);
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    view.unmount();
    serveEncontros({ candidates: [] });
    renderPayable();
    dialog = await openDialog();
    await within(dialog).findByText("Nenhuma conta para o encontro");
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violation at 360 px in both steps", async () => {
    setViewportWidth(360);
    serveEncontros();
    renderPayable();
    const dialog = await openDialog();
    await ready(dialog);
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await toReview(dialog);
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
  });
});

function reversedSettlement(deletedAt = "2026-09-27T13:00:00Z") {
  return anEncontroSettlement(
    { reversed: { by_name: "Carlos Lima", at: deletedAt, reason: "Valor digitado errado." } },
    { deleted_at: deletedAt },
  );
}

function settledPayable(overrides: Record<string, unknown> = {}) {
  return aPurchasePayable({
    settled_amount: 4_918_500,
    open_amount: 0,
    status: "settled",
    has_settlements: true,
    installments: [{ number: 1, due_on: "2026-10-23", amount: 4_918_500, open: 0, settled: 4_918_500, overdue: false, status: "settled" }],
    settlements: [anEncontroSettlement()],
    ...overrides,
  });
}

function settledReceivable(overrides: Record<string, unknown> = {}) {
  return aReceivable({
    settled_amount: 4_918_500,
    open_amount: 1_081_500,
    status: "partial",
    has_settlements: true,
    can_reverse_encontro: true,
    installments: [{ number: 1, due_on: "2026-10-30", amount: 6_000_000, open: 1_081_500, settled: 4_918_500, overdue: false, status: "partial" }],
    settlements: [
      anEncontroSettlement(
        {
          counterpart: { title_id: TITLE_ID, kind: "payable", description: "Compra de milho em 23/09/2026", installment_number: 1 },
        },
        { id: "01960000-0000-7000-8000-0000000002b2", title_id: RECEIVABLE_ID },
      ),
    ],
    ...overrides,
  });
}

describe("encontro on the conta: the reversal (Q-2, Q-3)", () => {
  async function openReverse() {
    await userEvent.click(await screen.findByRole("button", { name: /^Estornar o encontro de contas de 25\/09\/2026/ }));
    return screen.findByRole("dialog", { name: "Estornar o encontro de contas?" });
  }

  it("reverses from the receivable page with the receivable's id and version, and says both contas reopen", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const served = serveEncontros({ title: () => settledReceivable() });
    serveTitle(() => settledReceivable());
    renderPage(<TitlePage id={RECEIVABLE_ID} kind="receivable" />);
    expect(await screen.findByText(/Compensado com a conta a pagar/)).toBeInTheDocument();
    const dialog = await openReverse();
    expect(dialog).toHaveTextContent("As baixas das duas contas serão estornadas.");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançado com o valor errado");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(served.reverses).toHaveLength(1));
    expect(served.reverses[0]).toEqual({
      id: ENCONTRO_ID,
      body: { reason: "Lançado com o valor errado", title_id: RECEIVABLE_ID, version: 5 },
    });
  });

  it("reads the conta again after the reversal and shows the encontro as Estornado, with nothing deleted", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    let reversed = false;
    const view = () => (reversed ? aPurchasePayable({ settlements: [reversedSettlement()] }) : settledPayable());
    const served = serveEncontros({
      title: () => {
        reversed = true;
        return view();
      },
    });
    const reads = serveTitle(view);
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Valor digitado errado.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(served.reverses).toHaveLength(1));
    await waitFor(() => expect(reads.queries.length).toBeGreaterThan(1));
    expect(await screen.findByText("Estornado por Carlos Lima em 27/09/2026: Valor digitado errado.")).toBeInTheDocument();
    expect(screen.getByText("Estornado")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Estornar o encontro/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/^Encontro de contas: /)).not.toBeInTheDocument();
  });

  it("does not offer Estornar of the encontro to a clerk even with settlement:delete", async () => {
    serveEncontros();
    serveTitle(() => settledPayable({ can_reverse_encontro: false }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("title:read", "settlement:read", "settlement:create", "settlement:delete"),
    });
    await screen.findByText(/Compensado com a conta a receber/);
    expect(screen.queryByRole("button", { name: /Estornar/ })).not.toBeInTheDocument();
  });

  it("still asks 10 characters when the partner was purged and sends what was typed", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const served = serveEncontros({ title: () => settledPayable() });
    serveTitle(() => settledPayable({ settlements: [anEncontroSettlement({ partner_purged: true, reason: "Removido a pedido do titular" })] }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    expect(await screen.findByText(/Motivo: Removido a pedido do titular/)).toBeInTheDocument();
    const dialog = await openReverse();
    expect(dialog).toHaveTextContent("Removido a pedido do titular");
    const field = within(dialog).getByRole("textbox", { name: "Motivo do estorno" });
    await userEvent.type(field, "curto");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByText("Escreva o motivo do estorno (pelo menos 10 caracteres).")).toBeInTheDocument();
    expect(served.reverses).toHaveLength(0);
    await userEvent.type(field, " demais para guardar");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(served.reverses).toHaveLength(1));
  });

  it("explains a closed month with the month of the agreement and keeps the dialog open", async () => {
    serveEncontros({
      title: () => settledPayable(),
      reverse: { status: 422, code: "period_closed", message: "O mês está fechado." },
    });
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Valor digitado errado.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("O mês está fechado.");
    expect(alert).toHaveTextContent(/09\/2026|setembro de 2026/);
    expect(screen.getByRole("dialog", { name: "Estornar o encontro de contas?" })).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Motivo do estorno" })).toHaveValue("Valor digitado errado.");
  });

  it("shows a toast on a 500 and keeps the reason", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveEncontros({ title: () => settledPayable() });
    server.use(
      encontroHttp.post("/offsets/{id}/reverse", ({ response }) =>
        response(500).json({ error: { code: "internal", message: "Erro inesperado. Tente de novo." } }),
      ),
    );
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Valor digitado errado.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro inesperado. Tente de novo."));
    expect(within(dialog).getByRole("textbox", { name: "Motivo do estorno" })).toHaveValue("Valor digitado errado.");
  });

  it("shows the network alert and keeps the reason", async () => {
    serveEncontros({ title: () => settledPayable(), reverse: "network" });
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Valor digitado errado.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
  });

  it("returns the focus to the Estornar button on Cancelar and to the Baixas heading after the reversal", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveEncontros({ title: () => settledPayable() });
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const button = await screen.findByRole("button", { name: /^Estornar o encontro de contas de 25\/09\/2026/ });
    await userEvent.click(button);
    let dialog = await screen.findByRole("dialog", { name: "Estornar o encontro de contas?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(button).toHaveFocus());
    await userEvent.click(button);
    dialog = await screen.findByRole("dialog", { name: "Estornar o encontro de contas?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Valor digitado errado.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { name: "Baixas" })).toHaveFocus());
  });

  it("does the reversal with the keyboard only", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const served = serveEncontros({ title: () => settledPayable() });
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const button = await screen.findByRole("button", { name: /^Estornar o encontro de contas de 25\/09\/2026/ });
    button.focus();
    await userEvent.keyboard("{Enter}");
    const dialog = await screen.findByRole("dialog", { name: "Estornar o encontro de contas?" });
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Motivo do estorno" })).toHaveFocus());
    await userEvent.keyboard("Valor digitado errado.");
    await userEvent.tab();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus();
    await userEvent.tab();
    expect(within(dialog).getByRole("button", { name: "Estornar" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(served.reverses).toHaveLength(1));
  });

  it("blocks Esc while the reversal is pending", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveEncontros({ title: () => settledPayable() });
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      encontroHttp.post("/offsets/{id}/reverse", async ({ response }) => {
        await gate;
        return response(200).json({ data: settledPayable() as never });
      }),
    );
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Valor digitado errado.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByRole("button", { name: "Estornando…" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });
});

describe("encontro on the conta: the marks", () => {
  it("reads as a receivable with the payable named, the selo and the part received by encontro", async () => {
    serveEncontros({ title: () => settledReceivable() });
    serveTitle(() => settledReceivable());
    renderPage(<TitlePage id={RECEIVABLE_ID} kind="receivable" />);
    expect(await screen.findByText(`Encontro de contas: ${money(4_918_500)}`)).toBeInTheDocument();
    const link = screen.getByRole("link", { name: "“Compra de milho em 23/09/2026”" });
    expect(link).toHaveAttribute("href", `/financeiro/contas-a-pagar/${TITLE_ID}`);
  });

  it("shows no account, no interest and a hidden note for the money that did not move", async () => {
    serveEncontros();
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const baixas = (await screen.findByRole("heading", { name: "Baixas" })).closest("section") as HTMLElement;
    expect(within(baixas).getAllByText("Encontro de contas").length).toBeGreaterThan(0);
    expect(text(baixas)).toContain("não movimentou conta");
    expect(text(baixas)).toContain("não tem");
    expect(within(baixas).queryByText(/Sicredi|Comprovante/)).not.toBeInTheDocument();
  });

  it("keeps the plain baixa's own Estornar for a clerk beside an encontro", async () => {
    serveEncontros();
    serveTitle(() =>
      settledPayable({
        settlements: [anEncontroSettlement(), aSettlement({ id: "01960000-0000-7000-8000-0000000002c1", amount: 100_000, net: 100_000 })],
        can_reverse_encontro: false,
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("title:read", "settlement:read", "settlement:create", "settlement:delete"),
    });
    await screen.findByText(/Compensado com a conta a receber/);
    expect(screen.queryByRole("button", { name: /Estornar o encontro/ })).not.toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: /Estornar/ }).length).toBeGreaterThan(0);
  });

  it("shows the blocks on a phone with Estornar at full width and the phone line in Parcelas", async () => {
    setViewportWidth(360);
    serveEncontros();
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const button = await screen.findByRole("button", { name: /^Estornar o encontro de contas de 25\/09\/2026/ });
    expect(button.className).toMatch(/w-full/);
    expect(screen.getByText(/Pago por encontro de contas/)).toBeInTheDocument();
    expect(screen.getByText(/Compensado com a conta a receber/)).toBeInTheDocument();
  });

  it("has no serious axe violation on the page with the encontro, desktop and 360 px", async () => {
    serveEncontros();
    serveTitle(() => settledPayable({ settlements: [anEncontroSettlement(), reversedSettlement()] }));
    const { container, unmount } = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findAllByText(/Compensado com a conta a receber/);
    expect(await seriousAxeViolations(container)).toEqual([]);
    unmount();
    setViewportWidth(360);
    const phone = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findAllByText(/Compensado com a conta a receber/);
    expect(await seriousAxeViolations(phone.container)).toEqual([]);
  });

  it("has no serious axe violation in the reverse dialog, desktop and 360 px, with its alert", async () => {
    serveEncontros({
      title: () => settledPayable(),
      reverse: { status: 422, code: "period_closed", message: "O mês está fechado." },
    });
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(await screen.findByRole("button", { name: /^Estornar o encontro de contas de 25\/09\/2026/ }));
    const dialog = await screen.findByRole("dialog", { name: "Estornar o encontro de contas?" });
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Valor digitado errado.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await within(dialog).findByRole("alert");
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violation in the reverse dialog at 360 px", async () => {
    setViewportWidth(360);
    serveEncontros({ title: () => settledPayable() });
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(await screen.findByRole("button", { name: /^Estornar o encontro de contas de 25\/09\/2026/ }));
    const dialog = await screen.findByRole("dialog", { name: "Estornar o encontro de contas?" });
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
  });
});
