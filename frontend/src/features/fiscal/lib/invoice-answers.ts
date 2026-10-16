import type { components } from "@/lib/api/schema";
import type { Invoice } from "@/lib/records/invoices";

export type SefazAnswer = components["schemas"]["SefazAnswerData"];

export function answersOf(invoice: Invoice): SefazAnswer[] {
  return invoice.issue?.answers ?? [];
}

export function latestAnswer(invoice: Invoice): SefazAnswer | null {
  return answersOf(invoice).at(-1) ?? null;
}

export function latestAnswerWith(invoice: Invoice, result: string): SefazAnswer | null {
  return [...answersOf(invoice)].reverse().find((answer) => answer.result === result) ?? null;
}

export function refusedCancellation(invoice: Invoice): SefazAnswer | null {
  const latest = latestAnswer(invoice);
  return latest && latest.step === "cancellation" && latest.result !== "canceled" ? latest : null;
}

export function answerText(answer: SefazAnswer | null): string {
  return answer ? `${answer.code} · ${answer.message}` : "";
}
