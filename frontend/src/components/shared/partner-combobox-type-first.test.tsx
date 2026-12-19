import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import { aPartner, aPartnerListItem, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import { PartnerCombobox, SEARCH_ALL_PARTNERS, type PartnerComboboxProps } from "./partner-combobox";

const broker = aPartner({
  id: "01960000-0000-7000-8000-0000000000c1",
  name: "Corretora Grão Certo",
  types: ["broker"],
});
const joao = aPartner();

function Picker(props: Partial<PartnerComboboxProps>) {
  const [value, setValue] = useState<string | null>(null);
  return (
    <>
      {props.variant === "filter" ? null : <label htmlFor="corretor">Corretor</label>}
      <PartnerCombobox id="corretor" value={value} onChange={setValue} {...props} />
    </>
  );
}

function servePartners(byType: (type: string | null, search: string | null) => ReturnType<typeof aPartner>[]) {
  const seen: URL[] = [];
  server.use(
    http.get("/partners", ({ request, response }) => {
      const url = new URL(request.url);
      seen.push(url);
      const list = byType(url.searchParams.get("type"), url.searchParams.get("search"));
      return response(200).json(pageOf(list.map(aPartnerListItem), list.length));
    }),
  );
  return seen;
}

describe("PartnerCombobox with a type first", () => {
  it("lists the brokers with nothing typed, then searches every partner once the person types", async () => {
    const seen = servePartners((type) => (type === "broker" ? [broker] : [broker, joao]));
    renderInCompany(<Picker typeFirst="broker" />);

    await userEvent.click(screen.getByRole("combobox", { name: "Corretor" }));

    expect(await screen.findByRole("option", { name: /Corretora Grão Certo/ })).toBeInTheDocument();
    expect(screen.getByText(SEARCH_ALL_PARTNERS)).toBeInTheDocument();
    expect(seen[0]?.searchParams.get("type")).toBe("broker");

    await userEvent.type(screen.getByRole("combobox", { name: "Buscar parceiro" }), "Jo");

    expect(await screen.findByRole("option", { name: /João da Silva/ })).toBeInTheDocument();
    await waitFor(() => expect(seen[seen.length - 1]?.searchParams.get("search")).toBe("Jo"));
    const last = seen[seen.length - 1];
    expect(last?.searchParams.has("type")).toBe(false);
    expect(screen.queryByText(SEARCH_ALL_PARTNERS)).not.toBeInTheDocument();
  });

  it("says no broker is registered and links to registering one as a broker", async () => {
    servePartners(() => []);
    renderInCompany(<Picker typeFirst="broker" />);

    await userEvent.click(screen.getByRole("combobox", { name: "Corretor" }));

    expect(
      await screen.findByText("Nenhum corretor cadastrado. Digite para buscar em todos os parceiros."),
    ).toBeInTheDocument();
    expect(screen.queryByText(SEARCH_ALL_PARTNERS)).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar corretor" })).toHaveAttribute(
      "href",
      "/parceiros/novo?tipo=broker",
    );
  });

  it("keeps the plain words when nothing is found in a search", async () => {
    servePartners((type) => (type === "broker" ? [broker] : []));
    renderInCompany(<Picker typeFirst="broker" />, { membership: restrictedTo("partner:read") });

    await userEvent.click(screen.getByRole("combobox", { name: "Corretor" }));
    await screen.findByRole("option", { name: /Corretora Grão Certo/ });
    await userEvent.type(screen.getByRole("combobox", { name: "Buscar parceiro" }), "Zé");

    expect(await screen.findByText("Nenhum parceiro encontrado.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Cadastrar/ })).not.toBeInTheDocument();
  });

  it("starts a filter on Todos os corretores", async () => {
    servePartners(() => [broker]);
    renderInCompany(<Picker typeFirst="broker" variant="filter" label="Corretor" />);

    await userEvent.click(screen.getByRole("combobox", { name: "Corretor: Todos" }));

    expect(await screen.findByRole("option", { name: "Todos os corretores" })).toBeInTheDocument();
  });

  it("opens with the search already typed, over every partner", async () => {
    const seen = servePartners(() => [joao]);
    renderInCompany(<Picker typeFirst="broker" initialSearch="João" />);

    await userEvent.click(screen.getByRole("combobox", { name: "Corretor" }));

    expect(screen.getByRole("combobox", { name: "Buscar parceiro" })).toHaveValue("João");
    await waitFor(() => expect(seen.some((url) => url.searchParams.get("search") === "João")).toBe(true));
    expect(seen.every((url) => !url.searchParams.has("type"))).toBe(true);
  });
});
