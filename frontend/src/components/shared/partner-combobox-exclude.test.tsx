import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import type { PartnerType } from "@/lib/records/partners";
import { aPartner, aPartnerListItem, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { PartnerCombobox, isExcludedPartner } from "./partner-combobox";

const EXCLUDED: readonly PartnerType[] = ["broker", "employee", "supplier"];

const broker = aPartner({ id: "01960000-0000-7000-8000-0000000000c1", name: "Corretora Grão Certo", types: ["broker"] });
const worker = aPartner({ id: "01960000-0000-7000-8000-0000000000c2", name: "Pedro Funcionário", types: ["employee", "supplier"] });
const both = aPartner({ id: "01960000-0000-7000-8000-0000000000c3", name: "Sítio Fornecedor", types: ["producer", "supplier"] });
const joao = aPartner({ id: "01960000-0000-7000-8000-0000000000c4", name: "João da Silva", types: ["producer"] });

function Picker() {
  const [value, setValue] = useState<string | null>(null);
  return (
    <>
      <label htmlFor="produtor">Produtor</label>
      <PartnerCombobox id="produtor" value={value} onChange={setValue} excludeTypes={EXCLUDED} />
    </>
  );
}

describe("isExcludedPartner", () => {
  it("hides a partner only when every type it has is excluded", () => {
    expect(isExcludedPartner(broker, EXCLUDED)).toBe(true);
    expect(isExcludedPartner(worker, EXCLUDED)).toBe(true);
    expect(isExcludedPartner(both, EXCLUDED)).toBe(false);
    expect(isExcludedPartner(joao, EXCLUDED)).toBe(false);
    expect(isExcludedPartner(aPartner({ types: [] }), EXCLUDED)).toBe(false);
  });
});

describe("PartnerCombobox with excludeTypes", () => {
  it("asks 100 rows and leaves out the partners whose types are all excluded", async () => {
    const seen: URL[] = [];
    server.use(
      http.get("/partners", ({ request, response }) => {
        seen.push(new URL(request.url));
        const list = [broker, worker, both, joao];
        return response(200).json(pageOf(list.map(aPartnerListItem), list.length));
      }),
    );
    renderInCompany(<Picker />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produtor" }));

    expect(await screen.findByRole("option", { name: /João da Silva/ })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: /Sítio Fornecedor/ })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /Corretora Grão Certo/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /Pedro Funcionário/ })).not.toBeInTheDocument();
    expect(seen[0]?.searchParams.get("per_page")).toBe("100");
  });
});
