import { QueryClient, focusManager } from "@tanstack/react-query";
import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import type { Partner } from "@/lib/records/partners";
import { aPartner, aPartnerDetail, aPartnerListItem, anIncompletePartner, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import {
  COMPANY_STOCK_LABEL,
  PARTNER_INCOMPLETE_TEXTS,
  PartnerCombobox,
  type PartnerComboboxProps,
} from "./partner-combobox";

const joao = aPartner();
const cerealista = aPartner({
  id: "01960000-0000-7000-8000-0000000000b2",
  name: "Cerealista Boa Safra",
  document: "12ABC34501DE35",
  types: ["grain_merchant"],
});

function Picker({
  initial = null,
  onPick = vi.fn(),
  ...props
}: Partial<PartnerComboboxProps> & {
  initial?: string | null;
  onPick?: (value: string | null, partner: Partner | null) => void;
}) {
  const [value, setValue] = useState<string | null>(initial);
  return (
    <>
      {props.variant === "filter" ? null : <label htmlFor="dono">Dono</label>}
      <PartnerCombobox
        id="dono"
        value={value}
        onChange={(next, partner) => {
          setValue(next);
          onPick(next, partner);
        }}
        {...props}
      />
    </>
  );
}

describe("PartnerCombobox", () => {
  it("lists the partners with the masked document and filters by type", async () => {
    const seen: URL[] = [];
    server.use(
      http.get("/partners", ({ request, response }) => {
        seen.push(new URL(request.url));
        return response(200).json(pageOf([joao, cerealista].map(aPartnerListItem), 20));
      }),
    );
    const onPick = vi.fn();
    renderInCompany(<Picker type="producer" onPick={onPick} />);

    await userEvent.click(screen.getByRole("combobox", { name: "Dono" }));

    expect(await screen.findByRole("option", { name: /João da Silva/ })).toHaveTextContent(
      "529.982.247-25",
    );
    expect(screen.getByRole("option", { name: /Cerealista Boa Safra/ })).toHaveTextContent(
      "12.ABC.345/01DE-35",
    );
    expect(screen.getByText("2 parceiros")).toBeInTheDocument();
    expect(seen[0]?.searchParams.get("type")).toBe("producer");

    await userEvent.click(screen.getByRole("option", { name: /João da Silva/ }));
    expect(onPick).toHaveBeenCalledWith(joao.id, aPartnerListItem(joao));
  });

  it("offers the company's own stock first, as the screen asks", async () => {
    server.use(http.get("/partners", ({ response }) => response(200).json(pageOf([joao].map(aPartnerListItem), 20))));
    const onPick = vi.fn();
    renderInCompany(
      <Picker
        initial="companhia"
        leadingOptions={[{ value: "companhia", label: COMPANY_STOCK_LABEL }]}
        onPick={onPick}
      />,
    );

    const trigger = screen.getByRole("combobox", { name: "Dono" });
    expect(trigger).toHaveTextContent("Estoque da companhia");

    await userEvent.click(trigger);
    const options = await screen.findAllByRole("option");
    await waitFor(() => expect(screen.getAllByRole("option")).toHaveLength(2));
    expect(options[0]).toHaveTextContent("Estoque da companhia");

    await userEvent.click(screen.getByRole("option", { name: /João da Silva/ }));
    expect(onPick).toHaveBeenLastCalledWith(joao.id, aPartnerListItem(joao));
  });

  it("works as a filter with Todos os donos and Estoque da companhia first", async () => {
    server.use(http.get("/partners", ({ response }) => response(200).json(pageOf([joao].map(aPartnerListItem), 20))));
    const onPick = vi.fn();
    renderInCompany(
      <Picker
        variant="filter"
        label="Dono"
        allOptionLabel="Todos os donos"
        leadingOptions={[{ value: "companhia", label: COMPANY_STOCK_LABEL }]}
        onPick={onPick}
      />,
    );

    expect(screen.getByRole("combobox", { name: "Dono: Todos" })).toHaveAttribute("data-active", "false");
    await userEvent.click(screen.getByRole("combobox", { name: "Dono: Todos" }));
    await screen.findByRole("option", { name: /João da Silva/ });
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Todos os donos",
      "Estoque da companhia",
      "João da Silva529.982.247-25",
    ]);

    await userEvent.click(screen.getByRole("option", { name: "Estoque da companhia" }));

    expect(onPick).toHaveBeenLastCalledWith("companhia", null);
    expect(
      screen.getByRole("combobox", { name: "Dono: Estoque da companhia" }),
    ).toBeInTheDocument();
  });

  it("with the cerealistas first, says there is no cerealista and offers to register one", async () => {
    server.use(http.get("/partners", ({ response }) => response(200).json(pageOf([], 20))));
    renderInCompany(<Picker typeFirst="grain_merchant" />);

    await userEvent.click(screen.getByRole("combobox", { name: "Dono" }));

    expect(
      await screen.findByText("Nenhuma cerealista cadastrada. Digite para buscar em todos os parceiros."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar cerealista" })).toHaveAttribute(
      "href",
      "/parceiros/novo?tipo=grain_merchant",
    );
  });

  it("with the cerealistas first, a filter offers 'Todas as cerealistas'", async () => {
    server.use(http.get("/partners", ({ response }) => response(200).json(pageOf([cerealista].map(aPartnerListItem), 20))));
    renderInCompany(<Picker variant="filter" label="Destino" typeFirst="grain_merchant" />);

    await userEvent.click(screen.getByRole("combobox", { name: /^Destino/ }));

    expect(await screen.findByRole("option", { name: "Todas as cerealistas" })).toBeInTheDocument();
  });

  it("links to registering a partner when nothing is found", async () => {
    server.use(http.get("/partners", ({ response }) => response(200).json(pageOf([], 20))));
    renderInCompany(<Picker />);

    await userEvent.click(screen.getByRole("combobox", { name: "Dono" }));

    expect(await screen.findByText("Nenhum parceiro encontrado.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar parceiro" })).toHaveAttribute(
      "href",
      "/parceiros/novo",
    );
  });

  it("keeps the link to registering a partner in the same tab by default", async () => {
    server.use(http.get("/partners", ({ response }) => response(200).json(pageOf([], 20))));
    renderInCompany(<Picker />);

    await userEvent.click(screen.getByRole("combobox", { name: "Dono" }));

    const link = await screen.findByRole("link", { name: "Cadastrar parceiro" });
    expect(link).not.toHaveAttribute("target");
  });

  it("opens registering a partner in another tab and finds the new partner when the window comes back", async () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false, gcTime: Infinity, staleTime: 30_000 } },
    });
    let reads = 0;
    server.use(
      http.get("/partners", ({ response }) => {
        reads += 1;
        return response(200).json(pageOf(reads === 1 ? [] : [joao].map(aPartnerListItem), 20));
      }),
    );
    renderInCompany(<Picker createInNewTab />, { queryClient });

    await userEvent.click(screen.getByRole("combobox", { name: "Dono" }));

    const link = await screen.findByRole("link", { name: "Cadastrar parceiro (abre em outra aba)" });
    expect(link).toHaveAttribute("href", "/parceiros/novo");
    expect(link).toHaveAttribute("target", "_blank");
    expect(link).toHaveAttribute("rel", "noopener noreferrer");

    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });

    expect(await screen.findByRole("option", { name: /João da Silva/ })).toBeInTheDocument();
    expect(reads).toBe(2);
    focusManager.setFocused(undefined);
  });

  it("does not read the list again on focus while it is fresh, unless it opens a new tab", async () => {
    const queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false, gcTime: Infinity, staleTime: 30_000 } },
    });
    let reads = 0;
    server.use(
      http.get("/partners", ({ response }) => {
        reads += 1;
        return response(200).json(pageOf([joao].map(aPartnerListItem), 20));
      }),
    );
    renderInCompany(<Picker />, { queryClient });
    await userEvent.click(screen.getByRole("combobox", { name: "Dono" }));
    await screen.findByRole("option", { name: /João da Silva/ });

    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });

    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(reads).toBe(1);
    focusManager.setFocused(undefined);
  });

  it("shows the name of a partner chosen before, read by its id in the given company", async () => {
    const companies: (string | null)[] = [];
    server.use(
      http.get("/partners/{id}", ({ request, response }) => {
        companies.push(request.headers.get("X-Company-Id"));
        return response(200).json({ data: aPartnerDetail(cerealista) });
      }),
    );
    renderInCompany(
      <Picker initial={cerealista.id} companyId="01960000-0000-7000-8000-0000000000c9" />,
    );

    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Dono" })).toHaveTextContent(
        "Cerealista Boa Safra",
      ),
    );
    expect(companies).toEqual(["01960000-0000-7000-8000-0000000000c9"]);
  });

  it("is replaced by a sentence for who may not read partners", () => {
    renderInCompany(<Picker />, { membership: restrictedTo("movement:read") });

    expect(screen.queryByRole("combobox")).toBeNull();
    expect(screen.getByText("Você não tem permissão para ver os parceiros.")).toBeInTheDocument();
  });

  it("speaks of employees and links to registering one for employee:create when the type is employee", async () => {
    server.use(http.get("/partners", ({ response }) => response(200).json(pageOf([], 20))));
    renderInCompany(<Picker type="employee" />, {
      membership: restrictedTo("partner:read", "employee:create"),
    });

    await userEvent.click(screen.getByRole("combobox", { name: "Dono" }));

    expect(await screen.findByText("Nenhum funcionário encontrado.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar funcionário" })).toHaveAttribute(
      "href",
      "/funcionarios/novo",
    );
  });

  it("hides the employee link from who may create partners but not employees", async () => {
    server.use(http.get("/partners", ({ response }) => response(200).json(pageOf([], 20))));
    renderInCompany(<Picker type="employee" />, {
      membership: restrictedTo("partner:read", "partner:create"),
    });

    await userEvent.click(screen.getByRole("combobox", { name: "Dono" }));

    expect(await screen.findByText("Nenhum funcionário encontrado.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Cadastrar/ })).toBeNull();
  });

  it("marks an incomplete partner and shows that it has no CPF/CNPJ, still letting it be chosen", async () => {
    const maria = anIncompletePartner();
    const noPhone = aPartner({ id: "01960000-0000-7000-8000-0000000000b3", name: "Pedro Sem Fone", phone: null });
    server.use(
      http.get("/partners", ({ response }) => response(200).json(pageOf([joao, maria, noPhone].map(aPartnerListItem), 20))),
    );
    const onPick = vi.fn();
    renderInCompany(<Picker onPick={onPick} />);

    await userEvent.click(screen.getByRole("combobox", { name: "Dono" }));

    const option = await screen.findByRole("option", { name: /Maria Sem Documento, Cadastro incompleto/ });
    expect(option).toHaveTextContent(PARTNER_INCOMPLETE_TEXTS.noDocument);
    const pedro = screen.getByRole("option", { name: /Pedro Sem Fone, Cadastro incompleto/ });
    expect(pedro).toHaveTextContent("529.982.247-25");
    expect(pedro).not.toHaveTextContent(PARTNER_INCOMPLETE_TEXTS.noDocument);
    expect(screen.getByRole("option", { name: /João da Silva/ })).not.toHaveTextContent(
      PARTNER_INCOMPLETE_TEXTS.incomplete,
    );

    await userEvent.click(option);

    expect(onPick).toHaveBeenCalledWith(maria.id, aPartnerListItem(maria));
    expect(screen.getByRole("combobox", { name: "Dono" })).toHaveTextContent(
      "Maria Sem Documento, Cadastro incompleto",
    );
  });

  it("marks an incomplete partner chosen before, read by its id", async () => {
    const maria = anIncompletePartner();
    server.use(http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail(maria) })));
    renderInCompany(<Picker initial={maria.id} />);

    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Dono" })).toHaveTextContent(
        "Maria Sem Documento, Cadastro incompleto",
      ),
    );
  });
});
