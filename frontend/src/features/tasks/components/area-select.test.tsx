import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { renderInCompany } from "@/test/render";

import { aSector, anArea } from "../test/factories";
import { serveAreas, serveSectors } from "../test/helpers";
import { AreaSelect, SectorSelect } from "./area-select";

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const SILOS = anArea();
const BARRACAO = anArea({ id: "area-b", name: "Barracão" });

describe("area and sector filters", () => {
  it("shows Todas and Todos on the closed filters", async () => {
    serveAreas([SILOS]);
    serveSectors([aSector()]);
    renderInCompany(
      <>
        <AreaSelect variant="filter" value={null} onChange={() => undefined} />
        <SectorSelect variant="filter" areaId={null} value={null} onChange={() => undefined} />
      </>,
    );
    expect(await screen.findByRole("combobox", { name: "Área: Todas" })).toHaveTextContent("Área: Todas");
    expect(screen.getByRole("combobox", { name: "Setor: Todos" })).toHaveTextContent("Setor: Todos");
  });

  it("marks a filter only when it has a value", async () => {
    serveAreas([SILOS]);
    serveSectors([aSector()]);
    renderInCompany(
      <>
        <AreaSelect variant="filter" value={SILOS.id} onChange={() => undefined} />
        <SectorSelect variant="filter" areaId={null} value={null} onChange={() => undefined} />
      </>,
    );
    expect(await screen.findByRole("combobox", { name: `Área: ${SILOS.name}` })).toHaveAttribute("data-active", "true");
    expect(screen.getByRole("combobox", { name: "Setor: Todos" })).toHaveAttribute("data-active", "false");
  });

  it("groups the sectors by área when no área is chosen", async () => {
    const user = userEvent.setup();
    serveSectors([
      aSector({ id: "s1", name: "Moega" }),
      aSector({ id: "s2", name: "Oficina", area: { id: BARRACAO.id, name: BARRACAO.name } }),
      aSector({ id: "s3", name: "Secador" }),
    ]);
    renderInCompany(<SectorSelect variant="filter" areaId={null} value={null} onChange={() => undefined} />);
    await user.click(screen.getByRole("combobox", { name: "Setor: Todos" }));
    expect(await screen.findByRole("option", { name: "Todos os setores" })).toBeInTheDocument();
    const groups = screen.getAllByRole("group");
    const silos = groups.find((group) => within(group).queryByText("Silos e Armazenagem"));
    const barracao = groups.find((group) => within(group).queryByText("Barracão"));
    expect(silos && within(silos).getAllByRole("option").map((option) => option.textContent)).toEqual(["Moega", "Secador"]);
    expect(barracao && within(barracao).getAllByRole("option").map((option) => option.textContent)).toEqual(["Oficina"]);
  });

  it("lists the sectors of the chosen área without groups", async () => {
    const user = userEvent.setup();
    serveSectors([aSector({ id: "s1", name: "Moega" })]);
    renderInCompany(<SectorSelect variant="filter" areaId={SILOS.id} value={null} onChange={() => undefined} />);
    await user.click(screen.getByRole("combobox", { name: "Setor: Todos" }));
    expect(await screen.findByRole("option", { name: "Moega" })).toBeInTheDocument();
    expect(screen.queryByText("Silos e Armazenagem")).not.toBeInTheDocument();
  });
});
