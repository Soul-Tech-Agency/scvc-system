import { describe, expect, it } from "vitest";

import { metricName } from "@/features/dashboard/lib/metrics";
import { CHART_FIELDS, CHART_TITLES } from "@/features/dashboard/lib/texts";

import {
  FIELD_LABELS,
  VALUE_LABELS,
  diffRows,
  fieldDisplay,
  fieldLabelParts,
  fieldLabelText,
  flattenState,
  recordName,
  shownFieldsText,
} from "./audit-fields";

describe("audit fields", () => {
  it("names the fields from the registry and keeps unknown keys as they came", () => {
    expect(fieldLabelText(["phone"])).toBe("Telefone");
    expect(fieldLabelText(["farm_name"])).toBe("Fazenda");
    expect(fieldLabelText(["differs_from_register"])).toBe("Celular diferente do cadastro");
    expect(fieldLabelText(["participants", "producer"])).toBe("Produtor");
    expect(fieldLabelText(["lines", 0, "quantity"])).toBe("Linhas · 1 · Quantidade");
    expect(fieldLabelParts(["address", "landmark"])).toEqual([
      { text: "Endereço", known: true },
      { text: "landmark", known: false },
    ]);
    expect(fieldLabelText(["address", "street"])).toBe("Endereço · Rua");
    expect(fieldLabelText(["address", "number"])).toBe("Endereço · Número");
    expect(fieldLabelText(["address", "complement"])).toBe("Endereço · Complemento");
    expect(fieldLabelText(["address", "district"])).toBe("Endereço · Bairro");
    expect(fieldLabelText(["address", "city"])).toBe("Endereço · Município");
    expect(fieldLabelText(["address", "city_code"])).toBe("Endereço · Código IBGE do município");
    expect(fieldLabelText(["address", "state"])).toBe("Endereço · UF");
    expect(fieldLabelText(["address", "zip"])).toBe("Endereço · CEP");
    expect(fieldLabelText(["state"])).toBe("state");
    expect(fieldLabelText(["brand"])).toBe("Bandeira");
    expect(fieldLabelText(["last_digits"])).toBe("4 últimos dígitos");
    expect(fieldLabelText(["bank_account_id"])).toBe("Conta do débito");
    expect(fieldLabelText(["purchased_at"])).toBe("Hora da compra");
    expect(fieldLabelText(["remainder_due_on"])).toBe("Vencimento da parte sem contrato");
    expect(fieldLabelText(["card_id"])).toBe("Cartão");
    expect(fieldLabelText(["residue_product_id"])).toBe("Produto do resíduo");
    expect(fieldLabelText(["package_grams"])).toBe("Quilos por embalagem");
    expect(fieldLabelText(["received_tickets"])).toBe("Tickets já recebidos que mudaram");
    expect(fieldLabelText(["received_with_two_moistures"])).toBe("Ficaram com duas umidades");
    expect(fieldLabelText(["brokerage_leftover", "keeps"])).toBe("Fica com o corretor que saiu");
    expect(fieldLabelText(["company_withdrawal", "purpose"])).toBe("Retirada da companhia · Para quê");
    expect(fieldDisplay(["purpose"], "own_use")).toEqual({ type: "text", text: "Uso próprio" });
  });

  it("flattens nested objects and lists of objects, and keeps lists of plain values whole", () => {
    const entries = flattenState({
      name: "João",
      types: ["producer", "customer"],
      address: { street: "Rua A", city: "Bauru" },
      lines: [{ quantity: 10 }, { quantity: 20 }],
      empty: [],
    });
    expect(entries.map((entry) => entry.path)).toEqual([
      ["name"],
      ["types"],
      ["address", "street"],
      ["address", "city"],
      ["lines", 0, "quantity"],
      ["lines", 1, "quantity"],
      ["empty"],
    ]);
    expect(flattenState(null)).toEqual([]);
  });

  it("marks what changed, including fields that appear or disappear", () => {
    const rows = diffRows(
      { name: "João", phone: "+5514999991111", types: ["producer"], gone: 1 },
      { name: "João", phone: "+5514999992222", types: ["producer", "customer"], added: true },
    );
    expect(rows.map((row) => [row.path.join("."), row.changed])).toEqual([
      ["name", false],
      ["phone", true],
      ["types", true],
      ["gone", true],
      ["added", true],
    ]);
    expect(diffRows({ a: null }, {})[0].changed).toBe(false);
    expect(diffRows({ a: { x: 1, y: 2 } }, { a: { y: 2, x: 1 } }).every((row) => !row.changed)).toBe(
      true,
    );
  });

  it("shows each value by its kind", () => {
    expect(fieldDisplay(["phone"], "+5514999991111")).toEqual({ type: "phone", value: "+5514999991111" });
    expect(fieldDisplay(["document"], "52998224725")).toEqual({ type: "document", value: "52998224725" });
    expect(fieldDisplay(["cost"], 1250)).toEqual({ type: "money", cents: 1250 });
    expect(fieldDisplay(["first_weighing_at"], "2026-10-14T14:30:07-03:00")).toEqual({
      type: "datetime",
      value: "2026-10-14T14:30:07-03:00",
    });
    expect(fieldDisplay(["starts_on"], "2026-10-01")).toEqual({ type: "date", value: "2026-10-01" });
    expect(fieldDisplay(["at"], "2026-02-30T10:00:00Z")).toEqual({ type: "text", text: "2026-02-30T10:00:00Z" });
    expect(fieldDisplay(["at"], "2026-10-14T25:00:00Z")).toEqual({ type: "text", text: "2026-10-14T25:00:00Z" });
    expect(fieldDisplay(["on"], "2026-13-45")).toEqual({ type: "text", text: "2026-13-45" });
    expect(fieldDisplay(["on"], "2026-02-29")).toEqual({ type: "text", text: "2026-02-29" });
    expect(fieldDisplay(["on"], "2028-02-29")).toEqual({ type: "date", value: "2028-02-29" });
    expect(fieldDisplay(["third_party"], true)).toEqual({ type: "text", text: "Sim" });
    expect(fieldDisplay(["third_party"], false)).toEqual({ type: "text", text: "Não" });
    expect(fieldDisplay(["types"], ["producer", "customer", "other"])).toEqual({
      type: "text",
      text: "Produtor, Cliente, other",
    });
    expect(fieldDisplay(["role"], "owner")).toEqual({ type: "text", text: "Dono" });
    expect(fieldDisplay(["role"], "restricted")).toEqual({ type: "text", text: "Restringido" });
    expect(fieldDisplay(["kind"], "farm")).toEqual({ type: "text", text: "Fazenda" });
    expect(fieldDisplay(["kind"], "grain_merchant")).toEqual({ type: "text", text: "Cerealista" });
    expect(fieldDisplay(["kind"], "entry")).toEqual({ type: "text", text: "Entrada" });
    expect(fieldDisplay(["responsibles", 0, "kind"], "member")).toEqual({ type: "text", text: "Membro" });
    expect(fieldDisplay(["kind"], "exemplo")).toEqual({ type: "text", text: "exemplo" });
    expect(fieldDisplay(["name"], "owner")).toEqual({ type: "text", text: "owner" });
    expect(fieldDisplay(["address", "zip"], "17010000")).toEqual({ type: "text", text: "17010-000" });
    expect(fieldDisplay(["address", "zip"], "1701")).toEqual({ type: "text", text: "1701" });
    expect(fieldDisplay(["package_grams"], 20_500)).toEqual({ type: "text", text: "20,5\u00a0kg" });
    expect(fieldDisplay(["name"], "[anonymized]")).toEqual({ type: "anonymized" });
    expect(fieldDisplay(["name"], null)).toEqual({ type: "empty" });
    expect(fieldDisplay(["types"], [])).toEqual({ type: "empty" });
    expect(fieldDisplay(["name"], undefined)).toEqual({ type: "empty" });
  });

  it("tells a field from the group of the same name", () => {
    expect(fieldLabelText(["title"])).toBe("Título");
    expect(fieldLabelText(["title", "amount"])).toBe("Conta · Valor");
    expect(fieldLabelText(["rate"])).toBe("Percentual");
    expect(fieldLabelText(["payment", "rate"])).toBe("Pagamento · Tarifa");
    expect(fieldLabelText(["brokerage", "rate", "value"])).toBe("Corretagem · Comissão · Valor");
  });

  it("says (kg) in the name of every weight saved in kilograms", () => {
    const weights = Object.entries(FIELD_LABELS).filter(([key]) => key.endsWith("weight_kg"));
    expect(weights).toContainEqual(["net_weight_kg", "Peso líquido (kg)"]);
    expect(weights.filter(([, label]) => !label.endsWith(" (kg)"))).toEqual([]);
  });

  it("writes a weight saved in kilograms, as a number or as text, as the screens do", () => {
    expect(fieldDisplay(["gross_weight_kg"], 37_500)).toEqual({ type: "text", text: "37.500\u00a0kg" });
    expect(fieldDisplay(["discounts", 0, "weight_kg"], "1857.5")).toEqual({ type: "text", text: "1.857,5\u00a0kg" });
    expect(fieldDisplay(["do_not_post", "difference_kg"], "-500")).toEqual({ type: "text", text: "−500\u00a0kg" });
    expect(fieldDisplay(["final_weight_kg"], "a pesar")).toEqual({ type: "text", text: "a pesar" });
    expect(fieldDisplay(["final_weight_kg"], "[restricted]")).toEqual({ type: "restricted" });
    expect(fieldDisplay(["stock_weight_kg"], null)).toEqual({ type: "empty" });
  });

  it("shows a percentage saved in hundredths, or as text, as a percentage, never as money", () => {
    const [kind, percentage] = flattenState({ rate: { kind: "percentage", value: 150 } });
    expect(fieldDisplay(kind.path, kind.value)).toEqual({ type: "text", text: "Percentual" });
    expect(fieldDisplay(percentage.path, percentage.value)).toEqual({ type: "text", text: "1,50%" });
    const [, perSack] = flattenState({ rate: { kind: "per_sack", value: 150 } });
    expect(fieldDisplay(perSack.path, perSack.value)).toEqual({ type: "money", cents: 150 });
    expect(flattenState({ rate: { kind: "percentage", value: "[restricted]" } })[1].value).toBe("[restricted]");
    expect(fieldDisplay(["rate"], 163)).toEqual({ type: "text", text: "1,63%" });
    expect(fieldDisplay(["periods", 0, "lines", 1, "rate"], "11.00")).toEqual({ type: "text", text: "11,00%" });
    expect(fieldDisplay(["discounts", 0, "discount_percentage"], "2.5")).toEqual({ type: "text", text: "2,50%" });
    expect(fieldDisplay(["discounts", 0, "discount_percentage"], "3.125")).toEqual({ type: "text", text: "3,125%" });
    expect(fieldDisplay(["version", "taxes", "icms", "base_reduction"], "33.3333")).toEqual({ type: "text", text: "33,3333%" });
    expect(fieldDisplay(["version", "taxes", "ibs_cbs", "cbs_rate"], "0.9")).toEqual({ type: "text", text: "0,90%" });
    expect(fieldDisplay(["rate"], "a combinar")).toEqual({ type: "text", text: "a combinar" });
    expect(fieldDisplay(["payment", "rate"], 8_000)).toEqual({ type: "money", cents: 8_000 });
    expect(fieldDisplay(["lines", 0, "share"], 10_000)).toEqual({ type: "text", text: "100,00%" });
    expect(fieldDisplay(["fap_factor"], 10_500)).toEqual({ type: "text", text: "1,0500" });
  });

  it("writes a number saved as text with a comma, alone and in a list", () => {
    expect(fieldDisplay(["discounts", 0, "measured_value"], "18.5")).toEqual({ type: "text", text: "18,5" });
    expect(fieldDisplay(["items", 0, "measured_moisture"], "14")).toEqual({ type: "text", text: "14" });
    expect(fieldDisplay(["quantity"], "1250.75")).toEqual({ type: "text", text: "1.250,75" });
    expect(fieldDisplay(["items", 0, "unit_price_decimal"], "2.1666666667")).toEqual({ type: "text", text: "2,1666666667" });
    expect(fieldDisplay(["formula", "args", 0, "const"], "-0.5")).toEqual({ type: "text", text: "−0,5" });
    expect(fieldDisplay(["temperatures"], ["85", null, "90.5"])).toEqual({ type: "text", text: "85, —, 90,5" });
    expect(fieldDisplay(["measured_value"], "sem leitura")).toEqual({ type: "text", text: "sem leitura" });
    expect(fieldDisplay(["measured_value"], "[restricted]")).toEqual({ type: "restricted" });
    expect(fieldDisplay(["code"], "1.10")).toEqual({ type: "text", text: "1.10" });
  });

  it("writes a whole number in the unit its field is saved in", () => {
    expect(fieldDisplay(["employees", 0, "monthly_hours"], 22_000)).toEqual({ type: "text", text: "220,00" });
    expect(fieldDisplay(["employees", 0, "lines", 1, "reference"], 7_500)).toEqual({ type: "text", text: "7,5" });
    expect(fieldDisplay(["area_m2"], 120_000)).toEqual({ type: "text", text: "120.000" });
    expect(fieldDisplay(["items", 0, "quantity_grams"], 60_000_000)).toEqual({ type: "text", text: "60.000\u00a0kg" });
    expect(fieldDisplay(["items", 0, "unit_price"], 217)).toEqual({ type: "money", cents: 217 });
    expect(fieldDisplay(["brokerage_leftover", "keeps"], 100_000)).toEqual({ type: "money", cents: 100_000 });
  });

  it("shows the balance of a partner's credit in reais, and the one of the stock as it came", () => {
    const [, before, after] = flattenState({ move_id: "a", balance_before: 150_000, balance_after: "[restricted]" });
    expect(fieldDisplay(before.path, before.value)).toEqual({ type: "text", text: "R$\u00a01.500,00" });
    expect(fieldDisplay(after.path, after.value)).toEqual({ type: "restricted" });
    expect(flattenState({ ticket_id: "a", balance_before: 150_000 })[1].value).toBe(150_000);
  });

  it("shows the finance values in reais and in quilos, and a period by its month", () => {
    expect(fieldDisplay(["agreed_value"], 5_000_000)).toEqual({ type: "money", cents: 5_000_000 });
    expect(fieldDisplay(["settled"], true)).toEqual({ type: "text", text: "Sim" });
    expect(fieldDisplay(["surplus_quantity"], 60_000)).toEqual({ type: "text", text: "60\u00a0kg" });
    expect(fieldDisplay(["quantity"], 60_000)).toEqual({ type: "text", text: "60000" });
    expect(fieldDisplay(["scope", "from"], "2026-09")).toEqual({ type: "text", text: "09/2026" });
  });

  it("writes in words the permissions, the actions, and the names of fields kept inside a record", () => {
    expect(fieldDisplay(["permissions"], ["printable_form:read", "exemplo"])).toEqual({
      type: "text",
      text: "Ver Formulários, exemplo",
    });
    expect(fieldDisplay(["cause", "action"], "finance.withholding_tax.update")).toEqual({
      type: "text",
      text: "Alteração de imposto retido",
    });
    expect(fieldDisplay(["scale_change", "fields"], ["gross_weight_kg", "participants.producer"])).toEqual({
      type: "text",
      text: "Peso bruto (kg), Produtor",
    });
  });

  it("writes in words the codes of each module, by the field they are in", () => {
    expect(fieldDisplay(["status"], "awaiting_approval")).toEqual({ type: "text", text: "Aguardando aprovação" });
    expect(fieldDisplay(["stock_status"], "rejected")).toEqual({ type: "text", text: "Recusado pelo estoque" });
    expect(fieldDisplay(["issue", "status"], "rejected")).toEqual({ type: "text", text: "Rejeitada" });
    expect(fieldDisplay(["entry", "kind"], "charge")).toEqual({ type: "text", text: "Encargo" });
    expect(fieldDisplay(["kind"], "charge")).toEqual({ type: "text", text: "Cobrança" });
    expect(fieldDisplay(["crop"], "soybean")).toEqual({ type: "text", text: "Soja" });
    expect(fieldDisplay(["method"], "bank_account")).toEqual({ type: "text", text: "Conta bancária (TED)" });
  });

  it("writes when a routine repeats and what its run checked in words", () => {
    expect(fieldDisplay(["recurrence", "kind"], "weekly")).toEqual({ type: "text", text: "Em dias da semana" });
    expect(fieldDisplay(["recurrence", "weekdays"], [1, 4, 7])).toEqual({ type: "text", text: "seg, qui, dom" });
    expect(fieldLabelText(["recurrence", "every_days"])).toBe("Repetição · A cada quantos dias");
    expect(fieldLabelText(["items", 1, "checked"])).toBe("Itens · 2 · Marcado");
    expect(fieldLabelText(["record_of", "kind"])).toBe("Vistoria, tarefa ou rotina · Tipo");
    expect(fieldDisplay(["record_of", "kind"], "routine_run")).toEqual({ type: "text", text: "Execução da rotina" });
    expect(fieldDisplay(["status"], "pending")).toEqual({ type: "text", text: "Pendente" });
  });

  it("uses the Dashboard's own words for its numbers and charts", () => {
    expect(VALUE_LABELS.chart).toEqual(CHART_TITLES);
    for (const { value, label } of CHART_FIELDS.periods) expect(fieldDisplay(["period"], value)).toEqual({ type: "text", text: label });
    for (const [id, name] of Object.entries(VALUE_LABELS.metric)) expect(name).toBe(metricName(id));
  });

  it("shows the time clock's hours, months, and codes in words", () => {
    const week = [480, 480, 480, 480, 480, 240, 0];
    expect(fieldDisplay(["minutes"], week)).toEqual({
      type: "text",
      text: "seg 8h00, ter 8h00, qua 8h00, qui 8h00, sex 8h00, sáb 4h00, dom 0h00",
    });
    expect(fieldLabelText(["long_nights", 0, "minutes"])).toBe("Jornadas com mais de 12 horas · 1 · Horas");
    expect(fieldDisplay(["long_nights", 0, "minutes"], 805)).toEqual({ type: "text", text: "13h25" });
    expect(fieldDisplay(["month"], "2026-10-01")).toEqual({ type: "text", text: "10/2026" });
    expect(fieldDisplay(["starts_month"], "2027-01")).toEqual({ type: "text", text: "01/2027" });
    expect(fieldDisplay(["history", 0, "until"], "2026-09")).toEqual({ type: "text", text: "09/2026" });
    expect(fieldDisplay(["launched_months"], ["2026-10", "2026-11"])).toEqual({ type: "text", text: "10/2026, 11/2026" });
    expect(fieldDisplay(["month"], "2026-10-15")).toEqual({ type: "date", value: "2026-10-15" });
    expect(fieldDisplay(["kind"], "justified_absence")).toEqual({ type: "text", text: "Falta justificada" });
    expect(fieldDisplay(["new_kind"], "contractor")).toEqual({ type: "text", text: "PJ" });
    expect(fieldDisplay(["origin"], "manager")).toEqual({ type: "text", text: "Gestor" });
    expect(fieldDisplay(["reason"], "Esqueceu de bater a saída")).toEqual({
      type: "text",
      text: "Esqueceu de bater a saída",
    });
    expect(fieldDisplay(["amount"], 250_000)).toEqual({ type: "money", cents: 250_000 });
  });

  it("finds the record's name in the saved data", () => {
    expect(recordName({ name: "Antes" }, { name: "Depois" })).toEqual({ type: "name", text: "Depois" });
    expect(recordName({ name: "Antes" }, null)).toEqual({ type: "name", text: "Antes" });
    expect(recordName(null, { name: "[anonymized]" })).toEqual({ type: "anonymized" });
    expect(recordName({ name: "[restricted]" }, { name: "[restricted]" })).toEqual({ type: "restricted" });
    expect(recordName(null, { quantity: 1 })).toBeNull();
  });

  it("shows a restricted value as such, alone, in a list, and in a nested field", () => {
    expect(fieldDisplay(["pix_key"], "[restricted]")).toEqual({ type: "restricted" });
    expect(fieldDisplay(["document"], "[restricted]")).toEqual({ type: "restricted" });
    expect(fieldDisplay(["holder", "document"], "[restricted]")).toEqual({ type: "restricted" });
    expect(fieldDisplay(["documents"], ["[restricted]", "52998224725"])).toEqual({
      type: "text",
      text: "Dado restrito, 52998224725",
    });
  });

  it("always lists a restricted field among the changed ones", () => {
    const rows = diffRows(
      { name: "Conta", pix_key: "[restricted]", holder: { document: "[restricted]" }, keys: ["[restricted]"] },
      { name: "Conta", pix_key: "[restricted]", holder: { document: "[restricted]" }, keys: ["[restricted]"] },
    );
    expect(rows.map((row) => [row.path.join("."), row.changed])).toEqual([
      ["name", false],
      ["pix_key", true],
      ["holder.document", true],
      ["keys", true],
    ]);
    expect(diffRows({ pix_key: "abc" }, { pix_key: "[restricted]" })[0].changed).toBe(true);
    expect(diffRows({ pix_key: "[restricted]" }, { pix_key: null })[0].changed).toBe(true);
  });

  it("counts the fields shown", () => {
    expect(shownFieldsText(1)).toBe("1 campo mostrado");
    expect(shownFieldsText(12)).toBe("12 campos mostrados");
  });
});
