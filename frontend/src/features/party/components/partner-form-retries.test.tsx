import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { partnerKeys } from "@/lib/records/partners";
import { aPartner, aPartnerListItem, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import {
  ALREADY_SAVED,
  REMOVED,
  describeRegisterRetries,
  finished,
  formAlert,
  lose,
  open,
  press,
  serveRegister,
  type,
  type RegisterCase,
} from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import { PartnerNewPage } from "./partner-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const partner: RegisterCase = {
  path: "/partners",
  data: { data: aPartner() },
  page: <PartnerNewPage />,
  submit: "Cadastrar parceiro",
  done: "Parceiro cadastrado.",
  link: { name: "Ver parceiros (abre em outra aba)", href: "/parceiros" },
  trail: "Parceiros",
  withoutList: ["partner:create"],
  detail: "/parceiros",
  list: "/parceiros",
  another: "Salvar e cadastrar outro",
  refreshed: [partnerKeys.lists()],
  serve: () => undefined,
  fill: async () => {
    await type("Nome", "João da Silva");
    await type("CPF ou CNPJ (opcional)", "52998224725");
    await press("Adicionar telefone");
    await type("Telefone", "14999992222");
    await userEvent.click(screen.getByRole("checkbox", { name: "Produtor" }));
  },
  edit: () => type("Nome", "João da Silva Neto"),
};

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
});

afterEach(() => vi.restoreAllMocks());

describeRegisterRetries([partner]);

it("goes home when the member can't open the partners", async () => {
  serveRegister(partner.path, partner.data);
  open(partner.page, restrictedTo("partner:create"));
  await partner.fill();
  await press(partner.submit);
  await waitFor(() => expect(router.push).toHaveBeenCalledWith("/"));
  expect(router.push).toHaveBeenCalledTimes(1);
});

describe("a partner without a document, sent again", () => {
  async function loseWithSameName() {
    const saved = aPartner({ name: "João da Silva", document: null });
    server.use(http.get("/partners", ({ response }) => response(200).json(pageOf([aPartnerListItem(saved)]))));
    const world = serveRegister(partner.path, partner.data);
    open(partner.page);
    await type("Nome", "João da Silva");
    await userEvent.click(screen.getByRole("radio", { name: "Pessoa física" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Produtor" }));
    world.answers = false;
    await press(partner.submit);
    await press("Continuar");
    await waitFor(() => expect(formAlert()).toHaveFocus());
    world.answers = true;
    return world;
  }

  it("doesn't ask again about the same name", async () => {
    const world = await loseWithSameName();
    await press(partner.submit);
    await finished(partner);
    expect(world.sent[1]).toEqual(world.sent[0]);
    expect(world.saved.size).toBe(1);
  });

  it("asks again when the partner was changed", async () => {
    const world = await loseWithSameName();
    await userEvent.click(screen.getByRole("checkbox", { name: "Cliente" }));
    await press(partner.submit);
    expect(await screen.findByRole("button", { name: "Continuar" })).toBeInTheDocument();
    expect(world.sent).toHaveLength(1);
  });

  it("asks again before registering another", async () => {
    const world = await loseWithSameName();
    world.removed = true;
    await press(partner.submit);
    await waitFor(() => expect(formAlert()).toHaveTextContent(REMOVED));
    await press("Registrar outro");
    await press("Continuar");
    await finished(partner);
    expect(world.sent[2].key).not.toBe(world.sent[0].key);
    expect(world.saved.size).toBe(2);
  });

  it("asks about the same name of one registered after another", async () => {
    const world = await loseWithSameName();
    await press(partner.another ?? "");
    expect(await screen.findByText(`${ALREADY_SAVED} Formulário limpo.`)).toBeInTheDocument();
    await type("Nome", "João da Silva");
    await userEvent.click(screen.getByRole("radio", { name: "Pessoa física" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Produtor" }));
    await press(partner.submit);
    expect(await screen.findByRole("button", { name: "Continuar" })).toBeInTheDocument();
    expect(world.sent).toHaveLength(2);
  });

  it("says that it was already saved, not that data is missing", async () => {
    const world = serveRegister(partner.path, { data: aPartner({ incomplete: true, missing_fields: ["document"] }) });
    open(partner.page);
    await partner.fill();
    await lose(world, partner.another ?? "");
    await press(partner.another ?? "");
    expect(await screen.findByText(`${ALREADY_SAVED} Formulário limpo.`)).toBeInTheDocument();
  });
});
