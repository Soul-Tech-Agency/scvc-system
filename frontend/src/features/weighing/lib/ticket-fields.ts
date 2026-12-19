export const TICKET_FIELD_LABELS: Readonly<Record<string, string>> = {
  scale_code: "Código do ticket",
  direction: "Sentido",
  tare_weight_kg: "Tara",
  gross_weight_kg: "Peso bruto",
  first_weighing_at: "1ª pesagem",
  second_weighing_at: "2ª pesagem",
  tractor_plate: "Placa do cavalo",
  trailer_plates: "Placas da carreta",
  product: "Produto",
  "participants.producer": "Produtor",
  "participants.customer": "Cliente",
  "participants.carrier": "Transportadora",
  "participants.driver": "Motorista",
  "participants.grain_merchant": "Cerealista",
  discounts: "Descontos",
  third_party: "Pesagem avulsa",
  source_document: "Nº do documento de origem",
};

export type TicketFieldWord = { text: string; known: boolean };

export function ticketFieldWord(field: string): TicketFieldWord {
  const label = Object.hasOwn(TICKET_FIELD_LABELS, field) ? TICKET_FIELD_LABELS[field] : undefined;
  return label ? { text: label, known: true } : { text: field, known: false };
}
