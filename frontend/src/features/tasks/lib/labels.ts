import { formatCount } from "@/lib/formatters";
import { formatDecimalString } from "@/lib/number-text";

import type { ObservationSituation } from "../api/observations";
import type { Person, Priority, Task, TaskSituation, TaskStatus } from "../api/tasks";

export const TASKS_PATH = "/tarefas";
export const NEW_TASK_PATH = "/tarefas/nova";
export const TODAY_PATH = "/tarefas/hoje";
export const INSPECTION_PATH = "/tarefas/vistoria";
export const MY_TASKS_PATH = "/tarefas/minhas";
export const SUMMARY_PATH = "/tarefas/resumo";
export const AREAS_PATH = "/tarefas/areas";
export const NEW_SECTOR_PATH = "/tarefas/setores/novo";
export const OBSERVATIONS_PATH = "/tarefas/observacoes";
export const NEW_OBSERVATION_PATH = "/tarefas/observacoes/nova";
export const DAILY_REPORT_PATH = "/tarefas/relatorio";
export const ROUTINES_PATH = "/tarefas/rotinas";
export const NEW_ROUTINE_PATH = "/tarefas/rotinas/nova";
export const ROUTINE_RUNS_PATH = "/tarefas/execucoes";
export const ROUTINE_PAGES_LABEL = "Páginas de rotinas";
export const ROUTINE_PAGES = [
  { href: ROUTINES_PATH, label: "Rotinas" },
  { href: ROUTINE_RUNS_PATH, label: "Execuções" },
] as const;

export const taskHref = (id: string) => `${TASKS_PATH}/${id}`;
export const editTaskHref = (id: string) => `${TASKS_PATH}/${id}/editar`;
export const sectorHref = (id: string) => `/tarefas/setores/${id}`;
export const observationHref = (id: string) => `${OBSERVATIONS_PATH}/${id}`;
export const editObservationHref = (id: string) => `${OBSERVATIONS_PATH}/${id}/editar`;
export const routineHref = (id: string) => `${ROUTINES_PATH}/${id}`;
export const routineRunHref = (id: string) => `${ROUTINE_RUNS_PATH}/${id}`;
export const runsOfRoutineHref = (id: string) => `${ROUTINE_RUNS_PATH}?rotina=${id}`;
export const dailyReportHref = (date: string) => `${DAILY_REPORT_PATH}?dia=${date}`;
export const auditHref = (entity: string, id: string) => `/auditoria/alteracoes?entidade=${entity}&registro=${id}`;

export const NO_AREA_FILTER = "sem";
export const NO_AREA_LABEL = "Sem área";
export const NO_CARETAKER = "Sem responsável";
export const FORMER_MEMBER_SUFFIX = "(não é mais membro)";
export const UNKNOWN_PERSON = "Pessoa sem nome disponível";
export const NETWORK_TEXT = "Sem conexão com o servidor. Confira a internet e tente de novo.";
export const REFRESH_LABEL = "Atualizar";
export const RETRY_LABEL = "Tentar de novo";
export const TEXT_MAX = 200;
export const LONG_TEXT_MAX = 10_000;
export const COMMENT_MAX = 2000;
export const TOO_LONG = "Use até 200 caracteres.";
export const LONG_TOO_LONG = "Use até 10.000 caracteres.";
export const COMMENT_TOO_LONG = "Use até 2.000 caracteres.";

export function personName(person: Person): string {
  const name = person.name ?? UNKNOWN_PERSON;
  return person.member ? name : `${name} ${FORMER_MEMBER_SUFFIX}`;
}

export function peopleText(people: readonly Person[]): string {
  return people.map(personName).join(", ");
}

export function placeText({ area, sector }: { area: { name: string }; sector: { name: string } | null }): string {
  return sector ? `${area.name} · ${sector.name}` : area.name;
}

export function taskContext({ number, area, sector }: Pick<Task, "number" | "area" | "sector">): string {
  return [`nº ${number}`, area?.name ?? NO_AREA_LABEL, sector?.name].filter(Boolean).join(" · ");
}

export const TASK_STATUS_LABELS: Record<TaskStatus, string> = {
  to_do: "A fazer",
  in_progress: "Em andamento",
  done: "Concluída",
  canceled: "Cancelada",
};

export const TASK_SITUATION_LABELS: Record<TaskSituation, string> = {
  on_schedule: "Em dia",
  due_today: "Vence hoje",
  overdue: "Atrasada",
  on_time: "No prazo",
  late: "Com atraso",
};

export const PRIORITY_LABELS: Record<Priority, string> = {
  high: "Alta",
  medium: "Média",
  low: "Baixa",
};

export const OBSERVATION_SITUATION_LABELS: Record<ObservationSituation, string> = {
  ok: "OK",
  done: "Feito",
  minor: "Leve",
  moderate: "Média",
  severe: "Grave",
};

export function daysText(days: number): string {
  return days === 1 ? "1 dia" : `${formatCount(days)} dias`;
}

export function situationText(situation: TaskSituation, daysLate: number | null): string {
  const label = TASK_SITUATION_LABELS[situation];
  return daysLate !== null && daysLate > 0 && (situation === "overdue" || situation === "late")
    ? `${label} · ${daysText(daysLate)}`
    : label;
}

export function taskCountText(count: number): string {
  return count === 1 ? "1 tarefa" : `${formatCount(count)} tarefas`;
}

export function routineCountText(count: number): string {
  return count === 1 ? "1 rotina" : `${formatCount(count)} rotinas`;
}

export function runCountText(count: number): string {
  return count === 1 ? "1 execução" : `${formatCount(count)} execuções`;
}

export function observationCountText(count: number): string {
  return count === 1 ? "1 observação" : `${formatCount(count)} observações`;
}

export function scoreText(score: number): string {
  return `Nota ${formatDecimalString(String(score), { minDecimals: 1, maxDecimals: 1 })} de 5`;
}

export function itemCountText(count: number): string {
  return count === 1 ? "1 item" : `${formatCount(count)} itens`;
}

export function frequencyText(days: number): string {
  return days === 1 ? "Todo dia" : `A cada ${formatCount(days)} dias`;
}

export function isOpen(status: TaskStatus): boolean {
  return status === "to_do" || status === "in_progress";
}
