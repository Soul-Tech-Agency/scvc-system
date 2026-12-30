import { focusManager } from "@tanstack/react-query";
import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import { serveOpenItems } from "../test/partner-open-items";
import { RemovePartnerDialog } from "./remove-partner-dialog";

const joao = aPartner({ id: "p1" });
const NOTHING = "Nada em aberto: sem saldo no estoque, dívida de grão, conta ou contrato.";

function show(options: Partial<ActiveCompany> = {}) {
  const onOpenChange = vi.fn();
  const onRemoved = vi.fn();
  const dialog = (open: boolean) => (
    <RemovePartnerDialog partner={joao} open={open} onOpenChange={onOpenChange} onRemoved={onRemoved} />
  );
  const { rerender } = renderInCompany(dialog(true), options);
  return { onOpenChange, onRemoved, setOpen: (open: boolean) => rerender(dialog(open)) };
}

const plain = (element: Element) => element.textContent?.replace(/\s+/g, " ");
const confirmButton = (name = "Remover") => screen.getByRole("button", { name });

describe("RemovePartnerDialog", () => {
  it("lists what is still open, each with the link to its list", async () => {
    const asked = serveOpenItems({
      balance: 2,
      grain_debt: 1,
      receivable: 2,
      payable: 1,
      contract: 1,
      service_contract: 3,
      seller_contract: 1,
      buyer_contract: 2,
    });
    show();

    expect(await screen.findByText("Este parceiro ainda tem:")).toBeInTheDocument();
    const newTab = "(abre em outra aba)";
    expect(screen.getAllByRole("link").map((link) => [plain(link), link.getAttribute("href")])).toEqual([
      [`2 saldos no estoque ${newTab}`, "/estoque/saldos?dono=p1&safra=todas"],
      [`1 dívida de grão ${newTab}`, "/estoque/dividas-de-grao?dono=p1"],
      [`2 contas a receber em aberto (R$ 1.000,00) ${newTab}`, "/financeiro/contas-a-receber?parceiro=p1"],
      [`1 conta a pagar em aberto (R$ 500,00) ${newTab}`, "/financeiro/contas-a-pagar?parceiro=p1"],
      [`1 contrato de compra ou venda aberto ${newTab}`, "/comercial/contratos?parceiro=p1&safra=todas"],
      [`3 contratos de serviço abertos ${newTab}`, "/comercial/contratos/servico?cliente=p1&safra=todas"],
      [`1 contrato de sócio aberto, como vendedor ${newTab}`, "/comercial/contratos-de-socios?socio=p1&safra=todas"],
      [
        `2 contratos de sócio abertos, como comprador ${newTab}`,
        "/comercial/contratos-de-socios?comprador=p1&safra=todas",
      ],
    ]);
    for (const link of screen.getAllByRole("link")) expect(link).toHaveAttribute("target", "_blank");
    expect([...asked].sort()).toEqual([
      "/contracts?status=open&per_page=1&partner_id=p1",
      "/partner-contracts?status=open&per_page=1&buyer_id=p1",
      "/partner-contracts?status=open&per_page=1&seller_id=p1",
      "/service-contracts?status=open&per_page=1&partner_id=p1",
      "/stock-balances?owner_id=p1&per_page=100",
      "/titles?status=open&per_page=1&partner_id=p1&kind=payable",
      "/titles?status=open&per_page=1&partner_id=p1&kind=receivable",
    ]);
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("says that his stock stops only when he has stock or owes grain", async () => {
    serveOpenItems({ grain_debt: 1 });
    const { setOpen } = show();
    expect(await screen.findByText(/^Se você remover, .* O estoque dele fica parado: /)).toBeInTheDocument();

    setOpen(false);
    serveOpenItems({ payable: 1 });
    setOpen(true);
    expect(await screen.findByText(/^Se você remover, .* não dá mais para lançar nada novo para ele\.$/)).toBeInTheDocument();
  });

  it("removes him anyway when the person goes on", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveOpenItems({ receivable: 1 });
    const removed: string[] = [];
    server.use(
      http.delete("/partners/{id}", ({ params, response }) => {
        removed.push(params.id);
        return response(200).json({ data: { ...joao, deleted_at: "2026-10-15T10:00:00Z" } });
      }),
    );
    const { onOpenChange, onRemoved } = show();

    await userEvent.click(await screen.findByRole("button", { name: "Remover mesmo assim" }));

    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(removed).toEqual(["p1"]);
    expect(onRemoved).toHaveBeenCalledOnce();
    expect(success).toHaveBeenCalledWith("Parceiro removido.");
  });

  it("waits for every list before it says that nothing is open", async () => {
    serveOpenItems();
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.get("/contracts", async ({ response }) => {
        await gate;
        return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } });
      }),
    );
    show();

    expect(screen.getByRole("status")).toHaveTextContent("Conferindo saldos, contas e contratos…");
    expect(confirmButton()).toBeDisabled();
    release();
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent(NOTHING));
    expect(confirmButton()).toBeEnabled();
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
  });

  it("says what the person has no permission to check, and never that nothing is open", async () => {
    const asked = serveOpenItems();
    show({ membership: restrictedTo("partner:read", "partner:delete", "title:read") });

    expect(
      await screen.findByText(
        "Não foi possível conferir o estoque, os contratos, os contratos de serviço e os contratos de sócio, porque você não tem permissão para ver. Pode haver algo em aberto.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(NOTHING)).not.toBeInTheDocument();
    expect(confirmButton()).toBeEnabled();
    expect(asked.every((request) => request.startsWith("/titles?"))).toBe(true);
  });

  it("treats a list refused by the server as one without permission, next to what it found", async () => {
    serveOpenItems({ balance: 1 });
    server.use(
      http.get("/titles", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    show();

    expect(await screen.findByRole("link", { name: /^1 saldo no estoque/ })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Não foi possível conferir as contas, porque você não tem permissão para ver. Pode haver algo em aberto.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
  });

  it("says which list failed, and reads only that one again", async () => {
    const asked = serveOpenItems({ contract: 1 });
    let fails = true;
    server.use(
      http.get("/contracts", ({ response }) => {
        if (!fails) return undefined;
        return response(500).json(errorBody("internal", "Erro inesperado."));
      }),
    );
    show();

    expect(
      await screen.findByText("Não foi possível conferir os contratos agora. Pode haver algo em aberto."),
    ).toBeInTheDocument();
    expect(screen.queryByText(NOTHING)).not.toBeInTheDocument();
    expect(confirmButton()).toBeEnabled();

    fails = false;
    asked.length = 0;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("link", { name: /^1 contrato de compra ou venda aberto/ })).toBeInTheDocument();
    expect(asked).toEqual(["/contracts?status=open&per_page=1&partner_id=p1"]);
    expect(within(screen.getByRole("alertdialog")).queryByText(/^Não foi possível/)).not.toBeInTheDocument();
  });

  it("does not ask a farm for the contracts only a grain merchant has", async () => {
    const asked = serveOpenItems();
    show({ company: aCompany({ kind: "farm" }) });

    expect(await screen.findByText(NOTHING)).toBeInTheDocument();
    expect(asked.map((request) => request.split("?")[0]).sort()).toEqual([
      "/contracts",
      "/stock-balances",
      "/titles",
      "/titles",
    ]);
  });

  it("reads again when the person comes back from the other tab, with the rows still on screen", async () => {
    serveOpenItems({ receivable: 1, contract: 1 });
    show();
    const link = await screen.findByRole("link", { name: /^1 contrato de compra ou venda aberto/ });

    serveOpenItems({ contract: 1 });
    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });
    expect(link).toBeInTheDocument();
    expect(confirmButton("Remover mesmo assim")).toBeEnabled();
    await waitFor(() => expect(screen.getAllByRole("link")).toEqual([link]));
    focusManager.setFocused(undefined);
  });

  it("checks again each time it opens", async () => {
    serveOpenItems();
    const { setOpen } = show();
    expect(await screen.findByText(NOTHING)).toBeInTheDocument();

    setOpen(false);
    serveOpenItems({ balance: 1 });
    setOpen(true);
    expect(screen.queryByText(NOTHING)).not.toBeInTheDocument();
    expect(confirmButton()).toBeDisabled();
    expect(await screen.findByRole("link", { name: /^1 saldo no estoque/ })).toBeInTheDocument();
  });
});
