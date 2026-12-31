"use client";

import { Plus, TriangleAlert } from "lucide-react";
import { useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatCalendarDate, formatDuration, formatTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useMediaQuery } from "@/lib/use-media-query";

import { useCheckRole, useDayPunches, type DisregardedPunch, type Pair, type TimePunch } from "../api/time-clock";
import { managerLines } from "../lib/adjustments";
import { employeeTimeHref } from "../lib/labels";
import { ROLE_LABELS, closedMonthText, dayPunchIds, instantDate, longDate, marksOf, punchRoles, todayIn, type Mark } from "../lib/time";
import { InfoLine } from "./dialog-parts";
import { PunchDialog, type PunchAction } from "./punch-dialogs";
import { MarkBadges } from "./staff-badges";
import { TextLink } from "@/components/shared/text-link";

export type DaySummary = {
  date: string;
  pairs: Pair[];
  disregarded: DisregardedPunch[];
  minutes: number;
  incomplete?: boolean;
};

export type DayTarget = { employeeId: string; employeeName: string; day: DaySummary; closed: boolean | null };

const FIX_LINE = "Se faltou uma Saída, inclua a marcação que falta.";

function shortStamp(at: string): string {
  return `${formatTime(at)} de ${formatCalendarDate(instantDate(at)).slice(0, 5)}`;
}

function punchMarks(punch: TimePunch, pairs: readonly Pair[]): Mark[] {
  const pair = pairs.find((item) => item.entrada.punch_id === punch.id || item.saida?.punch_id === punch.id);
  const marks: Mark[] = [];
  if (pair?.long) marks.push("long");
  if (pair && !pair.saida && pair.incomplete) marks.push("incomplete");
  if (pair && !pair.saida && pair.in_progress) marks.push("in_progress");
  if (punch.chosen_role && !punch.role_check) marks.push("to_check");
  if (punch.adjusted) marks.push("adjusted");
  return marks;
}

function DayContent({
  target,
  onAction,
}: {
  target: DayTarget;
  onAction: (action: PunchAction) => void;
}) {
  const canUpdate = useCan("time_punch:update");
  const { day, closed } = target;
  const punches = useDayPunches(target.employeeId, day.date);
  const checkRole = useCheckRole();
  const accept = async (punch: TimePunch) => {
    try {
      await checkRole.mutateAsync({ id: punch.id, accept: true, version: punch.version });
      notify.success("Escolha aceita.");
    } catch (error) {
      if (isApiError(error) && isHandledByTheShell(error)) return;
      notify.error(errorMessage(error));
      void punches.refetch();
    }
  };
  const roles = punchRoles(day.pairs);
  const ids = dayPunchIds(day);
  const list = (punches.data?.data ?? [])
    .filter((punch) => ids.has(punch.id))
    .sort((a, b) => a.punched_at.localeCompare(b.punched_at));
  const counted = list.filter((punch) => !punch.disregarded);
  const disregarded = list.filter((punch) => punch.disregarded);
  const long = day.pairs.find((pair) => pair.long && pair.saida);
  const incomplete = day.pairs.find((pair) => !pair.saida && pair.incomplete);
  const month = day.date.slice(0, 7);
  const addButton = canUpdate && day.date <= todayIn() ? (
    <Button
      type="button"
      variant="outline"
      className="self-start"
      disabled={closed === true}
      onClick={() => onAction({ kind: "add", date: day.date })}
    >
      <Plus aria-hidden="true" data-icon="inline-start" />
      Incluir marcação
    </Button>
  ) : null;

  return (
    <div className="flex flex-col gap-4 px-4 pb-4">
      <p>{`Trabalhado: ${formatDuration(day.minutes)}`}</p>
      <MarkBadges marks={marksOf(day)} />
      {closed ? (
        <InfoLine>
          <span className="flex flex-col items-start gap-1">
            {closedMonthText(month)}
            <TextLink href={employeeTimeHref(target.employeeId, month)}>Ver o mês</TextLink>
          </span>
        </InfoLine>
      ) : null}
      {long?.saida || incomplete ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>
              {long?.saida
                ? `A jornada de ${shortStamp(long.entrada.at)} até ${shortStamp(long.saida.at)} passou de 12 horas (${formatDuration(long.minutes)}). ${FIX_LINE}`
                : incomplete?.without_entrada
                  ? `A Saída de ${formatTime(incomplete.entrada.at)} não tem Entrada. Se faltou uma Entrada, inclua a marcação que falta.`
                  : `A Entrada de ${formatTime(incomplete?.entrada.at)} não tem Saída. ${FIX_LINE}`}
            </p>
          </AlertDescription>
        </Alert>
      ) : null}
      {addButton}
      {punches.isPending ? (
        <div role="status" aria-busy="true" className="flex flex-col gap-2">
          <span className="sr-only">Carregando…</span>
          {Array.from({ length: 3 }, (_, index) => (
            <Skeleton key={index} className="h-16" />
          ))}
        </div>
      ) : punches.error ? (
        <ErrorAlert message={errorMessage(punches.error)} onRetry={() => void punches.refetch()} />
      ) : list.length === 0 ? (
        <p>Sem marcação neste dia.</p>
      ) : (
        <>
          <ul className="flex flex-col divide-y">
            {counted.map((punch) => {
              const role = ROLE_LABELS[roles.get(punch.id) ?? "entrada"];
              const toCheck = punch.chosen_role !== null && punch.role_check === null;
              const time = formatTime(punch.punched_at);
              return (
                <li key={punch.id}>
                  <section aria-label={`${role} às ${time}`} className="flex flex-col gap-1 py-3">
                    <span className="flex items-center justify-between">
                      <span>{role}</span>
                      <span className="text-lg tabular-nums">{time}</span>
                    </span>
                    <MarkBadges marks={punchMarks(punch, day.pairs)} />
                    {managerLines(punch).map((line) => (
                      <p key={line} className="text-sm wrap-anywhere text-muted-foreground">
                        {line}
                      </p>
                    ))}
                    {canUpdate && toCheck ? (
                      <span className="flex flex-wrap gap-2 pt-1">
                        <Button
                          type="button"
                          size="sm"
                          className="max-md:h-11"
                          disabled={checkRole.isPending}
                          aria-label={`Aceitar a escolha da marcação das ${time}`}
                          onClick={() => void accept(punch)}
                        >
                          Aceitar escolha
                        </Button>
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          className="max-md:h-11"
                          disabled={closed === true || checkRole.isPending}
                          aria-label={`Usar a ordem do sistema na marcação das ${time}`}
                          onClick={() => onAction({ kind: "system_role", punch })}
                        >
                          Usar a ordem do sistema
                        </Button>
                      </span>
                    ) : null}
                    {canUpdate ? (
                      <span className="flex gap-2 pt-1">
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          className="max-md:h-11"
                          disabled={closed === true}
                          aria-label={`Alterar a marcação das ${time}`}
                          onClick={() => onAction({ kind: "change", punch })}
                        >
                          Alterar
                        </Button>
                        <Button
                          type="button"
                          variant="outline"
                          size="sm"
                          className="max-md:h-11"
                          disabled={closed === true}
                          aria-label={`Desconsiderar a marcação das ${time}`}
                          onClick={() => onAction({ kind: "disregard", punch })}
                        >
                          Desconsiderar
                        </Button>
                      </span>
                    ) : null}
                  </section>
                </li>
              );
            })}
          </ul>
          {disregarded.length > 0 ? (
            <section aria-labelledby="disregarded-punches" className="flex flex-col gap-2">
              <h3 id="disregarded-punches" className="font-medium">
                Desconsideradas
              </h3>
              {disregarded.map((punch) => (
                <div key={punch.id} className="flex flex-col gap-1 text-sm">
                  <span>
                    <s className="tabular-nums">{formatTime(punch.punched_at)}</s> Desconsiderada
                  </span>
                  {managerLines(punch)
                    .filter((line) => line.startsWith("Desconsiderada"))
                    .map((line) => (
                      <p key={line} className="wrap-anywhere text-muted-foreground">
                        {line}
                      </p>
                    ))}
                </div>
              ))}
            </section>
          ) : null}
        </>
      )}
    </div>
  );
}

export function DayPunchesSheet({
  target,
  open,
  onOpenChange,
  onReload,
}: {
  target: DayTarget | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onReload: () => void;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const [action, setAction] = useState<PunchAction | null>(null);
  const [dialogOpen, setDialogOpen] = useState(false);
  return (
    <>
      <Sheet open={open && target !== null} onOpenChange={onOpenChange}>
        <SheetContent side={isDesktop ? "right" : "bottom"} className="max-h-[85dvh] sm:max-w-md md:max-h-dvh">
          <SheetHeader>
            <SheetTitle>
              {`Marcações de ${target?.employeeName ?? ""}`}
              {" "}
              <span className="sr-only">{target ? `em ${formatCalendarDate(target.day.date)}` : ""}</span>
            </SheetTitle>
            <SheetDescription>
              <span aria-hidden="true">{target ? longDate(target.day.date) : ""}</span>
              <span className="sr-only">Marcações do dia e o histórico dos ajustes.</span>
            </SheetDescription>
          </SheetHeader>
          {target ? (
            <DayContent
              target={target}
              onAction={(next) => {
                setAction(next);
                setDialogOpen(true);
              }}
            />
          ) : null}
        </SheetContent>
      </Sheet>
      {target ? (
        <PunchDialog
          action={action}
          open={dialogOpen}
          onOpenChange={setDialogOpen}
          employeeName={target.employeeName}
          employeeId={target.employeeId}
          monthOpen={target.closed === false}
          onReload={onReload}
        />
      ) : null}
    </>
  );
}
