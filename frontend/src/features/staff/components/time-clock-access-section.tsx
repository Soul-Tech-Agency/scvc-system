"use client";

import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatCalendarDate, formatDate } from "@/lib/formatters";

import type { Employee } from "../api/employees";
import {
  LINKED_ELSEWHERE,
  useReadEmployeeNow,
  type useReadAfterRelease,
  useReleaseTimeClock,
  useShowAccountName,
  useTimeClockAccess,
  type ShownAccount,
  type TimeClockAccess,
} from "../api/time-clock-access";
import { nameOf, phoneText } from "../lib/labels";
import { InfoLine, ProblemAlert, problemOf, type Problem } from "./dialog-parts";
import { TimeClockInviteDialog } from "./time-clock-invite-dialog";

const REFERENCE_MS = 10 * 60_000;
const NAME_EXPIRED = "O tempo para confirmar acabou. Toque em «Liberar o ponto» de novo.";

const BUTTON = "max-sm:w-full";

export function readyText(phone: string | null | undefined, readyFrom: string | null): string {
  const start = readyFrom ? `Pronto a partir de ${formatCalendarDate(readyFrom)}` : "Pronto para bater ponto";
  return phone ? `${start}, com o celular ${phoneText(phone)}.` : `${start}.`;
}

function stateText(access: TimeClockAccess): string | null {
  if (access.state === "invited") {
    return `Convidado em ${formatDate(access.invited_at)}, no celular ${phoneText(access.phone)}. Ainda não criou a conta.`;
  }
  if (access.state === "registered") return "Cadastrado. Falta você liberar o ponto.";
  return null;
}

function registerNotice(differs: TimeClockAccess["differs_from_register"], name: string): ReactNode {
  if (differs === null) return <InfoLine>{`O cadastro de ${name} não tem celular para comparar.`}</InfoLine>;
  if (!differs) return null;
  return (
    <ProblemAlert
      problem={{
        variant: "warning",
        message: `Este celular é diferente do que está no cadastro de ${name}. Confira com a pessoa antes de liberar.`,
      }}
    />
  );
}

export function TimeClockAccessSection({
  employee,
  onReleased,
  onLinked,
  onRefresh,
  giveAccess,
  children,
}: {
  employee: Employee;
  onReleased: ReturnType<typeof useReadAfterRelease>["onReleased"];
  onLinked: () => void;
  onRefresh: () => void;
  giveAccess: ReactNode;
  children: ReactNode;
}) {
  const access = useTimeClockAccess(employee.id, { enabled: true });
  const showName = useShowAccountName(employee.id);
  const linked = useRef(false);
  const release = useReleaseTimeClock(employee.id, {
    onReleased: (answer, refusal) => {
      linked.current = true;
      onReleased(answer, refusal);
    },
    onUnconfirmed: () => onReleased(LINKED_ELSEWHERE),
  });
  const [inviting, setInviting] = useState(false);
  const [account, setAccount] = useState<(ShownAccount & { until: number }) | null>(null);
  const [expired, setExpired] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);
  const stateId = useId();
  const releaseButton = useRef<HTMLButtonElement>(null);
  const name = nameOf(employee);
  const linkedElsewhere = access.data?.state === "ready" || access.data?.state === "not_a_member";
  const [linkProblem, setLinkProblem] = useState<string | null>(null);
  const readEmployee = useReadEmployeeNow(employee.id);
  const readState = access.refetch;
  const dialogOpen = useRef(false);
  const focusSection = useRef(onLinked);

  useEffect(() => {
    dialogOpen.current = inviting || account !== null;
    focusSection.current = onLinked;
  });

  const readLink = useCallback(async () => {
    setLinkProblem(null);
    onReleased(LINKED_ELSEWHERE);
    try {
      if ((await readEmployee()).user_id) {
        if (dialogOpen.current) focusSection.current();
        return;
      }
      await readState();
      setLinkProblem(errorMessage(null));
    } catch (error) {
      setLinkProblem(errorMessage(error));
    }
  }, [readEmployee, readState, onReleased]);

  useEffect(() => {
    if (!linkedElsewhere) return;
    const timer = window.setTimeout(() => void readLink(), 0);
    return () => window.clearTimeout(timer);
  }, [linkedElsewhere, readLink]);

  const until = account?.until;
  const releasing = release.isPending;
  useEffect(() => {
    if (until === undefined || releasing) return;
    const timer = window.setTimeout(() => {
      setAccount(null);
      setExpired(true);
    }, Math.max(0, until - Date.now()));
    return () => window.clearTimeout(timer);
  }, [until, releasing]);

  const readingName = showName.isPending;
  useEffect(() => {
    if (problem && !readingName) releaseButton.current?.focus();
  }, [problem, readingName]);

  if (access.isPending) return <Skeleton className="h-24" />;
  if (!access.data) {
    return (
      <div className="flex flex-col items-start gap-3">
        <ErrorAlert message={errorMessage(access.error)} onRetry={() => void access.refetch()} />
        {giveAccess}
      </div>
    );
  }

  const { state } = access.data;
  if (linkedElsewhere) {
    if (linkProblem === null) return <Skeleton className="h-24" />;
    return <ErrorAlert message={linkProblem} onRetry={() => void readLink()} />;
  }

  const text = stateText(access.data);
  const refresh = () => {
    setProblem(null);
    void access.refetch();
    onRefresh();
  };

  const askToRelease = async () => {
    setProblem(null);
    setExpired(false);
    try {
      const shown = await showName.mutateAsync();
      setAccount({ ...shown, until: Date.now() + REFERENCE_MS });
      showName.reset();
    } catch (error) {
      if (!isHandledByTheShell(error)) setProblem(problemOf(error));
    }
  };

  return (
    <div className="flex flex-col items-start gap-3">
      {problem ? <ProblemAlert problem={problem} onRefresh={refresh} /> : null}
      {expired && state === "registered" ? (
        <ProblemAlert problem={{ variant: "warning", message: NAME_EXPIRED }} />
      ) : null}
      <p id={stateId} role="status" aria-live="polite" className="empty:sr-only">
        {text}
      </p>
      {text ? null : children}
      <div className="flex w-full flex-col gap-2 sm:flex-row sm:flex-wrap sm:items-center">
        {state === "registered" ? (
          <PendingButton
            ref={releaseButton}
            type="button"
            pending={readingName}
            pendingLabel="Liberar o ponto"
            className={BUTTON}
            onClick={() => void askToRelease()}
          >
            Liberar o ponto
          </PendingButton>
        ) : null}
        <Button
          type="button"
          variant={state === "not_invited" ? "default" : "outline"}
          aria-describedby={stateId}
          className={BUTTON}
          onClick={() => setInviting(true)}
        >
          {state === "not_invited" ? "Convidar para bater o ponto" : "Convidar de novo"}
        </Button>
        {state === "registered" ? null : giveAccess}
      </div>
      <TimeClockInviteDialog
        employee={employee}
        invitedPhone={access.data.phone ?? null}
        open={inviting}
        onOpenChange={setInviting}
        onRefresh={refresh}
      />
      {account ? (
        <ConfirmDialog
          open
          onOpenChange={(open) => {
            if (!open) setAccount(null);
          }}
          title={`Liberar o ponto para ${name}?`}
          description={`A conta do celular ${phoneText(account.phone)} está no nome de ${account.name.replace(/\.$/, "")}. Confira se é a mesma pessoa. Ela vai ver só o que é dela.`}
          notice={registerNotice(access.data.differs_from_register, name)}
          noticeDescribes
          cancelLabel="Voltar"
          confirmLabel="É esta pessoa, liberar"
          variant="default"
          blockingCodes={{ conflict: null, employee_account_in_use: null }}
          onError={(error) => {
            if (isApiError(error) && error.status === 404) setAccount(null);
            void access.refetch();
          }}
          onConfirm={() => release.mutateAsync(account)}
          onCloseAutoFocus={(event) => {
            if (!linked.current) return;
            event.preventDefault();
            onLinked();
          }}
        />
      ) : null}
    </div>
  );
}
