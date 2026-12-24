"use client";

import { useRef, useState, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage, isHandledByTheShell } from "@/lib/api/api-error";
import { formatCalendarDate, formatDate, formatPhone } from "@/lib/formatters";

import type { Employee } from "../api/employees";
import {
  useReleaseTimeClock,
  useShowAccountName,
  useTimeClockAccess,
  type ShownAccount,
  type TimeClockAccess,
} from "../api/time-clock-access";
import { nameOf } from "../lib/labels";
import { ProblemAlert, problemOf, type Problem } from "./dialog-parts";
import { TimeClockInviteDialog } from "./time-clock-invite-dialog";

const BUTTON = "max-sm:h-11 max-sm:w-full";

export function readyText(phone: string | null | undefined, readyFrom: string | null): string {
  const start = readyFrom ? `Pronto a partir de ${formatCalendarDate(readyFrom)}` : "Pronto para bater ponto";
  return phone ? `${start}, com o celular ${formatPhone(phone)}.` : `${start}.`;
}

function stateText(access: TimeClockAccess): string | null {
  if (access.state === "invited") {
    return `Convidado em ${formatDate(access.invited_at)}, no celular ${formatPhone(access.phone)}. Ainda não criou a conta.`;
  }
  if (access.state === "registered") return "Cadastrado. Falta você liberar o ponto.";
  if (access.state === "ready") return readyText(access.phone, access.ready_from ?? null);
  return null;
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
  onReleased: (access: TimeClockAccess) => void;
  onLinked: () => void;
  onRefresh: () => void;
  giveAccess: ReactNode;
  children: ReactNode;
}) {
  const access = useTimeClockAccess(employee.id, { enabled: true });
  const showName = useShowAccountName(employee.id);
  const linked = useRef(false);
  const release = useReleaseTimeClock(employee.id, (answer) => {
    linked.current = true;
    onReleased(answer);
  });
  const [inviting, setInviting] = useState(false);
  const [account, setAccount] = useState<ShownAccount | null>(null);
  const [releasing, setReleasing] = useState(false);
  const [problem, setProblem] = useState<Problem | null>(null);
  const name = nameOf(employee);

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
  const text = stateText(access.data);
  const refresh = () => {
    setProblem(null);
    void access.refetch();
    onRefresh();
  };

  const askToRelease = async () => {
    setProblem(null);
    try {
      setAccount(await showName.mutateAsync());
      setReleasing(true);
    } catch (error) {
      if (!isHandledByTheShell(error)) setProblem(problemOf(error));
    }
  };

  return (
    <div className="flex flex-col items-start gap-3">
      {problem ? <ProblemAlert problem={problem} onRefresh={refresh} /> : null}
      {text ? <p>{text}</p> : children}
      {state === "ready" ? null : (
        <div className="flex w-full flex-col gap-2 sm:flex-row sm:flex-wrap sm:items-center">
          {state === "registered" ? (
            <PendingButton
              type="button"
              pending={showName.isPending}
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
            className={BUTTON}
            onClick={() => setInviting(true)}
          >
            {state === "not_invited" ? "Convidar para bater o ponto" : "Convidar de novo"}
          </Button>
          {state === "registered" ? null : giveAccess}
        </div>
      )}
      <TimeClockInviteDialog
        employee={employee}
        invitedPhone={access.data.phone ?? null}
        open={inviting}
        onOpenChange={setInviting}
        onRefresh={refresh}
      />
      <ConfirmDialog
        open={releasing}
        onOpenChange={setReleasing}
        title={`Liberar o ponto para ${name}?`}
        description={`A conta do celular ${formatPhone(account?.phone)} está no nome de ${account?.name.replace(/\.$/, "") ?? ""}. Confira se é a mesma pessoa. Ela vai ver só o que é dela.`}
        cancelLabel="Voltar"
        confirmLabel="É esta pessoa, liberar"
        variant="default"
        blockingCodes={{ conflict: null, employee_account_in_use: null }}
        onError={() => void access.refetch()}
        onConfirm={() => release.mutateAsync(account?.reference ?? "")}
        onCloseAutoFocus={(event) => {
          if (!linked.current) return;
          event.preventDefault();
          onLinked();
        }}
      />
    </div>
  );
}
