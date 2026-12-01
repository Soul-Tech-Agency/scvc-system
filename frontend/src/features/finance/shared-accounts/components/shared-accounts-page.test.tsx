import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { seriousAxeViolations } from "@/test/axe";
import { restrictedTo } from "@/test/render";

import { ACCOUNT_ID, CARD_ID, aCard, anAccount } from "../../test/factories";
import { renderPage, serveAccounts } from "../../test/helpers";
import { LINK_ID, aLink, failure, serveLinks, sharedHttp } from "../test/serve";
import { SharedAccountsPage } from "./shared-accounts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const OTHER = "Fazenda São Carlos";

async function card() {
  return screen.findByRole("region", { name: OTHER });
}

describe("SharedAccountsPage", () => {
  it("is for owners only (AC-29)", () => {
    renderPage(<SharedAccountsPage />, { membership: restrictedTo("account:read") });

    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("explains the empty state and offers to link", async () => {
    serveAccounts([anAccount()]);
    serveLinks([]);
    renderPage(<SharedAccountsPage />);

    expect(await screen.findByText("Nenhuma companhia vinculada")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Vincular companhia" }).length).toBeGreaterThan(0);
  });

  it("shows one card per link with a named switch per account and only the names offered to us (AC-2, AC-9)", async () => {
    serveAccounts([anAccount(), aCard()]);
    serveLinks([aLink({ offered_by_us: [{ account_id: CARD_ID, account_name: "Cartão Corporativo" }] })]);
    renderPage(<SharedAccountsPage />);

    const region = await card();
    expect(within(region).getByText("Vinculada em 11/11/2026")).toBeInTheDocument();
    expect(within(region).getByRole("switch", { name: `Oferecer Sicredi Principal à ${OTHER}` })).not.toBeChecked();
    expect(within(region).getByRole("switch", { name: `Oferecer Cartão Corporativo à ${OTHER}` })).toBeChecked();
    expect(within(region).getByRole("heading", { name: `Contas da ${OTHER} que esta companhia pode usar` })).toBeInTheDocument();
    expect(within(region).getByText("Cartão SCVC")).toBeInTheDocument();
    expect(within(region).getByText("Quem dá baixa precisa da permissão Usar conta de outra companhia.")).toBeInTheDocument();
  });

  it("offers an account and withdraws it, with the toasts of the design (AC-9, AC-22)", async () => {
    serveAccounts([anAccount()]);
    serveLinks([aLink()]);
    const calls: string[] = [];
    server.use(
      sharedHttp.post("/sharing-links/{id}/offers", async ({ request, params, response }) => {
        calls.push(`POST ${params.id} ${JSON.stringify(await request.json())}`);
        const offered = aLink({ offered_by_us: [{ account_id: ACCOUNT_ID, account_name: "Sicredi Principal" }] });
        serveLinks([offered]);
        return response(201).json({ data: offered });
      }),
      sharedHttp.delete("/sharing-links/{id}/offers/{account_id}", ({ params, response }) => {
        calls.push(`DELETE ${params.id} ${params.account_id}`);
        return response.untyped(new Response(null, { status: 204 }));
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<SharedAccountsPage />);
    const region = await card();
    const toggle = within(region).getByRole("switch", { name: `Oferecer Sicredi Principal à ${OTHER}` });

    await userEvent.click(toggle);
    await waitFor(() => expect(success).toHaveBeenCalledWith(`A ${OTHER} pode usar a conta Sicredi Principal.`));
    expect(calls[0]).toBe(`POST ${LINK_ID} {"account_id":"${ACCOUNT_ID}"}`);

    await userEvent.click(await screen.findByRole("switch", { name: `Oferecer Sicredi Principal à ${OTHER}`, checked: true }));
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        `A ${OTHER} não pode mais usar a conta Sicredi Principal. Os pagamentos já feitos continuam.`,
      ),
    );
    expect(calls[1]).toBe(`DELETE ${LINK_ID} ${ACCOUNT_ID}`);
  });

  it("puts the switch back and shows the API message when the offer is refused (link_owner_not_shared)", async () => {
    serveAccounts([anAccount()]);
    serveLinks([aLink()]);
    server.use(
      sharedHttp.post("/sharing-links/{id}/offers", ({ response }) =>
        response.untyped(failure(422, "link_owner_not_shared", "As companhias não têm mais um dono em comum.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<SharedAccountsPage />);
    const toggle = within(await card()).getByRole("switch", { name: `Oferecer Sicredi Principal à ${OTHER}` });

    await userEvent.click(toggle);

    await waitFor(() => expect(error).toHaveBeenCalledWith("As companhias não têm mais um dono em comum."));
    expect(toggle).not.toBeChecked();
  });

  it("treats a repeated offer (409) as already on, and a missing link (404) with the design's text", async () => {
    serveAccounts([anAccount()]);
    serveLinks([aLink()]);
    server.use(
      sharedHttp.post("/sharing-links/{id}/offers", ({ response }) =>
        response.untyped(failure(409, "account_already_offered", "Esta conta já está oferecida a esta companhia.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<SharedAccountsPage />);
    await userEvent.click(within(await card()).getByRole("switch", { name: `Oferecer Sicredi Principal à ${OTHER}` }));
    await waitFor(() => expect(screen.getByRole("switch", { name: `Oferecer Sicredi Principal à ${OTHER}` })).toBeEnabled());
    expect(error).not.toHaveBeenCalled();

    server.use(
      sharedHttp.post("/sharing-links/{id}/offers", ({ response }) =>
        response.untyped(failure(404, "not_found", "Registro não encontrado.")),
      ),
    );
    await userEvent.click(screen.getByRole("switch", { name: `Oferecer Sicredi Principal à ${OTHER}` }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Esta conta ou este vínculo não existe mais."));
  });

  it("warns when the companies no longer share an owner and blocks new offers only (AC-31)", async () => {
    serveAccounts([anAccount(), aCard()]);
    serveLinks([
      aLink({ shared_owner: false, offered_to_us: [], offered_by_us: [{ account_id: CARD_ID, account_name: "Cartão Corporativo" }] }),
    ]);
    renderPage(<SharedAccountsPage />);

    const region = await card();
    expect(within(region).getByText("As companhias não têm mais um dono em comum")).toBeInTheDocument();
    expect(within(region).getByRole("switch", { name: `Oferecer Sicredi Principal à ${OTHER}` })).toBeDisabled();
    expect(within(region).getByRole("switch", { name: `Oferecer Cartão Corporativo à ${OTHER}` })).toBeEnabled();
    expect(within(region).getByText(`A ${OTHER} ainda não ofereceu contas. Para oferecer, entre na ${OTHER} e abra esta página.`)).toBeInTheDocument();
  });

  it("undoes the link after confirmation (AC-21)", async () => {
    serveAccounts([anAccount()]);
    serveLinks([aLink()]);
    const removed: string[] = [];
    server.use(
      sharedHttp.delete("/sharing-links/{id}", ({ params, response }) => {
        removed.push(String(params.id));
        return response.untyped(new Response(null, { status: 204 }));
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<SharedAccountsPage />);

    await userEvent.click(within(await card()).getByRole("button", { name: "Desfazer vínculo" }));
    const dialog = await screen.findByRole("alertdialog", { name: `Desfazer o vínculo com a ${OTHER}?` });
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer vínculo" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Vínculo desfeito."));
    expect(removed).toEqual([LINK_ID]);
  });

  it("links another company the user owns and shows the 409 under the field (AC-8)", async () => {
    serveAccounts([anAccount()]);
    serveLinks([]);
    const farm = aCompany({
      id: "c0000000-0000-4000-8000-00000000fa01",
      name: OTHER,
      kind: "farm",
      document: "52998224725",
      membership: { member_id: "m1", role: "owner", permissions: [], effective_permissions: [] },
    });
    server.use(http.get("/companies", ({ response }) => response.untyped(Response.json({ data: [farm] }))));
    const bodies: unknown[] = [];
    server.use(
      sharedHttp.post("/sharing-links", async ({ request, response }) => {
        bodies.push(await request.json());
        return response.untyped(failure(409, "company_link_exists", "Estas companhias já estão vinculadas.", "company_id"));
      }),
    );
    renderPage(<SharedAccountsPage />);

    await userEvent.click((await screen.findAllByRole("button", { name: "Vincular companhia" }))[0] as HTMLElement);
    const dialog = await screen.findByRole("dialog", { name: "Vincular companhia" });
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: /Companhia/ })).toHaveTextContent(OTHER));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));

    expect(await within(dialog).findByText("Estas companhias já estão vinculadas.")).toBeInTheDocument();
    expect(bodies).toEqual([{ company_id: farm.id }]);
  });

  it("tells an owner of a single company why nothing can be linked", async () => {
    serveAccounts([anAccount()]);
    serveLinks([]);
    server.use(http.get("/companies", ({ response }) => response.untyped(Response.json({ data: [] }))));
    renderPage(<SharedAccountsPage />);

    await userEvent.click((await screen.findAllByRole("button", { name: "Vincular companhia" }))[0] as HTMLElement);
    const dialog = await screen.findByRole("dialog", { name: "Vincular companhia" });

    expect(await within(dialog).findByText("Você não é dono de outra companhia. Para vincular, é preciso ser dono das duas.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Vincular" })).not.toBeInTheDocument();
  });

  it("keeps the keyboard order of the design and has no serious accessibility violation", async () => {
    serveAccounts([anAccount(), aCard()]);
    serveLinks([aLink()]);
    const { container } = renderPage(<SharedAccountsPage />);
    await card();
    const user = userEvent.setup();
    const order: string[] = [];

    for (let step = 0; step < 8; step += 1) {
      await user.tab();
      const focused = document.activeElement;
      order.push(focused?.getAttribute("aria-label") ?? focused?.textContent ?? "");
    }

    expect(order.slice(order.indexOf("Vincular companhia"), order.indexOf("Vincular companhia") + 4)).toEqual([
      "Vincular companhia",
      `Oferecer Sicredi Principal à ${OTHER}`,
      `Oferecer Cartão Corporativo à ${OTHER}`,
      "Desfazer vínculo",
    ]);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
