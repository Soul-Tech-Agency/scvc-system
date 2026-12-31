import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Contract } from "../api/contracts";
import { contractKeys } from "../api/keys";
import { SALE_CONTRACT_ID, aContract, aSaleContract } from "../test/factories";
import {
  farmCompany,
  renderPage,
  serveContract,
  serveContractLinks,
  serveFixations,
  servePurchases,
  serveSales,
} from "../test/helpers";
import { USER_ANA, anAttachment } from "../test/signed-copies";
import { ContractPage } from "./contract-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const NOTICE = "Contrato removido por Maria em 10/01/2027.";
const live = aSaleContract({ number: "902/2026", version: 4 });
const removed = aSaleContract({
  number: "902/2026",
  deleted_at: "2027-01-10T15:00:00Z",
  removed_by_name: "Maria",
  removal_reason: "Digitado duas vezes.\nO certo é o 901/2026.",
  version: 3,
});

beforeEach(() => resetNavigation());

function serve(read: () => Contract) {
  serveContractLinks(() => []);
  serveFixations(() => []);
  serveSales(() => []);
  servePurchases(() => []);
  return serveContract(read);
}

function show(options?: Parameters<typeof renderPage>[1]) {
  return renderPage(<ContractPage id={SALE_CONTRACT_ID} />, options);
}

describe("The page of a removed contract", () => {
  it("says who removed it, when and why, and keeps the terms and the signed copies to read", async () => {
    serve(() => ({
      ...removed,
      pricing: "fixed",
      price_per_sack: 6_500,
      signed: true,
      attachments: [
        anAttachment({ file_name: "contrato-902-2026-1.pdf" }),
        anAttachment({
          id: "a2",
          file_name: "contrato-902-2026-2.pdf",
          removed_by: { user_id: USER_ANA, name: "Ana" },
          removed_at: "2026-11-02T12:00:00Z",
        }),
      ],
    }));
    show();
    expect(
      await screen.findByRole("heading", { level: 1, name: "Contrato de venda 902/2026 · Empresa B" }),
    ).toBeInTheDocument();
    expect(screen.getByText(NOTICE).closest("[role=status]")).toHaveTextContent(
      "Motivo: Digitado duas vezes. O certo é o 901/2026.",
    );
    expect(screen.getByText("Removido")).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent)).toEqual([
      "O contrato",
      "Vias assinadas (1)",
      "Padrão de classificação",
    ]);
    expect(screen.getAllByRole("listitem", { name: /^contrato-902/ })).toHaveLength(1);
    expect(screen.queryByText(/^Via removida/)).not.toBeInTheDocument();
    for (const name of ["Adicionar vias", "Mudar o número", "Mudar os compradores", "Definir os itens"]) {
      expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
      expect(screen.queryByRole("link", { name })).not.toBeInTheDocument();
    }

    await userEvent.click(screen.getByRole("button", { name: "Ações da via contrato-902-2026-1.pdf" }));
    const copy = await screen.findByRole("menu");
    expect(within(copy).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Abrir", "Baixar", "Remover"]);
    await userEvent.keyboard("{Escape}");
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver histórico"]);
    expect(within(menu).getByRole("menuitem", { name: "Ver histórico" })).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?entidade=contract&registro=${SALE_CONTRACT_ID}`,
    );
  });

  it("says what it doesn't know about one removed before the reason was asked", async () => {
    serve(() => ({ ...removed, removed_by_name: null, removal_reason: null }));
    show();
    expect(await screen.findByText("Contrato removido em 10/01/2027.")).toBeInTheDocument();
    expect(screen.getByText("Sem motivo registrado.")).toBeInTheDocument();
    expect(screen.getByText("Nenhuma via guardada.")).toBeInTheDocument();
  });

  it("erases a signed copy for who may change contracts, and still takes no new one", async () => {
    const success = vi.spyOn(notify, "success");
    let copy = anAttachment({ file_name: "contrato-902-2026-1.pdf" });
    const erased: string[] = [];
    serve(() => ({ ...removed, signed: copy.removed_at === null, attachments: [copy] }));
    server.use(
      http.delete("/contracts/{id}/attachments/{attachment_id}", ({ params, response }) => {
        erased.push(params.attachment_id);
        copy = { ...copy, removed_by: copy.uploaded_by, removed_at: "2027-01-11T12:00:00Z" };
        return response(204).empty();
      }),
    );
    show({ membership: restrictedTo("contract:read", "contract:update") });
    await userEvent.click(await screen.findByRole("button", { name: "Ações da via contrato-902-2026-1.pdf" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover esta via?" });
    expect(dialog).toHaveAccessibleDescription(
      "O arquivo contrato-902-2026-1.pdf é apagado de vez e não há como recuperá-lo. O contrato continua removido.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await screen.findByText("Nenhuma via guardada.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Vias assinadas (0)" })).toHaveFocus());
    expect(success).toHaveBeenCalledWith("Via removida.");
    expect(erased).toEqual([copy.id]);
    expect(screen.queryByRole("button", { name: "Adicionar vias" })).not.toBeInTheDocument();
  });

  describe("when it was closed before being removed", () => {
    const OWNER_REMOVES = "Contrato encerrado: só o dono remove uma via assinada.";
    const closed = { ...removed, status: "closed" as const, closed_at: "2026-12-20T12:00:00Z" };
    const withCopy = { ...closed, signed: true, attachments: [anAttachment({ file_name: "contrato-902-2026-1.pdf" })] };
    const openMenu = async () => {
      await userEvent.click(await screen.findByRole("button", { name: "Ações da via contrato-902-2026-1.pdf" }));
      await screen.findByRole("menuitem", { name: "Baixar" });
    };

    it("leaves the signed copy to the owner", async () => {
      serve(() => withCopy);
      show({ membership: restrictedTo("contract:read", "contract:update") });
      expect(await screen.findByText(OWNER_REMOVES)).toBeInTheDocument();
      await openMenu();
      expect(screen.queryByRole("menuitem", { name: "Remover" })).not.toBeInTheDocument();
    });

    it("lets the owner erase it, saying that the contract is closed", async () => {
      serve(() => withCopy);
      show();
      await openMenu();
      expect(screen.queryByText(OWNER_REMOVES)).not.toBeInTheDocument();
      await userEvent.click(screen.getByRole("menuitem", { name: "Remover" }));
      expect(await screen.findByRole("alertdialog", { name: "Remover esta via?" })).toHaveAccessibleDescription(
        "O contrato está encerrado. O arquivo contrato-902-2026-1.pdf é apagado de vez e não há como recuperá-lo. O contrato continua removido.",
      );
    });

    it("says nothing about the owner when no copy was kept", async () => {
      serve(() => closed);
      show({ membership: restrictedTo("contract:read", "contract:update") });
      expect(await screen.findByText("Nenhuma via guardada.")).toBeInTheDocument();
      expect(screen.queryByText(OWNER_REMOVES)).not.toBeInTheDocument();
    });
  });

  it("sends who can't bring it back to the owner", async () => {
    serve(() => ({ ...removed, signed: true, attachments: [anAttachment({ file_name: "contrato-902-2026-1.pdf" })] }));
    show({ membership: restrictedTo("contract:read") });
    expect(await screen.findByText("Para trazer de volta, peça ao dono.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Trazer de volta" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mais ações" })).not.toBeInTheDocument();
    expect(screen.queryByText("Você pode ver as vias, mas não anexar nem remover.")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ações da via contrato-902-2026-1.pdf" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Abrir", "Baixar"]);
  });

  it("does not exist for a farm when it is a purchase", async () => {
    serve(() => aContract({ deleted_at: removed.deleted_at }));
    show({ company: farmCompany });
    expect(await screen.findByRole("heading", { name: "Esta área não existe para a sua companhia" })).toBeInTheDocument();
    expect(screen.queryByText(/^Contrato removido/)).not.toBeInTheDocument();
  });

  it("stays on the screen while it is read again", async () => {
    let answer = () => {};
    const held = new Promise<void>((resolve) => {
      answer = resolve;
    });
    let reads = 0;
    server.use(
      http.get("/contracts/{id}", async ({ response }) => {
        reads += 1;
        if (reads > 1) await held;
        return response(200).json({ data: { ...removed, removed_by_name: reads > 1 ? "Ana" : "Maria" } });
      }),
    );
    const { queryClient } = show();
    await screen.findByText(NOTICE);
    act(() => void queryClient.invalidateQueries({ queryKey: contractKeys.detail(SALE_CONTRACT_ID) }));
    await waitFor(() => expect(reads).toBe(2));
    expect(screen.getByText(NOTICE)).toBeInTheDocument();
    answer();
    expect(await screen.findByText("Contrato removido por Ana em 10/01/2027.")).toBeInTheDocument();
  });

  it("takes the place of the contract that somebody else removed first", async () => {
    let contract: Contract = live;
    serve(() => contract);
    server.use(
      http.delete("/contracts/{id}", ({ response }) => {
        contract = removed;
        return response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Digitado duas vezes.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await screen.findByText(NOTICE)).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("brings the contract back in place, with its version, and puts the focus on the title", async () => {
    const success = vi.spyOn(notify, "success");
    let contract: Contract = removed;
    const bodies: unknown[] = [];
    serve(() => contract);
    server.use(
      http.post("/contracts/{id}/restore", async ({ request, response }) => {
        bodies.push(await request.json());
        contract = live;
        return response(200).json({ data: contract });
      }),
    );
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Trazer de volta" }));
    const dialog = await screen.findByRole("alertdialog", {
      name: "Trazer de volta o contrato de venda 902/2026 com Empresa B?",
    });
    await userEvent.click(within(dialog).getByRole("button", { name: "Trazer de volta" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Contrato de volta."));
    expect(bodies).toEqual([{ version: 3 }]);
    expect(await screen.findByRole("heading", { level: 2, name: "Fixações" })).toBeInTheDocument();
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });

  it("says at once that it can't come back when another buyer is gone", async () => {
    serve(() => ({
      ...removed,
      buyers: [
        { partner_id: "b1", name: "Empresa B", document: null, principal: true },
        { partner_id: "b2", name: null, document: null, principal: false },
      ],
    }));
    show();
    await userEvent.click(await screen.findByRole("button", { name: "Trazer de volta" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveAccessibleDescription(/^O cadastro de um parceiro deste contrato foi removido/);
    expect(within(dialog).getAllByRole("button").map((button) => button.textContent)).toEqual(["Fechar"]);
  });

  it("has no serious axe violation, on a computer and on a phone", async () => {
    serve(() => removed);
    for (const width of [1280, 320]) {
      setViewportWidth(width);
      const page = show();
      await screen.findByText(NOTICE);
      expect(await seriousAxeViolations()).toEqual([]);
      page.unmount();
    }
  });
});
