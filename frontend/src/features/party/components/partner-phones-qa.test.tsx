import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aPartner, aPartnerDetail, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { PartnerEditPage, PartnerNewPage } from "./partner-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const partner = aPartner({
  id: "p1",
  phone: "+5514999991111",
  phones: [
    { phone: "+5514999991111", label: "Celular", is_main: true },
    { phone: "+551433332222", label: "Casa", is_main: false },
  ],
});

beforeEach(() => {
  resetNavigation();
});

describe("partner phones, extra QA checks", { timeout: 30_000 }, () => {
  it("treats the same number typed in different formats as a duplicate", async () => {
    renderInCompany(<PartnerNewPage />);
    await userEvent.click(screen.getByRole("button", { name: "Adicionar telefone" }));
    await userEvent.click(screen.getByRole("textbox", { name: "Telefone" }));
    await userEvent.paste("14999992222");
    await userEvent.click(screen.getByRole("button", { name: "Adicionar telefone" }));
    await userEvent.click(screen.getByRole("textbox", { name: "Telefone 2" }));
    await userEvent.paste("+55 (14) 99999-2222");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar parceiro" }));
    expect(await screen.findByText("Este telefone já está na lista.")).toBeInTheDocument();
  });

  it("keeps every stored label when a third phone is added", async () => {
    server.use(http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail(partner) })));
    const bodies: unknown[] = [];
    server.use(
      http.patch("/partners/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: partner });
      }),
    );
    renderInCompany(<PartnerEditPage id="p1" />);
    await screen.findByRole("heading", { level: 1, name: "João da Silva" });
    await userEvent.click(screen.getByRole("button", { name: "Adicionar telefone" }));
    await userEvent.click(screen.getByRole("textbox", { name: "Telefone 3" }));
    await userEvent.paste("14988887777");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      phones: [
        { phone: "+5514999991111", label: "Celular", is_main: true },
        { phone: "+551433332222", label: "Casa", is_main: false },
        { phone: "+5514988887777", label: null, is_main: false },
      ],
    });
  });

  it("disables add at five rows and enables it again after removing one", async () => {
    renderInCompany(<PartnerNewPage />);
    const add = screen.getByRole("button", { name: "Adicionar telefone" });
    for (let i = 0; i < 5; i += 1) await userEvent.click(add);
    expect(add).toBeDisabled();
    expect(screen.getByText("Limite de 5 telefones.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover telefone 5" }));
    expect(add).toBeEnabled();
    expect(screen.queryByText("Limite de 5 telefones.")).toBeNull();
  });
  it("keeps focus in the phone field while typing with the API phones error on screen", async () => {
    server.use(http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail(partner) })));
    server.use(
      http.patch("/partners/{id}", ({ response }) =>
        response(422).json(errorBody("invalid", "Telefone inválido.", "phones")),
      ),
    );
    renderInCompany(<PartnerEditPage id="p1" />);
    await screen.findByRole("heading", { level: 1, name: "João da Silva" });
    await userEvent.click(screen.getByRole("radio", { name: "Principal, telefone 2" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await screen.findByText("Telefone inválido.");
    await waitFor(() => expect(screen.getByRole("radio", { name: "Principal, telefone 1" })).toHaveFocus());
    const second = screen.getByRole("textbox", { name: "Telefone 2" });
    await userEvent.click(second);
    await userEvent.type(second, "9");
    await userEvent.type(second, "8");
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(second).toHaveFocus();
  });
});
