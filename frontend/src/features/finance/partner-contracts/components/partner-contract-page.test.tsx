import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { PARTNER_CONTRACT_ID, SACK, aLoad, aPartnerContract, anAttachment } from "../test/factories";
import { partnerHttp, servePartnerContract } from "../test/serve";
import { PartnerContractPage } from "./partner-contract-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function renderPage(membership?: ReturnType<typeof restrictedTo>) {
  return renderInCompany(<PartnerContractPage id={PARTNER_CONTRACT_ID} />, membership ? { membership } : {});
}

describe("PartnerContractPage", () => {
  beforeEach(() => resetNavigation());

  it("shows the full name, the always-on notice and the progress", async () => {
    servePartnerContract(aPartnerContract());
    renderPage();
    expect(await screen.findByRole("heading", { level: 1, name: /Contrato de sócio 004\/2026 · Magno para Trading Y/ })).toBeInTheDocument();
    expect(screen.getByText(/nada entra nas vendas, nas contas nem no resultado da empresa/)).toBeInTheDocument();
    const progress = screen.getByRole("region", { name: "Andamento" });
    expect(within(progress).getByText("1.200,00 sc")).toBeInTheDocument();
    expect(within(progress).getByText("3.800,00 sc")).toBeInTheDocument();
    expect(screen.queryByText(/Entregue acima do contrato/)).not.toBeInTheDocument();
  });

  it("warns about over-delivery, a closed contract and a former sócio", async () => {
    servePartnerContract(
      aPartnerContract({
        status: "closed",
        closed_at: "2026-11-20T10:00:00-03:00",
        over_delivered: 50 * SACK,
        seller_is_shareholder: false,
        delivered: 5050 * SACK,
        to_deliver: 0,
      }),
    );
    renderPage();
    expect(await screen.findByText("Entregue acima do contrato: 50,00 sc.")).toBeInTheDocument();
    expect(screen.getByText(/Este contrato foi encerrado em 20\/11\/2026/)).toBeInTheDocument();
    expect(screen.getByText(/Magno não é mais sócio nas configurações/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Reabrir contrato" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Editar" })).not.toBeInTheDocument();
  });

  it("lists loads with the harvest note and no money", async () => {
    servePartnerContract(
      aPartnerContract({
        loads: [aLoad(), aLoad({ withdrawal_id: "w2", ticket_scale_code: null, harvest_differs: true, harvest_name: "Soja 2024/25" })],
      }),
    );
    renderPage();
    const loads = await screen.findByRole("region", { name: "Cargas (2)" });
    expect(within(loads).getByText("Ticket 48213")).toBeInTheDocument();
    expect(within(loads).getByText("Saída manual")).toBeInTheDocument();
    expect(within(loads).getByText("Carga lançada na safra Soja 2024/25.")).toBeInTheDocument();
    expect(within(loads).queryByText(/R\$/)).not.toBeInTheDocument();
  });

  it("unlinks a load naming the contract it is linked to", async () => {
    const user = userEvent.setup();
    const deleted: string[] = [];
    servePartnerContract(aPartnerContract({ loads: [aLoad()] }));
    server.use(
      partnerHttp.delete("/withdrawals/{id}/partner-contract", ({ request, response }) => {
        deleted.push(new URL(request.url).searchParams.get("partner_contract_id") ?? "");
        return response(200).json({ data: {} });
      }),
    );
    renderPage();
    await user.click(await screen.findByRole("button", { name: "Ações da carga de 12/11/2026" }));
    await user.click(await screen.findByRole("menuitem", { name: "Desligar do contrato" }));
    await user.click(await screen.findByRole("button", { name: "Desligar" }));
    await waitFor(() => expect(deleted).toEqual([aPartnerContract().id]));
  });

  it("says the link changed on a 409 when unlinking, closes the dialog and shows no generic error", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => undefined as never);
    const user = userEvent.setup();
    servePartnerContract(aPartnerContract({ loads: [aLoad()] }));
    server.use(
      partnerHttp.delete("/withdrawals/{id}/partner-contract", ({ response }) =>
        response(409).json(errorBody("conflict", "Registro alterado.")),
      ),
    );
    renderPage();
    await user.click(await screen.findByRole("button", { name: "Ações da carga de 12/11/2026" }));
    await user.click(await screen.findByRole("menuitem", { name: "Desligar do contrato" }));
    await user.click(await screen.findByRole("button", { name: "Desligar" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith(expect.stringMatching(/O vínculo desta carga mudou/)));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Desligar" })).toBeNull());
  });

  it("disables Remover when a load is linked", async () => {
    const user = userEvent.setup();
    servePartnerContract(aPartnerContract({ loads: [aLoad()] }));
    renderPage();
    await user.click(await screen.findByRole("button", { name: "Mais ações" }));
    expect(await screen.findByText("Tem cargas ligadas. Encerre o contrato.")).toBeInTheDocument();
  });

  it("shows the notes with the load line and the exact sentence", async () => {
    servePartnerContract(
      aPartnerContract({
        loads: [aLoad()],
        attachments: [
          anAttachment({ withdrawal_id: "w1", withdrawal_ticket_scale_code: "48213", withdrawal_linked: false }),
          anAttachment({ id: "a2", file_name: "gone.pdf", removed_at: "2026-11-13T10:00:00-03:00", removed_by: { user_id: "u", name: "Ana" } }),
        ],
      }),
    );
    renderPage();
    expect(await screen.findByRole("heading", { level: 2, name: "Notas do sócio (1)" })).toBeInTheDocument();
    expect(screen.getByText("A nota do sócio fica guardada aqui, no contrato. Ela não entra nas notas da empresa.")).toBeInTheDocument();
    expect(screen.getByText(/Carga: ticket 48213 \(desligada do contrato\)/)).toBeInTheDocument();
    expect(screen.getByText(/Nota removida por Ana em 13\/11\/2026/)).toBeInTheDocument();
  });

  it("opens a photo note in the viewer instead of a new tab", async () => {
    const user = userEvent.setup();
    const open = vi.spyOn(window, "open").mockImplementation(() => null);
    servePartnerContract(
      aPartnerContract({
        attachments: [anAttachment({ kind: "photo", content_type: "image/jpeg", file_name: "nota-1.jpg" })],
      }),
    );
    renderPage();
    await user.click(await screen.findByRole("button", { name: "Abrir nota-1.jpg" }));
    expect(await screen.findByRole("dialog")).toBeVisible();
    expect(open).not.toHaveBeenCalled();
    open.mockRestore();
  });

  it("keeps the focus on the list when the open photo is removed meanwhile", async () => {
    const photo = anAttachment({ kind: "photo", content_type: "image/jpeg", file_name: "nota-1.jpg" });
    servePartnerContract(aPartnerContract({ attachments: [photo] }));
    const { queryClient } = renderPage();
    const list = (await screen.findByRole("listitem", { name: "nota-1.jpg" })).closest("ul");
    await userEvent.click(screen.getByRole("button", { name: "Abrir nota-1.jpg" }));
    expect(await screen.findByRole("dialog", { name: "Foto 1 de 1" })).toBeInTheDocument();

    servePartnerContract(
      aPartnerContract({ attachments: [{ ...photo, removed_at: "2026-11-13T10:00:00-03:00", removed_by: { user_id: "u", name: "Ana" } }] }),
    );
    void queryClient.invalidateQueries();

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(list).toHaveFocus());
  });

  it("opens a PDF note in a tab opened at the click", async () => {
    const user = userEvent.setup();
    const tab = { opener: {}, closed: false, location: { href: "" }, close: vi.fn() };
    const open = vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
    servePartnerContract(aPartnerContract({ attachments: [anAttachment()] }));
    let answer = () => {};
    const waiting = new Promise<void>((resolve) => {
      answer = resolve;
    });
    server.use(
      rawHttp.get(/\/partner-contracts\/.+\/attachments\/.+/, async () => {
        await waiting;
        return new HttpResponse("%PDF", { headers: { "content-type": "application/pdf" } });
      }),
    );
    renderPage();
    await user.click(await screen.findByRole("button", { name: `Abrir ${anAttachment().file_name}` }));
    expect(open).toHaveBeenCalledOnce();
    expect(tab.location.href).toBe("");
    answer();
    await waitFor(() => expect(tab.location.href).toMatch(/^blob:/));
    expect(tab.opener).toBeNull();
    tab.closed = true;
    open.mockRestore();
  });

  it("closes the tab and says why when the PDF note does not come", async () => {
    const user = userEvent.setup();
    const tab = { opener: {}, closed: false, location: { href: "" }, close: vi.fn() };
    const open = vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window);
    const error = vi.spyOn(notify, "error");
    servePartnerContract(aPartnerContract({ attachments: [anAttachment()] }));
    server.use(rawHttp.get(/\/partner-contracts\/.+\/attachments\/.+/, () => HttpResponse.error()));
    renderPage();
    await user.click(await screen.findByRole("button", { name: `Abrir ${anAttachment().file_name}` }));
    await waitFor(() => expect(tab.close).toHaveBeenCalledOnce());
    expect(error).toHaveBeenCalledOnce();
    open.mockRestore();
  });

  it("shows the removal date of a note in Brasília time (not the UTC day)", async () => {
    servePartnerContract(
      aPartnerContract({
        attachments: [
          anAttachment({ id: "a3", file_name: "late.pdf", removed_at: "2026-11-14T01:30:00Z", removed_by: { user_id: "u", name: "Ana" } }),
        ],
      }),
    );
    renderPage();
    expect(await screen.findByText(/Nota removida por Ana em 13\/11\/2026/)).toBeInTheDocument();
  });

  it("changes the load of a note with PATCH", async () => {
    const user = userEvent.setup();
    const bodies: unknown[] = [];
    servePartnerContract(aPartnerContract({ loads: [aLoad()], attachments: [anAttachment()] }));
    server.use(
      partnerHttp.patch("/partner-contracts/{id}/attachments/{attachment_id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: anAttachment({ withdrawal_id: "01960000-0000-7000-8000-0000000000c6" }) });
      }),
    );
    renderPage();
    await user.click(await screen.findByRole("button", { name: /Mudar a carga: contrato-socio/ }));
    await user.click(await screen.findByRole("combobox", { name: "Carga" }));
    await user.click(await screen.findByRole("option", { name: /Ticket 48213/ }));
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ withdrawal_id: "01960000-0000-7000-8000-0000000000c6" }]));
  });

  it("keeps the window of the load open while it saves", async () => {
    const user = userEvent.setup();
    let answer: () => void = () => undefined;
    const held = new Promise<void>((resolve) => {
      answer = resolve;
    });
    servePartnerContract(aPartnerContract({ loads: [aLoad()], attachments: [anAttachment()] }));
    server.use(
      partnerHttp.patch("/partner-contracts/{id}/attachments/{attachment_id}", async ({ response }) => {
        await held;
        return response(200).json({ data: anAttachment() });
      }),
    );
    renderPage();
    await user.click(await screen.findByRole("button", { name: /Mudar a carga: contrato-socio/ }));
    await user.click(await screen.findByRole("button", { name: "Salvar" }));

    const cancel = await screen.findByRole("button", { name: "Cancelar" });
    await waitFor(() => expect(cancel).toBeDisabled());
    await user.keyboard("{Escape}");
    expect(cancel).toBeInTheDocument();
    answer();
    await waitFor(() => expect(cancel).not.toBeInTheDocument());
  });

  it("is read-only for a reader without update", async () => {
    servePartnerContract(aPartnerContract({ attachments: [anAttachment()] }));
    renderPage(restrictedTo("partner_contract:read"));
    expect(await screen.findByText("Você pode ver as notas, mas não anexar nem remover.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Adicionar notas" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mais ações" })).not.toBeInTheDocument();
  });

  it("shows forbidden without partner_contract:read, and not found on 404", async () => {
    renderPage(restrictedTo("contract:read"));
    expect(await screen.findByText(/permissão/i)).toBeInTheDocument();
  });

  it("shows the not found state", async () => {
    server.use(
      partnerHttp.get("/partner-contracts/{id}", ({ response }) =>
        response(404).json({ error: { code: "not_found", message: "Registro não encontrado.", field: null } }),
      ),
    );
    renderPage();
    expect(await screen.findByText("Registro não encontrado")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para contratos de sócios" })).toBeInTheDocument();
  });

  it("goes to the edit page", async () => {
    const user = userEvent.setup();
    servePartnerContract(aPartnerContract());
    renderPage();
    await user.click(await screen.findByRole("button", { name: "Editar" }));
    expect(router.push).toHaveBeenCalledWith(`/comercial/contratos-de-socios/${PARTNER_CONTRACT_ID}/editar`);
  });
});
