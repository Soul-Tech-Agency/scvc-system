"use client";

import { onlineManager } from "@tanstack/react-query";
import { CalendarClock, ChevronRight, CircleAlert, CircleCheck, Link2Off, UserX } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState, type EmptyStateProps } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { DateTime, Duration } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { NETWORK_ERROR_CODE, errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { minutesBetween } from "@/lib/api/server-time";
import { formatTime } from "@/lib/formatters";
import { addMonths } from "@/lib/month";
import { MY_TASKS_HREF } from "@/lib/navigation";
import { hasAnyPermission } from "@/lib/permissions";
import { COMPANY_SETTINGS_PATH } from "@/lib/routes";

import { NOT_ADMITTED_YET, useOwnEmployee, useWaitForTheLink, type Employee } from "../api/employees";
import { useOwnTimeSheet, useRegisterPunch, type Pair, type RegisteredPunch, type OwnTimeSheetBody } from "../api/time-clock";
import { KIND_LABELS, MY_TIME_PATH, nameOf, startLabel } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { addDays, instantDate, longDate, todayIn } from "../lib/time";
import { MarkBadge } from "./staff-badges";

export const NOT_EMPLOYEE_TITLE = "Você não está cadastrado como funcionário";
const NOT_REGISTERED = "O ponto não foi registrado.";
const NETWORK_PUNCH =
  "Sem conexão com o servidor. Confira a internet e toque em Registrar ponto de novo. Se continuar, avise seu gestor.";
const UNCERTAIN = "Não deu para confirmar o ponto.";
const CHECK_THE_LIST = "Confira a lista antes de tentar de novo.";
const PUNCHES_CHANGED = "punches_changed";
const READ_TIMEOUT = 10_000;
const FIVE_MINUTES = 5;
const TWELVE_HOURS = 12 * 60;

type Outcome =
  | { kind: "registered"; punch: Pick<RegisteredPunch, "punched_at" | "role"> }
  | { kind: "failed"; title: string; text: string };

export function NotEmployee() {
  return (
    <EmptyState
      icon={UserX}
      title={NOT_EMPLOYEE_TITLE}
      description="Esta página é de quem trabalha na companhia e tem o celular ligado ao cadastro de funcionário. Fale com um dono da companhia."
      action={
        <Button asChild variant="outline">
          <Link href={COMPANY_SETTINGS_PATH}>Ver dados da companhia</Link>
        </Button>
      }
    />
  );
}

export function isNotEmployee(error: unknown): boolean {
  return isNotFound(error) || (isApiError(error) && error.code === "not_an_employee");
}

function Waiting({ icon, title, description, action }: Pick<EmptyStateProps, "icon" | "title" | "description" | "action">) {
  return (
    <div className="mx-auto w-full max-w-md">
      <DocumentTitle title="Início" />
      <PageHeader title="Início" />
      <EmptyState icon={icon} title={title} description={description} action={action} />
    </div>
  );
}

function NotLinkedYet() {
  const company = useActiveCompany()?.company.name ?? "";
  useWaitForTheLink(isNotEmployee);
  return (
    <Waiting
      icon={Link2Off}
      title="Falta ligar sua conta ao ponto"
      description={`Você já está na companhia ${company}. Peça ao seu gestor para ligar sua conta ao seu cadastro de funcionário.`}
      action={
        <Button asChild variant="outline">
          <Link href={MY_TASKS_HREF}>Ver minhas tarefas</Link>
        </Button>
      }
    />
  );
}

type TodayView = {
  pairs: Pair[];
  carried: Pair | null;
  minutes: number;
  serverTime: string;
};

function todayView(sheets: (OwnTimeSheetBody | undefined)[], serverTime: string): TodayView {
  const today = todayIn(serverTime);
  const yesterday = addDays(today, -1);
  const days = sheets.flatMap((sheet) => sheet?.data.days ?? []);
  const day = days.find((item) => item.date === today);
  const carried = days.find((item) => item.date === yesterday)?.pairs.find((pair) => pair.in_progress) ?? null;
  return { pairs: day?.pairs ?? [], carried, minutes: day?.minutes ?? 0, serverTime };
}

function lastPunchAt(view: TodayView): string | null {
  const times = [...(view.carried ? [view.carried] : []), ...view.pairs].flatMap((pair) =>
    pair.saida ? [pair.entrada.at, pair.saida.at] : [pair.entrada.at],
  );
  return times.sort().at(-1) ?? null;
}

function PunchRow({ role, at, adjusted }: { role: "Entrada" | "Saída"; at: string; adjusted: boolean }) {
  return (
    <li className="flex flex-col gap-1" aria-label={`${role} às ${formatTime(at)}`}>
      <span className="flex items-center justify-between text-base">
        <span>{role}</span>
        <span className="text-lg tabular-nums">{formatTime(at)}</span>
      </span>
      {adjusted ? <MarkBadge mark="adjusted" /> : null}
    </li>
  );
}

function PairRows({ pair }: { pair: Pair }) {
  return (
    <>
      <PunchRow role="Entrada" at={pair.entrada.at} adjusted={pair.entrada.adjusted} />
      {pair.saida ? (
        <>
          <PunchRow role="Saída" at={pair.saida.at} adjusted={pair.saida.adjusted} />
          {pair.long ? <MarkBadge mark="long" /> : null}
        </>
      ) : null}
    </>
  );
}

function TodayPunches({ view }: { view: TodayView }) {
  const open = view.carried ?? view.pairs.find((pair) => pair.in_progress) ?? null;
  const next = open ? "Saída" : "Entrada";
  const openMinutes = open ? minutesBetween(open.entrada.at, view.serverTime) : 0;
  const openDay = open && instantDate(open.entrada.at) === todayIn(view.serverTime) ? "hoje" : "ontem";
  return (
    <div className="flex flex-col gap-4">
      {view.carried ? <p>{`Em andamento desde ontem, ${formatTime(view.carried.entrada.at)}.`}</p> : null}
      {view.pairs.length === 0 && !view.carried ? (
        <p>Você ainda não registrou o ponto hoje.</p>
      ) : (
        <ul className="flex flex-col gap-3">
          {view.carried ? <PairRows pair={view.carried} /> : null}
          {view.pairs.map((pair) => (
            <PairRows key={pair.entrada.punch_id} pair={pair} />
          ))}
        </ul>
      )}
      {view.pairs.length > 0 ? (
        <div className="flex flex-col gap-1">
          <p className="flex items-center justify-between text-base">
            <span>Trabalhado hoje</span>
            <Duration minutes={view.minutes} className="text-lg tabular-nums" />
          </p>
          {view.pairs.some((pair) => pair.in_progress) ? <MarkBadge mark="in_progress" /> : null}
        </div>
      ) : null}
      <p id="next-punch" className="text-base">{`O próximo ponto será uma ${next}.`}</p>
      {open && openMinutes > TWELVE_HOURS ? (
        <p className="text-base">
          {`Sua última Entrada, de ${openDay} às ${formatTime(open.entrada.at)}, ainda não tem Saída. Registre o ponto agora; se esqueceu de bater a saída, avise seu gestor: ele corrige.`}
        </p>
      ) : null}
    </div>
  );
}

function bringIntoView(element: HTMLElement | null) {
  element?.scrollIntoView?.({ block: "center" });
}

function OutcomeAlert({ outcome }: { outcome: Outcome }) {
  if (outcome.kind === "registered") {
    return (
      <Alert ref={bringIntoView} variant="success" role="status">
        <CircleCheck aria-hidden="true" />
        <AlertTitle>{`Ponto registrado às ${formatTime(outcome.punch.punched_at)}.`}</AlertTitle>
        <AlertDescription>{outcome.punch.role === "entrada" ? "Entrada" : "Saída"}</AlertDescription>
      </Alert>
    );
  }
  return (
    <Alert ref={bringIntoView} variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertTitle>{outcome.title}</AlertTitle>
      <AlertDescription>{outcome.text}</AlertDescription>
    </Alert>
  );
}

function isOffline(): boolean {
  return !onlineManager.isOnline() || !navigator.onLine;
}

function isUncertain(error: unknown, offline: boolean): boolean {
  if (!isApiError(error)) return true;
  if (error.code === NETWORK_ERROR_CODE) return !offline;
  return error.status >= 500;
}

function withinReadTimeout<T>(reading: Promise<T>): Promise<T | null> {
  return new Promise((resolve) => {
    const timer = setTimeout(() => resolve(null), READ_TIMEOUT);
    void reading
      .catch(() => null)
      .then((result) => {
        clearTimeout(timer);
        resolve(result);
      });
  });
}

function arrivedPunch(
  sheets: (OwnTimeSheetBody | undefined)[],
  sent: string | null | undefined,
): Pick<RegisteredPunch, "punched_at" | "role"> | null {
  const last = sheets.at(-1)?.meta.last_punch_id;
  if (sent === undefined || !last || last === sent) return null;
  const pairs = sheets.flatMap((sheet) => sheet?.data.days ?? []).flatMap((day) => day.pairs);
  for (const { entrada, saida } of pairs) {
    if (entrada.punch_id === last && !entrada.adjusted) return { punched_at: entrada.at, role: "entrada" };
    if (saida?.punch_id === last && !saida.adjusted) return { punched_at: saida.at, role: "saida" };
  }
  return null;
}

function failureOf(error: unknown): Outcome {
  if (isApiError(error) && error.code === PUNCHES_CHANGED) return { kind: "failed", title: error.message, text: "" };
  if (isApiError(error) && error.code === NETWORK_ERROR_CODE) return { kind: "failed", title: NOT_REGISTERED, text: NETWORK_PUNCH };
  if (isApiError(error) && error.code === "not_an_employee") return { kind: "failed", title: error.message, text: "" };
  return { kind: "failed", title: NOT_REGISTERED, text: errorMessage(error) };
}

function Home({ employee, onEmployeeRefetch }: { employee: Employee; onEmployeeRefetch: () => void }) {
  const company = useActiveCompany()?.company.name ?? "";
  const [now, setNow] = useState(() => todayIn());
  const month = now.slice(0, 7);
  const current = useOwnTimeSheet(month);
  const previous = useOwnTimeSheet(addMonths(month, -1), { enabled: now.endsWith("-01") });
  const register = useRegisterPunch();
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  const [confirming, setConfirming] = useState<{ at: string; lastPunchId: string | null | undefined } | null>(null);
  const [unread, setUnread] = useState(false);
  const [tapping, setTapping] = useState(false);
  const busy = useRef(false);
  const serverTime = current.data?.meta.server_time ?? null;
  if (serverTime && todayIn(serverTime) !== now) setNow(todayIn(serverTime));
  const view = serverTime ? todayView([previous.data, current.data], serverTime) : null;

  const readAgain = async () => {
    const reading = Promise.all([now.endsWith("-01") ? previous.refetch() : null, current.refetch()]);
    const [before, latest] = (await withinReadTimeout(reading)) ?? [null, null];
    const read = latest?.isSuccess && (before === null || before.isSuccess);
    setUnread(!read);
    return read ? [before?.data, latest.data] : null;
  };

  const punch = async (lastPunchId: string | null | undefined) => {
    setOutcome(null);
    const offline = isOffline();
    try {
      setOutcome({ kind: "registered", punch: await register.mutateAsync(lastPunchId) });
      await readAgain();
    } catch (error) {
      if (isApiError(error) && isHandledByTheShell(error)) return;
      if (isUncertain(error, offline)) {
        const arrived = arrivedPunch((await readAgain()) ?? [], lastPunchId);
        setOutcome(arrived ? { kind: "registered", punch: arrived } : { kind: "failed", title: UNCERTAIN, text: CHECK_THE_LIST });
        return;
      }
      setOutcome(failureOf(error));
      if (isApiError(error) && error.code === PUNCHES_CHANGED) await readAgain();
      else if (isApiError(error) && error.code === "not_an_employee") onEmployeeRefetch();
      else setUnread(true);
    }
  };

  const once = async (action: () => Promise<void>) => {
    if (busy.current) return;
    busy.current = true;
    setTapping(true);
    try {
      await action();
    } finally {
      busy.current = false;
      setTapping(false);
    }
  };

  const check = async () => {
    const sheets = (unread ? await readAgain() : null) ?? [previous.data, current.data];
    const latest = sheets.at(-1);
    const time = latest?.meta.server_time;
    const last = time ? lastPunchAt(todayView(sheets, time)) : null;
    if (time && last && minutesBetween(last, time) < FIVE_MINUTES) {
      setConfirming({ at: formatTime(last), lastPunchId: latest.meta.last_punch_id });
      return;
    }
    await punch(latest?.meta.last_punch_id);
  };

  return (
    <div className="mx-auto flex w-full max-w-md flex-col gap-6 pb-28 md:pb-0">
      <DocumentTitle title="Início" />
      <PageHeader title="Início" />
      <section className="flex flex-col gap-2">
        <p className="text-xl font-semibold">{nameOf(employee)}</p>
        <LabeledValueList>
          <LabeledValue label="Tipo" value={KIND_LABELS[employee.kind]} />
          <LabeledValue label="Função" value={employee.job_title} />
          <LabeledValue label={startLabel(employee.kind)} value={<DateTime value={employee.admitted_on} format="date" />} />
          <LabeledValue label="Companhia" value={company} />
        </LabeledValueList>
      </section>
      <section aria-labelledby="today" className="flex flex-col gap-3">
        <h2 id="today" className="text-lg font-semibold">
          Ponto de hoje
        </h2>
        <p className="text-muted-foreground">{longDate(now)}</p>
        {outcome ? <OutcomeAlert outcome={outcome} /> : null}
        {current.isPending ? (
          <div role="status" aria-busy="true" className="flex flex-col gap-2">
            <span className="sr-only">Carregando…</span>
            <Skeleton className="h-6" />
            <Skeleton className="h-6" />
          </div>
        ) : view ? (
          <>
            {outcome?.kind === "registered" && current.isError ? (
              <div className="flex flex-col items-start gap-2">
                <p>Toque em Atualizar para ver o dia completo.</p>
                <Button type="button" variant="outline" onClick={() => void current.refetch()}>
                  Atualizar
                </Button>
              </div>
            ) : null}
            <TodayPunches view={view} />
          </>
        ) : (
          <ErrorAlert message="Não foi possível carregar o ponto de hoje." onRetry={() => void current.refetch()} />
        )}
      </section>
      <div className="flex flex-col gap-3">
        <Button asChild variant="outline" className="h-12 justify-between">
          <Link href={MY_TIME_PATH}>
            Ver meu ponto do mês
            <ChevronRight aria-hidden="true" />
          </Link>
        </Button>
      </div>
      <div className="fixed inset-x-0 bottom-0 border-t bg-background p-4 pb-[calc(1rem+env(safe-area-inset-bottom))] md:static md:border-0 md:p-0">
        <PendingButton
          type="button"
          pending={tapping}
          pendingLabel="Registrando…"
          aria-describedby={view ? "next-punch" : undefined}
          className="h-14 w-full text-lg font-semibold"
          onClick={() => void once(check)}
        >
          Registrar ponto
        </PendingButton>
      </div>
      <ConfirmDialog
        open={confirming !== null}
        onOpenChange={(open) => {
          if (!open) setConfirming(null);
        }}
        title={`Você já registrou o ponto às ${confirming?.at ?? ""}. Registrar outro?`}
        description={null}
        cancelLabel="Voltar"
        confirmLabel="Registrar outro"
        variant="default"
        onConfirm={() => {
          void once(() => punch(confirming?.lastPunchId));
        }}
      />
    </div>
  );
}

function HomeSkeleton() {
  return (
    <div className="mx-auto flex w-full max-w-md flex-col gap-6">
      <DocumentTitle title="Início" />
      <PageHeader title="Início" />
      <div role="status" aria-busy="true" className="flex flex-col gap-3">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-7 w-48" />
        <Skeleton className="h-24" />
        <Skeleton className="h-32" />
      </div>
      <Button type="button" disabled className="h-14 w-full text-lg font-semibold">
        Carregando…
      </Button>
    </div>
  );
}

export function EmployeeHome() {
  const employee = useOwnEmployee();
  const membership = useActiveCompany()?.membership;
  if (employee.isPending) return <HomeSkeleton />;
  if (isApiError(employee.error) && employee.error.code === NOT_ADMITTED_YET) {
    return (
      <Waiting
        icon={CalendarClock}
        title={employee.error.message.replace(/\.$/, "")}
        description="É a data da sua admissão. Se estiver errada, fale com seu gestor."
      />
    );
  }
  if (isNotEmployee(employee.error) && !hasAnyPermission(membership)) return <NotLinkedYet />;
  if (isNotEmployee(employee.error)) {
    return (
      <div className="mx-auto w-full max-w-md">
        <DocumentTitle title="Início" />
        <PageHeader title="Início" />
        <NotEmployee />
      </div>
    );
  }
  if (!employee.data) {
    return (
      <div className="mx-auto w-full max-w-md">
        <DocumentTitle title="Início" />
        <PageHeader title="Início" />
        <ErrorAlert message={errorMessage(employee.error)} onRetry={() => void employee.refetch()} />
      </div>
    );
  }
  return <Home employee={employee.data} onEmployeeRefetch={() => void employee.refetch()} />;
}
