import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { SettlementDialog } from "@/features/finance/components/settlement-dialog";
import type { Title } from "@/features/finance/api/titles";
import { aSettlement, aTitle, anAccount } from "@/features/finance/test/factories";
import { renderPage, serveAccounts } from "@/features/finance/test/helpers";
import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { aDocument, URL_OF } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 60_000 });
beforeEach(() => {
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
});
configure({ asyncUtilTimeout: 8_000 });

function Opener({ title }: { title: Title }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>Abrir</button>
      <SettlementDialog open={open} onOpenChange={setOpen} title={title} />
    </>
  );
}

async function openDialog(title: Title) {
  renderPage(<Opener title={title} />);
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  return screen.findByRole("dialog", { name: `Dar baixa em ${title.description}` });
}

function serveSettlement(counter: { posts: number }) {
  server.use(
    http.post("/settlements", ({ response }) => {
      counter.posts += 1;
      return response(201).json({ data: aSettlement() });
    }),
  );
}

async function fillAndSubmit(dialog: HTMLElement, name = "pix.pdf") {
  await userEvent.click(within(dialog).getByRole("button", { name: /Comprovante \(opcional\)/ }));
  await userEvent.upload(dialog.querySelector("input[type=file]") as HTMLInputElement, new File(["%PDF"], name, { type: "application/pdf" }));
  await waitFor(() => expect(within(dialog).getByText(name)).toBeInTheDocument());
  await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
}

const failing = (code: string, status: number, message: string, extra: Record<string, unknown> = {}, field: string | null = null) =>
  HttpResponse.json({ error: { code, message, field, ...extra } }, { status });

describe("settlement dialog with a comprovante", () => {
  it("keeps the baixa and offers to send again when the upload fails, without a second baixa", async () => {
    serveAccounts([anAccount()]);
    const counter = { posts: 0 };
    serveSettlement(counter);
    const keys: (string | null)[] = [];
    let uploads = 0;
    server.use(
      rawHttp.post(URL_OF("/documents"), ({ request }) => {
        keys.push(request.headers.get("Idempotency-Key"));
        uploads += 1;
        if (uploads === 1) return HttpResponse.json({ error: { code: "internal", message: "Falhou aqui.", field: null } }, { status: 500 });
        return HttpResponse.json({ data: aDocument({ id: "new" }) }, { status: 201 });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const dialog = await openDialog(aTitle());
    await userEvent.click(within(dialog).getByRole("button", { name: /Comprovante \(opcional\)/ }));
    await userEvent.upload(dialog.querySelector("input[type=file]") as HTMLInputElement, new File(["%PDF"], "pix.pdf", { type: "application/pdf" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O comprovante não foi enviado.");
    expect(alert).toHaveTextContent("A baixa está salva.");
    expect(alert).toHaveTextContent("Falhou aqui.");
    expect(screen.queryByRole("button", { name: "Dar baixa" })).not.toBeInTheDocument();
    expect(counter.posts).toBe(1);

    await userEvent.click(screen.getByRole("button", { name: "Tentar enviar de novo" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada. Comprovante anexado."));
    expect(counter.posts).toBe(1);
    expect(keys[0]).toBeTruthy();
    expect(keys[1]).toBe(keys[0]);
  });

  it("closes without the comprovante and says so", async () => {
    serveAccounts([anAccount()]);
    serveSettlement({ posts: 0 });
    server.use(rawHttp.post(URL_OF("/documents"), () => HttpResponse.json({ error: { code: "internal", message: "x", field: null } }, { status: 500 })));
    const success = vi.spyOn(notify, "success");
    const dialog = await openDialog(aTitle());
    await userEvent.click(within(dialog).getByRole("button", { name: /Comprovante \(opcional\)/ }));
    await userEvent.upload(dialog.querySelector("input[type=file]") as HTMLInputElement, new File(["%PDF"], "pix.pdf", { type: "application/pdf" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    await userEvent.click(await screen.findByRole("button", { name: "Fechar sem o comprovante" }));
    expect(success).toHaveBeenCalledWith("Baixa registrada. Sem comprovante.");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("does not draw the comprovante part for a payroll account without Folha", async () => {
    serveAccounts([anAccount()]);
    const dialog = await openDialog({ ...aTitle(), documents_restricted: true } as Title);
    expect(within(dialog).queryByRole("button", { name: /Comprovante/ })).not.toBeInTheDocument();
  });

  it("offers to link the same document or attach anyway on a duplicate, without blocking", async () => {
    serveAccounts([anAccount()]);
    const counter = { posts: 0 };
    serveSettlement(counter);
    const hit = { document_id: "dup1", file_name: "x.pdf", reason: "same_file", targets: [{ target: "settlement", title_id: "t9", settlement_id: "s9", label: "Baixa de 13/10/2026" }] };
    const flags: (string | null)[] = [];
    let linked: unknown = null;
    server.use(
      rawHttp.post(URL_OF("/documents"), async ({ request }) => {
        const body = await request.text();
        flags.push(/name="confirm_duplicate"/.test(body) ? "confirmed" : null);
        return flags.length === 1 ? failing("possible_duplicate", 409, "Possível duplicidade.", { duplicates: [hit] }) : HttpResponse.json({ data: aDocument({ id: "new" }) }, { status: 201 });
      }),
      rawHttp.post(URL_OF("/documents/dup1/links"), async ({ request }) => {
        linked = await request.json();
        return HttpResponse.json({ data: aDocument({ id: "dup1" }) });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const dialog = await openDialog(aTitle());
    await fillAndSubmit(dialog);
    const notice = await screen.findByRole("group", { name: "Possível duplicidade" });
    expect(screen.queryByRole("button", { name: "Tentar enviar de novo" })).not.toBeInTheDocument();
    await userEvent.click(within(notice).getByRole("button", { name: "Anexar mesmo assim" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada. Comprovante anexado."));
    expect(flags).toEqual([null, "confirmed"]);
    expect(counter.posts).toBe(1);
    expect(linked).toBeNull();
  });

  it("links the same document to the new baixa", async () => {
    serveAccounts([anAccount()]);
    serveSettlement({ posts: 0 });
    const hit = { document_id: "dup1", file_name: "x.pdf", reason: "same_transaction", targets: [] };
    let linked: unknown = null;
    server.use(
      rawHttp.post(URL_OF("/documents"), () => failing("possible_duplicate", 409, "m", { duplicates: [hit] })),
      rawHttp.post(URL_OF("/documents/dup1/links"), async ({ request }) => {
        linked = await request.json();
        return HttpResponse.json({ data: aDocument({ id: "dup1" }) });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const dialog = await openDialog(aTitle());
    await fillAndSubmit(dialog);
    await userEvent.click(await screen.findByRole("button", { name: "Vincular o mesmo documento" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Comprovante vinculado."));
    expect(linked).toMatchObject({ links: [{ target: "settlement" }] });
  });

  it("lets the person fix a field the API refused and sends again with a new key", async () => {
    serveAccounts([anAccount()]);
    serveSettlement({ posts: 0 });
    const keys: (string | null)[] = [];
    server.use(
      rawHttp.post(URL_OF("/documents"), ({ request }) => {
        keys.push(request.headers.get("Idempotency-Key"));
        return keys.length === 1 ? failing("invalid", 422, "Número de transação inválido.", {}, "transaction_id") : HttpResponse.json({ data: aDocument({ id: "new" }) }, { status: 201 });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const dialog = await openDialog(aTitle());
    await fillAndSubmit(dialog);
    const field = await screen.findByRole("textbox", { name: /Número da transação/ });
    await userEvent.type(field, "E2E123");
    await userEvent.click(screen.getByRole("button", { name: "Tentar enviar de novo" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada. Comprovante anexado."));
    expect(keys[1]).not.toBe(keys[0]);
  });

  it("says to attach later when the conta is at the limit, with no retry", async () => {
    serveAccounts([anAccount()]);
    serveSettlement({ posts: 0 });
    server.use(rawHttp.post(URL_OF("/documents"), () => failing("attachment_limit", 422, "Esta baixa já tem 10 documentos.", {}, "file")));
    const dialog = await openDialog(aTitle());
    await fillAndSubmit(dialog);
    expect(await screen.findByText("Esta baixa já tem 10 documentos.")).toBeInTheDocument();
    expect(screen.getByText("A baixa está salva. Anexe o comprovante depois, na conta.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Tentar enviar de novo" })).not.toBeInTheDocument();
  });

  it("blocks Cancel and Esc while the comprovante is uploading and shows the sending label", async () => {
    serveAccounts([anAccount()]);
    serveSettlement({ posts: 0 });
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      rawHttp.post(URL_OF("/documents"), async () => {
        await gate;
        return HttpResponse.json({ data: aDocument({ id: "new" }) }, { status: 201 });
      }),
    );
    const dialog = await openDialog(aTitle());
    await fillAndSubmit(dialog);
    expect(await within(dialog).findByRole("button", { name: "Enviando o comprovante…" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("does not show the old retry view when the dialog is opened again", async () => {
    serveAccounts([anAccount()]);
    serveSettlement({ posts: 0 });
    server.use(rawHttp.post(URL_OF("/documents"), () => failing("internal", 500, "Erro interno. Tente novamente.")));
    const title = aTitle();
    const dialog = await openDialog(title);
    await fillAndSubmit(dialog);
    await userEvent.click(await screen.findByRole("button", { name: "Fechar sem o comprovante" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
    const again = await screen.findByRole("dialog", { name: `Dar baixa em ${title.description}` });
    expect(within(again).getByRole("button", { name: "Dar baixa" })).toBeInTheDocument();
    expect(screen.queryByText("O comprovante não foi enviado.")).not.toBeInTheDocument();
  });
});
