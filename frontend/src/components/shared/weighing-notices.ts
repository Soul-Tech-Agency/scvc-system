import { noticeSource, type AppNotice, type NoticeSignal, type NoticeSource } from "@/components/shared/notice-source";
import { formatCount } from "@/lib/formatters";
import type { CompanyKind } from "@/lib/navigation";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { hasPermission, type Membership } from "@/lib/permissions";
import {
  SCALE_REVIEW_HREF,
  canSeeScaleReviewCounter,
  useScaleReviewSummaryQuery,
  type ScaleReviewSummary,
} from "@/lib/records/scale-review-summary";
import { PARTICIPANT_CODES_PATH, PRODUCT_CODES_PATH, TICKETS_PATH } from "@/lib/routes";

export const LINK_CODES_LABEL = "Vincular códigos";

function counted(count: number, one: string, many: string): string {
  return `${formatCount(count)} ${count === 1 ? one : many}`;
}

export function reviewWords(removals: number, changes: number): Pick<AppNotice, "title" | "detail"> {
  const removed = counted(removals, "exclusão", "exclusões");
  const changed = counted(changes, "alteração", "alterações");
  if (changes === 0) {
    return { title: removals === 1 ? "Exclusão para revisar" : "Exclusões para revisar", detail: removed };
  }
  if (removals === 0) {
    return { title: changes === 1 ? "Alteração para revisar" : "Alterações para revisar", detail: changed };
  }
  return { title: "Exclusões e alterações para revisar", detail: `${removed} e ${changed}` };
}

function scaleNotices(summary: ScaleReviewSummary): AppNotice[] {
  if (!summary.can_decide) return [];
  const { removals, changes, reasons_pending: reasons } = summary;
  const notices: AppNotice[] = [];
  if (removals > 0 || changes > 0) {
    notices.push({
      id: "scale-review",
      category: "scale",
      ...reviewWords(removals, changes),
      count: removals + changes,
      href: `${SCALE_REVIEW_HREF}?aba=${removals > 0 ? "exclusoes" : "alteracoes"}`,
    });
  }
  if (reasons > 0) {
    notices.push({
      id: "scale-reasons",
      category: "scale",
      title: reasons === 1 ? "Excluído sem motivo" : "Excluídos sem motivo",
      detail: counted(reasons, "ticket espera o motivo", "tickets esperam o motivo"),
      count: reasons,
      href: `${SCALE_REVIEW_HREF}?aba=exclusoes&mostrar=sem-motivo`,
    });
  }
  return notices;
}

function codesPath(membership: Membership): string | null {
  if (hasPermission(membership, "participant_alias:read")) return PARTICIPANT_CODES_PATH;
  if (hasPermission(membership, "product_alias:read")) return PRODUCT_CODES_PATH;
  return null;
}

function ticketNotices(summary: ScaleReviewSummary, membership: Membership): AppNotice[] {
  const { awaiting_links: awaiting, rejected } = summary;
  const codes = codesPath(membership);
  const notices: AppNotice[] = [];
  if (awaiting > 0) {
    notices.push({
      id: "tickets-awaiting-links",
      category: "tickets",
      title: "Aguardando vínculo",
      detail: awaiting === 1 ? "Ainda não entrou no estoque" : "Ainda não entraram no estoque",
      count: awaiting,
      href: `${TICKETS_PATH}?situacao=awaiting_links&periodo=todos`,
      shortcut: codes ? { label: LINK_CODES_LABEL, href: codes } : undefined,
    });
  }
  if (rejected > 0) {
    notices.push({
      id: "tickets-rejected",
      category: "tickets",
      title: rejected === 1 ? "Recusado pelo estoque" : "Recusados pelo estoque",
      detail: rejected === 1 ? "Precisa de correção" : "Precisam de correção",
      count: rejected,
      href: `${TICKETS_PATH}?situacao=rejected&periodo=todos`,
    });
  }
  return notices;
}

function weighingSignals(summary: ScaleReviewSummary, readAt: number): NoticeSignal[] {
  const reviews: NoticeSignal[] = summary.can_decide
    ? [
        { id: "scale-removals", count: summary.removals, tone: "notice", readAt },
        { id: "scale-changes", count: summary.changes, tone: "notice", readAt },
        { id: "scale-reasons", count: summary.reasons_pending, tone: "notice", readAt },
      ]
    : [];
  return [
    ...reviews,
    { id: "tickets-awaiting-links", count: summary.awaiting_links > 0 ? 1 : 0, tone: "notice", readAt },
    { id: "tickets-rejected", count: summary.rejected > 0 ? 1 : 0, tone: "notice", readAt },
  ];
}

export function useWeighingNotices(kind: CompanyKind, membership: Membership): NoticeSource {
  const allowed = canSeeScaleReviewCounter(kind, membership);
  const isSoundOn = useNoticeSoundOn();
  const summary = useScaleReviewSummaryQuery(allowed, isSoundOn);
  return noticeSource(
    summary,
    allowed,
    (data) => [...scaleNotices(data), ...ticketNotices(data, membership)],
    weighingSignals,
  );
}
