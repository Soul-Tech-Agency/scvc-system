import { formatMoney } from "@/lib/formatters";

export const PRODUCER_NOTES = ["with_note", "note_to_come", "without_note"] as const;
export type ProducerNote = (typeof PRODUCER_NOTES)[number];

export const PRODUCER_NOTE_CHOICES = ["here", "coming", "without"] as const;
export type ProducerNoteChoice = (typeof PRODUCER_NOTE_CHOICES)[number];

export const PRODUCER_NOTE_MESSAGES = {
  required: "Diga se a compra tem nota do produtor.",
  confirm: "Confirme que não haverá retenção de Funrural.",
};

export const PRODUCER_NOTE_TEXTS = {
  section: "Nota do produtor",
  question: "A compra tem nota do produtor?",
  here: "Sim, a nota já está aqui",
  coming: "Sim, a nota ainda vai chegar",
  without: "Não tem nota",
  withNote: "Sim, tem nota",
  confirm: "Confirmar que não haverá retenção de Funrural",
  nothingToGuide: "Nada vai para a guia do mês.",
  arrived: "A nota já chegou",
};

const PRODUCER_NOTE_LABELS: Record<ProducerNote, string> = {
  with_note: "Tem nota",
  note_to_come: "A nota ainda vai chegar",
  without_note: "Não tem nota",
};

export function producerNoteLabel(note: ProducerNote | null | undefined, arrived = false): string {
  if (note === "note_to_come" && arrived) return PRODUCER_NOTE_TEXTS.arrived;
  return note ? PRODUCER_NOTE_LABELS[note] : "Não informado";
}

const PRODUCER_NOTE_OF: Record<ProducerNoteChoice, ProducerNote> = {
  here: "with_note",
  coming: "note_to_come",
  without: "without_note",
};

export function producerNoteOf(choice: ProducerNoteChoice): ProducerNote {
  return PRODUCER_NOTE_OF[choice];
}

export function withoutNoteText(gross: number | null): string {
  const receives =
    gross === null
      ? "O produtor recebe o valor cheio da compra, calculado quando houver preço e quantidade."
      : `O produtor recebe o valor cheio da compra: ${formatMoney(gross)}.`;
  return `${receives} ${PRODUCER_NOTE_TEXTS.nothingToGuide}`;
}

export function guideText(withheld: number): string {
  return withheld > 0 ? `Vai para a guia do mês: ${formatMoney(withheld)}.` : PRODUCER_NOTE_TEXTS.nothingToGuide;
}
