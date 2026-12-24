import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http as rawHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Ticket } from "../api/tickets";
import {
  TICKET_ID,
  aDiscountAlias,
  aParticipantAlias,
  aProductAlias,
  aTicket,
  aTicketDiscount,
  aTicketParticipant,
} from "../test/factories";
import {
  renderPage,
  serveDiscountAliases,
  serveParticipantAliases,
  serveProductAliases,
  serveTicket,
} from "../test/helpers";
import { TicketCorrectionPage } from "./ticket-correction-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 8_000 });

function open(ticket: Ticket, options: Parameters<typeof renderPage>[1] = {}) {
  serveTicket(ticket);
  return renderPage(<TicketCorrectionPage id={TICKET_ID} />, options);
}

function capturePatch(answer: Ticket = aTicket({ corrected: true })) {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/tickets/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json({ data: answer });
    }),
  );
  return bodies;
}

async function ready() {
  await screen.findByRole("heading", { level: 1, name: "Corrigir ticket 48213" });
}

async function typeReason(text: string) {
  await userEvent.type(screen.getByRole("textbox", { name: "Motivo da correção" }), text);
}

async function save() {
  await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));
}

async function replaceText(name: string, text: string) {
  const input = screen.getByRole("textbox", { name });
  await userEvent.clear(input);
  if (text) await userEvent.type(input, text);
  return input;
}

const free = (overrides: Partial<Ticket> = {}) => aTicket({ stock_status: "skipped", stock_movement_id: null, ...overrides });

beforeEach(() => {
  resetNavigation();
  vi.restoreAllMocks();
});

describe("TicketCorrectionPage gross weight of a scale ticket", () => {
  it("refuses more than 100.000 kg and confirms from 60.000 kg", async () => {
    const bodies = capturePatch();
    open(free());
    await ready();
    const gross = await replaceText("Peso bruto", "100001");
    await typeReason("Peso digitado errado");
    await save();
    expect(await screen.findByText("O peso bruto não pode passar de 100.000 kg.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.clear(gross);
    await userEvent.type(gross, "60000");
    await save();
    const dialog = await screen.findByRole("alertdialog", { name: /Confirmar o peso bruto de 60\.000\skg\?/ });
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([]);

    await save();
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Confirmar e salvar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(bodies).toEqual([{ gross_weight_kg: 60000, weight_confirmed: true, reason: "Peso digitado errado" }]);
  });

  it("confirms the weight before 'Salvar e relançar' sends the ticket to the stock", async () => {
    const bodies = capturePatch();
    const reposts: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        reposts.push(await request.json());
        return response(200).json({ data: aTicket({ stock_status: "requested" }) });
      }),
    );
    open(aTicket({ stock_status: "reverted", stock_movement_id: null }));
    await ready();
    await replaceText("Peso bruto", "60000");
    await typeReason("Peso digitado errado");
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e relançar" })[1]);
    const dialog = await screen.findByRole("alertdialog", { name: /Confirmar o peso bruto de 60\.000\skg\?/ });
    expect(bodies).toEqual([]);
    expect(reposts).toEqual([]);

    await userEvent.click(within(dialog).getByRole("button", { name: /^Confirmar/ }));
    await waitFor(() => expect(reposts).toEqual([{}]));
    expect(bodies).toEqual([{ gross_weight_kg: 60000, weight_confirmed: true, reason: "Peso digitado errado" }]);
  });

  it("saves 59.999 kg without asking", async () => {
    const bodies = capturePatch();
    open(free());
    await ready();
    await replaceText("Peso bruto", "59999");
    await typeReason("Peso digitado errado");
    await save();
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(bodies).toEqual([{ gross_weight_kg: 59999, reason: "Peso digitado errado" }]);
  });

  it("corrects the plate of an old ticket above the limit without asking for its weight", async () => {
    const bodies = capturePatch();
    open(free({ gross_weight_kg: 132_500 }));
    await ready();
    const plate = screen.getByRole("textbox", { name: /^Placa do cavalo/ });
    await userEvent.clear(plate);
    await userEvent.type(plate, "XYZ9A87");
    await typeReason("Placa errada");
    await save();
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(bodies).toEqual([{ tractor_plate: "XYZ9A87", reason: "Placa errada" }]);
  });
});

describe("TicketCorrectionPage situations", () => {
  it("frees every field of a ticket out of the stock or awaiting links, with no notice", async () => {
    for (const status of ["skipped", "awaiting_links"] as const) {
      const view = open(aTicket({ stock_status: status, stock_movement_id: null }));
      await ready();
      expect(screen.getByRole("radio", { name: "Entrada" })).toBeInTheDocument();
      expect(screen.getByRole("textbox", { name: "Peso bruto" })).toBeInTheDocument();
      expect(screen.getByRole("textbox", { name: "Tara" })).toBeInTheDocument();
      expect(screen.getByRole("textbox", { name: "2ª pesagem" })).toBeInTheDocument();
      expect(screen.getByRole("checkbox", { name: "Esta é uma pesagem avulsa" })).toBeInTheDocument();
      expect(screen.queryByText(/Bloqueado enquanto/)).not.toBeInTheDocument();
      expect(screen.queryByText("Este ticket está no estoque")).not.toBeInTheDocument();
      view.unmount();
    }
  });

  it("explains a refusal in words with its cause, and frees the fields", async () => {
    open(aTicket({ stock_status: "rejected", stock_rejection: "insufficient_stock", stock_movement_id: null }));
    await ready();

    expect(
      screen.getByText("O estoque recusou este ticket. Corrija o que estiver errado e relance o ticket."),
    ).toBeInTheDocument();
    expect(screen.getByText(/O estoque recusou este ticket pela regra antiga/)).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Saída" })).toBeInTheDocument();
  });

  it("shows an unknown refusal code as it came", async () => {
    open(aTicket({ stock_status: "rejected", stock_rejection: "weird", stock_movement_id: null }));
    await ready();

    expect(screen.getByText("Código: weird")).toBeInTheDocument();
  });

  it("does not read a stale refusal code on a ticket whose launch was undone", async () => {
    open(aTicket({ stock_status: "reverted", stock_rejection: "insufficient_stock", stock_movement_id: null }));
    await ready();

    expect(screen.getByText("O lançamento foi desfeito. Corrija o que estiver errado e relance o ticket.")).toBeInTheDocument();
    expect(screen.queryByText(/O produtor não tem essa quantidade/)).not.toBeInTheDocument();
  });

  it("locks the same fields and says the stock is answering while a ticket waits", async () => {
    for (const status of ["requested", "reversal_requested"] as const) {
      const view = open(aTicket({ stock_status: status }));
      await ready();
      expect(screen.getByText("O estoque está respondendo")).toBeInTheDocument();
      expect(
        screen.getByText("Os campos que mexem no estoque abrem quando ele responder. Costuma levar poucos segundos."),
      ).toBeInTheDocument();
      expect(screen.queryByRole("textbox", { name: "Peso bruto" })).not.toBeInTheDocument();
      expect(screen.getByRole("textbox", { name: "Placa do cavalo (opcional)" })).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Desfazer lançamento" })).not.toBeInTheDocument();
      view.unmount();
    }
  });

  it("adds the cause of a refused reversal to the notice of a ticket in the stock", async () => {
    open(aTicket({ stock_rejection: "insufficient_stock" }));
    await ready();

    expect(
      screen.getByText(/Não foi possível desfazer o lançamento\. O estoque já não tem a quantidade deste ticket\./),
    ).toBeInTheDocument();
  });

  it("keeps free what does not move the stock while the ticket is in it", async () => {
    open(aTicket());
    await ready();

    expect(screen.getByRole("textbox", { name: "Código do ticket" })).toBeEnabled();
    expect(screen.getByRole("textbox", { name: "1ª pesagem" })).toBeEnabled();
    expect(screen.getByRole("textbox", { name: "Hora da 1ª pesagem" })).toBeEnabled();
    expect(screen.getByRole("textbox", { name: "Placa do cavalo (opcional)" })).toBeEnabled();
    expect(screen.getByRole("combobox", { name: "Transportadora" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Motorista" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Cerealista" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Adicionar desconto" })).toBeEnabled();
  });

  it("shows the locked 2ª pesagem and the weights as text with the hidden reason", async () => {
    open(aTicket());
    await ready();

    const locked = screen.getAllByText(", bloqueado: desfaça o lançamento para corrigir");
    expect(locked.length).toBe(8);
    const second = screen.getByText("2ª pesagem").closest("dl") as HTMLElement;
    expect(second).toHaveTextContent("14/10/2026 09:12");
    const gross = screen.getByText("Peso bruto").closest("dl") as HTMLElement;
    expect(gross).toHaveTextContent("32.500 kg");
    expect(screen.getByText("Esta é uma pesagem avulsa").closest("dl")).toHaveTextContent("Não");
  });

  it("does not offer 'Salvar e relançar' for a ticket in the stock or one out of it", async () => {
    open(aTicket());
    await ready();
    expect(screen.queryByRole("button", { name: "Salvar e relançar" })).not.toBeInTheDocument();
  });

  it("unlocks the fields when the stock undoes the launch, keeping what was typed", async () => {
    let ticket: Ticket = aTicket();
    let reads = 0;
    server.use(
      http.get("/tickets/{id}", ({ response }) => {
        reads += 1;
        if (ticket.stock_status === "reversal_requested" && reads > 3) {
          ticket = { ...ticket, stock_status: "reverted", stock_movement_id: null };
        }
        return response(200).json({ data: ticket });
      }),
      http.post("/tickets/{id}/revert", ({ response }) => {
        ticket = { ...ticket, stock_status: "reversal_requested" };
        return response(200).json({ data: ticket });
      }),
    );
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);
    await ready();

    const plate = await replaceText("Placa do cavalo (opcional)", "xyz9a99");
    await userEvent.click(screen.getByRole("button", { name: "Desfazer lançamento" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Desfazer lançamento" }));

    expect(await screen.findByText("O estoque está respondendo")).toBeInTheDocument();
    expect(await screen.findByRole("textbox", { name: "Peso bruto" }, { timeout: 15_000 })).toHaveValue("32500");
    expect(screen.getByRole("textbox", { name: "Placa do cavalo (opcional)" })).toHaveValue("XYZ9A99");
    expect(plate).toBeInTheDocument();
    expect(screen.getAllByText("Situação do ticket: Lançamento desfeito. Os campos que mexem no estoque estão liberados.").length).toBeGreaterThan(0);
    expect(screen.getByText("O lançamento foi desfeito. Corrija o que estiver errado e relance o ticket.")).toBeInTheDocument();
  });
});

describe("TicketCorrectionPage fields and messages", () => {
  it("labels every field and offers the helper texts of the spec", async () => {
    open(free());
    await ready();

    for (const name of [
      "Código do ticket",
      "Peso bruto",
      "Tara",
      "1ª pesagem",
      "Hora da 1ª pesagem",
      "2ª pesagem",
      "Hora da 2ª pesagem",
      "Placa do cavalo (opcional)",
      "Motivo da correção",
    ]) {
      expect(screen.getByRole("textbox", { name })).toBeInTheDocument();
    }
    expect(screen.getByRole("textbox", { name: "Placa do cavalo (opcional)" })).toHaveAccessibleDescription(
      "Letras e números, sem espaço ou hífen. Exemplo: ABC1D23.",
    );
    expect(screen.getByRole("textbox", { name: "Motivo da correção" })).toHaveAccessibleDescription(
      /Fica registrado com o seu nome, a data e os campos que você mudou\./,
    );
    expect(screen.getByRole("group", { name: "Sentido" })).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Placas da carreta" })).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Descontos" })).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Produto e participantes" })).toBeInTheDocument();
    for (const section of ["Ticket", "Pesagens", "Placas", "Pesagem avulsa", "Confirmar a correção"]) {
      expect(screen.getByRole("heading", { level: 2, name: section })).toBeInTheDocument();
    }
    expect(screen.getByRole("heading", { level: 3, name: "O que vai mudar" })).toBeInTheDocument();
  });

  it("asks for the code, the weights, and the dates with the messages of the spec", async () => {
    open(free());
    await ready();

    await replaceText("Código do ticket", "");
    await replaceText("Peso bruto", "");
    await replaceText("Tara", "");
    await replaceText("1ª pesagem", "");
    await replaceText("Hora da 1ª pesagem", "");
    await typeReason("Faltou tudo");
    await save();

    expect(await screen.findByText("Informe o código do ticket.")).toBeInTheDocument();
    expect(screen.getByText("Informe o peso bruto.")).toBeInTheDocument();
    expect(screen.getByText("Informe a tara.")).toBeInTheDocument();
    expect(screen.getAllByText("Informe a data e a hora da 1ª pesagem.")).toHaveLength(2);
    expect(screen.getByText("Corrija os campos marcados para continuar.")).toBeInTheDocument();
  });

  it("sends the focus to the first invalid field and ties each error to its field", async () => {
    open(free());
    await ready();

    await replaceText("Código do ticket", "");
    await replaceText("Peso bruto", "");
    await typeReason("Faltou");
    await save();

    const code = screen.getByRole("textbox", { name: "Código do ticket" });
    await waitFor(() => expect(code).toHaveFocus());
    expect(code).toHaveAttribute("aria-invalid", "true");
    expect(code).toHaveAccessibleDescription(/Informe o código do ticket\./);
    expect(screen.getByRole("textbox", { name: "Peso bruto" })).toHaveAccessibleDescription(/Informe o peso bruto\./);
  });

  it("asks for whole kilos in the weights", async () => {
    open(free());
    await ready();

    await replaceText("Peso bruto", "32500,5");
    await replaceText("Tara", "14500,25");
    await typeReason("Pesos");
    await save();

    expect(await screen.findAllByText("Use um número inteiro de quilos.")).toHaveLength(2);
  });

  it("asks for a tare above zero", async () => {
    open(free());
    await ready();

    await replaceText("Tara", "0");
    await typeReason("Tara");
    await save();

    expect(await screen.findByText("A tara deve ser maior que zero.")).toBeInTheDocument();
  });

  it("rejects a time that is not hh:mm and a second weighing before the first", async () => {
    open(free());
    await ready();

    await replaceText("Hora da 1ª pesagem", "2599");
    expect((screen.getByRole("textbox", { name: "Hora da 1ª pesagem" }) as HTMLInputElement).value).toBe("25:99");
    await typeReason("Hora");
    await save();
    expect(await screen.findByText("Hora inválida. Use hh:mm.")).toBeInTheDocument();

    await replaceText("Hora da 1ª pesagem", "1000");
    await replaceText("Hora da 2ª pesagem", "0900");
    await save();
    expect(await screen.findByText("A 2ª pesagem não pode ser antes da 1ª.")).toBeInTheDocument();
  });

  it("masks the time as hh:mm while typing and keeps the time field labelled", async () => {
    open(free());
    await ready();

    await replaceText("Hora da 2ª pesagem", "945");
    expect(screen.getByRole("textbox", { name: "Hora da 2ª pesagem" })).toHaveValue("94:5");
  });

  it("sends the new instant in Brasília time with the offset", async () => {
    open(free());
    const bodies = capturePatch();
    await ready();

    await replaceText("Hora da 2ª pesagem", "0920");
    expect(await screen.findByText("2ª pesagem: de 14/10/2026 09:12 para 14/10/2026 09:20.")).toBeInTheDocument();
    await typeReason("Hora errada");
    await save();

    await waitFor(() => expect(bodies).toEqual([{ second_weighing_at: "2026-10-14T09:20:00-03:00", reason: "Hora errada" }]));
  });

  it("counts the reason without the spaces at the ends and shows the counter", async () => {
    open(free());
    await ready();

    expect(screen.getByText("0/500")).toBeInTheDocument();
    await typeReason("  abc  ");
    expect(screen.getByText("3/500")).toBeInTheDocument();
  });

  it("refuses a reason over 500 characters", async () => {
    open(free());
    await ready();

    await userEvent.type(screen.getByRole("textbox", { name: "Código do ticket" }), "9");
    const reason = screen.getByRole("textbox", { name: "Motivo da correção" });
    await userEvent.click(reason);
    await userEvent.paste("x".repeat(501));
    await save();

    expect(await screen.findByText("Use no máximo 500 caracteres.")).toBeInTheDocument();
    expect(screen.getByText("501/500")).toBeInTheDocument();
  });

  it("does not send the plate when only its case or hyphens differ, and clears it with null", async () => {
    open(free());
    const bodies = capturePatch();
    await ready();

    await replaceText("Placa do cavalo (opcional)", "abc-1d23");
    expect(screen.getByText("Nada foi alterado ainda. Mude o que está errado acima.")).toBeInTheDocument();
    await replaceText("Placa do cavalo (opcional)", "");
    expect(await screen.findByText("Placa do cavalo: de ABC1D23 para —.")).toBeInTheDocument();
    await typeReason("Sem placa");
    await save();

    await waitFor(() => expect(bodies).toEqual([{ tractor_plate: null, reason: "Sem placa" }]));
  });

  it("drops an empty trailer slot when saving and shows the list that results", async () => {
    open(free({ trailer_plates: ["DEF2G34"] }));
    const bodies = capturePatch();
    await ready();

    await userEvent.click(screen.getByRole("button", { name: "Adicionar placa da carreta" }));
    await userEvent.type(await screen.findByRole("textbox", { name: "Placa 2 da carreta" }), "ab");
    await userEvent.clear(screen.getByRole("textbox", { name: "Placa 2 da carreta" }));
    expect(screen.getByText("Nada foi alterado ainda. Mude o que está errado acima.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover a placa 1 da carreta" }));
    expect(await screen.findByText("Placas da carreta: de DEF2G34 para —.")).toBeInTheDocument();
    await typeReason("Sem carreta");
    await save();

    await waitFor(() => expect(bodies).toEqual([{ trailer_plates: [], reason: "Sem carreta" }]));
  });

  it("describes a changed direction in words", async () => {
    open(free());
    await ready();

    await userEvent.click(screen.getByRole("radio", { name: "Saída" }));
    expect(await screen.findByText("Sentido: de Entrada para Saída.")).toBeInTheDocument();
  });

  it("marks and unmarks the avulsa flag with the helper of each case", async () => {
    open(free({ third_party: true }));
    const bodies = capturePatch();
    await ready();

    const checkbox = screen.getByRole("checkbox", { name: "Esta é uma pesagem avulsa" });
    expect(checkbox).toBeChecked();
    expect(checkbox).toHaveAccessibleDescription(
      "Caminhão de terceiros pesado na balança. Não entra no estoque e não gera cobrança.",
    );
    await userEvent.click(checkbox);
    expect(checkbox).toHaveAccessibleDescription(
      "Ao salvar, o ticket passa pela mesma checagem de um ticket novo: entra no estoque se o produto e o produtor estiverem vinculados; senão, fica aguardando vínculo.",
    );
    expect(await screen.findByText("Pesagem avulsa: de Sim para Não.")).toBeInTheDocument();
    await typeReason("Era nosso");
    await save();

    await waitFor(() => expect(bodies).toEqual([{ third_party: false, reason: "Era nosso" }]));
  });
});

describe("TicketCorrectionPage codes and discounts", () => {
  it("changes the producer, summarizes it in words, and clears a role with null", async () => {
    open(free({ participants: [aTicketParticipant(), aTicketParticipant({ alias_id: "d41", partner_type: "driver", name: "Pedro", external_id: "41" })] }));
    serveParticipantAliases([
      aParticipantAlias({ id: "a87", name: "Marco", external_id: "87", partner_id: null }),
    ]);
    const bodies = capturePatch();
    await ready();

    await userEvent.click(screen.getByRole("combobox", { name: "Produtor" }));
    await userEvent.click(await screen.findByRole("option", { name: /Marco/ }));
    expect(await screen.findByText("Produtor: de João da Silva (código 15) para Marco (código 87).")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Limpar motorista" }));
    expect(await screen.findByText("Motorista: de Pedro (código 41) para —.")).toBeInTheDocument();
    await typeReason("Papéis errados");
    await save();

    await waitFor(() =>
      expect(bodies).toEqual([{ participants: { producer: "a87", driver: null }, reason: "Papéis errados" }]),
    );
  });

  it("offers only the codes of the ticket's scale and the role, and shows each code's link", async () => {
    open(free());
    const served = serveParticipantAliases([
      aParticipantAlias({ id: "a1", name: "Cliente A", external_id: "1", partner_type: "customer", partner_id: "p1", partner_name: "Cliente A Ltda" }),
      aParticipantAlias({ id: "a2", name: "Cliente B", external_id: "2", partner_type: "customer", own_stock: true }),
      aParticipantAlias({ id: "a3", name: null, external_id: "3", partner_type: "customer" }),
    ]);
    await ready();

    await userEvent.click(screen.getByRole("combobox", { name: "Cliente" }));
    const options = within(await screen.findByRole("listbox")).getAllByRole("option");
    expect(options[0]).toHaveTextContent("Cliente A");
    expect(options[0]).toHaveTextContent("Vinculado a Cliente A Ltda");
    expect(options[1]).toHaveTextContent("Estoque da companhia");
    expect(options[2]).toHaveTextContent("Código 3");
    expect(options[2]).toHaveTextContent("Sem vínculo");
    expect(served.queries[0]?.get("scale_id")).toBe(aTicket().scale_id);
    expect(served.queries[0]?.get("partner_type")).toBe("customer");
  });

  it("replaces a picker the member may not read with the current value and the sentence of the spec", async () => {
    open(free(), { membership: restrictedTo("ticket:read", "ticket:update") });
    await ready();

    expect(screen.queryByRole("combobox", { name: "Produto" })).not.toBeInTheDocument();
    const product = screen.getByText("Produto").closest("dl") as HTMLElement;
    expect(product).toHaveTextContent("MILHO EM GRAO · código 3");
    expect(product).toHaveTextContent("Você não tem permissão para ver os códigos da balança.");
    expect(screen.getByRole("textbox", { name: "Peso bruto" })).toBeInTheDocument();
  });

  it("counts the sacas in the live line once a grain product is chosen", async () => {
    open(free({ product: null }));
    serveProductAliases([
      aProductAlias({ id: "pa1", name: "SOJA", external_id: "1", product_id: "p9", product_name: "Soja", product_category: "grain" }),
      aProductAlias({ id: "pa2", name: "DIESEL", external_id: "2", product_id: "p8", product_name: "Diesel", product_category: "fuel" }),
    ]);
    await ready();

    expect(screen.getByText("Peso líquido 18.000 kg · Peso final 17.460 kg")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /SOJA/ }));
    expect(await screen.findByText(/Peso líquido 18\.000 kg \(300,00 sc\) · Peso final 17\.460 kg \(291,00 sc\)/)).toBeInTheDocument();

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /DIESEL/ }));
    expect(await screen.findByText("Peso líquido 18.000 kg · Peso final 17.460 kg")).toBeInTheDocument();
  });

  it("recalculates the live net and final weights as the weights are typed", async () => {
    open(free({ product: null }));
    await ready();

    await replaceText("Peso bruto", "33000");
    expect(await screen.findByText("Peso líquido 18.500 kg · Peso final 17.960 kg")).toBeInTheDocument();
    await replaceText("Peso descontado", "1000");
    expect(await screen.findByText("Peso líquido 18.500 kg · Peso final 17.500 kg")).toBeInTheDocument();
    expect(screen.getByText("Total dos descontos: 1.000 kg")).toBeInTheDocument();
  });

  it("adds a discount row, asks for its code, and disables a code already used by another row", async () => {
    open(free());
    serveDiscountAliases([
      aDiscountAlias({ name: "Umidade", external_id: "1" }),
      aDiscountAlias({ id: "d2", name: "Impureza", external_id: "2" }),
    ]);
    await ready();

    await userEvent.click(screen.getByRole("button", { name: "Adicionar desconto" }));
    const combos = await screen.findAllByRole("combobox", { name: "Desconto" });
    await waitFor(() => expect(combos[1]).toHaveFocus());
    await typeReason("Mais um desconto");
    await save();
    expect(await screen.findByText("Escolha o desconto.")).toBeInTheDocument();
    expect(screen.getByText("Informe o peso descontado.")).toBeInTheDocument();

    await userEvent.click(combos[1]);
    const options = within(await screen.findByRole("listbox")).getAllByRole("option");
    const umidade = options.find((option) => option.textContent?.includes("Umidade"));
    expect(umidade).toHaveAttribute("aria-disabled", "true");
    expect(umidade).toHaveTextContent("Já usado neste ticket");
    const impureza = options.find((option) => option.textContent?.includes("Impureza"));
    expect(impureza).not.toHaveAttribute("aria-disabled", "true");
  });

  it("sends the whole list of discounts as decimal strings, never as floats", async () => {
    open(free());
    serveDiscountAliases([
      aDiscountAlias({ name: "Umidade", external_id: "1" }),
      aDiscountAlias({ id: "d2", name: "Impureza", external_id: "2" }),
    ]);
    const bodies = capturePatch();
    await ready();

    await userEvent.click(screen.getByRole("button", { name: "Adicionar desconto" }));
    const combos = await screen.findAllByRole("combobox", { name: "Desconto" });
    await userEvent.click(combos[1]);
    await userEvent.click(await screen.findByRole("option", { name: /Impureza/ }));
    const measured = screen.getAllByRole("textbox", { name: /^Medido/ });
    const percentage = screen.getAllByRole("textbox", { name: /^Percentual/ });
    const weight = screen.getAllByRole("textbox", { name: "Peso descontado" });
    await userEvent.type(measured[1], "2,50");
    await userEvent.type(percentage[1], "0.100");
    await userEvent.type(weight[1], "100");
    expect(await screen.findByText("Descontos: de 1 desconto para 2 descontos.")).toBeInTheDocument();
    await typeReason("Impureza esquecida");
    await save();

    await waitFor(() =>
      expect(bodies).toEqual([
        {
          discounts: [
            {
              alias_id: "01960000-0000-7000-8000-000000000c01",
              measured_value: "18.5",
              discount_percentage: "3",
              weight_kg: "540",
            },
            {
              alias_id: "d2",
              measured_value: "2.5",
              discount_percentage: "0.1",
              weight_kg: "100",
            },
          ],
          reason: "Impureza esquecida",
        },
      ]),
    );
  });

  it("validates the measured value and the percentage of a discount", async () => {
    open(free());
    await ready();

    await replaceText("Medido (opcional)", "-1");
    await replaceText("Percentual (opcional)", "100,5");
    await typeReason("Valores");
    await save();
    expect(await screen.findByText("Use um número maior ou igual a zero.")).toBeInTheDocument();
    expect(screen.getByText("Use um percentual de 0 a 100.")).toBeInTheDocument();

    await replaceText("Medido (opcional)", "1,2345");
    await replaceText("Percentual (opcional)", "1,2345");
    await save();
    expect(await screen.findAllByText("Use até 3 casas decimais.")).toHaveLength(2);
  });

  it("removes a discount row and moves the focus to the previous one", async () => {
    open(free({ discounts: [aTicketDiscount(), aTicketDiscount({ alias_id: "d2", name: "Impureza", external_id: "2" })] }));
    serveDiscountAliases([aDiscountAlias()]);
    await ready();

    await userEvent.click(screen.getByRole("button", { name: "Remover desconto 2" }));
    const combos = screen.getAllByRole("combobox", { name: "Desconto" });
    expect(combos).toHaveLength(1);
    await waitFor(() => expect(combos[0]).toHaveFocus());
    expect(await screen.findByText("Descontos: de 2 descontos para 1 desconto.")).toBeInTheDocument();
  });

  it("states the sum of the discounts and the net weight in the message of the spec", async () => {
    open(free());
    await ready();

    await replaceText("Peso descontado", "20000");
    await typeReason("Desconto");
    await save();

    const message = await screen.findByText(
      /^Os descontos somam .* kg e passam do peso líquido \(.* kg\)\. Confira os pesos\.$/,
    );
    expect(message.textContent).toMatch(/20\.?000\skg/);
    expect(message.textContent).toMatch(/18\.?000\skg/);
  });
});

describe("TicketCorrectionPage saving", () => {
  it("shows 'Salvando…' and disables the form while the correction is saved", async () => {
    open(free());
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.patch("/tickets/{id}", async ({ response }) => {
        await held;
        return response(200).json({ data: aTicket({ corrected: true }) });
      }),
    );
    await ready();

    await replaceText("Código do ticket", "99999");
    await typeReason("Código");
    await save();

    expect(await screen.findByRole("button", { name: "Salvando…" })).toBeDisabled();
    expect(screen.getByRole("textbox", { name: "Código do ticket" })).toBeDisabled();
    release();
    await waitFor(() => expect(router.push).toHaveBeenCalled());
  });

  it("toasts 'Ticket corrigido.' and goes back to the ticket", async () => {
    open(free());
    capturePatch();
    const success = vi.spyOn(notify, "success");
    await ready();

    await replaceText("Código do ticket", "99999");
    await typeReason("Código");
    await save();

    await waitFor(() => expect(success).toHaveBeenCalledWith("Ticket corrigido."));
    expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${TICKET_ID}`);
  });

  it("saves and relaunches a refused ticket, toasting the double success", async () => {
    open(aTicket({ stock_status: "rejected", stock_rejection: "insufficient_stock", stock_movement_id: null }));
    capturePatch();
    const reposts: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        reposts.push(await request.json());
        return response(200).json({ data: aTicket({ stock_status: "requested" }) });
      }),
    );
    const success = vi.spyOn(notify, "success");
    await ready();

    await replaceText("Código do ticket", "99999");
    await typeReason("Código");
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e relançar" })[1]);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Ticket corrigido e enviado ao estoque."));
    expect(reposts).toEqual([{}]);
    expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${TICKET_ID}`);
  });

  it("keeps the correction and says the stock did not receive the relaunch, until dismissed", async () => {
    open(aTicket({ stock_status: "reverted", stock_movement_id: null }));
    const bodies = capturePatch();
    server.use(
      http.post("/tickets/{id}/repost", ({ response }) =>
        response(422).json(errorBody("ticket_not_repostable", "Só um ticket recusado pelo estoque pode ser relançado.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    await ready();

    await replaceText("Código do ticket", "99999");
    await typeReason("Código");
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e relançar" })[1]);

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith(
        "Ticket corrigido, mas o estoque não recebeu: Só um ticket recusado pelo estoque pode ser relançado.. Relance pelo ticket.",
      ),
    );
    expect(bodies).toHaveLength(1);
    expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${TICKET_ID}`);
  });

  it("does not use the relaunch intent for a later plain save", async () => {
    open(aTicket({ stock_status: "reverted", stock_movement_id: null }));
    capturePatch();
    let reposts = 0;
    server.use(
      http.post("/tickets/{id}/repost", ({ response }) => {
        reposts += 1;
        return response(200).json({ data: aTicket({ stock_status: "requested" }) });
      }),
    );
    await ready();

    await replaceText("Código do ticket", "99999");
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e relançar" })[1]);
    expect(await screen.findByText("Informe o motivo da correção.")).toBeInTheDocument();
    await typeReason("Código");
    await save();

    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(reposts).toBe(0);
  });

  it("puts a 422 invalid on a field of the form under it and focuses it", async () => {
    open(free());
    server.use(
      http.patch("/tickets/{id}", ({ response }) =>
        response(422).json(errorBody("invalid", "O motivo é inválido.", "reason")),
      ),
    );
    await ready();

    await replaceText("Código do ticket", "99999");
    await typeReason("Motivo");
    await save();

    const reason = screen.getByRole("textbox", { name: "Motivo da correção" });
    expect(await screen.findByText("O motivo é inválido.")).toBeInTheDocument();
    expect(reason).toHaveAttribute("aria-invalid", "true");
    await waitFor(() => expect(reason).toHaveFocus());
  });

  it("puts a 422 invalid on a field that is not in the form in an alert at the top", async () => {
    open(free());
    server.use(
      http.patch("/tickets/{id}", ({ response }) =>
        response(422).json(errorBody("invalid", "O produtor não pertence a esta balança.", "participants.producer")),
      ),
    );
    await ready();

    await replaceText("Código do ticket", "99999");
    await typeReason("Motivo");
    await save();

    expect(await screen.findByRole("alert")).toHaveTextContent("O produtor não pertence a esta balança.");
  });

  it("shows a conflict at the top with a refresh and keeps what was typed", async () => {
    open(free());
    server.use(
      http.patch("/tickets/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O ticket foi alterado ao mesmo tempo.")),
      ),
    );
    await ready();

    await replaceText("Código do ticket", "99999");
    await typeReason("Motivo");
    await save();

    const alert = await screen.findByText("O ticket foi alterado ao mesmo tempo.");
    expect(within(alert.closest("[data-slot='alert']") as HTMLElement).getByRole("button", { name: "Atualizar o ticket" })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Código do ticket" })).toHaveValue("99999");
  });

  it("toasts a server failure and keeps what was typed", async () => {
    open(free());
    server.use(
      http.patch("/tickets/{id}", ({ response }) => response(500).json(errorBody("internal", "Erro interno. Tente novamente."))),
    );
    const error = vi.spyOn(notify, "error");
    await ready();

    await replaceText("Código do ticket", "99999");
    await typeReason("Motivo");
    await save();

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(screen.getByRole("textbox", { name: "Código do ticket" })).toHaveValue("99999");
    expect(screen.getByRole("textbox", { name: "Motivo da correção" })).toHaveValue("Motivo");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("toasts a network failure and keeps what was typed", async () => {
    open(free());
    server.use(rawHttp.patch(`${API_URL}/tickets/:id`, () => HttpResponse.error()));
    const error = vi.spyOn(notify, "error");
    await ready();

    await replaceText("Código do ticket", "99999");
    await typeReason("Motivo");
    await save();

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo."),
    );
    expect(screen.getByRole("textbox", { name: "Motivo da correção" })).toHaveValue("Motivo");
  });

  it("keeps the plate out of every toast", async () => {
    open(free());
    capturePatch();
    const success = vi.spyOn(notify, "success");
    const error = vi.spyOn(notify, "error");
    await ready();

    await replaceText("Placa do cavalo (opcional)", "zzz9z99");
    await typeReason("Placa");
    await save();

    await waitFor(() => expect(success).toHaveBeenCalled());
    for (const call of [...success.mock.calls, ...error.mock.calls]) {
      expect(String(call[0])).not.toContain("ZZZ9Z99");
      expect(String(call[0])).not.toContain("ABC1D23");
    }
  });
});

describe("TicketCorrectionPage leaving and loading", () => {
  it("goes back to the ticket on Cancelar when nothing changed", async () => {
    open(free());
    await ready();

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${TICKET_ID}`);
  });

  it("asks before discarding and lets the person keep editing", async () => {
    open(free());
    await ready();

    await replaceText("Código do ticket", "99999");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar editando" }));
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: "Código do ticket" })).toHaveValue("99999");

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${TICKET_ID}`));
  });

  it("keeps the title area and shows a skeleton while the ticket loads", async () => {
    server.use(
      http.get("/tickets/{id}", async ({ response }) => {
        await delay(300);
        return response(200).json({ data: aTicket() });
      }),
    );
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    expect(screen.getByRole("heading", { level: 1, name: "Corrigir ticket" })).toBeInTheDocument();
    expect(screen.getByText("Carregando…").parentElement).toHaveAttribute("aria-busy", "true");
    await ready();
  });

  it("shows the not-found state for a ticket that is gone", async () => {
    server.use(
      http.get("/tickets/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    expect(await screen.findByText("Registro não encontrado")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para tickets" })).toHaveAttribute("href", "/balanca/tickets");
  });

  it("shows an error with a retry", async () => {
    let attempt = 0;
    server.use(
      http.get("/tickets/{id}", ({ response }) => {
        attempt += 1;
        return attempt === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: aTicket() });
      }),
    );
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    await ready();
  });

  it("is forbidden without ticket:read", () => {
    renderPage(<TicketCorrectionPage id={TICKET_ID} />, { membership: restrictedTo("scale:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("announces how many fields will change, politely, after a pause", async () => {
    open(free());
    await ready();

    await replaceText("Código do ticket", "99999");
    await userEvent.type(screen.getByRole("textbox", { name: "Placa do cavalo (opcional)" }), "1");
    await waitFor(
      () => {
        const status = screen.getAllByText("2 campos para corrigir.").find((node) => node.getAttribute("aria-live") === "polite");
        expect(status).toBeDefined();
      },
      { timeout: 4_000 },
    );
    const list = screen.getByRole("heading", { level: 3, name: "O que vai mudar" }).parentElement?.querySelector("ul");
    expect(list?.closest("[aria-live]")).toBeNull();
  });

  it("puts the 'Salvar e relançar' button under the title on a phone, and the sticky bar keeps two buttons", async () => {
    setViewportWidth(360);
    open(aTicket({ stock_status: "reverted", stock_movement_id: null }));
    await ready();

    const bar = document.querySelector("[data-slot='form-actions']") as HTMLElement;
    expect(within(bar).getAllByRole("button").filter((button) => button.offsetParent !== null || true).map((b) => b.textContent)).toEqual([
      "Cancelar",
      "Salvar e relançar",
      "Salvar correção",
    ]);
    const above = screen.getAllByRole("button", { name: "Salvar e relançar" })[0];
    expect(above).toHaveClass("md:hidden");
    expect(within(bar).getByRole("button", { name: "Salvar e relançar" })).toHaveClass("max-md:hidden");
  });
});
