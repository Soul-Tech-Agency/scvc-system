"use client";

import { CalendarClock, ChevronRight, CircleAlert, CircleCheck, Link2Off, UserX } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { DateTime, Duration } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, type ApiError } from "@/lib/api/api-error";
import { minutesBetween } from "@/lib/api/server-time";
import { formatTime } from "@/lib/formatters";
import { addMonths } from "@/lib/month";
import { MY_TASKS_HREF, TODAY_HREF } from "@/lib/navigation";
import { hasAnyPermission } from "@/lib/permissions";
import { COMPANY_SETTINGS_PATH } from "@/lib/routes";

import { NOT_ADMITTED_YET, useOwnEmployee, type Employee } from "../api/employees";
import { useOwnTimeSheet, type Pair } from "../api/time-clock";
import { KIND_LABELS, MY_TIME_PATH, nameOf, startLabel } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { ROLE_LABELS, firstRole, instantDate, longDate, todayIn, type PunchRole } from "../lib/time";
import { todayView, type TodayView } from "../lib/today";
import { MarkBadge } from "./staff-badges";
import { usePunch, type Outcome, type Punching } from "./use-punch";

export const NOT_EMPLOYEE_TITLE = "Você não está cadastrado como funcionário";
const TWELVE_HOURS = 12 * 60;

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

function NotLinked() {
  return (
    <EmptyState
      icon={Link2Off}
      title="Sua conta não está ligada a um cadastro ativo nesta companhia"
      description="Fale com seu gestor."
      action={
        <>
          <Button asChild variant="outline">
            <Link href={TODAY_HREF}>Minhas tarefas de hoje</Link>
          </Button>
          <Button asChild variant="outline">
            <Link href={MY_TASKS_HREF}>Ver minhas tarefas</Link>
          </Button>
        </>
      }
    />
  );
}

export function isNotAdmittedYet(error: unknown): error is ApiError {
  return isApiError(error) && error.code === NOT_ADMITTED_YET;
}

export function NotAdmittedYet({ error }: { error: ApiError }) {
  return (
    <EmptyState
      icon={CalendarClock}
      title={error.message.replace(/\.$/, "")}
      description="É a data da sua admissão. Se estiver errada, fale com seu gestor."
    />
  );
}

function PunchRow({ role, at, adjusted }: { role: string; at: string; adjusted: boolean }) {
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
      <PunchRow role={ROLE_LABELS[firstRole(pair)]} at={pair.entrada.at} adjusted={pair.entrada.adjusted} />
      {pair.saida ? (
        <>
          <PunchRow role="Saída" at={pair.saida.at} adjusted={pair.saida.adjusted} />
          {pair.long ? <MarkBadge mark="long" /> : null}
        </>
      ) : null}
    </>
  );
}

function openPairOf(view: TodayView): Pair | null {
  return view.carried ?? view.pairs.find((pair) => pair.in_progress) ?? null;
}

const OTHER_ROLE: Readonly<Record<PunchRole, PunchRole>> = { entrada: "saida", saida: "entrada" };

function TodayPunches({ view, picked, onPick }: { view: TodayView; picked: PunchRole | null; onPick: (role: PunchRole | null) => void }) {
  const open = openPairOf(view);
  const suggested: PunchRole = open ? "saida" : "entrada";
  const next = ROLE_LABELS[picked ?? suggested];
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
      <div className="flex flex-col items-start gap-2">
        <p id="next-punch" className="text-base" aria-live="polite">
          {picked ? `O próximo ponto será uma ${next}, como você escolheu. Seu gestor vai conferir.` : `O próximo ponto será uma ${next}.`}
        </p>
        <Button type="button" variant="outline" className="h-11" onClick={() => onPick(picked ? null : OTHER_ROLE[suggested])}>
          {`Trocar para ${ROLE_LABELS[picked ? suggested : OTHER_ROLE[suggested]]}`}
        </Button>
      </div>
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
  const active = useActiveCompany()?.company.id;
  const elsewhere = outcome.company.id === active ? null : outcome.company.name;
  if (outcome.kind === "registered") {
    return (
      <Alert ref={bringIntoView} variant="success" role="status">
        <CircleCheck aria-hidden="true" />
        <AlertTitle>{`Ponto registrado às ${formatTime(outcome.punch.punched_at)}.`}</AlertTitle>
        <AlertDescription>
          {[outcome.punch.role === "entrada" ? "Entrada" : "Saída", elsewhere].filter(Boolean).join(" · ")}
        </AlertDescription>
      </Alert>
    );
  }
  return (
    <Alert ref={bringIntoView} variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertTitle>{outcome.title}</AlertTitle>
      <AlertDescription>{[outcome.text, elsewhere].filter(Boolean).join(" · ")}</AlertDescription>
    </Alert>
  );
}

function DaySkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-2">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-6" />
      <Skeleton className="h-6" />
    </div>
  );
}

function Home({ employee, punching }: { employee: Employee; punching: Punching }) {
  const active = useActiveCompany()?.company;
  const company = { id: active?.id ?? "", name: active?.name ?? "" };
  const { outcome, confirming, tapping } = punching;
  const [now, setNow] = useState(() => todayIn());
  const month = now.slice(0, 7);
  const current = useOwnTimeSheet(month);
  const previous = useOwnTimeSheet(addMonths(month, -1), { enabled: now.endsWith("-01") });
  const serverTime = current.data?.meta.server_time ?? null;
  if (serverTime && todayIn(serverTime) !== now) setNow(todayIn(serverTime));
  const view = serverTime ? todayView([previous.data, current.data], serverTime) : null;
  const lastPunchId = current.data?.meta.last_punch_id ?? null;
  const [choice, setChoice] = useState<{ role: PunchRole; after: string | null } | null>(null);
  const suggested: PunchRole = view && openPairOf(view) ? "saida" : "entrada";
  const picked = view && choice?.after === lastPunchId && choice.role !== suggested ? choice.role : null;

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
          <LabeledValue label="Companhia" value={company.name} />
        </LabeledValueList>
      </section>
      <section aria-labelledby="today" className="flex flex-col gap-3">
        <h2 id="today" className="text-lg font-semibold">
          Ponto de hoje
        </h2>
        <p className="text-muted-foreground">{longDate(now)}</p>
        {outcome ? <OutcomeAlert outcome={outcome} /> : null}
        {current.isPending ? (
          <DaySkeleton />
        ) : view ? (
          <>
            {current.isError ? (
              <div className="flex flex-col items-start gap-2">
                <p>Toque em Atualizar para ver o dia completo.</p>
                <Button type="button" variant="outline" onClick={() => void current.refetch()}>
                  Atualizar
                </Button>
              </div>
            ) : null}
            <TodayPunches
              view={view}
              picked={picked}
              onPick={(role) => setChoice(role ? { role, after: lastPunchId } : null)}
            />
          </>
        ) : (
          <ErrorAlert message="Não foi possível carregar o ponto de hoje." onRetry={() => void current.refetch()} />
        )}
      </section>
      <div className="flex flex-col gap-3">
        <Button asChild variant="outline" className="h-12 justify-between">
          <Link href={TODAY_HREF}>
            Minhas tarefas de hoje
            <ChevronRight aria-hidden="true" />
          </Link>
        </Button>
        <Button asChild variant="outline" className="h-12 justify-between">
          <Link href={MY_TIME_PATH}>
            Ver meu ponto do mês
            <ChevronRight aria-hidden="true" />
          </Link>
        </Button>
      </div>
      <div data-bottom-actions className="fixed inset-x-0 bottom-0 border-t bg-background p-4 pb-[calc(1rem+env(safe-area-inset-bottom))] md:static md:border-0 md:p-0">
        <PendingButton
          type="button"
          pending={tapping}
          pendingLabel="Registrando…"
          aria-describedby={view ? "next-punch" : undefined}
          className="h-14 w-full text-lg font-semibold"
          onClick={() => punching.tap({ userId: employee.user_id ?? employee.id, company, today: now, ...(picked ? { role: picked } : {}) })}
        >
          Registrar ponto
        </PendingButton>
      </div>
      <ConfirmDialog
        open={confirming?.target.company.id === company.id}
        onOpenChange={(open) => {
          if (!open) punching.dismiss();
        }}
        title={`Você já registrou o ponto às ${confirming?.at ?? ""}. Registrar outro?`}
        description={null}
        cancelLabel="Voltar"
        confirmLabel="Registrar outro"
        variant="default"
        onConfirm={punching.confirm}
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
  const withoutPermission = !hasAnyPermission(useActiveCompany()?.membership);
  const employee = useOwnEmployee({ untilLinked: withoutPermission });
  const punching = usePunch(() => void employee.refetch());
  const refused = isNotAdmittedYet(employee.error) || isNotEmployee(employee.error);
  if (employee.data && !refused) return <Home employee={employee.data} punching={punching} />;
  if (employee.isPending && !punching.outcome) return <HomeSkeleton />;
  return (
    <div className="mx-auto flex w-full max-w-md flex-col gap-6">
      <DocumentTitle title="Início" />
      <PageHeader title="Início" />
      {punching.outcome ? <OutcomeAlert outcome={punching.outcome} /> : null}
      {employee.isPending ? (
        <DaySkeleton />
      ) : isNotAdmittedYet(employee.error) ? (
        <NotAdmittedYet error={employee.error} />
      ) : isNotEmployee(employee.error) ? (
        withoutPermission ? (
          <NotLinked />
        ) : (
          <NotEmployee />
        )
      ) : (
        <ErrorAlert message={errorMessage(employee.error)} onRetry={() => void employee.refetch()} />
      )}
    </div>
  );
}
