import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { aUser } from "@/test/factories";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import {
  MemberCombobox,
  type MemberChoice,
  type MultipleMemberComboboxProps,
  type SingleMemberComboboxProps,
} from "./member-combobox";

const ANA = { user_id: "01960000-0000-7000-8000-0000000000e1", name: "Ana Souza" };
const BRUNO = { user_id: "01960000-0000-7000-8000-0000000000e2", name: "Bruno Lima" };
const CARLA = { user_id: "01960000-0000-7000-8000-0000000000e3", name: "Carla Dias" };

function serveMemberNames(members = [ANA, BRUNO, CARLA]) {
  const seen: URL[] = [];
  server.use(
    mswHttp.get(`${API_URL}/member-names`, ({ request }) => {
      const url = new URL(request.url);
      seen.push(url);
      const search = url.searchParams.get("search")?.toLowerCase() ?? "";
      const data = members.filter((member) => member.name.toLowerCase().includes(search));
      return HttpResponse.json({ data, meta: { page: 1, per_page: 20, total: data.length } });
    }),
  );
  return seen;
}

function Single(props: Partial<SingleMemberComboboxProps>) {
  const [value, setValue] = useState<string | null>(props.value ?? null);
  return (
    <>
      {props.variant === "filter" ? null : <label htmlFor="responsavel">Responsável</label>}
      <MemberCombobox id="responsavel" {...props} value={value} onChange={(next) => setValue(next)} />
      <output>{String(value)}</output>
    </>
  );
}

function Multiple(props: Partial<MultipleMemberComboboxProps> & { initial?: string[] }) {
  const [value, setValue] = useState<string[]>(props.initial ?? []);
  return (
    <>
      <label htmlFor="responsaveis">Responsáveis</label>
      <MemberCombobox
        id="responsaveis"
        multiple
        selected={props.selected}
        max={props.max}
        maxMessage={props.maxMessage}
        value={value}
        onChange={(next: string[], members: MemberChoice[]) => {
          setValue(next);
          props.onChange?.(next, members);
        }}
      />
      <output>{value.join(",")}</output>
    </>
  );
}

describe("MemberCombobox (6.12)", () => {
  it("lists the names of the company's members, searched by the API, and keeps the user_id", async () => {
    const seen = serveMemberNames();
    renderInCompany(<Single />);

    await userEvent.click(screen.getByRole("combobox", { name: "Responsável" }));
    expect(await screen.findByRole("option", { name: "Ana Souza" })).toBeInTheDocument();
    expect(screen.getByText("3 membros")).toBeInTheDocument();

    await userEvent.type(screen.getByRole("combobox", { name: "Buscar membro" }), "bru");
    await waitFor(() => expect(seen.at(-1)?.searchParams.get("search")).toBe("bru"));
    await userEvent.click(await screen.findByRole("option", { name: "Bruno Lima" }));

    expect(screen.getByRole("status")).toHaveTextContent(BRUNO.user_id);
    expect(screen.getByRole("combobox", { name: "Responsável" })).toHaveTextContent("Bruno Lima");
    expect(seen[0]?.searchParams.get("per_page")).toBe("20");
  });

  it("says when nobody is found", async () => {
    serveMemberNames([]);
    renderInCompany(<Single />, { membership: { member_id: "m", role: "restricted", permissions: [] } });

    await userEvent.click(screen.getByRole("combobox", { name: "Responsável" }));

    expect(await screen.findByText("Nenhum membro encontrado.")).toBeInTheDocument();
  });

  it("shows the chosen name from the record being edited", () => {
    renderInCompany(<Single value={ANA.user_id} selected={ANA} />);

    expect(screen.getByRole("combobox", { name: "Responsável" })).toHaveTextContent("Ana Souza");
  });

  it("starts a filter with Todos and Eu", async () => {
    serveMemberNames();
    const me = aUser();
    server.use(http.get("/me", ({ response }) => response(200).json({ data: me })));
    renderInCompany(<Single variant="filter" label="Responsável" />);

    await userEvent.click(screen.getByRole("combobox", { name: "Responsável: Todos" }));
    await screen.findByRole("option", { name: "Eu" });
    await userEvent.click(screen.getByRole("option", { name: "Eu" }));

    expect(screen.getByRole("status")).toHaveTextContent(me.id);
    expect(screen.getByRole("combobox", { name: "Responsável: Eu" })).toBeInTheDocument();
  });

  it("chooses several people as chips, each removable by name", async () => {
    serveMemberNames();
    renderInCompany(<Multiple />);

    await userEvent.click(screen.getByRole("combobox", { name: "Responsáveis" }));
    await userEvent.click(await screen.findByRole("option", { name: "Ana Souza" }));
    await userEvent.click(screen.getByRole("option", { name: "Carla Dias" }));

    expect(screen.getByRole("option", { name: "Ana Souza" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("status")).toHaveTextContent(`${ANA.user_id},${CARLA.user_id}`);

    await userEvent.keyboard("{Escape}");
    await userEvent.click(screen.getByRole("button", { name: "Remover Ana Souza" }));

    expect(screen.getByRole("status")).toHaveTextContent(CARLA.user_id);
    expect(screen.queryByRole("button", { name: "Remover Ana Souza" })).not.toBeInTheDocument();
  });

  it("stops at the screen's limit and says so", async () => {
    serveMemberNames();
    const message = "Escolha no máximo 3 responsáveis pelo setor.";
    renderInCompany(<Multiple max={1} maxMessage={message} />);

    await userEvent.click(screen.getByRole("combobox", { name: "Responsáveis" }));
    await userEvent.click(await screen.findByRole("option", { name: "Ana Souza" }));

    expect(screen.getByRole("option", { name: "Bruno Lima" })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getAllByText(message).length).toBeGreaterThan(0);
  });

  it("keeps a person who left as a chip that can only be removed", () => {
    const onChange = vi.fn();
    renderInCompany(
      <Multiple
        initial={[ANA.user_id]}
        selected={[{ ...ANA, former: true }]}
        onChange={onChange}
      />,
    );

    const chip = screen.getByText("Ana Souza (não é mais membro)").closest("li");
    expect(chip).not.toBeNull();
    expect(within(chip as HTMLElement).getByRole("button", { name: "Remover Ana Souza" })).toBeInTheDocument();
  });

  it("never shows an id when the screen gave no name for a chosen person", () => {
    renderInCompany(<Multiple initial={[CARLA.user_id]} />);

    const chips = screen.getByRole("list");
    expect(within(chips).getByText("Pessoa sem nome disponível")).toBeInTheDocument();
    expect(chips).not.toHaveTextContent(CARLA.user_id);
  });

  it("offers a Concluir button in the sheet on phones", async () => {
    serveMemberNames();
    const { setViewportWidth } = await import("@/test/match-media");
    setViewportWidth(360);
    renderInCompany(<Multiple />);

    await userEvent.click(screen.getByRole("combobox", { name: "Responsáveis" }));
    await userEvent.click(await screen.findByRole("option", { name: "Bruno Lima" }));
    await userEvent.click(screen.getByRole("button", { name: "Concluir" }));

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent(BRUNO.user_id);
  });
});
