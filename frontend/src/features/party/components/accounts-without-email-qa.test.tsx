import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { PublicFlowProvider } from "@/lib/public-flow";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aMember, aUser, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderInCompany, renderWithProviders } from "@/test/render";

import { ActiveCompanyPurgePage } from "./company-purge-page";
import { MembersPage } from "./members-page";
import { ProfilePage } from "./profile-page";
import { SignUpForm } from "./sign-up-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const EMAIL = "E-mail (opcional)";
const field = (name: string) => screen.getByRole("textbox", { name });

function renderSignUp() {
  return renderWithProviders(
    <PublicFlowProvider>
      <SignUpForm returnPath={null} />
    </PublicFlowProvider>,
  );
}

describe("Accounts without e-mail, QA", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());

  it("has no serious axe violation on the sign-up, with and without the channel choice", async () => {
    const { container } = renderSignUp();
    expect(await seriousAxeViolations(container)).toEqual([]);

    await userEvent.type(field(EMAIL), "ana@fazenda.com.br");
    expect(screen.getByRole("radiogroup")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("announces the channel choice in a polite status and keeps the focus on the e-mail", async () => {
    renderSignUp();

    await userEvent.type(field(EMAIL), "a");

    const status = screen.getByText("Campos do canal do código mostrados");
    expect(status).toHaveAttribute("aria-live", "polite");
    expect(field(EMAIL)).toHaveFocus();
    expect(screen.queryByText("Sem e-mail? Deixe em branco. Enviaremos o código pelo WhatsApp.")).not.toBeInTheDocument();
  });

  it("orders the fields name, document, celular, then the optional e-mail", () => {
    renderSignUp();

    const names = screen.getAllByRole("textbox").map((input) => input.getAttribute("name"));
    expect(names).toEqual(["name", "document", "phone", "email"]);
  });

  it("puts the API's refusal of the e-mail channel without e-mail under the e-mail (AC-2)", async () => {
    const message = "Informe o e-mail para receber o código por e-mail.";
    server.use(http.post("/users", ({ response }) => response(422).json(errorBody("invalid", message, "email"))));
    renderSignUp();

    await userEvent.type(field("Nome completo"), "José Silva");
    await userEvent.type(field("CPF ou CNPJ"), "529.982.247-25");
    await userEvent.type(field("Celular"), "14999999999");
    await userEvent.click(screen.getByRole("button", { name: "Criar conta" }));

    await waitFor(() => expect(field(EMAIL)).toHaveAccessibleDescription(message));
    expect(field(EMAIL)).toHaveFocus();
  });

  it("has no serious axe violation on the profile without e-mail and in the add dialog", async () => {
    setLocation("/perfil");
    server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser({ email: null }) })));
    const { container } = renderWithProviders(<ProfilePage />);

    await screen.findByText("Sem e-mail");
    expect(await seriousAxeViolations(container)).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Adicionar e-mail" }));
    const dialog = screen.getByRole("dialog", { name: "Adicionar e-mail" });
    expect(within(dialog).getByRole("textbox", { name: "E-mail" })).toHaveFocus();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.getByRole("button", { name: "Adicionar e-mail" })).toHaveFocus());
  });

  it("shows only the celular line for a member without e-mail at 360 px, with no axe violation", async () => {
    setViewportWidth(360);
    server.use(
      http.get("/members", ({ response }) =>
        response(200).json({
          data: [aMember({ name: "José Silva", email: null, phone: "+5514999999999" })],
          meta: { page: 1, per_page: 20, total: 1 },
        }),
      ),
    );
    const { container } = renderInCompany(
      <NuqsTestingAdapter>
        <MembersPage />
      </NuqsTestingAdapter>,
    );

    const item = (await screen.findByText("José Silva")).closest("li") as HTMLElement;
    expect(within(item).getByText("(14) 99999-9999")).toBeInTheDocument();
    expect(within(item).queryByText("Sem e-mail")).not.toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("has no serious axe violation on the purge step 1 of an owner without e-mail", async () => {
    server.use(
      http.get("/me", ({ response }) => response(200).json({ data: aUser({ email: null }) })),
      http.get("/company", ({ response }) => response(200).json({ data: aCompany({ id: "c1" }) })),
    );
    const { container } = renderInCompany(
      <NuqsTestingAdapter>
        <ActiveCompanyPurgePage />
      </NuqsTestingAdapter>,
      {
        company: aCompany({ id: "c1" }),
        membership: { member_id: "01960000-0000-7000-8000-0000000000a1", role: "owner", permissions: [] },
      },
    );

    await screen.findByText(/Você não tem e-mail cadastrado\.$/);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
