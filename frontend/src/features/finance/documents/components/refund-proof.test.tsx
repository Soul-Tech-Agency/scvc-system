import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ReverseSettlementDialog } from "@/features/finance/components/settlement-dialog";
import { aSettlement } from "@/features/finance/test/factories";
import { giveReason, renderPage } from "@/features/finance/test/helpers";
import { aDocument, URL_OF } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const PDF = () => new File(["%PDF"], "devolucao.pdf", { type: "application/pdf" });

let calls: string[];
let keys: (string | null)[];
let bodies: string[];

beforeEach(() => {
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
  calls = [];
  keys = [];
  bodies = [];
  server.use(
    rawHttp.get(URL_OF("/documents/duplicates"), () => HttpResponse.json({ duplicates: [], restricted_count: 0 })),
    http.delete("/settlements/{id}", ({ response }) => {
      calls.push("reverse");
      return response(200).json({ data: aSettlement() });
    }),
  );
});

function answerUploads(answer: (attempt: number) => Response) {
  server.use(
    rawHttp.post(URL_OF("/documents"), async ({ request }) => {
      calls.push("upload");
      keys.push(request.headers.get("Idempotency-Key"));
      bodies.push(await request.text());
      return answer(keys.length) as HttpResponse<string>;
    }),
  );
}

const stored = () => HttpResponse.json({ data: aDocument({ id: "new", type: "comprovante", refund: true }) }, { status: 201 });
const failed = (status: number, code: string, message: string, details = {}) =>
  HttpResponse.json({ error: { code, message, field: null, ...details } }, { status });

function Reverser({ required = true, onReversed }: { required?: boolean; onReversed?: () => void }) {
  const [open, setOpen] = useState(true);
  return (
    <ReverseSettlementDialog
      settlement={{ ...aSettlement({ settled_on: "2026-11-13" }), refund_proof_required: required || undefined }}
      open={open}
      onOpenChange={setOpen}
      undone={false}
      onReversed={onReversed ?? (() => undefined)}
      onRefresh={() => undefined}
    />
  );
}

async function show(props: Parameters<typeof Reverser>[0] = {}) {
  renderPage(<Reverser {...props} />);
  return screen.findByRole("alertdialog", { name: "Estornar a baixa de 13/11/2026?" });
}

const field = (dialog: HTMLElement) => within(dialog).getByLabelText("Comprovante da devolução");
const givenBack = (dialog: HTMLElement) => within(dialog).getByRole("radio", { name: "O dinheiro foi devolvido" });
const mistake = (dialog: HTMLElement) =>
  within(dialog).getByRole("radio", { name: "Foi digitado por engano: nenhum dinheiro saiu nem entrou" });
const confirm = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "Estornar baixa" }));

async function choose(dialog: HTMLElement) {
  await userEvent.upload(field(dialog), PDF());
  await within(dialog).findByText("devolucao.pdf");
}

describe("the proof that the money came back", () => {
  it("is not asked when the server doesn't ask for it", async () => {
    const dialog = await show({ required: false });
    expect(within(dialog).queryByLabelText("Comprovante da devolução")).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("radio")).not.toBeInTheDocument();
    await giveReason();
    await confirm(dialog);
    await waitFor(() => expect(calls).toEqual(["reverse"]));
  });

  it("keeps the payment and takes the focus to the field when it is missing", async () => {
    answerUploads(stored);
    const dialog = await show();
    await giveReason();
    await confirm(dialog);

    await waitFor(() => expect(field(dialog)).toHaveAccessibleDescription("Anexe o comprovante para continuar."));
    expect(field(dialog)).toHaveFocus();
    expect(field(dialog)).toBeInvalid();
    expect(within(dialog).getByText("A baixa não foi estornada.")).toBeInTheDocument();
    expect(calls).toEqual([]);
  });

  it("sends the file as the proof of the refund and then reverses, by keyboard", async () => {
    answerUploads(stored);
    const onReversed = vi.fn();
    const dialog = await show({ onReversed });
    await choose(dialog);
    await giveReason();
    await userEvent.tab();
    await userEvent.tab();
    expect(within(dialog).getByRole("button", { name: "Estornar baixa" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(onReversed).toHaveBeenCalledOnce());
    expect(calls).toEqual(["upload", "reverse"]);
    expect(bodies[0]).toMatch(/name="refund"\r\n\r\ntrue/);
    expect(bodies[0]).toMatch(/name="type"\r\n\r\ncomprovante/);
  });

  it("sends the same key again after a failed upload and doesn't reverse before it", async () => {
    answerUploads((attempt) => (attempt === 1 ? failed(500, "internal", "Falhou aqui.") : stored()));
    const dialog = await show();
    await choose(dialog);
    await giveReason();
    await confirm(dialog);
    await waitFor(() => expect(field(dialog)).toHaveAccessibleDescription("Falhou aqui."));
    expect(calls).toEqual(["upload"]);

    await confirm(dialog);
    await waitFor(() => expect(calls).toEqual(["upload", "upload", "reverse"]));
    expect(keys[1]).toBe(keys[0]);
  });

  it("doesn't upload the file twice when only the reversal failed", async () => {
    answerUploads(stored);
    let attempts = 0;
    server.use(
      http.delete("/settlements/{id}", ({ response }) => {
        attempts += 1;
        calls.push("reverse");
        return attempts === 1
          ? response(422).json(errorBody("period_closed", "O mês está fechado."))
          : response(200).json({ data: aSettlement() });
      }),
    );
    const dialog = await show();
    await choose(dialog);
    await giveReason();
    await confirm(dialog);
    expect(await within(dialog).findByText("O mês está fechado.")).toBeInTheDocument();

    await confirm(dialog);
    await waitFor(() => expect(calls).toEqual(["upload", "reverse", "reverse"]));
  });

  it("shows the server's refusal of the payment's own proof under the field", async () => {
    const refusal = "Este arquivo já é o comprovante do pagamento. Anexe o comprovante da devolução do dinheiro.";
    answerUploads(() => failed(422, "refund_proof_is_payment_proof", refusal));
    const dialog = await show();
    await choose(dialog);
    await giveReason();
    await confirm(dialog);

    await waitFor(() => expect(field(dialog)).toHaveAccessibleDescription(refusal));
    expect(calls).toEqual(["upload"]);
  });

  it("asks to confirm a file already attached elsewhere", async () => {
    answerUploads((attempt) => (attempt === 1 ? failed(409, "possible_duplicate", "Possível duplicidade.", { duplicates: [] }) : stored()));
    const dialog = await show();
    await choose(dialog);
    await giveReason();
    await confirm(dialog);
    await waitFor(() => expect(field(dialog)).toHaveAccessibleDescription(/Este arquivo já está anexado em outro lugar/));

    await confirm(dialog);
    await waitFor(() => expect(calls).toEqual(["upload", "upload", "reverse"]));
    expect(bodies[0]).not.toContain('name="confirm_duplicate"');
    expect(bodies[1]).toContain('name="confirm_duplicate"');
  });

  it("sends the file again when the server no longer finds the proof", async () => {
    answerUploads(stored);
    let attempts = 0;
    server.use(
      http.delete("/settlements/{id}", ({ response }) => {
        attempts += 1;
        calls.push("reverse");
        return attempts === 1
          ? response(422).json(errorBody("refund_proof_required", "Anexe o comprovante."))
          : response(200).json({ data: aSettlement() });
      }),
    );
    const dialog = await show();
    await choose(dialog);
    await giveReason();
    await confirm(dialog);
    expect(await within(dialog).findByText("Anexe o comprovante.")).toBeInTheDocument();

    await confirm(dialog);
    await waitFor(() => expect(calls).toEqual(["upload", "reverse", "upload", "reverse"]));
    expect(keys[1]).not.toBe(keys[0]);
  });

  it("warns of another amount and reverses when it is confirmed again", async () => {
    const warning = "O comprovante da devolução é de R$ 9,00, e a baixa foi de R$ 10,00. Se está certo, confirme o estorno de novo.";
    const sent: unknown[] = [];
    answerUploads(stored);
    server.use(
      http.delete("/settlements/{id}", async ({ request, response }) => {
        sent.push(await request.json());
        return sent.length === 1
          ? response(409).json(errorBody("refund_proof_amount_differs", warning))
          : response(200).json({ data: aSettlement() });
      }),
    );
    const onReversed = vi.fn();
    const dialog = await show({ onReversed });
    await choose(dialog);
    await giveReason("Venda desfeita.");
    await confirm(dialog);
    expect(await within(dialog).findByText(warning)).toBeInTheDocument();
    expect(onReversed).not.toHaveBeenCalled();

    await confirm(dialog);
    await waitFor(() => expect(onReversed).toHaveBeenCalledOnce());
    expect(calls).toEqual(["upload"]);
    expect(sent).toEqual([
      { reason: "Venda desfeita.", to_correct: false },
      { reason: "Venda desfeita.", to_correct: false, confirm_refund_amount: true },
    ]);
  });
});

describe("a payment that exists, typed with wrong data", () => {
  const wrongData = (dialog: HTMLElement) =>
    within(dialog).getByRole("radio", { name: "O pagamento existe, lancei com dado errado" });

  it("asks for no proof and sends the statement with the reason", async () => {
    const sent: unknown[] = [];
    server.use(
      http.delete("/settlements/{id}", async ({ request, response }) => {
        sent.push(await request.json());
        return response(200).json({ data: aSettlement() });
      }),
    );
    const onReversed = vi.fn();
    const dialog = await show({ onReversed });
    await userEvent.click(wrongData(dialog));
    expect(wrongData(dialog)).toBeChecked();
    expect(within(dialog).queryByLabelText("Comprovante da devolução")).not.toBeInTheDocument();

    await confirm(dialog);
    expect(within(dialog).getByRole("textbox", { name: "Motivo do estorno" })).toHaveAccessibleDescription(
      "Escreva o motivo do estorno (pelo menos 10 caracteres).",
    );
    expect(sent).toEqual([]);

    await giveReason("Valor com um zero a mais.");
    await confirm(dialog);
    await waitFor(() => expect(onReversed).toHaveBeenCalledOnce());
    expect(calls).toEqual([]);
    expect(sent).toEqual([{ reason: "Valor com um zero a mais.", to_correct: false, wrong_data: true }]);
  });

  it("shows the server's refusal in the dialog", async () => {
    const refusal = "Escolha uma opção ou a outra. Nada foi estornado.";
    server.use(
      http.delete("/settlements/{id}", ({ response }) => response(422).json(errorBody("invalid", refusal, "wrong_data"))),
    );
    const dialog = await show();
    await userEvent.click(wrongData(dialog));
    await giveReason();
    await confirm(dialog);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(refusal);
    expect(wrongData(dialog)).toBeChecked();
  });
});

describe("a payment typed by mistake", () => {
  it("is chosen by keyboard, asks for no proof and sends what the person stated with the reason", async () => {
    const sent: unknown[] = [];
    server.use(
      http.delete("/settlements/{id}", async ({ request, response }) => {
        sent.push(await request.json());
        return response(200).json({ data: aSettlement() });
      }),
    );
    const onReversed = vi.fn();
    const dialog = await show({ onReversed });
    expect(givenBack(dialog)).toBeChecked();
    expect(mistake(dialog)).not.toBeChecked();
    givenBack(dialog).focus();
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() => expect(mistake(dialog)).toBeChecked());
    expect(within(dialog).queryByLabelText("Comprovante da devolução")).not.toBeInTheDocument();

    await confirm(dialog);
    expect(within(dialog).getByRole("textbox", { name: "Motivo do estorno" })).toHaveAccessibleDescription(
      "Escreva o motivo do estorno (pelo menos 10 caracteres).",
    );
    expect(sent).toEqual([]);

    await giveReason("Digitada duas vezes.");
    await confirm(dialog);
    await waitFor(() => expect(onReversed).toHaveBeenCalledOnce());
    expect(calls).toEqual([]);
    expect(sent).toEqual([{ reason: "Digitada duas vezes.", to_correct: false, no_money_moved: true }]);
  });

  it("isn't stated when the person goes back to the money given back", async () => {
    const dialog = await show();
    await userEvent.click(mistake(dialog));
    await userEvent.click(givenBack(dialog));
    await giveReason();
    await confirm(dialog);
    await waitFor(() => expect(field(dialog)).toHaveAccessibleDescription("Anexe o comprovante para continuar."));
    expect(calls).toEqual([]);
  });

  it("shows the server's refusal in the dialog", async () => {
    const refusal =
      "Esta baixa não passou por nenhuma conta do caixa. Estorne sem marcar que foi digitada por engano, só com o motivo. Nada foi estornado.";
    server.use(
      http.delete("/settlements/{id}", ({ response }) =>
        response(422).json(errorBody("invalid", refusal, "no_money_moved")),
      ),
    );
    const dialog = await show();
    await userEvent.click(mistake(dialog));
    await giveReason();
    await confirm(dialog);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(refusal);
    expect(mistake(dialog)).toBeChecked();
  });
});
