import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aPartner, aPartnerDetail, aPartnerListItem, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { PartnerEditPage, PartnerNewPage } from "./partner-form";
import { PartnerSectionNav } from "./partner-section-nav";
import { PartnersPage } from "./partners-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const joao = aPartner({ id: "p1" });

function servePartner() {
  server.use(http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail(joao) })));
}

function navLinks() {
  const nav = screen.getByRole("navigation", { name: "Páginas do parceiro" });
  return within(nav).getAllByRole("link");
}

beforeEach(() => {
  resetNavigation();
  setLocation("/parceiros/p1");
});

describe("The partner's pages, on the page of the partner", { timeout: 30_000 }, () => {
  it("keeps the partner's name as the title and the breadcrumb, and draws the pages under the header", async () => {
    servePartner();
    renderInCompany(<PartnerEditPage id="p1" />);

    const heading = await screen.findByRole("heading", { level: 1, name: "João da Silva" }, { timeout: 6_000 });
    const nav = screen.getByRole("navigation", { name: "Páginas do parceiro" });
    const firstField = screen.getByRole("textbox", { name: "Nome" });

    expect(heading.compareDocumentPosition(nav) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(nav.compareDocumentPosition(firstField) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(document.title).toBe("João da Silva · SCVC Sistemas");
    const breadcrumb = screen.getByRole("navigation", { name: "Trilha de navegação" });
    expect(within(breadcrumb).getByRole("link", { name: "Parceiros" })).toHaveAttribute("href", "/parceiros");
    expect(within(breadcrumb).getByText("João da Silva")).toHaveAttribute("aria-current", "page");
    expect(navLinks().map((link) => link.getAttribute("aria-current"))).toEqual(["page", null, null]);
  });

  it("draws the pages on the read-only view too, only with the links the member may open", async () => {
    servePartner();
    renderInCompany(<PartnerEditPage id="p1" />, {
      membership: restrictedTo("partner:read", "partner_payment_account:read"),
    });

    await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.", {}, { timeout: 6_000 });

    expect(navLinks().map((link) => [link.textContent, link.getAttribute("href")])).toEqual([
      ["Dados", "/parceiros/p1"],
      ["Contas para pagamento", "/parceiros/p1/contas-para-pagamento"],
    ]);
  });

  it("draws only the link of the withheld taxes for who may read only those", async () => {
    servePartner();
    renderInCompany(<PartnerEditPage id="p1" />, {
      membership: restrictedTo("partner:read", "partner_payment_account:create", "withholding_tax:read"),
    });

    await screen.findByRole("heading", { level: 1, name: "João da Silva" }, { timeout: 6_000 });

    expect(navLinks().map((link) => link.textContent)).toEqual(["Dados", "Impostos retidos"]);
  });

  it("is reached with the keyboard right after the breadcrumb and before the form", async () => {
    servePartner();
    renderInCompany(<PartnerEditPage id="p1" />);
    await screen.findByRole("heading", { level: 1, name: "João da Silva" }, { timeout: 6_000 });
    const user = userEvent.setup();
    const stops: string[] = [];

    for (let stop = 0; stop < 8; stop += 1) {
      await user.tab();
      stops.push(document.activeElement?.textContent || document.activeElement?.getAttribute("aria-label") || "");
    }

    const indexOf = (text: string) => stops.findIndex((each) => each === text);
    expect(indexOf("Parceiros")).toBeGreaterThanOrEqual(0);
    expect(indexOf("Dados")).toBeGreaterThan(indexOf("Parceiros"));
    expect(indexOf("Contas para pagamento")).toBe(indexOf("Dados") + 1);
    expect(indexOf("Impostos retidos")).toBe(indexOf("Contas para pagamento") + 1);
  });

  it("has no serious or critical accessibility violation with the pages drawn", async () => {
    servePartner();
    renderInCompany(<PartnerEditPage id="p1" />);
    await screen.findByRole("heading", { level: 1, name: "João da Silva" }, { timeout: 6_000 });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("draws no pages when the partner does not exist, fails to load, or is not allowed", async () => {
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    const missing = renderInCompany(<PartnerEditPage id="p1" />);
    await screen.findByRole("heading", { name: "Registro não encontrado" }, { timeout: 6_000 });
    expect(screen.queryByRole("navigation", { name: "Páginas do parceiro" })).not.toBeInTheDocument();
    missing.unmount();

    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    const failed = renderInCompany(<PartnerEditPage id="p1" />);
    await screen.findByText("Erro interno. Tente novamente.", {}, { timeout: 6_000 });
    expect(screen.queryByRole("navigation", { name: "Páginas do parceiro" })).not.toBeInTheDocument();
    failed.unmount();

    renderInCompany(<PartnerEditPage id="p1" />, { membership: restrictedTo("partner:create") });
    await screen.findByRole("heading", { name: "Sem permissão para ver esta página" });
    expect(screen.queryByRole("navigation", { name: "Páginas do parceiro" })).not.toBeInTheDocument();
  });
});

describe("The partner's pages, marking the page that is open", () => {
  it.each([
    ["/parceiros/p1", 0],
    ["/parceiros/p1/contas-para-pagamento", 1],
    ["/parceiros/p1/impostos-retidos", 2],
  ])("marks the link of %s as the current page and no other", (path, index) => {
    setLocation(path);
    renderInCompany(<PartnerSectionNav partnerId="p1" />);

    const marks = navLinks().map((link) => link.getAttribute("aria-current"));

    expect(marks).toEqual(marks.map((_, each) => (each === index ? "page" : null)));
  });
});

describe("The partner's pages, on the row menu of the list", { timeout: 30_000 }, () => {
  it("offers only the withheld taxes to who may read only those, and neither to who may read none", async () => {
    server.use(
      http.get("/partners", ({ response }) => response(200).json(pageOf([joao].map(aPartnerListItem)))),
    );
    const first = renderInCompany(
      <NuqsTestingAdapter hasMemory>
        <PartnersPage />
      </NuqsTestingAdapter>,
      { membership: restrictedTo("partner:read", "withholding_tax:read") },
    );
    await userEvent.click(
      await screen.findByRole("button", { name: "Ações de João da Silva" }, { timeout: 6_000 }),
    );
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver",
      "Impostos retidos",
    ]);
    await userEvent.keyboard("{Escape}");
    first.unmount();

    renderInCompany(
      <NuqsTestingAdapter hasMemory>
        <PartnersPage />
      </NuqsTestingAdapter>,
      { membership: restrictedTo("partner:read") },
    );
    await userEvent.click(await screen.findByRole("button", { name: "Ações de João da Silva" }, { timeout: 6_000 }));
    expect(
      within(await screen.findByRole("menu")).getAllByRole("menuitem").map((item) => item.textContent),
    ).toEqual(["Ver"]);
  });
});

describe("The partner's pages, the button for who registers accounts but cannot read them", { timeout: 30_000 }, () => {
  it("sits in the header before Remover parceiro, and takes the member to the form", async () => {
    servePartner();
    renderInCompany(<PartnerEditPage id="p1" />, {
      membership: restrictedTo("partner:read", "partner_payment_account:create", "partner:delete"),
    });

    const register = await screen.findByRole("link", { name: "Nova conta para pagamento" }, { timeout: 6_000 });
    const remove = screen.getByRole("button", { name: "Remover parceiro" });

    expect(register).toHaveAttribute("href", "/parceiros/p1/contas-para-pagamento/nova");
    expect(register.compareDocumentPosition(remove) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.queryByRole("navigation", { name: "Páginas do parceiro" })).not.toBeInTheDocument();
  });

  it("shows on the read-only view too, because it does not depend on changing the partner", async () => {
    servePartner();
    renderInCompany(<PartnerEditPage id="p1" />, {
      membership: restrictedTo("partner:read", "partner_payment_account:create"),
    });

    await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.", {}, { timeout: 6_000 });

    expect(screen.getByRole("link", { name: "Nova conta para pagamento" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover parceiro" })).not.toBeInTheDocument();
  });

  it("never shows on the page of a partner who does not exist yet", async () => {
    renderInCompany(<PartnerNewPage />, {
      membership: restrictedTo("partner:create", "partner_payment_account:create"),
    });

    await screen.findByRole("heading", { level: 1, name: "Novo parceiro" });

    expect(screen.queryByRole("link", { name: "Nova conta para pagamento" })).not.toBeInTheDocument();
  });

  it("has no serious or critical accessibility violation next to Remover parceiro", async () => {
    servePartner();
    renderInCompany(<PartnerEditPage id="p1" />, {
      membership: restrictedTo("partner:read", "partner:update", "partner:delete", "partner_payment_account:create"),
    });
    await screen.findByRole("link", { name: "Nova conta para pagamento" }, { timeout: 6_000 });

    expect(await seriousAxeViolations()).toEqual([]);
  });
});
