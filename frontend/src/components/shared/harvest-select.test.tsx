import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import type { Harvest } from "@/lib/records/harvests";
import { aHarvest, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import {
  HarvestSelect,
  WITHOUT_HARVEST_LABEL,
  type HarvestSelectProps,
} from "./harvest-select";

const soja2526 = aHarvest();
const soja2425 = aHarvest({
  id: "01960000-0000-7000-8000-0000000000f2",
  name: "Soja 2024/25",
  starts_on: "2024-09-01",
  ends_on: "2025-04-30",
});

function Picker({
  initial = null,
  onPick = vi.fn(),
  ...props
}: Partial<HarvestSelectProps> & {
  initial?: string | null;
  onPick?: (value: string | null, harvest: Harvest | null) => void;
}) {
  const [value, setValue] = useState<string | null>(initial);
  return (
    <>
      {props.variant === "filter" ? null : <label htmlFor="safra">Safra</label>}
      <HarvestSelect
        id="safra"
        value={value}
        onChange={(next, harvest) => {
          setValue(next);
          onPick(next, harvest);
        }}
        {...props}
      />
    </>
  );
}

function listHarvests(harvests: Harvest[], seen: URL[] = []) {
  return http.get("/harvests", ({ request, response }) => {
    seen.push(new URL(request.url));
    return response(200).json(pageOf(harvests));
  });
}

describe("HarvestSelect", () => {
  it("lists the harvests of a crop with their period, and Sem safra last", async () => {
    const seen: URL[] = [];
    server.use(listHarvests([soja2526, soja2425], seen));
    const onPick = vi.fn();
    renderInCompany(
      <Picker
        crop="soybean"
        trailingOptions={[{ value: "sem-safra", label: WITHOUT_HARVEST_LABEL }]}
        onPick={onPick}
      />,
    );

    const trigger = screen.getByRole("combobox", { name: "Safra" });
    expect(trigger).toHaveTextContent("Escolha a safra");
    await waitFor(() => expect(seen).toHaveLength(1));
    expect(seen[0]?.searchParams.get("crop")).toBe("soybean");
    expect(seen[0]?.searchParams.get("per_page")).toBe("100");

    await userEvent.click(trigger);

    const options = screen.getAllByRole("option");
    expect(options.map((option) => option.textContent)).toEqual([
      "Soja 2025/2601/09/2025 a 30/04/2026",
      "Soja 2024/2501/09/2024 a 30/04/2025",
      "Sem safra",
    ]);

    await userEvent.click(screen.getByRole("option", { name: /Soja 2024\/25/ }));

    expect(onPick).toHaveBeenCalledWith(soja2425.id, soja2425);
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2024/25");
  });

  it("shows the quantity available in each option when the form gives it", async () => {
    server.use(listHarvests([soja2526]));
    renderInCompany(
      <Picker
        trailingOptions={[{ value: "sem-safra", label: WITHOUT_HARVEST_LABEL }]}
        optionNote={(value) => (value === "sem-safra" ? "8.000 kg" : "Disponível: 600,00 sc")}
      />,
    );

    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Safra" })).not.toBeDisabled(),
    );
    await userEvent.click(screen.getByRole("combobox", { name: "Safra" }));

    expect(await screen.findByRole("option", { name: /Soja 2025\/26/ })).toHaveTextContent(
      "Disponível: 600,00 sc",
    );
    expect(screen.getByRole("option", { name: /Sem safra/ })).toHaveTextContent("8.000 kg");
  });

  it("chooses a special option without a harvest", async () => {
    server.use(listHarvests([soja2526]));
    const onPick = vi.fn();
    renderInCompany(
      <Picker trailingOptions={[{ value: "sem-safra", label: WITHOUT_HARVEST_LABEL }]} onPick={onPick} />,
    );

    await userEvent.click(screen.getByRole("combobox", { name: "Safra" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sem safra" }));

    expect(onPick).toHaveBeenCalledWith("sem-safra", null);
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Sem safra");
  });

  it("works as a filter with Todas as safras first", async () => {
    server.use(listHarvests([soja2526]));
    const onPick = vi.fn();
    renderInCompany(
      <Picker
        variant="filter"
        label="Safra"
        allOptionLabel="Todas as safras"
        trailingOptions={[{ value: "sem-safra", label: WITHOUT_HARVEST_LABEL }]}
        onPick={onPick}
        initial={soja2526.id}
      />,
    );

    const trigger = await screen.findByRole("combobox", { name: "Safra: Soja 2025/26" });
    expect(trigger).toHaveAttribute("data-active", "true");
    await userEvent.click(trigger);
    expect(screen.getAllByRole("option")[0]).toHaveTextContent("Todas as safras");

    await userEvent.click(screen.getByRole("option", { name: "Todas as safras" }));
    expect(screen.getByRole("combobox")).toHaveAttribute("data-active", "false");

    expect(onPick).toHaveBeenLastCalledWith(null, null);
    expect(screen.getByRole("combobox", { name: "Safra: Todas" })).toHaveTextContent("Safra: Todas");
  });

  it("reads the name of a harvest that is not in the list", async () => {
    server.use(
      listHarvests([soja2526]),
      http.get("/harvests/{id}", ({ response }) =>
        response(200).json({ data: aHarvest({ id: "01960000-0000-7000-8000-0000000000f9", name: "Milho 2025" }) }),
      ),
    );
    renderInCompany(<Picker initial="01960000-0000-7000-8000-0000000000f9" crop="soybean" />);

    expect(screen.getByTestId("harvest-selected-skeleton")).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Milho 2025"),
    );
  });

  it("offers to try again when the list fails", async () => {
    let calls = 0;
    server.use(
      http.get("/harvests", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json(pageOf([soja2526]));
      }),
    );
    renderInCompany(<Picker />);

    await waitFor(() => expect(calls).toBe(1));
    await userEvent.click(screen.getByRole("combobox", { name: "Safra" }));
    await userEvent.click(
      await screen.findByRole("option", { name: "Não foi possível carregar. Tentar de novo." }),
    );
    await waitFor(() => expect(calls).toBe(2));

    await userEvent.click(screen.getByRole("combobox", { name: "Safra" }));
    expect(await screen.findByRole("option", { name: /Soja 2025\/26/ })).toBeInTheDocument();
  });

  it("says when there is no harvest", async () => {
    server.use(listHarvests([]));
    renderInCompany(<Picker />);

    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Safra" })).toBeInTheDocument(),
    );
    await userEvent.click(screen.getByRole("combobox", { name: "Safra" }));

    expect(await screen.findByText("Nenhuma safra encontrada.")).toBeInTheDocument();
  });

  it("clears an optional choice", async () => {
    server.use(listHarvests([soja2526]));
    const onPick = vi.fn();
    renderInCompany(<Picker initial={soja2526.id} clearLabel="Limpar usado na safra" onPick={onPick} />);

    const field = await screen.findByRole("combobox", { name: "Safra" });
    expect(await within(field).findByText("Soja 2025/26")).toHaveClass("mr-10", "md:mr-8");
    await userEvent.click(screen.getByRole("button", { name: "Limpar usado na safra" }));

    expect(onPick).toHaveBeenCalledWith(null, null);
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Escolha a safra");
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveFocus();
  });

  it.each([
    ["the mouse", (option: HTMLElement) => userEvent.click(option)],
    ["a finger", (option: HTMLElement) => userEvent.pointer({ keys: "[TouchA]", target: option })],
    ["Enter", () => userEvent.keyboard("{Enter}")],
    ["the space bar", () => userEvent.keyboard(" ")],
  ])("tells that the option already shown was chosen again with %s", async (_how, choose) => {
    server.use(listHarvests([soja2425, soja2526]));
    const onPick = vi.fn();
    const onChooseAgain = vi.fn();
    renderInCompany(<Picker initial={soja2526.id} onPick={onPick} onChooseAgain={onChooseAgain} />);
    const field = await screen.findByRole("combobox", { name: "Safra" });
    await waitFor(() => expect(field).toHaveTextContent("Soja 2025/26"));

    field.focus();
    await userEvent.keyboard("{Enter}");
    const option = await screen.findByRole("option", { name: /^Soja 2025\/26/ });
    await waitFor(() => expect(option).toHaveFocus());
    expect(onChooseAgain).not.toHaveBeenCalled();
    await choose(option);

    await waitFor(() => expect(screen.queryByRole("option")).toBeNull());
    expect(onChooseAgain).toHaveBeenCalled();
    expect(onPick).not.toHaveBeenCalled();
  });

  it("says nothing of that when the list is only closed, nor of another option", async () => {
    server.use(listHarvests([soja2425, soja2526]));
    const onPick = vi.fn();
    const onChooseAgain = vi.fn();
    renderInCompany(<Picker initial={soja2526.id} onPick={onPick} onChooseAgain={onChooseAgain} />);
    const field = await screen.findByRole("combobox", { name: "Safra" });
    await waitFor(() => expect(field).toHaveTextContent("Soja 2025/26"));

    await userEvent.click(field);
    await screen.findByRole("option", { name: /^Soja 2025\/26/ });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("option")).toBeNull());
    await userEvent.click(field);
    await userEvent.click(await screen.findByRole("option", { name: /^Soja 2024\/25/ }));

    expect(onPick).toHaveBeenCalledWith(soja2425.id, expect.objectContaining({ id: soja2425.id }));
    expect(onChooseAgain).not.toHaveBeenCalled();
  });

  it("takes a space typed in the search as the search, not as a choice", async () => {
    const milho = aHarvest({ id: "01960000-0000-7000-8000-0000000000f3", name: "Milho 2026" });
    server.use(listHarvests([soja2526, milho]));
    const onChooseAgain = vi.fn();
    renderInCompany(<Picker initial={soja2526.id} onChooseAgain={onChooseAgain} />);
    const field = await screen.findByRole("combobox", { name: "Safra" });
    await waitFor(() => expect(field).toHaveTextContent("Soja 2025/26"));

    field.focus();
    await userEvent.keyboard("{Enter}");
    const option = await screen.findByRole("option", { name: /^Soja 2025\/26/ });
    await waitFor(() => expect(option).toHaveFocus());
    await userEvent.keyboard("soja 2");

    expect(option).toHaveFocus();
    expect(onChooseAgain).not.toHaveBeenCalled();
  });

  it("is replaced by a sentence for who may not read harvests", () => {
    renderInCompany(<Picker />, { membership: restrictedTo("movement:create") });

    expect(screen.queryByRole("combobox")).toBeNull();
    expect(screen.getByText("Você não tem permissão para ver as safras.")).toBeInTheDocument();
  });

  it("reads the harvests of another company", async () => {
    const companies: (string | null)[] = [];
    server.use(
      http.get("/harvests", ({ request, response }) => {
        companies.push(request.headers.get("X-Company-Id"));
        return response(200).json(pageOf([]));
      }),
    );
    renderInCompany(<Picker companyId="01960000-0000-7000-8000-0000000000c9" />);

    await waitFor(() => expect(companies).toEqual(["01960000-0000-7000-8000-0000000000c9"]));
  });
});
