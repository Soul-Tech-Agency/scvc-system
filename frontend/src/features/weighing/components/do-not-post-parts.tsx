"use client";

import { CircleAlert } from "lucide-react";
import Link from "next/link";
import { useEffect, type ReactNode, type Ref } from "react";
import type { FieldError as FormFieldError, UseFormRegisterReturn } from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { LINK_CLASS } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldLabel } from "@/components/ui/field";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { NETWORK_ERROR_CODE, errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { cn } from "@/lib/utils";

import type { CoveringExit, useCoveringExits } from "../api/do-not-post";
import { exitKindAndQuantity, exitLeftLine, exitMoveLine, exitWhenAndWho } from "../lib/do-not-post";
import { NETWORK_TEXT, REFRESH_LABEL, ticketHref } from "../lib/labels";
import { hasCode, isForbidden, isNotFound } from "../lib/page-errors";
import { DO_NOT_POST_MESSAGES } from "../schemas/do-not-post-schema";

export const CONFLICT_TEXT = "Este ticket mudou enquanto você olhava. Atualize e confira de novo.";
export const CONFIRM_LABEL = "Entendi e quero continuar";
export const LOAD_ERROR = "Não foi possível carregar as saídas.";
export const RETRY_LABEL = "Tentar de novo";
export const MOVEMENTS_PATH = "/estoque/movimentos";

export type Problem = { message: string; refresh: "stay" | "close" | null };

export function useExitHref() {
  const canSeeMovements = useCan("movement:read");
  const canSeeTickets = useCan("ticket:read");
  return (exit: Pick<CoveringExit, "covered_by" | "covered_by_id">): string | null => {
    if (exit.covered_by === "movement") return canSeeMovements ? `${MOVEMENTS_PATH}/${exit.covered_by_id}` : null;
    return canSeeTickets ? ticketHref(exit.covered_by_id) : null;
  };
}

export function NewTabLink({ href, children, className }: { href: string; children: ReactNode; className?: string }) {
  return (
    <Link
      href={href}
      target="_blank"
      rel="noopener"
      className={cn(LINK_CLASS, "inline-flex min-h-8 items-center max-md:min-h-11", className)}
    >
      <span>
        {children}
        <span className="sr-only"> (abre em outra aba)</span>
      </span>
    </Link>
  );
}

export function ExitText({ exit, id }: { exit: CoveringExit; id?: string }) {
  const left = exitLeftLine(exit);
  const move = exitMoveLine(exit);
  return (
    <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-sm wrap-anywhere">
      <span id={id ? `${id}-name` : undefined} className="flex flex-col gap-0.5">
        <span className="font-medium">{exitWhenAndWho(exit)}</span>
        <span className="text-muted-foreground tabular-nums">{exitKindAndQuantity(exit.covered_by, exit)}</span>
      </span>
      <span id={id ? `${id}-more` : undefined} className="flex flex-col gap-0.5 text-muted-foreground tabular-nums">
        {left ? <span>{left}</span> : null}
        {move ? <span>{move}</span> : null}
      </span>
    </span>
  );
}

export function SeeExit({ exit }: { exit: CoveringExit }) {
  const href = useExitHref()(exit);
  if (!href) return null;
  return (
    <NewTabLink href={href}>
      Ver<span className="sr-only">{` a saída de ${exitWhenAndWho(exit)}`}</span>
    </NewTabLink>
  );
}

export function ProblemAlert({ message, children }: { message: string; children?: ReactNode }) {
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{message}</p>
        {children}
      </AlertDescription>
    </Alert>
  );
}

export function RefreshButton({ onClick }: { onClick: () => void }) {
  return (
    <Button type="button" variant="outline" className="text-foreground" onClick={onClick}>
      {REFRESH_LABEL}
    </Button>
  );
}

export function ExitsUnavailable({
  exits,
  onRefreshAndClose,
}: {
  exits: ReturnType<typeof useCoveringExits>;
  onRefreshAndClose: () => void;
}) {
  if (exits.isPending) {
    return (
      <div role="status" aria-busy="true" className="flex flex-col gap-2">
        <span className="sr-only">Carregando…</span>
        {Array.from({ length: 3 }, (_, index) => (
          <Skeleton key={index} className="h-16" />
        ))}
      </div>
    );
  }
  if (isNotFound(exits.error) || hasCode(exits.error, "ticket_not_markable")) {
    return (
      <ProblemAlert message={errorMessage(exits.error)}>
        <RefreshButton onClick={onRefreshAndClose} />
      </ProblemAlert>
    );
  }
  return (
    <ProblemAlert message={LOAD_ERROR}>
      <Button type="button" variant="outline" className="text-foreground" onClick={() => void exits.refetch()}>
        {RETRY_LABEL}
      </Button>
    </ProblemAlert>
  );
}

export function NoExits({ text, hasMore }: { text: string; hasMore: boolean }) {
  const canSeeMovements = useCan("movement:read");
  return (
    <div role="status" className="flex flex-col items-start gap-2 text-sm">
      <p>{text}</p>
      {hasMore && canSeeMovements ? <NewTabLink href={MOVEMENTS_PATH}>Ver os movimentos</NewTabLink> : null}
    </div>
  );
}

export function problemOf(error: unknown): Problem | "forbidden" | null {
  if (isForbidden(error)) return "forbidden";
  if (hasCode(error, "conflict")) return { message: CONFLICT_TEXT, refresh: "stay" };
  if (isNotFound(error) || hasCode(error, "ticket_in_stock", "ticket_not_markable", "ticket_not_marked", "ticket_not_posted")) {
    return { message: errorMessage(error), refresh: "close" };
  }
  if (hasCode(error, NETWORK_ERROR_CODE)) return { message: NETWORK_TEXT, refresh: null };
  if (isApiError(error) && error.status === 422) return { message: error.message, refresh: null };
  if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
  return null;
}

export function isReasonRefused(error: unknown): boolean {
  return isApiError(error) && error.code === "invalid" && error.field === "reason";
}

export function ConfirmTick({
  id,
  ref,
  checked,
  missing,
  pending,
  onChange,
}: {
  id: string;
  ref: Ref<HTMLButtonElement>;
  checked: boolean;
  missing: boolean;
  pending: boolean;
  onChange: (checked: boolean) => void;
}) {
  const invalid = missing && !checked;
  return (
    <div className="flex flex-col gap-1">
      <Label htmlFor={id} className="min-h-11 font-normal">
        <Checkbox
          ref={ref}
          id={id}
          checked={checked}
          disabled={pending}
          aria-invalid={invalid || undefined}
          aria-describedby={invalid ? `${id}-error` : undefined}
          onCheckedChange={(next) => onChange(next === true)}
        />
        {CONFIRM_LABEL}
      </Label>
      {invalid ? <FieldErrorMessage id={`${id}-error`} message={DO_NOT_POST_MESSAGES.difference} /> : null}
    </div>
  );
}

export function DoNotPostReason({
  id,
  label = "Motivo",
  registered,
  error,
  pending,
}: {
  id: string;
  label?: string;
  registered: UseFormRegisterReturn;
  error: FormFieldError | undefined;
  pending: boolean;
}) {
  const refused = error?.type === "invalid";
  useEffect(() => {
    if (refused && !pending) document.getElementById(id)?.focus();
  }, [refused, pending, id]);
  return (
    <fieldset disabled={pending} className="flex min-w-0 flex-col">
      <Field data-invalid={error ? true : undefined}>
        <FieldLabel htmlFor={id}>{label}</FieldLabel>
        <Textarea
          {...registered}
          id={id}
          rows={3}
          autoComplete="off"
          aria-invalid={error ? true : undefined}
          aria-describedby={error ? `${id}-error` : undefined}
          className="min-h-11 max-md:text-base"
        />
        {error ? <FieldErrorMessage id={`${id}-error`} message={error.message} /> : null}
      </Field>
    </fieldset>
  );
}
