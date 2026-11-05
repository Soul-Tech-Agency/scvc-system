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

import { aDocument, URL_OF } from "../test/factories";
import { XhrOverFetch } from "../test/xhr-over-fetch";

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
});
