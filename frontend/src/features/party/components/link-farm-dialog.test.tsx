import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import type { Company } from "@/lib/account/queries";
import { notify } from "@/lib/notify";
import { aCompany, aPartner, aPartnerDetail, aPartnerListItem, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";
import { failTheReread } from "@/test/reread";

import { CompanyLinksSection } from "./company-links-section";
import { foundByDocumentText } from "./link-farm-dialog";

const merchant = aCompany();
const farmA = aCompany({ id: "fa", name: "Fazenda Boa Vista", document: "52998224725", kind: "farm" });
const farmB = aCompany({ id: "fb", name: "Sítio Santa Rita", document: "11144477735", kind: "farm" });
const partnerA = aPartner({ id: "pa", name: "Boa Vista (cadastro)", document: "52998224725" });

function serve({ companies = [merchant, farmA], partners = [partnerA] }: { companies?: Company[]; partners?: ReturnType<typeof aPartner>[] } = {}) {
  server.use(
    http.get("/company-links", ({ response }) => response(200).json(pageOf([]))),
    http.get("/companies", ({ response }) => response(200).json(pageOf(companies))),
    http.get("/partners", ({ response }) => response(200).json(pageOf(partners.map(aPartnerListItem)))),
    http.get("/partners/{id}", ({ params, response }) =>
      response(200).json({ data: aPartnerDetail(partners.find((partner) => partner.id === params.id) ?? partnerA) }),
    ),
  );
}

function Section() {
  return (
    <ActiveCompanyProvider value={{ company: merchant, membership: merchant.membership! }}>
      <CompanyLinksSection company={merchant} isOwner canReadPartners />
    </ActiveCompanyProvider>
  );
}

async function openDialog() {
  renderWithProviders(<Section />);
  await screen.findByText("Nenhuma fazenda vinculada.");
  await userEvent.click(screen.getByRole("button", { name: "Vincular fazenda" }));
  return screen.getByRole("dialog", { name: "Vincular fazenda" });
}

const submit = (dialog: HTMLElement) =>
  userEvent.click(within(dialog).getByRole("button", { name: "Vincular fazenda" }));

describe("LinkFarmDialog", { timeout: 20_000 }, () => {
  it("shows the required messages when nothing is chosen", async () => {
    serve({ companies: [merchant, farmA, farmB] });
    const dialog = await openDialog();
    const farmField = await within(dialog).findByRole("combobox", { name: "Fazenda" });
    expect(within(dialog).getByText("Escolha a fazenda primeiro.")).toBeInTheDocument();
    await submit(dialog);
    await waitFor(() => expect(farmField).toHaveAccessibleDescription(/Escolha a fazenda\./));
    expect(farmField).toHaveFocus();
    expect(within(dialog).getByText("Escolha o cadastro da fazenda.")).toBeInTheDocument();
  });

  it("does not pick a record when several have the farm's document", async () => {
    serve({ partners: [partnerA, aPartner({ id: "pb", name: "Boa Vista (outro)", document: "52998224725" })] });
    const dialog = await openDialog();
    expect(await within(dialog).findByRole("combobox", { name: "Fazenda" })).toHaveTextContent(farmA.name);
    expect(within(dialog).queryByText(foundByDocumentText(partnerA.name))).toBeNull();
    await submit(dialog);
    expect(await within(dialog).findByText("Escolha o cadastro da fazenda.")).toBeInTheDocument();
  });

  it("lists every farm disabled when all are already linked", async () => {
    server.use(
      http.get("/company-links", ({ response }) =>
        response(200).json(
          pageOf([
            {
              id: "l1",
              farm: { id: farmA.id, name: farmA.name },
              grain_merchant: { id: merchant.id, name: merchant.name },
              partner: { id: partnerA.id, name: partnerA.name },
              partner_removed: false,
              created_at: "2026-10-27T13:00:00Z",
            },
          ]),
        ),
      ),
      http.get("/companies", ({ response }) => response(200).json(pageOf([merchant, farmA]))),
    );
    renderWithProviders(<Section />);
    await userEvent.click(await screen.findByRole("button", { name: "Vincular fazenda" }));
    const dialog = screen.getByRole("dialog", { name: "Vincular fazenda" });
    expect(
      await within(dialog).findByText("Todas as suas fazendas já estão vinculadas a esta cerealista."),
    ).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Fazenda" }));
    expect(await screen.findByRole("option", { name: /Fazenda Boa Vista.*Já vinculada/ })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
  });

  it.each([
    [422, "link_partner_not_company", "O cadastro escolhido na cerealista não tem o documento da fazenda."],
    [404, "not_found", "Este cadastro não existe mais. Escolha outro."],
  ])("puts a %i %s under the record field", async (status, code, message) => {
    serve();
    server.use(
      http.post("/company-links", ({ response }) =>
        response(status as 422).json(errorBody(code, status === 422 ? message : "Registro não encontrado.", status === 422 ? "partner_id" : undefined)),
      ),
    );
    const dialog = await openDialog();
    await within(dialog).findByText(foundByDocumentText(partnerA.name));
    await submit(dialog);
        const partnerField = within(dialog).getByRole("combobox", { name: "Cadastro da fazenda nesta cerealista" });
    await waitFor(() => expect(partnerField).toHaveAccessibleDescription(new RegExp(message.replace(".", "\\."))));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("shows invalid_company_kind at the top of the dialog", async () => {
    serve();
    server.use(
      http.post("/company-links", ({ response }) =>
        response(422).json(errorBody("invalid_company_kind", "O vínculo liga uma fazenda a uma cerealista.")),
      ),
    );
    const dialog = await openDialog();
    await within(dialog).findByText(foundByDocumentText(partnerA.name));
    await submit(dialog);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("O vínculo liga uma fazenda a uma cerealista.");
  });

  it("keeps the remove confirmation open on an unexpected error", async () => {
    const error = vi.spyOn(notify, "error").mockReturnValue("t");
    server.use(
      http.get("/company-links", ({ response }) =>
        response(200).json(
          pageOf([
            {
              id: "l1",
              farm: { id: farmA.id, name: farmA.name },
              grain_merchant: { id: merchant.id, name: merchant.name },
              partner: null,
              partner_removed: false,
              created_at: "2026-10-27T13:00:00Z",
            },
          ]),
        ),
      ),
      http.delete("/company-links/{id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno.")),
      ),
    );
    renderWithProviders(<Section />);
    await userEvent.click(await screen.findByRole("button", { name: `Desfazer o vínculo com ${farmA.name}` }));
    await userEvent.click(screen.getByRole("button", { name: "Desfazer vínculo" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno."));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("keeps the chosen farm when reading the companies again fails", async () => {
    serve({ companies: [merchant, farmA, farmB] });
    const { queryClient } = renderWithProviders(<Section />);
    await screen.findByText("Nenhuma fazenda vinculada.");
    await userEvent.click(screen.getByRole("button", { name: "Vincular fazenda" }));
    const farm = await screen.findByRole("combobox", { name: "Fazenda" });
    await userEvent.click(farm);
    await userEvent.click(await screen.findByRole("option", { name: /Sítio Santa Rita/ }));
    await failTheReread(queryClient, "/companies");
    expect(screen.getByRole("combobox", { name: "Fazenda" })).toHaveTextContent("Sítio Santa Rita");
  });
});
