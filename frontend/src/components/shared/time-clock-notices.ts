import { noticeSource, type AppNotice, type NoticeSource } from "@/components/shared/notice-source";
import { formatDate, formatDateTimeText } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { hasPermission, type Membership } from "@/lib/permissions";
import { useTimeClockNoticesQuery, type TimeClockNotices } from "@/lib/records/time-clock-notices";

const INCOMPLETE_ID = "time-clock-incomplete";
const OWN_ID = "time-clock-own-change";
const HREF = "/ponto";
const DAYS_NAMED = 3;

type Notices = TimeClockNotices["data"];
type OwnAdjustment = Notices["own_adjustments"][number];
type OwnExpectedChange = Notices["own_expected_changes"][number];

function incompleteNotice(days: Notices["incomplete"]): AppNotice[] {
  if (days.length === 0) return [];
  const named = days.slice(0, DAYS_NAMED).map((day) => `${day.employee_name ?? "Funcionário"} em ${formatDate(day.date)}`);
  const others = days.length - named.length;
  return [
    {
      id: INCOMPLETE_ID,
      category: "time_clock",
      title: days.length === 1 ? "Marcação incompleta" : "Marcações incompletas",
      detail: `Falta a saída: ${named.join(", ")}${others > 0 ? ` e mais ${others}` : ""}.`,
      count: days.length,
      href: HREF,
    },
  ];
}

function changeText({ kind, before, after }: OwnAdjustment): string {
  if (kind === "add") return `incluiu ${formatDateTimeText(after)}`;
  if (kind === "disregard") return `desconsiderou ${formatDateTimeText(before)}`;
  return `mudou de ${formatDateTimeText(before)} para ${formatDateTimeText(after)}`;
}

function expectedChangeTexts({ subject, removed, starts_on, ends_on }: OwnExpectedChange) {
  const first = formatDate(starts_on);
  if (subject === "schedule") {
    return removed
      ? { title: "Removeu o próprio horário previsto", days: `que valia a partir de ${first}` }
      : { title: "Mudou o próprio horário previsto", days: `a partir de ${first}` };
  }
  return {
    title: removed ? "Removeu a própria ausência" : "Registrou a própria ausência",
    days: ends_on === null || ends_on === starts_on ? `em ${first}` : `de ${first} a ${formatDate(ends_on)}`,
  };
}

function ownNotices({ own_adjustments, own_closings, own_expected_changes = [] }: Notices): AppNotice[] {
  return [
    ...own_adjustments.map((change) => ({
      id: `${OWN_ID}-${change.id}`,
      category: "time_clock" as const,
      title: "Ajuste no próprio ponto",
      detail: `${change.user_name ?? "Um funcionário"} ${changeText(change)}. Motivo: ${change.reason}`,
      href: HREF,
    })),
    ...own_closings.map((closing) => ({
      id: `${OWN_ID}-${closing.id}`,
      category: "time_clock" as const,
      title: "Fechou o próprio mês de ponto",
      detail: `${closing.user_name ?? "Um funcionário"} fechou ${formatYearMonth(closing.month)} em ${formatDateTimeText(closing.closed_at)}.`,
      href: HREF,
    })),
    ...own_expected_changes.map((change) => {
      const { title, days } = expectedChangeTexts(change);
      return {
        id: `${OWN_ID}-${change.subject}-${change.changed_at}`,
        category: "time_clock" as const,
        title,
        detail: `${change.user_name ?? "Um funcionário"} ${title.toLowerCase()}, ${days}.`,
        href: HREF,
      };
    }),
  ];
}

export function useTimeClockNotices(membership: Membership): NoticeSource {
  const allowed = hasPermission(membership, "time_punch:read") && hasPermission(membership, "time_punch:update");
  const isSoundOn = useNoticeSoundOn();
  const notices = useTimeClockNoticesQuery(allowed, isSoundOn);
  return noticeSource(
    notices,
    allowed,
    ({ data }) => [...incompleteNotice(data.incomplete), ...ownNotices(data)],
    ({ data }, readAt) => {
      const own = ownNotices(data);
      return [
        {
          id: INCOMPLETE_ID,
          count: data.incomplete.length,
          tone: "notice",
          readAt,
          toastFor: data.incomplete.length > 0 ? INCOMPLETE_ID : undefined,
        },
        { id: OWN_ID, count: own.length, tone: "notice", readAt, toastFor: own[0]?.id },
      ];
    },
  );
}
