import {
  AlarmClock,
  ArrowDown,
  ArrowUp,
  Ban,
  CalendarCheck,
  CalendarClock,
  CalendarX2,
  CheckCheck,
  CheckCircle2,
  CircleAlert,
  CircleDashed,
  CirclePlay,
  Clock,
  Equal,
  OctagonAlert,
  Sparkles,
  TriangleAlert,
  XCircle,
  type LucideIcon,
} from "lucide-react";

import { StatusBadge, type StatusBadgeVariant } from "@/components/shared/status-badge";
import { formatDate } from "@/lib/formatters";

import type { ObservationSituation } from "../api/observations";
import type { RoutineRun } from "../api/routine-runs";
import type { Priority, TaskSituation, TaskStatus } from "../api/tasks";
import {
  OBSERVATION_SITUATION_LABELS,
  PRIORITY_LABELS,
  TASK_STATUS_LABELS,
  situationText,
} from "../lib/labels";

type Look = { variant: StatusBadgeVariant; icon: LucideIcon };

const STATUS_LOOKS: Record<TaskStatus, Look> = {
  to_do: { variant: "outline", icon: CircleDashed },
  in_progress: { variant: "info", icon: CirclePlay },
  done: { variant: "success", icon: CheckCircle2 },
  canceled: { variant: "outline", icon: Ban },
};

const SITUATION_LOOKS: Record<TaskSituation, Look> = {
  on_schedule: { variant: "outline", icon: CalendarClock },
  due_today: { variant: "warning", icon: AlarmClock },
  overdue: { variant: "destructive", icon: CalendarX2 },
  on_time: { variant: "success", icon: CalendarCheck },
  late: { variant: "warning", icon: Clock },
};

const PRIORITY_ICONS: Record<Priority, LucideIcon> = { high: ArrowUp, medium: Equal, low: ArrowDown };

const OBSERVATION_LOOKS: Record<ObservationSituation, Look> = {
  ok: { variant: "success", icon: CheckCircle2 },
  done: { variant: "secondary", icon: CheckCheck },
  minor: { variant: "info", icon: CircleAlert },
  moderate: { variant: "warning", icon: TriangleAlert },
  severe: { variant: "destructive", icon: OctagonAlert },
};

export function NewTaskBadge() {
  return <StatusBadge variant="info" icon={Sparkles} label="Nova" />;
}

export function TaskStatusBadge({ status }: { status: TaskStatus }) {
  return <StatusBadge {...STATUS_LOOKS[status]} label={TASK_STATUS_LABELS[status]} />;
}

export function TaskSituationBadge({
  situation,
  daysLate,
}: {
  situation: TaskSituation | null;
  daysLate: number | null;
}) {
  if (situation === null) return null;
  return <StatusBadge {...SITUATION_LOOKS[situation]} label={situationText(situation, daysLate)} />;
}

export function RunStatusBadge({ run }: { run: Pick<RoutineRun, "status" | "not_done" | "late" | "concluded_at"> }) {
  if (run.late) return <StatusBadge variant="warning" icon={Clock} label={`Feita em ${formatDate(run.concluded_at)} (atrasada)`} />;
  if (run.status === "done") return <StatusBadge variant="success" icon={CheckCircle2} label="Feita" />;
  if (run.not_done) return <StatusBadge variant="destructive" icon={XCircle} label="Não feita" />;
  return <StatusBadge variant="outline" icon={CircleDashed} label="Pendente" />;
}

export function PriorityBadge({ priority }: { priority: Priority }) {
  return <StatusBadge variant="outline" icon={PRIORITY_ICONS[priority]} label={PRIORITY_LABELS[priority]} />;
}

export function ObservationSituationBadge({ situation }: { situation: ObservationSituation }) {
  return <StatusBadge {...OBSERVATION_LOOKS[situation]} label={OBSERVATION_SITUATION_LABELS[situation]} />;
}
