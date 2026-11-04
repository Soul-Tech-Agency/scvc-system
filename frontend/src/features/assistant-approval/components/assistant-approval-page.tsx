"use client";

import { CircleAlert, CircleCheck, CircleX, Info, TriangleAlert } from "lucide-react";
import { useSearchParams } from "next/navigation";
import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatDateTimeText } from "@/lib/formatters";
import { useOnlineStatus } from "@/lib/use-online-status";

import { NOT_AWAITING_CODE, useApproval, useDecideApproval, type Approval } from "../api/approval";

export const APPROVAL_TITLE = "Aprovar pedido do assistente";
export const PRODUCTION_WARNING =
  "Esta nota é de produção: ela tem valor fiscal e vai para a SEFAZ. Confira o cliente, os itens e o total.";
export const APPROVED_TEXT = "Aprovado. Volte à conversa e peça ao assistente para continuar.";
export const REFUSED_TEXT = "Recusado. Nada foi enviado.";
export const EXPIRED_TEXT = "Este pedido expirou. Peça ao assistente uma nova prévia.";
export const DECIDED_TEXT = "Este pedido já foi decidido.";
export const NOT_FOUND_TITLE = "Pedido não encontrado";
export const NOT_FOUND_TEXT = "Este pedido não existe ou não é seu. Peça ao assistente uma nova prévia.";
export const REFUSE_TITLE = "Recusar este pedido?";
export const REFUSE_TEXT = "Nada será enviado. Para fazer isso depois, peça ao assistente uma nova prévia.";

type Decision = "approved" | "refused";

export function requestLine(approval: Pick<Approval, "client_name">): string {
  return `O assistente conectado (${approval.client_name}) pediu para fazer isto:`;
}

export function companyLine(approval: Pick<Approval, "company_name">): string {
  return `Em ${approval.company_name}`;
}

function ApprovalCard({ children }: { children: ReactNode }) {
  return (
    <div className="mx-auto flex w-full max-w-md flex-col gap-6 sm:rounded-xl sm:border sm:p-6">
      {children}
    </div>
  );
}

function Heading({ children }: { children: ReactNode }) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  return (
    <h1 ref={heading} tabIndex={-1} className="text-xl font-semibold outline-none">
      {children}
    </h1>
  );
}

const subscribeToNothing = () => () => undefined;

function SystemHost() {
  const host = useSyncExternalStore(
    subscribeToNothing,
    () => window.location.host,
    () => "",
  );
  return <p className="text-sm text-muted-foreground wrap-anywhere">Endereço: {host}</p>;
}

function ApprovalSkeleton() {
  return (
    <ApprovalCard>
      <div role="status" aria-busy="true" className="flex flex-col gap-4">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-7 w-3/4" />
        <Skeleton className="h-5" />
        <Skeleton className="h-24" />
        <Skeleton className="h-16" />
        <div className="flex gap-3">
          <Skeleton className="h-10 flex-1" />
          <Skeleton className="h-10 flex-1" />
        </div>
      </div>
    </ApprovalCard>
  );
}

function NotFound() {
  return (
    <ApprovalCard>
      <Heading>{APPROVAL_TITLE}</Heading>
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertTitle>{NOT_FOUND_TITLE}</AlertTitle>
        <AlertDescription>{NOT_FOUND_TEXT}</AlertDescription>
      </Alert>
    </ApprovalCard>
  );
}

function Result({ variant, children }: { variant: "success" | "info" | "warning"; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => box.current?.focus(), []);
  const Icon = variant === "success" ? CircleCheck : variant === "warning" ? CircleX : Info;
  return (
    <div ref={box} tabIndex={-1} role="status" className="outline-none">
      <Alert variant={variant}>
        <Icon aria-hidden="true" />
        <AlertDescription>{children}</AlertDescription>
      </Alert>
    </div>
  );
}

function Summary({ approval }: { approval: Approval }) {
  return (
    <>
      <p className="font-medium wrap-anywhere">{companyLine(approval)}</p>
      <p>{requestLine(approval)}</p>
      {approval.summary.map((lines, block) => (
        <ul
          key={`${block}-${lines.join("|")}`}
          className="flex flex-col gap-1 rounded-md border bg-muted/40 p-3 text-sm wrap-anywhere"
        >
          {lines.map((line, index) => (
            <li key={`${index}-${line}`}>{String(line)}</li>
          ))}
        </ul>
      ))}
    </>
  );
}

function resultOf(state: Approval["state"], decision: Decision | null) {
  if (decision === "approved" || state === "approved") return { variant: "success", text: APPROVED_TEXT } as const;
  if (decision === "refused" || state === "refused") return { variant: "warning", text: REFUSED_TEXT } as const;
  if (state === "expired") return { variant: "info", text: EXPIRED_TEXT } as const;
  if (state === "used") return { variant: "info", text: DECIDED_TEXT } as const;
  return null;
}

function Decide({ approval, id }: { approval: Approval; id: string }) {
  const online = useOnlineStatus();
  const { approve, refuse, refresh } = useDecideApproval(id);
  const [decision, setDecision] = useState<Decision | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const [refusing, setRefusing] = useState(false);
  const busy = approve.isPending || refuse.isPending;
  const result = resultOf(approval.state, decision);

  const handleFailure = async (error: unknown) => {
    if (isApiError(error) && error.code === NOT_AWAITING_CODE) {
      await refresh();
      return;
    }
    if (isHandledByTheShell(error)) return;
    setFailure(errorMessage(error));
  };

  const handleApprove = async () => {
    if (busy) return;
    setFailure(null);
    try {
      await approve.mutateAsync();
      setDecision("approved");
    } catch (error) {
      await handleFailure(error);
    }
  };

  const handleRefuse = async () => {
    setFailure(null);
    try {
      await refuse.mutateAsync();
      setDecision("refused");
    } catch (error) {
      if (isApiError(error) && error.code === NOT_AWAITING_CODE) {
        await refresh();
        return;
      }
      throw error;
    }
  };

  return (
    <ApprovalCard>
      <div className="flex flex-col gap-1">
        <Heading>{APPROVAL_TITLE}</Heading>
        <SystemHost />
      </div>
      <Summary approval={approval} />
      {result ? (
        <Result variant={result.variant}>{result.text}</Result>
      ) : (
        <>
          <Alert variant="warning" role="group" aria-label="Aviso">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>{PRODUCTION_WARNING}</AlertDescription>
          </Alert>
          <p className="text-sm text-muted-foreground">Vale até {formatDateTimeText(approval.expires_at)}.</p>
          <div aria-live="polite">
            {failure ? (
              <Alert variant="destructive" role="alert">
                <CircleAlert aria-hidden="true" />
                <AlertDescription>{failure}</AlertDescription>
              </Alert>
            ) : null}
          </div>
          <div className="flex flex-col-reverse gap-3 sm:flex-row sm:justify-between">
            <PendingButton
              type="button"
              variant="outline"
              pending={refuse.isPending}
              pendingLabel="Recusando…"
              disabled={busy}
              className="max-sm:h-11"
              onClick={() => setRefusing(true)}
            >
              Recusar
            </PendingButton>
            <PendingButton
              type="button"
              pending={approve.isPending}
              pendingLabel="Aprovando…"
              disabled={busy || !online}
              className="max-sm:h-11"
              onClick={() => void handleApprove()}
            >
              Aprovar
            </PendingButton>
          </div>
          <ConfirmDialog
            open={refusing}
            onOpenChange={setRefusing}
            title={REFUSE_TITLE}
            description={REFUSE_TEXT}
            confirmLabel="Recusar"
            pendingLabel="Recusando…"
            cancelLabel="Voltar"
            variant="destructive"
            onConfirm={handleRefuse}
          />
        </>
      )}
    </ApprovalCard>
  );
}

function LoadedApproval({ id }: { id: string }) {
  const approval = useApproval(id);
  if (approval.isPending) return <ApprovalSkeleton />;
  if (isApiError(approval.error) && approval.error.status === 404) return <NotFound />;
  if (!approval.data || approval.isRefetchError) {
    return (
      <ApprovalCard>
        <Heading>{APPROVAL_TITLE}</Heading>
        <ErrorAlert message={errorMessage(approval.error)} onRetry={() => void approval.refetch()} />
      </ApprovalCard>
    );
  }
  return <Decide approval={approval.data} id={id} />;
}

export function AssistantApprovalPage() {
  const id = useSearchParams().get("c");
  if (!id) return <NotFound />;
  return <LoadedApproval key={id} id={id} />;
}
