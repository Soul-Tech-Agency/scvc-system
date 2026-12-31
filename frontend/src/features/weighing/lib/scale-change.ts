import { MINUS_SIGN, formatDateTime } from "@/lib/formatters";
import { formatQuantity, formatWeightKg, kgDecimalToGrams } from "@/lib/units";

import type { CorrectionSource, FieldChange, ScaleChange, ScaleCorrection, ScaleRedo } from "../api/scale-changes";
import { allRedosOf, changesOf, correctionsOf, sourceOf } from "../api/scale-changes";
import type { DeletionReason, ScaleRemoval, ScaleRemovalEvent } from "../api/scale-removals";
import type { Ticket } from "../api/tickets";
import { DIRECTION_LABELS } from "./labels";
import { deletionReasonLabel, reviewReasonText } from "./scale-removal";
import { ticketFieldWord } from "./ticket-fields";

export const CHANGE_IN_REVIEW = "Alteração para revisar";
export const NO_WEIGHT_DIFFERENCE = "sem diferença de peso";
export const NOT_SENT_BY_SCALE = "Não informado pela balança";
export const HISTORY_PAGE = 10;
const EX_MEMBER_NAME = "um ex-membro";

const TRANSPORT_FIELDS = new Set(["tractor_plate", "trailer_plates", "participants.driver", "participants.carrier"]);

export type ChangeLine = { key: string; label: string; before: string | null; after: string | null };

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function textOf(value: unknown): string | null {
  if (typeof value === "string") return value;
  if (typeof value === "number" && Number.isFinite(value)) return String(value);
  return null;
}

export function decimalText(value: string): string {
  const match = /^(-?)(\d+)(?:\.(\d+))?$/.exec(value.trim());
  if (!match) return value;
  const [, sign, whole, fraction = ""] = match;
  const digits = fraction.replace(/0+$/, "");
  const integer = Number(whole).toLocaleString("pt-BR");
  return `${sign}${integer}${digits ? `,${digits}` : ""}`;
}

export function differenceText(kg: string): string {
  const grams = kgDecimalToGrams(kg);
  if (grams === null) return kg;
  if (grams === 0) return NO_WEIGHT_DIFFERENCE;
  const text = formatQuantity(Math.abs(grams), "kg");
  return grams > 0 ? `+${text}` : `${MINUS_SIGN}${text}`;
}

function aliasText(value: unknown): string | null {
  if (!isRecord(value)) return textOf(value);
  const name = textOf(value.name);
  if (name) return name;
  const code = textOf(value.external_id);
  return code ? `Código ${code}` : null;
}

function valueText(field: string, value: unknown): string | null {
  if (value === null || value === undefined || value === "") return null;
  if (field === "direction" && (value === "inbound" || value === "outbound")) return DIRECTION_LABELS[value];
  if (typeof value === "boolean") return value ? "Sim" : "Não";
  if (Array.isArray(value)) {
    const items = value.map((item) => aliasText(item)).filter((item): item is string => item !== null);
    return items.length > 0 ? items.join(", ") : null;
  }
  if (isRecord(value)) return aliasText(value);
  if (field.endsWith("_kg")) {
    const text = textOf(value);
    return text === null ? null : formatWeightKg(text);
  }
  if (field.endsWith("_at") && typeof value === "string") return formatDateTime(value);
  return textOf(value);
}

function discountText(value: Record<string, unknown> | undefined): string | null {
  if (!value) return null;
  const measured = textOf(value.measured_value) ?? textOf(value.discount_percentage);
  const weight = textOf(value.weight_kg);
  const kg = weight === null ? null : formatWeightKg(weight);
  if (measured === null) return kg;
  const percent = `${decimalText(measured)}%`;
  return kg === null ? percent : `${percent} (${kg})`;
}

function discountLines(change: FieldChange, index: number): ChangeLine[] {
  const list = (value: unknown) => (Array.isArray(value) ? value.filter(isRecord) : []);
  const before = list(change.before);
  const after = list(change.after);
  const keyOf = (item: Record<string, unknown>, position: number) => textOf(item.alias_id) ?? `${position}`;
  const keys = [...new Set([...before.map(keyOf), ...after.map(keyOf)])];
  return keys.flatMap((key) => {
    const old = before.find((item, position) => keyOf(item, position) === key);
    const next = after.find((item, position) => keyOf(item, position) === key);
    const beforeText = discountText(old);
    const afterText = discountText(next);
    if (beforeText === afterText) return [];
    const name = textOf(next?.name) ?? textOf(old?.name) ?? ticketFieldWord("discounts").text;
    return [{ key: `${index}-${key}`, label: name, before: beforeText, after: afterText }];
  });
}

export function changeLines(changes: readonly FieldChange[]): ChangeLine[] {
  return changes.flatMap((change, index) => {
    if (change.field === "discounts") return discountLines(change, index);
    return [
      {
        key: `${index}-${change.field}`,
        label: ticketFieldWord(change.field).text,
        before: valueText(change.field, change.before),
        after: valueText(change.field, change.after),
      },
    ];
  });
}

export function lineSummary(lines: readonly ChangeLine[]): string {
  return lines.map((line) => `${line.label}: ${line.before ?? "vazio"} → ${line.after ?? "vazio"}`).join("; ");
}

export function changedLine(change: Pick<ScaleChange, "changed_at_scale_at" | "detected_at">): string {
  if (change.changed_at_scale_at === null) return `Detectado em ${formatDateTime(change.detected_at)}`;
  return `Alterado na balança em ${formatDateTime(change.changed_at_scale_at)} · detectado em ${formatDateTime(change.detected_at)}`;
}

export function reasonsShort(reasons: readonly string[], closedMonth: string | null = null): string {
  return reasons
    .map((code) => reviewReasonText(code, null, closedMonth).text.replace(/[.:]$/, ""))
    .join("; ");
}

function personName(person: { name: string | null } | null | undefined): string {
  return person?.name ?? EX_MEMBER_NAME;
}

export type RedoNoticeParts = { before: string; code: string; after: string };

export function redoNoticeParts(redo: ScaleRedo): RedoNoticeParts {
  const diff = differenceText(redo.difference_kg);
  const code = redo.other_scale_code;
  if (redo.role === "new") {
    if (redo.status === "confirmed") {
      const removed = redo.other_removed_at ? ` (excluído na balança em ${formatDateTime(redo.other_removed_at)})` : "";
      return { before: "Substitui o ticket ", code, after: `${removed}. Diferença no peso final: ${diff}.` };
    }
    return {
      before: "Possível substituto: este ticket pode ser a nova pesagem do ticket ",
      code,
      after: ", excluído na balança. Confirmar?",
    };
  }
  if (redo.status === "confirmed") {
    return {
      before: "Substituído pelo ticket ",
      code,
      after: ` em ${formatDateTime(redo.paired_at)}. Diferença no peso final: ${diff}.`,
    };
  }
  return { before: "Possível substituto: ticket ", code, after: ` (${diff}). Confirmar?` };
}

export function redoNoticeText(redo: ScaleRedo): string {
  const parts = redoNoticeParts(redo);
  return `${parts.before}${parts.code}${parts.after}`;
}

export function linksStayText(oldCode: string): string {
  return `Os vínculos do ticket ${oldCode} não passam sozinhos para o novo ticket. Refaça-os no registro de cada um.`;
}

export function redoMarkText(redo: ScaleRedo): string {
  return redo.role === "new" ? `Substitui ${redo.other_scale_code}` : `Substituído por ${redo.other_scale_code}`;
}

export type HistoryIcon = "pencil" | "scale" | "trash" | "undo" | "alert" | "pin" | "rotate" | "replace" | "message";

export type HistoryEntry = {
  key: string;
  at: string;
  icon: HistoryIcon;
  header: string;
  reason?: string;
  lines?: ChangeLine[];
  fields?: string[];
  outcomes?: string[];
};

const AUTOMATIC_OUTCOME = "Estoque estornado e relançado automaticamente.";

function decisionText(episode: ScaleChange, decision: string): string {
  const when = episode.resolved_at ? ` em ${formatDateTime(episode.resolved_at)}` : "";
  const reason = episode.decision_reason ? ` Motivo: ${episode.decision_reason}` : "";
  return `${decision} por ${personName(episode.resolved_by)}${when}.${reason}`;
}

function appliedOutcomes(episode: ScaleChange | null, source: CorrectionSource): string[] | undefined {
  if (source === "scale_redo" || episode?.automatic) return [AUTOMATIC_OUTCOME];
  if (!episode) return undefined;
  const outcomes: string[] = [];
  if (episode.reasons.length > 0) outcomes.push(`Enviado para revisão: ${reasonsShort(episode.reasons)}.`);
  if (episode.resolved_by) outcomes.push(decisionText(episode, "Aceito"));
  return outcomes.length > 0 ? outcomes : undefined;
}

function correctionEntry(
  correction: ScaleCorrection,
  index: number,
  episodes: readonly ScaleChange[],
): HistoryEntry {
  const source = sourceOf(correction);
  const at = correction.corrected_at;
  const when = formatDateTime(at);
  const entry: HistoryEntry = { key: `correction-${index}-${at}`, at, icon: source === "user" ? "pencil" : "scale", header: "" };
  if (correction.changes) entry.lines = changeLines(correction.changes);
  else entry.fields = correction.fields.map((field) => ticketFieldWord(field).text);
  if (source === "user") {
    entry.header =
      correction.user_name === null ? `Corrigido por um ex-membro em ${when}` : `Corrigido por ${correction.user_name} em ${when}`;
    entry.reason = `Motivo: ${correction.reason}`;
    return entry;
  }
  if (source === "scale_transport") {
    entry.header = `Transporte completado pela balança em ${when}`;
    return entry;
  }
  const episode = episodes.find((each) => each.id === correction.scale_change_id) ?? null;
  entry.header = `Alterado na balança em ${formatDateTime(episode?.changed_at_scale_at ?? at)}`;
  const transportOnly = correction.fields.length > 0 && correction.fields.every((field) => TRANSPORT_FIELDS.has(field));
  if (transportOnly && source === "scale" && !episode) return entry;
  entry.reason = "Motivo: Corrigido pela balança";
  entry.outcomes = appliedOutcomes(episode, source);
  return entry;
}

function episodeEntry(episode: ScaleChange, joined: ReadonlySet<string>): HistoryEntry | null {
  const applied = episode.status === "applied";
  if (applied && joined.has(episode.id)) return null;
  if (!applied && episode.status !== "in_review" && episode.status !== "declined" && episode.status !== "reverting") {
    return null;
  }
  const shown = episode.changed_at_scale_at ?? episode.detected_at;
  const entry: HistoryEntry = {
    key: `change-${episode.id}`,
    at: applied ? (episode.applied_at ?? episode.detected_at) : episode.detected_at,
    icon: "scale",
    header: `Alterado na balança em ${formatDateTime(shown)}`,
    lines: changeLines(episode.changes),
  };
  if (applied) {
    entry.reason = "Motivo: Corrigido pela balança";
    entry.outcomes = appliedOutcomes(episode, "scale");
    return entry;
  }
  const outcomes: string[] = [];
  if (episode.reasons.length > 0) {
    outcomes.push(`Enviado para revisão: ${reasonsShort(episode.reasons, episode.closed_month)}.`);
  }
  if (episode.status === "declined" && episode.resolved_by) {
    outcomes.push(decisionText(episode, "Mantido como estava"));
  }
  if (episode.status === "reverting" && episode.resolved_by) outcomes.push(decisionText(episode, "Aceito"));
  entry.outcomes = outcomes;
  return entry;
}

function actorName(event: ScaleRemovalEvent): string {
  return event.actor.name ?? EX_MEMBER_NAME;
}

function reasonWord(reason: DeletionReason | null | undefined, redoCode: string | null): string {
  if (!reason) return "";
  if (reason === "redone" && redoCode) return `Refeito no ticket ${redoCode}`;
  return deletionReasonLabel(reason);
}

function eventEntry(
  removal: ScaleRemoval,
  event: ScaleRemovalEvent,
  index: number,
  redoCode: string | null,
  closedMonth: string | null,
): HistoryEntry | null {
  const key = `event-${removal.id}-${index}`;
  const at = event.at;
  const when = formatDateTime(at);
  switch (event.kind) {
    case "detected": {
      const removed = formatDateTime(removal.removed_at_scale_at ?? at);
      const who = removal.removed_by_scale_user ? ` por ${removal.removed_by_scale_user}` : "";
      const origin = removal.origin === "reconciliation" ? "pela conferência com a balança" : "pelo aplicativo da balança";
      return { key, at, icon: "trash", header: `Excluído na balança em ${removed}${who}. Detectado em ${when} ${origin}.` };
    }
    case "to_review":
      return {
        key,
        at,
        icon: "alert",
        header: removal.reasons.length > 0
          ? `Enviado para revisão em ${when}: ${reasonsShort(removal.reasons, closedMonth)}.`
          : `Enviado para revisão em ${when}.`,
      };
    case "reversed":
      return removal.automatic
        ? {
            key,
            at,
            icon: "undo",
            header: `Estorno automático em ${when}: ticket excluído na balança em ${formatDateTime(removal.removed_at_scale_at ?? removal.detected_at)}.`,
          }
        : {
            key,
            at,
            icon: "undo",
            header: `Estoque estornado na revisão por ${actorName(event)} em ${when}.`,
          };
    case "kept":
      return { key, at, icon: "pin", header: `Mantido no sistema por ${actorName(event)} em ${when}.` };
    case "returned":
      return {
        key,
        at,
        icon: "rotate",
        header:
          removal.outcome === "returned_reposted"
            ? `Voltou na balança em ${when}; relançado no estoque automaticamente.`
            : `Voltou na balança em ${when}. Relance no estoque se estiver certo.`,
      };
    case "reason_set":
      if (event.actor.kind === "system") {
        return {
          key,
          at,
          icon: "replace",
          header: `Motivo da exclusão definido pelo sistema: ${reasonWord(event.reason, redoCode)}.`,
        };
      }
      return {
        key,
        at,
        icon: "message",
        header: `Motivo da exclusão definido por ${actorName(event)}: ${reasonWord(event.reason, redoCode)}.`,
      };
    case "reason_changed":
      return {
        key,
        at,
        icon: "message",
        header: `Motivo da exclusão alterado por ${actorName(event)}: de ${reasonWord(event.before_reason, redoCode)} para ${reasonWord(event.reason, redoCode)}.`,
      };
    default:
      return null;
  }
}

function redoEntries(redo: ScaleRedo): HistoryEntry[] {
  const entries: HistoryEntry[] = [];
  if (redo.status === "confirmed") {
    const sentence =
      redo.role === "old"
        ? `Ligado ao ticket ${redo.other_scale_code}: substitui este ticket.`
        : `Substitui o ticket ${redo.other_scale_code}.`;
    const by = redo.confirmed_by?.kind === "user" ? `Por ${redo.confirmed_by.name ?? EX_MEMBER_NAME}.` : "Pelo sistema.";
    entries.push({ key: `redo-${redo.id}`, at: redo.paired_at, icon: "replace", header: `${sentence} ${by}` });
  }
  if (redo.status === "rejected") {
    entries.push({
      key: `redo-rejected-${redo.id}`,
      at: redo.rejected_at ?? redo.paired_at,
      icon: "replace",
      header: redo.rejected_by
        ? `Ligação com o ticket ${redo.other_scale_code} desfeita por ${personName(redo.rejected_by)}.`
        : `Ligação com o ticket ${redo.other_scale_code} desfeita pelo sistema.`,
    });
  }
  return entries;
}

export function historyEntries(ticket: Ticket): HistoryEntry[] {
  const episodes = changesOf(ticket);
  const corrections = correctionsOf(ticket);
  const redos = allRedosOf(ticket);
  const redoCode =
    redos.find((redo) => redo.role === "old" && redo.status !== "rejected")?.other_scale_code ?? null;
  const joined = new Set(
    corrections.map((correction) => correction.scale_change_id).filter((id): id is string => Boolean(id)),
  );
  const entries: HistoryEntry[] = [
    ...corrections.map((correction, index) => correctionEntry(correction, index, episodes)),
    ...episodes.map((episode) => episodeEntry(episode, joined)).filter((entry): entry is HistoryEntry => entry !== null),
    ...(ticket.scale_removals ?? []).flatMap((removal) =>
      (removal.events ?? [])
        .map((event, index) => eventEntry(removal, event, index, redoCode, ticket.closed_month))
        .filter((entry): entry is HistoryEntry => entry !== null),
    ),
    ...redos.flatMap(redoEntries),
  ];
  return entries
    .map((entry, order) => ({ entry, order }))
    .sort((a, b) => new Date(b.entry.at).getTime() - new Date(a.entry.at).getTime() || b.order - a.order)
    .map(({ entry }) => entry);
}

export function lastTransportFill(ticket: Ticket): string | null {
  const fills = correctionsOf(ticket).filter((correction) => sourceOf(correction) === "scale_transport");
  return fills.at(-1)?.corrected_at ?? null;
}
