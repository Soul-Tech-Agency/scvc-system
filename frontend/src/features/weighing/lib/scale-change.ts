import { MINUS_SIGN, formatDateTime } from "@/lib/formatters";
import { formatQuantity, formatWeightKg, kgDecimalToGrams } from "@/lib/units";

import type { FieldChange, ScaleChange, ScaleCorrection, ScaleRedo } from "../api/scale-changes";
import { changesOf, correctionsOf, redosOf, sourceOf } from "../api/scale-changes";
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
  if (typeof value === "number") return String(value);
  return null;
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
  if (field.endsWith("_kg")) return formatWeightKg(typeof value === "number" ? value : String(value));
  if (field.endsWith("_at") && typeof value === "string") return formatDateTime(value);
  return textOf(value);
}

function discountText(value: Record<string, unknown> | undefined): string | null {
  if (!value) return null;
  const measured = textOf(value.measured_value) ?? textOf(value.discount_percentage);
  const weight = textOf(value.weight_kg);
  const kg = weight === null ? null : formatWeightKg(weight);
  if (measured === null) return kg;
  const percent = `${measured.replace(".", ",")}%`;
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

export function reasonsShort(reasons: readonly string[], stockRejection: string | null = null): string {
  return reasons
    .map((code) => reviewReasonText(code, stockRejection).text.replace(/[.:]$/, ""))
    .join("; ");
}

function personName(person: { name: string | null } | null | undefined): string {
  return person?.name ?? EX_MEMBER_NAME;
}

export function redoNoticeText(redo: ScaleRedo, removedAtText: string | null): string {
  const diff = differenceText(redo.difference_kg);
  if (redo.role === "new") {
    return redo.status === "confirmed"
      ? `Substitui o ticket ${redo.other_scale_code}${removedAtText ? ` (excluído na balança em ${removedAtText})` : ""}. Diferença no peso final: ${diff}.`
      : `Possível substituto: este ticket pode ser a nova pesagem do ticket ${redo.other_scale_code}, excluído na balança. Confirmar?`;
  }
  return redo.status === "confirmed"
    ? `Substituído pelo ticket ${redo.other_scale_code} em ${formatDateTime(redo.paired_at)}. Diferença no peso final: ${diff}.`
    : `Possível substituto: ticket ${redo.other_scale_code} (${diff}). Confirmar?`;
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

const NEAR_MS = 5_000;

function near(a: string | null, b: string): boolean {
  if (!a) return false;
  return Math.abs(new Date(a).getTime() - new Date(b).getTime()) <= NEAR_MS;
}

function correctionEntry(correction: ScaleCorrection, index: number, episodes: readonly ScaleChange[]): HistoryEntry {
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
  entry.header = `Alterado na balança em ${when}`;
  const transportOnly = correction.fields.length > 0 && correction.fields.every((field) => TRANSPORT_FIELDS.has(field));
  if (transportOnly && source === "scale") return entry;
  entry.reason = "Motivo: Corrigido pela balança";
  if (source === "scale_redo") {
    entry.outcomes = ["Estoque estornado e relançado automaticamente."];
    return entry;
  }
  const episode = episodes.find((each) => each.status === "applied" && !each.automatic && near(each.applied_at, at));
  if (episode) {
    entry.outcomes = [
      ...(episode.reasons.length > 0 ? [`Enviado para revisão: ${reasonsShort(episode.reasons)}.`] : []),
      `Aplicado na revisão por ${personName(episode.resolved_by)}.`,
    ];
  }
  return entry;
}

function episodeEntry(episode: ScaleChange): HistoryEntry | null {
  if (episode.status !== "in_review" && episode.status !== "declined" && episode.status !== "reverting") return null;
  const at = episode.changed_at_scale_at ?? episode.detected_at;
  const outcomes: string[] = [];
  if (episode.reasons.length > 0) outcomes.push(`Enviado para revisão: ${reasonsShort(episode.reasons)}.`);
  if (episode.status === "declined") outcomes.push(`Mantida a versão do sistema por ${personName(episode.resolved_by)}.`);
  return {
    key: `change-${episode.id}`,
    at,
    icon: "scale",
    header: `Alterado na balança em ${formatDateTime(at)}`,
    lines: changeLines(episode.changes),
    outcomes,
  };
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
          ? `Enviado para revisão em ${when}: ${reasonsShort(removal.reasons)}.`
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
            header: `Estoque estornado na revisão por ${removal.resolved_by?.name ?? EX_MEMBER_NAME} em ${when}.`,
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

function redoEntry(redo: ScaleRedo): HistoryEntry | null {
  if (redo.status !== "confirmed") return null;
  const sentence =
    redo.role === "old"
      ? `Ligado ao ticket ${redo.other_scale_code}: substitui este ticket.`
      : `Substitui o ticket ${redo.other_scale_code}.`;
  const by = redo.confirmed_by?.kind === "user" ? `Por ${redo.confirmed_by.name ?? EX_MEMBER_NAME}.` : "Pelo sistema.";
  return { key: `redo-${redo.id}`, at: redo.paired_at, icon: "replace", header: `${sentence} ${by}` };
}

export function historyEntries(ticket: Ticket): HistoryEntry[] {
  const episodes = changesOf(ticket);
  const redos = redosOf(ticket);
  const redoCode = redos.find((redo) => redo.role === "old")?.other_scale_code ?? null;
  const entries: HistoryEntry[] = [
    ...correctionsOf(ticket).map((correction, index) => correctionEntry(correction, index, episodes)),
    ...episodes.map(episodeEntry).filter((entry): entry is HistoryEntry => entry !== null),
    ...(ticket.scale_removals ?? []).flatMap((removal) =>
      (removal.events ?? [])
        .map((event, index) => eventEntry(removal, event, index, redoCode))
        .filter((entry): entry is HistoryEntry => entry !== null),
    ),
    ...redos.map(redoEntry).filter((entry): entry is HistoryEntry => entry !== null),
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
