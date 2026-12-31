import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Activity, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { EMPLOYEE_ID, OCT_16_PAIRS, aClosing, aDay, aPair, aSheet } from "../test/factories";
import { jsonOf, renderPage, serveSheet } from "../test/helpers";
import { EmployeeTimeSheetPage } from "./employee-time-sheet-page";
import { TimeSheetPrintPage } from "./time-sheet-print-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const NOVEMBER = "2026-11-04T13:00:00Z";
const october = aSheet({
  days: [
    aDay("2026-10-09", [aPair("2026-10-09T10:58:00Z", "2026-10-09T14:30:00Z"), aPair("2026-10-09T16:00:00Z", null, { incomplete: true })], {
      incomplete: true,
    }),
    aDay("2026-10-13", [aPair("2026-10-13T09:00:00Z", "2026-10-13T23:00:00Z", { long: true })]),
    aDay("2026-10-16", OCT_16_PAIRS, { disregarded: [{ punch_id: "d1", at: "2026-10-16T15:41:00Z" }] }),
  ],
});

const complete = aSheet({ ...october, days: october.days.filter((day) => !day.incomplete) });
const NIGHT = aPair("2026-10-20T16:00:00Z", "2026-10-21T10:00:00Z", { long: true });
const MISSING = aDay("2026-10-09", [aPair("2026-10-09T10:58:00Z", null, { incomplete: true })], { incomplete: true });
const PICKED = aDay("2026-10-16", [{ ...OCT_16_PAIRS[0], entrada: { ...OCT_16_PAIRS[0].entrada, to_check: true } }]);

async function openClosing(user: ReturnType<typeof userEvent.setup>) {
  await user.click(await screen.findByRole("button", { name: "Fechar o mês de outubro de 2026" }));
  return screen.findByRole("dialog", { name: "Fechar o mês de outubro de 2026" });
}

describe("EmployeeTimeSheetPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(NOVEMBER));
    vi.spyOn(notify, "success");
  });
  afterEach(() => vi.useRealTimers());

  it("shows every day of an ended open month, the days to check, and the totals", async () => {
    serveSheet(october, NOVEMBER);
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10" });

    expect(await screen.findByRole("heading", { level: 1, name: "Ponto de José da Silva" })).toBeInTheDocument();
    expect(screen.getByText("Folha de outubro: aberta")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Imprimir folha de outubro de 2026" })).toHaveAttribute(
      "href",
      `/funcionarios/${EMPLOYEE_ID}/ponto/2026-10/folha`,
    );
    expect(screen.getByText("2 dias para conferir:")).toBeInTheDocument();
    expect(screen.getByText(/13\/10\/2026 \(jornada com mais de 12 horas\)/)).toBeInTheDocument();
    expect(screen.getByText(/09\/10\/2026 \(marcação incompleta\)/)).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Ponto de outubro de 2026" });
    expect(within(table).getAllByRole("row")).toHaveLength(31 + 2);
    expect(within(table).getByText("07:58 → 11:30 · 13:00 → 17:32")).toBeInTheDocument();
    expect(within(table).getByText("3 dias com marcação")).toBeInTheDocument();
  });

  it.each([
    ["registered", "1 dia com marcação"],
    ["day_laborer", "1 dia com marcação (dia trabalhado)"],
  ] as const)("writes a single day in the singular (%s)", async (employee_kind, text) => {
    serveSheet(aSheet({ employee_kind }), NOVEMBER);
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10" });
    const table = await screen.findByRole("table", { name: "Ponto de outubro de 2026" });
    expect(within(table).getByText(text)).toBeInTheDocument();
  });

  it("says every reason a day is to check", async () => {
    const long = aPair("2026-10-13T09:00:00Z", "2026-10-13T23:00:00Z", { long: true });
    serveSheet(aSheet({ days: [aDay("2026-10-13", [{ ...long, entrada: { ...long.entrada, to_check: true } }])] }), NOVEMBER);
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10" });

    expect(
      await screen.findByText(/13\/10\/2026 \(jornada com mais de 12 horas, escolha do funcionário para conferir\)/),
    ).toBeInTheDocument();
  });

  it("closes the month with the signature date once the long days are checked and each long night has a reason", async () => {
    serveSheet(aSheet({ ...complete, days: [...complete.days, aDay("2026-10-20", [NIGHT])] }), NOVEMBER);
    const closes: Record<string, unknown>[] = [];
    server.use(
      http.post("/employees/{id}/time-sheets/{month}/close", async ({ request, params, response }) => {
        closes.push({ month: params.month, ...(await jsonOf(request)) });
        return response(200).json({ data: aClosing({ month: "2026-10" }) });
      }),
    );
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10" });

    const user = userEvent.setup({ delay: null });
    const dialog = await openClosing(user);
    const date = within(dialog).getByLabelText("Data da assinatura");
    await user.clear(date);
    await user.type(date, "03112026");
    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));
    expect(await within(dialog).findByText("Informe o motivo da jornada.")).toBeInTheDocument();
    expect(within(dialog).getByText("Confira essas jornadas e marque para fechar o mês.")).toBeInTheDocument();
    expect(closes).toEqual([]);

    await user.type(within(dialog).getByLabelText("Motivo da jornada de 20/10/2026"), "Colheita até de manhã");
    await user.click(within(dialog).getByRole("checkbox", { name: "Conferi a jornada com mais de 12 horas em: 13/10/2026." }));
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));
    await waitFor(() =>
      expect(closes).toEqual([
        {
          month: "2026-10",
          signed_on: "2026-11-03",
          confirm_long_days: true,
          confirm_roles_to_check: false,
          long_nights: [{ punch_id: NIGHT.entrada.punch_id, reason: "Colheita até de manhã" }],
        },
      ]),
    );
    expect(notify.success).toHaveBeenCalledWith("Mês fechado.");
  });

  it("asks for the confirmation of the picked roles when the server doesn't refuse them", async () => {
    const [first, ...others] = OCT_16_PAIRS;
    const picked = { ...first, entrada: { ...first.entrada, to_check: true } };
    serveSheet(aSheet({ roles_to_check_refuse: false, days: [aDay("2026-10-16", [picked, ...others])] }), NOVEMBER);
    const closes: Record<string, unknown>[] = [];
    server.use(
      http.post("/employees/{id}/time-sheets/{month}/close", async ({ request, response }) => {
        closes.push(await jsonOf(request));
        return response(200).json({ data: aClosing({ month: "2026-10" }) });
      }),
    );
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10" });
    const user = userEvent.setup();
    const dialog = await openClosing(user);
    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));
    expect(await within(dialog).findByText("Confira as escolhas ou marque para fechar assim mesmo.")).toBeInTheDocument();
    expect(closes).toEqual([]);

    await user.click(within(dialog).getByRole("checkbox", { name: /^1 marcação tem Entrada ou Saída escolhida/ }));
    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));
    await waitFor(() => expect(closes).toEqual([expect.objectContaining({ confirm_roles_to_check: true })]));
  });

  it("lists the days to check and offers no confirmation when the server refuses them", async () => {
    const [first, ...others] = OCT_16_PAIRS;
    const picked = { ...first, entrada: { ...first.entrada, to_check: true } };
    serveSheet(aSheet({ days: [aDay("2026-10-16", [picked, ...others])] }), NOVEMBER);
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10" });
    const dialog = await openClosing(userEvent.setup());
    expect(within(dialog).getByText("Falta conferir a Entrada ou Saída escolhida neste dia. Confira e feche o mês de novo:")).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "O mês só fecha depois de conferir as escolhas do funcionário. Toque em “Voltar” e em “Ver o dia”, na lista de dias para conferir.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getAllByRole("listitem").map((item) => item.textContent)).toEqual(["16/10/2026"]);
    expect(within(dialog).queryByRole("checkbox")).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Fechar mês" })).not.toBeInTheDocument();
  });

  it("lists the days with a missing punch instead of closing the month", async () => {
    serveSheet(october, NOVEMBER);
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10" });
    const user = userEvent.setup();
    const dialog = await openClosing(user);
    expect(within(dialog).getByText("Falta marcação neste dia. Corrija o ponto e feche o mês de novo:")).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "O mês só fecha com todas as entradas e saídas marcadas. Toque em “Voltar” e, nas ações do dia (três pontos), em “Ver as marcações”.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getAllByRole("listitem").map((item) => item.textContent)).toEqual(["09/10/2026"]);
    expect(within(dialog).queryByRole("button", { name: "Fechar mês" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("says the missing days in the plural when they are more than one", async () => {
    const before = aDay("2026-10-08", [aPair("2026-10-08T10:58:00Z", null, { incomplete: true })], { incomplete: true });
    serveSheet(aSheet({ days: [before, MISSING] }), NOVEMBER);
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10" });
    const dialog = await openClosing(userEvent.setup());
    expect(within(dialog).getByText("Falta marcação nestes dias. Corrija o ponto e feche o mês de novo:")).toBeInTheDocument();
    expect(within(dialog).getAllByRole("listitem").map((item) => item.textContent)).toEqual(["08/10/2026", "09/10/2026"]);
  });

  it("reads the sheet again when the server finds a missing punch the page did not know", async () => {
    let fresh = false;
    serveSheet(() => (fresh ? october : aSheet({ days: [aDay("2026-10-16", OCT_16_PAIRS)] })), NOVEMBER);
    server.use(
      http.post("/employees/{id}/time-sheets/{month}/close", ({ response }) => {
        fresh = true;
        return response(422).json(errorBody("month_incomplete", "Falta marcação de José da Silva em: 09/10/2026. Corrija antes de fechar o mês."));
      }),
    );
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10" });
    const user = userEvent.setup();
    const dialog = await openClosing(user);
    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));
    expect(await within(dialog).findByText("Falta marcação neste dia. Corrija o ponto e feche o mês de novo:")).toBeInTheDocument();
    expect(within(dialog).getByText("09/10/2026")).toBeInTheDocument();
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("keeps the warning, the date, and the typed reasons when the sheet changed meanwhile", async () => {
    const LATER_NIGHT = aPair("2026-10-22T16:00:00Z", "2026-10-23T10:00:00Z", { long: true });
    let fresh = false;
    serveSheet(
      () =>
        aSheet({
          days: [aDay("2026-10-20", [NIGHT]), ...(fresh ? [aDay("2026-10-22", [LATER_NIGHT])] : [])],
        }),
      NOVEMBER,
    );
    const message = "Informe o motivo da jornada de mais de 12 horas em: 22/10/2026.";
    server.use(
      http.post("/employees/{id}/time-sheets/{month}/close", ({ response }) => {
        fresh = true;
        return response(422).json(errorBody("long_nights_unconfirmed", message));
      }),
    );
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10" });
    const user = userEvent.setup({ delay: null });
    const dialog = await openClosing(user);
    const date = within(dialog).getByLabelText("Data da assinatura");
    await user.clear(date);
    await user.type(date, "03112026");
    await user.type(within(dialog).getByLabelText("Motivo da jornada de 20/10/2026"), "Colheita até de manhã");
    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));

    expect(await within(dialog).findByLabelText("Motivo da jornada de 22/10/2026")).toHaveValue("");
    expect(within(dialog).getByText(message)).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Motivo da jornada de 20/10/2026")).toHaveValue("Colheita até de manhã");
    expect(within(dialog).getByLabelText("Data da assinatura")).toHaveValue("03/11/2026");
  });

  it("does not offer the reopening to who is not an owner", async () => {
    serveSheet(aSheet({ ...october, closing: aClosing({ month: "2026-10" }) }), NOVEMBER);
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, {
      searchParams: "?mes=2026-10",
      membership: restrictedTo("time_punch:read", "time_punch:update"),
    });
    expect(await screen.findByText("Folha de outubro: mês fechado")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Reabrir o mês/ })).not.toBeInTheDocument();
  });

  it("has no serious accessibility violations on an ended open month", async () => {
    serveSheet(october, NOVEMBER);
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10" });
    await screen.findByRole("table", { name: "Ponto de outubro de 2026" });
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("refuses closing twice with the API's message and offers to close the dialog", async () => {
    serveSheet(aSheet({ days: [aDay("2026-10-16", OCT_16_PAIRS)] }), NOVEMBER);
    server.use(
      http.post("/employees/{id}/time-sheets/{month}/close", ({ response }) =>
        response(409).json(errorBody("month_already_closed", "Este mês já foi fechado.")),
      ),
    );
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10" });
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Fechar o mês de outubro de 2026" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Fechar mês" }));
    expect(await within(dialog).findByText("Este mês já foi fechado.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Fechar mês" })).not.toBeInTheDocument();
    expect(within(dialog).getAllByRole("button", { name: "Fechar" }).length).toBeGreaterThan(0);
  });

  it("reopens a closed month with a reason", async () => {
    serveSheet(aSheet({ ...october, closing: aClosing({ month: "2026-10", signed_on: "2026-11-03", created_at: "2026-11-03T13:12:00Z" }) }), NOVEMBER);
    const reasons: Record<string, unknown>[] = [];
    server.use(
      http.post("/employees/{id}/time-sheets/{month}/reopen", async ({ request, response }) => {
        reasons.push(await jsonOf(request));
        return response(200).json({ data: aClosing({ reopened_at: NOVEMBER }) });
      }),
    );
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10" });
    expect(await screen.findByText("Folha de outubro: mês fechado")).toBeInTheDocument();
    expect(screen.getByText("Assinada em 03/11/2026. Fechado por Ana Souza em 03/11/2026 às 10:12.")).toBeInTheDocument();

    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Reabrir o mês de outubro de 2026" }));
    const dialog = await screen.findByRole("dialog", { name: "Reabrir o mês de outubro de 2026?" });
    await user.click(within(dialog).getByRole("button", { name: "Reabrir mês" }));
    expect(await within(dialog).findByText("Informe o motivo da reabertura.")).toBeInTheDocument();
    await user.type(within(dialog).getByLabelText("Motivo"), "O funcionário pediu para corrigir a saída");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir mês" }));
    await waitFor(() => expect(reasons).toEqual([{ reason: "O funcionário pediu para corrigir a saída" }]));
  });

  it.each([
    { who: "who closes the month", membership: undefined, step: "feche o mês com a data da assinatura" },
    {
      who: "who only reads",
      membership: restrictedTo("time_punch:read"),
      step: "entregue a quem ajusta o ponto, para fechar o mês",
    },
  ])("tells $who what to do with the signed sheet", async ({ membership, step }) => {
    serveSheet(october, NOVEMBER);
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { searchParams: "?mes=2026-10", membership });
    expect(
      await screen.findByText(
        `Imprima a folha, peça para José da Silva assinar e ${step}. Depois de fechado, as marcações não mudam.`,
      ),
    ).toBeInTheDocument();
  });

  it("says the current month has not ended and is read-only with only time_punch:read", async () => {
    vi.setSystemTime(new Date("2026-10-16T17:30:00Z"));
    serveSheet(october, "2026-10-16T17:30:00Z");
    renderPage(<EmployeeTimeSheetPage id={EMPLOYEE_ID} />, { membership: restrictedTo("time_punch:read") });
    expect(await screen.findByText("Folha de outubro: o mês ainda não terminou")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a folha de outubro de 2026" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Fechar o mês/ })).not.toBeInTheDocument();
  });
});

function KeptPrintPage() {
  const [shown, setShown] = useState(true);
  return (
    <>
      <button type="button" onClick={() => setShown((visible) => !visible)}>
        Trocar de página
      </button>
      <Activity mode={shown ? "visible" : "hidden"}>
        <TimeSheetPrintPage id={EMPLOYEE_ID} month="2026-10" />
      </Activity>
    </>
  );
}

describe("TimeSheetPrintPage", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(NOVEMBER));
  });
  afterEach(() => vi.useRealTimers());

  it("draws the sheet to sign: header, every day, notes in words, legend, declaration, and signatures", async () => {
    serveSheet(october, NOVEMBER);
    renderPage(<TimeSheetPrintPage id={EMPLOYEE_ID} month="2026-10" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Folha de ponto de outubro de 2026" })).toBeInTheDocument();
    const table = await screen.findByRole("table", { name: "Marcações de José da Silva em outubro de 2026" });
    expect(screen.getByText("CNPJ 11.222.333/0001-81")).toBeInTheDocument();
    expect(screen.getByText("529.982.247-25")).toBeInTheDocument();
    expect(within(table).getByText("José da Silva · 10/2026")).toBeInTheDocument();
    expect(within(table).getByText("07:58 → 11:30 · 13:00 → sem saída")).toBeInTheDocument();
    expect(within(table).getByText("Incompleta")).toBeInTheDocument();
    expect(within(table).getByText("Jornada com mais de 12 horas")).toBeInTheDocument();
    expect(within(table).getByText("Desconsiderada: 12:41")).toBeInTheDocument();
    expect(within(table).getByText("Total do mês: 25h36 em 3 dias com marcação")).toBeInTheDocument();
    expect(screen.getByText("Jornada com mais de 12 horas: conta inteira nas horas.")).toBeInTheDocument();
    expect(screen.getByText("Marcação desconsiderada: não conta nas horas.")).toBeInTheDocument();
    expect(screen.getByText("Declaro que as marcações acima correspondem à minha jornada de trabalho neste mês.")).toBeInTheDocument();
    expect(screen.getByText("Empregador")).toBeInTheDocument();
    expect(screen.queryByText(/REP/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Imprimir" })).toBeEnabled();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it.each([
    ["registered", "Total do mês: 8h04 em 1 dia com marcação"],
    ["day_laborer", "Total do mês: 8h04 em 1 dia com marcação (dia trabalhado)"],
  ] as const)("writes a single day in the singular on the sheet to sign (%s)", async (employee_kind, total) => {
    serveSheet(aSheet({ employee_kind }), NOVEMBER);
    renderPage(<TimeSheetPrintPage id={EMPLOYEE_ID} month="2026-10" />);
    expect(await screen.findByText(total)).toBeInTheDocument();
  });

  it("hides the rest of the paper only while it is the page on the screen", async () => {
    serveSheet(october, NOVEMBER);
    renderPage(<KeptPrintPage />);
    await screen.findByRole("article");
    const rules = [...document.querySelectorAll("style")].find((style) => style.textContent?.includes("@page"));
    expect(rules?.media).toBe("");
    await userEvent.click(screen.getByRole("button", { name: "Trocar de página" }));
    expect(rules?.isConnected).toBe(true);
    expect(rules?.media).toBe("not all");
    await userEvent.click(screen.getByRole("button", { name: "Trocar de página" }));
    expect(rules?.media).toBe("");
  });

  it.each([
    { who: "who checks the picks", membership: undefined, next: "Toque em “Voltar ao ponto” e confira antes de imprimir." },
    {
      who: "who only reads the sheets",
      membership: restrictedTo("time_punch:read"),
      next: "Peça a quem ajusta o ponto para conferir antes de imprimir.",
    },
  ])("tells $who, on the page and on the paper before the signatures, of a picked role to check, and still prints", async ({ membership, next }) => {
    const [first, ...others] = OCT_16_PAIRS;
    const picked = { ...first, entrada: { ...first.entrada, to_check: true } };
    serveSheet(aSheet({ days: [aDay("2026-10-16", [picked, ...others])] }), NOVEMBER);
    renderPage(<TimeSheetPrintPage id={EMPLOYEE_ID} month="2026-10" />, { membership });

    const paper = await screen.findByRole("article");
    const warning = "Falta conferir a Entrada ou Saída escolhida pelo funcionário em: 16/10/2026. As horas ainda podem mudar.";
    const signature = within(paper).getByText("Empregador");
    expect(within(paper).getByText(warning).compareDocumentPosition(signature)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    expect(screen.getByText(`${warning} ${next}`)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Imprimir" })).toBeEnabled();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it.each([
    { who: "who closes the month", membership: undefined, next: "feche o mês." },
    {
      who: "who only reads",
      membership: restrictedTo("time_punch:read"),
      next: "peça a quem ajusta o ponto para fechar o mês.",
    },
  ])("tells $who what comes after the signature", async ({ membership, next }) => {
    serveSheet(aSheet(), NOVEMBER);
    renderPage(<TimeSheetPrintPage id={EMPLOYEE_ID} month="2026-10" />, { membership });
    expect(
      await screen.findByText(`Confira a folha antes de imprimir. Depois que José da Silva assinar, ${next}`),
    ).toBeInTheDocument();
  });

  it("tells on the page which day misses a punch, instead of asking for the signature", async () => {
    serveSheet(aSheet({ days: [MISSING] }), NOVEMBER);
    renderPage(<TimeSheetPrintPage id={EMPLOYEE_ID} month="2026-10" />);

    expect(
      await screen.findByText(
        "Falta marcação em: 09/10/2026. As horas ainda podem mudar. Toque em “Voltar ao ponto” e confira antes de imprimir.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/feche o mês/)).not.toBeInTheDocument();
  });

  it.each([
    {
      sheet: "a missing punch and a picked role",
      now: NOVEMBER,
      days: [MISSING, PICKED],
      line: "Falta marcação em: 09/10/2026. Falta conferir a Entrada ou Saída escolhida pelo funcionário em: 16/10/2026. As horas ainda podem mudar.",
    },
    {
      sheet: "the last day's night shift, printed on the morning of the 1st",
      now: "2026-11-01T08:00:00Z",
      days: [aDay("2026-10-31", [aPair("2026-11-01T01:00:00Z", null, { in_progress: true })])],
      line: "Falta marcação em: 31/10/2026. As horas ainda podem mudar.",
    },
    {
      sheet: "a missing punch in a month not ended, but not the shift in progress",
      now: "2026-10-16T17:30:00Z",
      days: [MISSING, aDay("2026-10-16", [aPair("2026-10-16T16:00:00Z", null, { in_progress: true })])],
      line: "Falta marcação em: 09/10/2026. As horas ainda podem mudar.",
    },
  ])("tells on the paper, before the signatures, of $sheet", async ({ now, days, line }) => {
    vi.setSystemTime(new Date(now));
    serveSheet(aSheet({ days }), now);
    renderPage(<TimeSheetPrintPage id={EMPLOYEE_ID} month="2026-10" />);

    const paper = await screen.findByRole("article");
    const signature = within(paper).getByText("Empregador");
    expect(within(paper).getByText(line).compareDocumentPosition(signature)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  });

  it.each([
    { sheet: "an open month with nothing to check", days: [aDay("2026-10-16", OCT_16_PAIRS)], closing: null },
    { sheet: "a closed month, whose hours no longer change", days: [MISSING, PICKED], closing: aClosing({ month: "2026-10" }) },
  ])("has no such warning in $sheet", async ({ days, closing }) => {
    serveSheet(aSheet({ days, closing }), NOVEMBER);
    renderPage(<TimeSheetPrintPage id={EMPLOYEE_ID} month="2026-10" />);

    expect(await screen.findByRole("article")).toBeInTheDocument();
    expect(screen.queryByText(/Falta (marcação|conferir)|As horas ainda podem mudar/)).not.toBeInTheDocument();
  });

  it("marks a sheet of a month not ended as partial", async () => {
    vi.setSystemTime(new Date("2026-10-16T17:30:00Z"));
    serveSheet(october, "2026-10-16T17:30:00Z");
    renderPage(<TimeSheetPrintPage id={EMPLOYEE_ID} month="2026-10" />);
    expect(await screen.findByText("Folha parcial até 16/10/2026 às 14:30. O mês ainda não terminou.")).toBeInTheDocument();
    expect(screen.getByText("Este mês ainda não terminou. A folha sai marcada como parcial e não deve ser assinada.")).toBeInTheDocument();
  });
});
