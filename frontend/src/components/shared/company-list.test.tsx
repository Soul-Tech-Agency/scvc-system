import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";

import { CompanyList } from "./company-list";

const merchant = aCompany();
const farm = aCompany({
  id: "c2",
  name: "Fazenda Santa Luzia",
  kind: "farm",
  document: "52998224725",
  membership: { member_id: "m2", role: "restricted", permissions: ["partner:read"], effective_permissions: ["partner:read"] },
});

describe("CompanyList", () => {
  it("shows each company with its kind, document, and role, named for the choice", () => {
    render(<CompanyList companies={[merchant, farm]} onChoose={vi.fn()} />);

    const first = screen.getByRole("button", { name: "Abrir Cerealista Boa Safra, Cerealista, Dono" });
    expect(within(first).getByText("CNPJ 11.222.333/0001-81")).toBeInTheDocument();
    const second = screen.getByRole("button", { name: "Abrir Fazenda Santa Luzia, Fazenda, Restringido" });
    expect(within(second).getByText("CPF 529.982.247-25")).toBeInTheDocument();
    expect(within(second).getByText("Restringido")).toBeInTheDocument();
    expect(screen.getAllByRole("listitem")).toHaveLength(2);
  });

  it("chooses at once on click or Enter", async () => {
    const onChoose = vi.fn();
    render(<CompanyList companies={[merchant, farm]} onChoose={onChoose} focusFirst />);

    expect(screen.getByRole("button", { name: /Cerealista Boa Safra/ })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await userEvent.click(screen.getByRole("button", { name: /Fazenda Santa Luzia/ }));

    expect(onChoose.mock.calls.map(([company]) => company.id)).toEqual([merchant.id, "c2"]);
  });

  it("leaves the role out when the API gives none", () => {
    render(<CompanyList companies={[aCompany({ membership: null })]} onChoose={vi.fn()} />);

    expect(screen.getByRole("button", { name: "Abrir Cerealista Boa Safra, Cerealista" })).toBeInTheDocument();
  });
});
