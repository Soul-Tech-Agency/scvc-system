import { formatMoney } from "@/lib/formatters";

export type ProducerNote = "with_note" | "without_note";

export type SavedProducerNote = ProducerNote | "note_to_come";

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
  withNoteHelp: "Já está aqui ou ainda vai chegar.",
  confirm: "Confirmar que não haverá retenção de Funrural",
  nothingToGuide: "Nada vai para a guia do governo.",
};

const PRODUCER_NOTE_LABELS: Record<SavedProducerNote, string> = {
  with_note: "Tem nota",
  note_to_come: "A nota ainda vai chegar",
  without_note: "Não tem nota",
};

export function producerNoteLabel(note: SavedProducerNote | null | undefined): string {
  return note ? PRODUCER_NOTE_LABELS[note] : "Não informado";
}

export function producerNoteOf(choice: ProducerNoteChoice): ProducerNote {
  return choice === "without" ? "without_note" : "with_note";
}

export function withoutNoteText(gross: number | null): string {
  const receives =
    gross === null
      ? "O produtor recebe o valor cheio da compra, calculado quando houver preço e quantidade."
      : `O produtor recebe o valor cheio da compra: ${formatMoney(gross)}.`;
  return `${receives} ${PRODUCER_NOTE_TEXTS.nothingToGuide}`;
}

export function guideText(withheld: number): string {
  return withheld > 0 ? `Vai para a guia do governo: ${formatMoney(withheld)}.` : PRODUCER_NOTE_TEXTS.nothingToGuide;
}
