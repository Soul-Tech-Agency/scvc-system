import { noticeSource, type AppNotice, type NoticeSignal, type NoticeSource } from "@/components/shared/notice-source";
import { formatCount } from "@/lib/formatters";
import type { CompanyKind } from "@/lib/navigation";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { MANUAL_TICKET_APPROVE, hasPermission, type Membership } from "@/lib/permissions";
import {
  SCALE_REVIEW_HREF,
  canSeeScaleReviewCounter,
  useScaleReviewSummaryQuery,
  type ScaleReviewSummary,
} from "@/lib/records/scale-review-summary";
import { PARTICIPANT_CODES_PATH, PRODUCT_CODES_PATH, REFUSED_LOADS_PATH, TICKETS_PATH } from "@/lib/routes";

export const LINK_CODES_LABEL = "Vincular códigos";
const REVIEW_NOTICE = "scale-review";
const LINKS_NOTICE = "tickets-awaiting-links";
const REJECTED_NOTICE = "tickets-rejected";
const MONTH_NOTICE = "tickets-awaiting-month";
const DUPLICATES_NOTICE = "tickets-possible-duplicates";
const APPROVAL_NOTICE = "tickets-awaiting-approval";
const DISCOUNT_NOTICE = "tickets-single-discount";

type TicketList = keyof NonNullable<ScaleReviewSummary["ticket_ids"]>;

function approvalsToDecide(summary: ScaleReviewSummary, membership: Membership): number {
  return hasPermission(membership, MANUAL_TICKET_APPROVE) ? (summary.awaiting_approval ?? 0) : 0;
}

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
      id: REVIEW_NOTICE,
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
  const {
    awaiting_links: awaiting,
    rejected,
    months_closed: waitingMonth,
    possible_duplicates: duplicates,
    single_discounts: discounts = 0,
  } = summary;
  const codes = codesPath(membership);
  const notices: AppNotice[] = [];
  if (awaiting > 0) {
    notices.push({
      id: LINKS_NOTICE,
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
      id: REJECTED_NOTICE,
      category: "tickets",
      title: rejected === 1 ? "Recusado pelo estoque" : "Recusados pelo estoque",
      detail: rejected === 1 ? "Precisa de correção" : "Precisam de correção",
      count: rejected,
      href: REFUSED_LOADS_PATH,
    });
  }
  if (waitingMonth > 0) {
    notices.push({
      id: MONTH_NOTICE,
      category: "tickets",
      title: "Esperando o mês reabrir",
      detail: waitingMonth === 1 ? "Veja o que ele espera" : "Veja o que cada um espera",
      count: waitingMonth,
      href: `${SCALE_REVIEW_HREF}?aba=mes-fechado`,
    });
  }
  if (duplicates > 0) {
    notices.push({
      id: DUPLICATES_NOTICE,
      category: "tickets",
      title: "Conferir duplicado",
      detail: duplicates === 1 ? "Espera uma pessoa para entrar no estoque" : "Esperam uma pessoa para entrar no estoque",
      count: duplicates,
      href: `${TICKETS_PATH}?situacao=conferir_duplicado&periodo=todos`,
    });
  }
  const approvals = approvalsToDecide(summary, membership);
  if (approvals > 0) {
    notices.push({
      id: APPROVAL_NOTICE,
      category: "tickets",
      title: "Esperando aprovação",
      detail:
        approvals === 1
          ? "Ticket manual que só entra no estoque se você aprovar"
          : "Tickets manuais que só entram no estoque se você aprovar",
      count: approvals,
      href: `${TICKETS_PATH}?situacao=esperando_aprovacao&periodo=todos`,
    });
  }
  if (discounts > 0) {
    notices.push({
      id: DISCOUNT_NOTICE,
      category: "tickets",
      title: discounts === 1 ? "Ticket com desconto para conferir" : "Tickets com desconto para conferir",
      detail: "Confira se não faltou algum",
      count: discounts,
      href: `${TICKETS_PATH}?desconto=conferir&periodo=todos`,
    });
  }
  return notices;
}

function weighingSignals(summary: ScaleReviewSummary, readAt: number, membership: Membership): NoticeSignal[] {
  const signal = (id: string, list: TicketList, toastFor?: string): NoticeSignal => {
    const count = summary[list] ?? 0;
    const items = summary.ticket_ids?.[list];
    return { id, count, items: items?.length === count ? items : undefined, tone: "notice", readAt, toastFor };
  };
  const reviews = [
    signal("scale-removals", "removals", REVIEW_NOTICE),
    signal("scale-changes", "changes", REVIEW_NOTICE),
    signal("scale-reasons", "reasons_pending"),
  ];
  const approvals = signal(APPROVAL_NOTICE, "awaiting_approval", APPROVAL_NOTICE);
  const discounts = signal(DISCOUNT_NOTICE, "single_discounts", DISCOUNT_NOTICE);
  return [
    ...(summary.can_decide ? reviews : []),
    signal(LINKS_NOTICE, "awaiting_links", LINKS_NOTICE),
    signal(REJECTED_NOTICE, "rejected", REJECTED_NOTICE),
    signal(MONTH_NOTICE, "months_closed", MONTH_NOTICE),
    signal(DUPLICATES_NOTICE, "possible_duplicates", DUPLICATES_NOTICE),
    ...(hasPermission(membership, MANUAL_TICKET_APPROVE) ? [approvals] : []),
    ...(summary.single_discounts === undefined ? [] : [discounts]),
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
    (data, readAt) => weighingSignals(data, readAt, membership),
  );
}
