import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Field, FieldLabel } from "@/components/ui/field";
import type { MonthPeriodValue } from "@/lib/month-period";
import type { NumberFieldValue } from "@/lib/form-schemas";
import type { PeriodValue } from "@/lib/period";
import { pageOf, aPartnerListItem } from "@/test/factories";
import { seriousAxeViolations } from "@/test/axe";
import { setCoarsePointer, setViewportWidth } from "@/test/match-media";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, renderWithProviders } from "@/test/render";

import { AreaInput } from "./area-input";
import { FileInput } from "./file-input";
import { MemberCombobox } from "./member-combobox";
import { MonthInput } from "./month-input";
import { MonthRangeFilter } from "./month-range-filter";
import { NameInput } from "./name-input";
import { PartnerCombobox } from "./partner-combobox";
import { PeriodFilter } from "./period-filter";
import { SectionNav } from "./section-nav";

const ANA = { user_id: "01960000-0000-7000-8000-0000000000e1", name: "Ana Souza" };
const BRUNO = { user_id: "01960000-0000-7000-8000-0000000000e2", name: "Bruno Lima" };
const CARLA = { user_id: "01960000-0000-7000-8000-0000000000e3", name: "Carla Dias" };

function serveMembers() {
  server.use(
    mswHttp.get(`${API_URL}/member-names`, ({ request }) => {
      const search = new URL(request.url).searchParams.get("search")?.toLowerCase() ?? "";
      const data = [ANA, BRUNO, CARLA].filter((member) => member.name.toLowerCase().includes(search));
      return HttpResponse.json({ data, meta: { page: 1, per_page: 20, total: data.length } });
    }),
  );
}

function AreaField({ initial = null }: { initial?: NumberFieldValue }) {
  const [value, setValue] = useState<NumberFieldValue>(initial);
  return (
    <Field>
      <FieldLabel htmlFor="area">Área do talhão</FieldLabel>
      <AreaInput id="area" value={value} onChange={setValue} />
    </Field>
  );
}

function MonthField() {
  const [value, setValue] = useState("");
  return (
    <Field>
      <FieldLabel htmlFor="mes">Mês de referência</FieldLabel>
      <MonthInput id="mes" value={value} onChange={setValue} />
    </Field>
  );
}

function MonthsFilter({ initial }: { initial?: MonthPeriodValue }) {
  const [value, setValue] = useState<MonthPeriodValue>(initial ?? { preset: "mes", from: null, to: null });
  return <MonthRangeFilter value={value} onChange={setValue} />;
}

function SingleMember({ variant }: { variant?: "field" | "filter" }) {
  const [value, setValue] = useState<string | null>(null);
  return (
    <Field>
      <FieldLabel htmlFor="responsavel">Responsável</FieldLabel>
      <MemberCombobox
        id="responsavel"
        label="Responsável"
        variant={variant}
        value={value}
        onChange={(next) => setValue(next)}
      />
    </Field>
  );
}

function MultipleMembers({ initial = [] }: { initial?: string[] }) {
  const [value, setValue] = useState<string[]>(initial);
  return (
    <Field>
      <FieldLabel htmlFor="responsaveis">Responsáveis</FieldLabel>
      <MemberCombobox
        id="responsaveis"
        multiple
        label="Responsáveis"
        selected={[ANA, BRUNO, CARLA]}
        value={value}
        onChange={(next) => setValue(next)}
      />
    </Field>
  );
}

function PeriodField() {
  const [value, setValue] = useState<PeriodValue>({ preset: "7d", from: null, to: null });
  return <PeriodFilter value={value} onChange={setValue} />;
}

function StoreField() {
  const [value, setValue] = useState("");
  return (
    <Field>
      <FieldLabel htmlFor="loja">Loja</FieldLabel>
      <NameInput
        id="loja"
        value={value}
        onChange={setValue}
        suggest={async () => ["Agro Center", "Agropecuária Boa Terra"]}
        suggestKey={(term) => ["stores", term]}
      />
    </Field>
  );
}

function BrokerField() {
  const [value, setValue] = useState<string | null>(null);
  return (
    <Field>
      <FieldLabel htmlFor="corretor">Corretor</FieldLabel>
      <PartnerCombobox id="corretor" typeFirst="broker" value={value} onChange={setValue} />
    </Field>
  );
}

beforeEach(() => {
  vi.useRealTimers();
});

describe("the popovers of the pickers and filters", () => {
  it("give their dialog an accessible name (axe aria-dialog-name): MonthInput, MonthRangeFilter, PeriodFilter", async () => {
    const month = render(<MonthField />);
    await userEvent.click(screen.getByRole("button", { name: "Abrir os meses" }));
    expect(await screen.findByRole("dialog", { name: "Mês de referência" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    month.unmount();

    const months = render(<MonthsFilter />);
    await userEvent.click(screen.getByRole("button", { name: /Meses:/ }));
    expect(await screen.findByRole("dialog", { name: "Meses" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    months.unmount();

    render(<PeriodField />);
    await userEvent.click(screen.getByRole("button", { name: /Período:/ }));
    expect(await screen.findByRole("dialog", { name: "Período" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("name the dialog of MemberCombobox and PartnerCombobox with the field's label", async () => {
    serveMembers();
    const member = renderInCompany(<SingleMember />);
    await userEvent.click(screen.getByRole("combobox", { name: "Responsável" }));
    expect(await screen.findByRole("dialog", { name: "Responsável" })).toBeInTheDocument();
    await screen.findByRole("option", { name: "Ana Souza" });
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    member.unmount();

    server.use(http.get("/partners", ({ response }) => response(200).json(pageOf([aPartnerListItem()], 20))));
    renderInCompany(<BrokerField />);
    await userEvent.click(screen.getByRole("combobox", { name: "Corretor" }));
    expect(await screen.findByRole("dialog", { name: "Corretor" })).toBeInTheDocument();
    await screen.findByRole("option", { name: /João da Silva/ });
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("keeps the suggestions of NameInput a listbox of the combobox, not a nameless dialog", async () => {
    renderWithProviders(<StoreField />);

    await userEvent.type(screen.getByRole("combobox", { name: "Loja" }), "agro");

    expect(await screen.findByRole("listbox")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });
});

describe("AreaInput, accessibility (7.13, 10)", () => {
  it("has no serious axe violation with its label, its unit and its echo", async () => {
    render(<AreaField initial={2_420_000} />);

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious axe violation with the unit list open", async () => {
    render(<AreaField />);
    await userEvent.click(screen.getByRole("combobox", { name: /^Unidade da área/ }));
    await screen.findByRole("listbox");

    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("changes the unit with the keyboard only and keeps the typed number", async () => {
    render(<AreaField />);
    const input = screen.getByRole("textbox", { name: "Área do talhão" });
    await userEvent.click(input);
    await userEvent.keyboard("100");
    await userEvent.tab();

    const select = screen.getByRole("combobox", { name: "Unidade da área alq. paulista" });
    expect(select).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard("{ArrowUp}{Enter}");

    expect(input).toHaveValue("100");
    expect(screen.getByRole("combobox", { name: "Unidade da área ha" })).toHaveFocus();
    expect(screen.getByText(/^= 100,00.ha/)).toBeInTheDocument();
  });

  it("gives the echo to the field as its description", async () => {
    render(<AreaField />);
    const input = screen.getByRole("textbox", { name: "Área do talhão" });
    await userEvent.type(input, "2,5");

    expect(input).toHaveAccessibleDescription(/= 6,05.ha · 2,50.alq\. paulista · 1,25.alq\. mineiro/);
  });
});

describe("MonthInput, accessibility (7.5, 10)", () => {
  it("has no serious axe violation", async () => {
    render(<MonthField />);

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("opens the months with the keyboard, puts the focus on the current month, and gives it back on closing", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
    render(<MonthField />);

    await userEvent.tab();
    await userEvent.tab();
    const opener = screen.getByRole("button", { name: "Abrir os meses" });
    expect(opener).toHaveFocus();
    await userEvent.keyboard("{Enter}");

    const october = await screen.findByRole("button", { name: "outubro de 2026" });
    expect(october).toHaveFocus();
    expect(october).toHaveAttribute("aria-current", "date");
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("button", { name: "outubro de 2026" })).not.toBeInTheDocument();
    expect(opener).toHaveFocus();
  });

  it("chooses a month with the keyboard and writes it back in the field", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
    render(<MonthField />);

    await userEvent.tab();
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("button", { name: "outubro de 2026" });
    await userEvent.tab({ shift: true });
    await userEvent.keyboard("{Enter}");

    expect(screen.getByRole("textbox", { name: "Mês de referência" })).toHaveValue("09/2026");
  });

  it("opens as a bottom sheet with a title on a phone, with no serious axe violation", async () => {
    setViewportWidth(360);
    render(<MonthField />);
    await userEvent.click(screen.getByRole("button", { name: "Abrir os meses" }));

    const sheet = await screen.findByRole("dialog");
    expect(within(sheet).getByRole("heading", { name: "Mês de referência" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });
});

describe("MonthRangeFilter, accessibility (6.2, 10)", () => {
  it("has no serious axe violation closed, open, and on a custom range with errors", async () => {
    render(<MonthsFilter />);
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: /Meses:/ }));
    await screen.findByRole("radiogroup");
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await userEvent.click(screen.getByRole("radio", { name: "Personalizado" }));
    await userEvent.click(screen.getByRole("button", { name: "Aplicar" }));
    await screen.findAllByText("Informe o mês.");
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("chooses a preset with the keyboard only and gives the focus back to the button", async () => {
    render(<MonthsFilter />);
    await userEvent.tab();
    const trigger = screen.getByRole("button", { name: /Meses:/ });
    expect(trigger).toHaveFocus();
    await userEvent.keyboard("{Enter}");

    const current = await screen.findByRole("radio", { name: "Este mês" });
    expect(current).toHaveFocus();
    await userEvent.keyboard("{ArrowDown}");
    expect(screen.getByRole("radio", { name: "Mês passado" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");

    expect(screen.queryByRole("radiogroup")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Meses:/ })).toHaveTextContent("Mês passado");
    expect(screen.getByRole("button", { name: /Meses:/ })).toHaveFocus();
  });

  it("opens as a bottom sheet named Meses on a phone and applies a custom range from it", async () => {
    setViewportWidth(360);
    render(<MonthsFilter />);

    await userEvent.click(screen.getByRole("button", { name: /Meses:/ }));
    const sheet = await screen.findByRole("dialog", { name: "Meses" });
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await userEvent.click(within(sheet).getByRole("radio", { name: "Personalizado" }));
    await userEvent.type(within(sheet).getByRole("textbox", { name: "De" }), "072026");
    await userEvent.type(within(sheet).getByRole("textbox", { name: "Até" }), "092026");
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Meses:/ })).toHaveTextContent("07/2026 a 09/2026");
  });

  it("closes with Esc and keeps the period", async () => {
    render(<MonthsFilter initial={{ preset: "3m", from: null, to: null }} />);
    await userEvent.click(screen.getByRole("button", { name: /Meses:/ }));
    await screen.findByRole("radiogroup");

    await userEvent.keyboard("{Escape}");

    expect(screen.queryByRole("radiogroup")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Meses:/ })).toHaveTextContent("Últimos 3 meses");
    expect(screen.getByRole("button", { name: /Meses:/ })).toHaveFocus();
  });
});

describe("MemberCombobox, accessibility (6.12, 10)", () => {
  it("has no serious axe violation closed, open as a field, and open as a filter", async () => {
    serveMembers();
    const field = renderInCompany(<SingleMember />);
    expect(await seriousAxeViolations()).toEqual([]);
    await userEvent.click(screen.getByRole("combobox", { name: "Responsável" }));
    await screen.findByRole("option", { name: "Ana Souza" });
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    field.unmount();

    server.use(
      mswHttp.get(`${API_URL}/me`, () =>
        HttpResponse.json({ data: { id: ANA.user_id, name: ANA.name, email: "ana@example.com", phone: null } }),
      ),
    );
    renderInCompany(<SingleMember variant="filter" />);
    await userEvent.click(screen.getByRole("combobox", { name: "Responsável: Todos" }));
    await screen.findByRole("option", { name: "Ana Souza" });
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violation with chips and the list open in multiple mode", async () => {
    serveMembers();
    renderInCompany(<MultipleMembers initial={[ANA.user_id, BRUNO.user_id]} />);
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(screen.getByRole("combobox", { name: "Responsáveis" }));
    await screen.findByRole("option", { name: "Carla Dias" });
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("chooses and unchooses people with the keyboard only, the list staying open", async () => {
    serveMembers();
    renderInCompany(<MultipleMembers />);

    await userEvent.tab();
    const trigger = screen.getByRole("combobox", { name: "Responsáveis" });
    expect(trigger).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    const search = await screen.findByRole("combobox", { name: "Buscar membro" });
    expect(search).toHaveFocus();
    await screen.findByRole("option", { name: "Ana Souza" });

    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard("{ArrowDown}{Enter}");

    expect(screen.getByRole("option", { name: "Ana Souza" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("option", { name: "Bruno Lima" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByRole("option", { name: "Carla Dias" })).toHaveAttribute("aria-checked", "false");
    expect(search).toHaveFocus();

    await userEvent.keyboard("{Escape}");
    expect(trigger).toHaveFocus();
    expect(screen.getByRole("button", { name: "Remover Ana Souza" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover Bruno Lima" })).toBeInTheDocument();
  });

  it("marks the list as multi-selectable (aria-multiselectable) so a screen reader says several can be chosen", async () => {
    serveMembers();
    renderInCompany(<MultipleMembers />);

    await userEvent.click(screen.getByRole("combobox", { name: "Responsáveis" }));
    await screen.findByRole("option", { name: "Ana Souza" });

    expect(screen.getByRole("listbox")).toHaveAttribute("aria-multiselectable", "true");
  });

  it("keeps the focus in the control after a chip is removed with the keyboard, on the next chip or the combobox", async () => {
    serveMembers();
    renderInCompany(<MultipleMembers initial={[ANA.user_id, BRUNO.user_id]} />);

    screen.getByRole("button", { name: "Remover Ana Souza" }).focus();
    await userEvent.keyboard("{Enter}");

    expect(screen.queryByRole("button", { name: "Remover Ana Souza" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover Bruno Lima" })).toHaveFocus();

    await userEvent.keyboard("{Enter}");

    expect(screen.queryByRole("button", { name: /^Remover/ })).not.toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Responsáveis" })).toHaveFocus();
  });

  it("names each chip's button with the person", async () => {
    serveMembers();
    renderInCompany(<MultipleMembers initial={[CARLA.user_id]} />);

    expect(screen.getByRole("button", { name: "Remover Carla Dias" })).toBeInTheDocument();
  });
});

describe("FileInput, accessibility (6.17, 10)", () => {
  const messages = {
    photoLimit: "Esta observação já tem 10 fotos.",
    videoLimit: "Esta observação já tem 3 vídeos.",
    photoOverflow: "Só cabem 10 fotos por observação. As primeiras foram adicionadas.",
    videoOverflow: "Só cabem 3 vídeos por observação. Os primeiros foram adicionados.",
  };

  function media(existing = { photos: 0, videos: 0 }) {
    return (
      <FileInput
        multiple
        maxPhotos={10}
        maxVideos={3}
        existing={existing}
        onFiles={vi.fn()}
        messages={messages}
      />
    );
  }

  it("has no serious axe violation on a computer", async () => {
    render(media());

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious axe violation on a phone, with a limit reached", async () => {
    setCoarsePointer(true);
    setViewportWidth(360);
    render(media({ photos: 10, videos: 0 }));

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("reaches every button of the phone with the Tab key, in the order of the spec", async () => {
    setCoarsePointer(true);
    setViewportWidth(360);
    render(media());

    await userEvent.tab();
    expect(screen.getByLabelText("Tirar foto")).toHaveFocus();
    await userEvent.tab();
    expect(screen.getByLabelText("Gravar vídeo")).toHaveFocus();
    await userEvent.tab();
    expect(screen.getByLabelText("Escolher da galeria")).toHaveFocus();
  });

  it("gives the group a name for a screen reader", () => {
    setCoarsePointer(true);
    render(media());

    expect(screen.getByRole("group", { name: "Adicionar fotos e vídeos" })).toBeInTheDocument();
  });

  it("has no serious axe violation on the single variant with a chosen file", async () => {
    const file = new File(["<xml/>"], "nf-4821.xml", { type: "text/xml" });
    render(
      <Field>
        <FieldLabel htmlFor="xml">XML da nota (opcional)</FieldLabel>
        <FileInput
          id="xml"
          value={file}
          onChange={vi.fn()}
          accept=".xml"
          maxBytes={1_048_576}
          messages={{ type: "Use o arquivo XML, com final .xml.", tooLarge: "O arquivo passa de 1 MB.", empty: "O arquivo está vazio." }}
        />
      </Field>,
    );

    expect(await seriousAxeViolations()).toEqual([]);
  });
});

describe("SectionNav, accessibility (5.2, 10)", () => {
  it("has no serious axe violation with icons and a highlighted item", async () => {
    renderWithProviders(
      <SectionNav
        label="Tipos de compra"
        links={[
          { href: "/comercial/compras", label: "Grão (produtores)", highlighted: true },
          { href: "/comercial/compras/pedidos", label: "Pedidos de compra" },
        ]}
      />,
    );

    expect(await seriousAxeViolations()).toEqual([]);
    expect(screen.getByRole("navigation", { name: "Tipos de compra" })).toBeInTheDocument();
  });
});
