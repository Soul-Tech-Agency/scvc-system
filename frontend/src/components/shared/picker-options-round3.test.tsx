import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import type { Harvest } from "@/lib/records/harvests";
import { aHarvest, aProduct, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { HarvestSelect, harvestOptionLine } from "./harvest-select";
import { ProductCombobox } from "./product-combobox";

function productsOf(count: number, category: string, offset = 0) {
  return Array.from({ length: count }, (_, index) =>
    aProduct({
      id: `01960000-0000-7000-8000-${String(offset + index).padStart(12, "0")}`,
      name: `${category} ${offset + index}`,
      category,
      subcategory: "other",
      unit: "liter",
    }),
  );
}

function ProductPicker(props: { excludeCategories?: string[]; only?: string }) {
  const [value, setValue] = useState<string | null>(null);
  return (
    <>
      <label htmlFor="produto">Produto</label>
      <ProductCombobox id="produto" value={value} onChange={setValue} {...props} />
    </>
  );
}

describe("ProductCombobox, leaving categories out or taking one only", () => {
  it("asks for 100, drops the excluded categories on the screen, and lists up to 20", async () => {
    const seen: URL[] = [];
    const list = [...productsOf(5, "grain"), ...productsOf(25, "agrochemical", 100)];
    server.use(
      http.get("/products", ({ request, response }) => {
        seen.push(new URL(request.url));
        return response(200).json(pageOf(list, 100));
      }),
    );
    renderInCompany(<ProductPicker excludeCategories={["grain"]} />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));

    await screen.findByRole("option", { name: /agrochemical 100/ });
    expect(screen.getAllByRole("option")).toHaveLength(20);
    expect(screen.queryByRole("option", { name: /^grain/ })).not.toBeInTheDocument();
    expect(screen.getByText("Digite para encontrar outros.")).toBeInTheDocument();
    expect(seen[0]?.searchParams.get("per_page")).toBe("100");
    expect(seen[0]?.searchParams.has("category")).toBe(false);
  });

  it("asks the API for a single category with only", async () => {
    const seen: URL[] = [];
    server.use(
      http.get("/products", ({ request, response }) => {
        seen.push(new URL(request.url));
        return response(200).json(pageOf([aProduct()], 20));
      }),
    );
    renderInCompany(<ProductPicker only="grain" />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));

    await screen.findByRole("option", { name: /Soja/ });
    expect(seen[0]?.searchParams.get("category")).toBe("grain");
    expect(seen[0]?.searchParams.get("per_page")).toBe("20");
  });
});

const latest = aHarvest({ id: "01960000-0000-7000-8000-0000000000f2", name: "Milho 2026", crop: "corn" });
const older = aHarvest();

function HarvestPicker({ initial = null, onPick = vi.fn() }: { initial?: string | null; onPick?: (id: string | null, harvest: Harvest | null) => void }) {
  const [value, setValue] = useState<string | null>(initial);
  return (
    <>
      <label htmlFor="safra">Safra</label>
      <HarvestSelect
        id="safra"
        required
        value={value}
        onChange={(next, harvest) => {
          setValue(next);
          onPick(next, harvest);
        }}
      />
    </>
  );
}

describe("HarvestSelect, the type line and the required mode", () => {
  it("adds the type of the safra to the period when the harvest has one", () => {
    expect(harvestOptionLine({ ...aHarvest(), season: "second" } as Harvest)).toBe(
      "01/09/2025 a 30/04/2026 · 2ª safra",
    );
    expect(harvestOptionLine(aHarvest())).toBe("01/09/2025 a 30/04/2026");
  });

  it("opens on the latest harvest, with no Todas as safras", async () => {
    server.use(http.get("/harvests", ({ response }) => response(200).json(pageOf([latest, older], 100))));
    const onPick = vi.fn();
    renderInCompany(<HarvestPicker onPick={onPick} />);

    await waitFor(() => expect(onPick).toHaveBeenCalledWith(latest.id, latest));
    expect(onPick).toHaveBeenCalledTimes(1);
    await userEvent.click(screen.getByRole("combobox", { name: "Safra" }));
    expect(screen.queryByRole("option", { name: /Todas/ })).not.toBeInTheDocument();
    expect(screen.getAllByRole("option")).toHaveLength(2);
  });

  it("drops a harvest the registry does not find and applies the default", async () => {
    server.use(http.get("/harvests", ({ response }) => response(200).json(pageOf([latest, older], 100))));
    const onPick = vi.fn();
    renderInCompany(<HarvestPicker initial="01960000-0000-7000-8000-0000000000ff" onPick={onPick} />);

    await waitFor(() => expect(onPick).toHaveBeenCalledWith(latest.id, latest));
  });

  it("keeps a harvest the registry has", async () => {
    server.use(http.get("/harvests", ({ response }) => response(200).json(pageOf([latest, older], 100))));
    const onPick = vi.fn();
    renderInCompany(<HarvestPicker initial={older.id} onPick={onPick} />);

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    expect(onPick).not.toHaveBeenCalled();
  });
});
