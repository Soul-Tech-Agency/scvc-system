import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { Toaster } from "sonner";
import { describe, expect, it, vi } from "vitest";

import { accountKeys } from "@/lib/account/keys";
import { notify } from "@/lib/notify";
import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";

import { CancelPurgeDialog } from "./cancel-purge-dialog";

const canceledRequest = {
  id: "p1",
  company_id: "c9",
  requested_by: "u1",
  channel: "email" as const,
  status: "canceled" as const,
  purge_at: "2026-10-15T17:30:00Z",
  canceled_by: "u1",
  created_at: "2026-10-14T17:00:00Z",
};

function Removed({ onCanceled = vi.fn() }: { onCanceled?: () => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Cancelar o pedido
      </button>
      <CancelPurgeDialog
        open={open}
        onOpenChange={setOpen}
        target={{ kind: "removed", companyId: "c9" }}
        companyName="Cerealista Antiga"
        onCanceled={onCanceled}
      />
      <Toaster />
    </>
  );
}

async function openDialog() {
  await userEvent.click(screen.getByRole("button", { name: "Cancelar o pedido" }));
  return screen.getByRole("alertdialog", {
    name: "Cancelar o pedido para apagar Cerealista Antiga?",
  });
}

describe("CancelPurgeDialog for a removed company", () => {
  it("names the company, says what stays, and cancels with Voltar beside it", async () => {
    let path = "";
    server.use(
      http.post("/companies/{id}/purge/cancel", ({ request, response }) => {
        path = new URL(request.url).pathname;
        return response(200).json({ data: canceledRequest });
      }),
    );
    const onCanceled = vi.fn();
    const { queryClient } = renderWithProviders(<Removed onCanceled={onCanceled} />);
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");

    const dialog = await openDialog();
    expect(dialog).toHaveTextContent(
      "Nada será apagado e a companhia continua removida, com os dados guardados. Os donos são avisados.",
    );
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    expect(await screen.findByText("Pedido cancelado.")).toBeInTheDocument();
    expect(path).toBe("/companies/c9/purge/cancel");
    expect(onCanceled).toHaveBeenCalledWith(canceledRequest);
    expect(invalidate).toHaveBeenCalledWith({ queryKey: accountKeys.removedCompanies() });
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("keeps the dialog open with the API's message when the export already began", async () => {
    server.use(
      http.post("/companies/{id}/purge/cancel", ({ response }) =>
        response(422).json(
          errorBody(
            "purge_not_cancelable",
            "A exportação da companhia já começou e o pedido não pode mais ser cancelado.",
          ),
        ),
      ),
    );
    const { queryClient } = renderWithProviders(<Removed />);
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");

    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "A exportação da companhia já começou e o pedido não pode mais ser cancelado.",
    );
    expect(invalidate).toHaveBeenCalledWith({ queryKey: accountKeys.removedCompanies() });
  });

  it("says the request was already canceled on a 404 and closes", async () => {
    server.use(
      http.post("/companies/{id}/purge/cancel", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderWithProviders(<Removed />);

    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    expect(await screen.findByText("Esse pedido já tinha sido cancelado.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("keeps the network message inside the dialog", async () => {
    server.use(http.post("/companies/{id}/purge/cancel", () => Response.error()));
    renderWithProviders(<Removed />);

    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
  });
});

describe("CancelPurgeDialog for the active company", () => {
  it("tells the 404 of a company that is gone from a request already canceled", async () => {
    server.use(
      http.post("/company/purge/cancel", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
      http.get("/company", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    function Active() {
      const [open, setOpen] = useState(true);
      return (
        <>
          <CancelPurgeDialog
            open={open}
            onOpenChange={setOpen}
            target={{ kind: "active", companyId: aCompany().id }}
            companyName="Cerealista Boa Safra"
          />
          <Toaster />
        </>
      );
    }
    const info = vi.spyOn(notify, "info");
    renderWithProviders(<Active />);

    const dialog = screen.getByRole("alertdialog", { name: "Cancelar o pedido para apagar a companhia?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(info).not.toHaveBeenCalled();
  });
});
