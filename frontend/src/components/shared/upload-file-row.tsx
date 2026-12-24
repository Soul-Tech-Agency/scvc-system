"use client";

import {
  CircleAlert,
  CircleCheck,
  Clock,
  TriangleAlert,
  Upload,
  WifiOff,
  X,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { Spinner } from "@/components/ui/spinner";
import { formatFileSize, formatSentSize } from "@/lib/files";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { keptUntil, viewPercent, type UploadRowStatus, type UploadView } from "@/lib/upload-view";
import { cn } from "@/lib/utils";

const ICONS: Partial<Record<UploadRowStatus, { icon: LucideIcon; tone: string }>> = {
  waiting: { icon: Clock, tone: "text-muted-foreground" },
  sending: { icon: Upload, tone: "text-muted-foreground" },
  offline: { icon: WifiOff, tone: "text-muted-foreground" },
  interrupted: { icon: TriangleAlert, tone: "text-warning" },
  done: { icon: CircleCheck, tone: "text-success" },
  failed: { icon: CircleAlert, tone: "text-destructive" },
  refused: { icon: CircleAlert, tone: "text-destructive" },
};

const CANCELABLE: ReadonlySet<UploadRowStatus> = new Set<UploadRowStatus>([
  "checking",
  "sending",
  "retrying",
  "offline",
  "interrupted",
]);

const WITH_BAR: ReadonlySet<UploadRowStatus> = new Set<UploadRowStatus>([
  "sending",
  "retrying",
  "offline",
  "interrupted",
  "attaching",
]);

const WITH_DEADLINE: ReadonlySet<UploadRowStatus> = new Set<UploadRowStatus>([
  "sending",
  "retrying",
  "offline",
]);

export const PARTS_WORTH_ASKING = 2;

function stateText(view: UploadView): string {
  switch (view.status) {
    case "preparing":
      return UPLOAD_TEXTS.preparing;
    case "checking":
      return UPLOAD_TEXTS.checking;
    case "waiting":
      return view.message ?? UPLOAD_TEXTS.waiting;
    case "sending":
      return UPLOAD_TEXTS.sending(viewPercent(view));
    case "retrying":
      return view.retry ? UPLOAD_TEXTS.retrying(view.retry.attempt, view.retry.of) : UPLOAD_TEXTS.checking;
    case "offline":
      return UPLOAD_TEXTS.offline;
    case "attaching":
      return view.message ?? UPLOAD_TEXTS.attaching;
    case "done":
      return UPLOAD_TEXTS.done;
    case "canceling":
      return UPLOAD_TEXTS.canceling;
    case "failed":
      return view.message ? `${UPLOAD_TEXTS.notSent} ${view.message}` : UPLOAD_TEXTS.notSent;
    case "interrupted":
    case "refused":
      return view.message ?? UPLOAD_TEXTS.notSent;
  }
}

function useWaitOver(from: number | null): boolean {
  const [overFor, setOverFor] = useState<number | null>(null);
  useEffect(() => {
    if (from === null) return;
    const timer = window.setTimeout(() => setOverFor(from), Math.max(0, from - Date.now()));
    return () => window.clearTimeout(timer);
  }, [from]);
  return from === null || overFor === from;
}

export type UploadFileRowProps = {
  name: string;
  kindLabel: string;
  view: UploadView;
  as?: "li" | "div";
  onRetry?: () => void;
  onRestart?: () => void;
  onCancel?: () => unknown;
  onRemove?: () => void;
  onAsking?: (asking: boolean) => void;
  focusCancel?: boolean;
  children?: ReactNode;
};

function nextFocus(row: HTMLElement | null): () => void {
  const sibling = row?.nextElementSibling ?? row?.previousElementSibling ?? null;
  const host = row?.closest<HTMLElement>("[data-upload-host], [role='dialog'], form") ?? null;
  const focusable = "button:not([disabled]), input:not([disabled]):not([tabindex='-1'])";
  return () => {
    const active = document.activeElement;
    if (active && active !== document.body && active !== row && !row?.contains(active)) return;
    const target = sibling?.querySelector<HTMLElement>(focusable) ?? host?.querySelector<HTMLElement>(focusable);
    target?.focus();
  };
}

export function UploadFileRow({
  name,
  kindLabel,
  view,
  as: Root = "li",
  onRetry,
  onRestart,
  onCancel,
  onRemove,
  onAsking,
  focusCancel = false,
  children,
}: UploadFileRowProps) {
  const row = useRef<HTMLElement | null>(null);
  const cancelButton = useRef<HTMLButtonElement>(null);
  const refocus = useRef(focusCancel);
  const cancelFocused = useRef(false);
  const [asking, setAsking] = useState(false);
  const waitOver = useWaitOver(view.retryFrom);
  const { status } = view;
  const percent = viewPercent(view);
  const until = keptUntil(view);
  const look = ICONS[status];
  const Icon = look?.icon;
  const showBar = WITH_BAR.has(status) && view.partsReceived > 0;
  const canCancel =
    onCancel !== undefined && (CANCELABLE.has(status) || (status === "waiting" && view.uploadId !== null));
  const canRemove =
    onRemove !== undefined &&
    (status === "failed" || status === "refused" || (status === "waiting" && view.uploadId === null));
  const canAsk = asking && canCancel;

  useLayoutEffect(() => {
    if (canCancel || !cancelFocused.current) return;
    cancelFocused.current = false;
    const active = document.activeElement;
    if (!active || active === document.body) row.current?.focus();
  }, [canCancel]);

  useEffect(() => {
    if (!canAsk || !onAsking) return;
    onAsking(true);
    return () => onAsking(false);
  }, [canAsk, onAsking]);

  useEffect(() => {
    if (!refocus.current || !cancelButton.current) return;
    refocus.current = false;
    cancelButton.current.focus();
  }, [status]);

  const cancel = async () => {
    const focusNext = nextFocus(row.current);
    await onCancel?.();
    window.setTimeout(focusNext, 0);
  };

  const again = (action: (() => void) | undefined) => {
    refocus.current = true;
    action?.();
  };

  const hasButtons = canCancel || canRemove || view.action !== null;

  return (
    <Root
      ref={(node: HTMLElement | null) => {
        row.current = node;
      }}
      tabIndex={-1}
      className="flex min-w-0 flex-col gap-2 rounded-md border p-3 outline-none focus-visible:ring-2 focus-visible:ring-ring"
      data-upload-status={status}
    >
      <div className="flex items-start gap-3">
        {Icon ? (
          <Icon aria-hidden="true" className={cn("mt-0.5 size-6 shrink-0", look.tone)} />
        ) : (
          <Spinner aria-hidden="true" role={undefined} aria-label={undefined} className="mt-0.5 size-6 shrink-0" />
        )}
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <p className="truncate font-medium" title={name}>
            {name}
          </p>
          <p className="text-sm text-muted-foreground tabular-nums">{`${kindLabel} · ${formatFileSize(view.sizeBytes)}`}</p>
          {view.resumedFrom !== null && status === "sending" ? (
            <p className="text-sm text-muted-foreground wrap-anywhere">{UPLOAD_TEXTS.resumed(name, view.resumedFrom)}</p>
          ) : null}
          {showBar ? (
            <Progress
              value={percent}
              aria-hidden="true"
              className="h-2 *:data-[slot=progress-indicator]:motion-reduce:transition-none"
            />
          ) : null}
          <div className="flex flex-wrap items-baseline justify-between gap-x-3 text-sm">
            <p
              className={cn(
                "min-w-0 wrap-anywhere",
                status === "interrupted" && "font-medium",
                (status === "failed" || status === "refused") && "text-destructive",
              )}
            >
              {stateText(view)}
            </p>
            {status === "sending" ? (
              <p className="ml-auto text-muted-foreground tabular-nums">
                {formatSentSize(view.receivedBytes, view.sizeBytes)}
              </p>
            ) : null}
          </div>
          {view.hint ? <p className="text-sm text-muted-foreground">{view.hint}</p> : null}
          {until && WITH_DEADLINE.has(status) ? (
            <p className="text-xs text-muted-foreground">{UPLOAD_TEXTS.deadline(until)}</p>
          ) : null}
          {view.action === "retry" && !waitOver ? (
            <p className="text-sm text-muted-foreground">{UPLOAD_TEXTS.waitAMinute}</p>
          ) : null}
          {children}
        </div>
      </div>
      {hasButtons ? (
        <div className="flex flex-col gap-2 md:flex-row md:flex-wrap md:justify-end">
          {view.action === "retry" && onRetry ? (
            <Button
              type="button"
              size="sm"
              className="max-md:h-11"
              disabled={!waitOver}
              aria-label={UPLOAD_TEXTS.retryNamed(name)}
              onClick={() => again(onRetry)}
            >
              {UPLOAD_TEXTS.retry}
            </Button>
          ) : null}
          {view.action === "restart" && onRestart ? (
            <Button
              type="button"
              size="sm"
              className="max-md:h-11"
              aria-label={UPLOAD_TEXTS.restartNamed(name)}
              onClick={() => again(onRestart)}
            >
              {UPLOAD_TEXTS.restart}
            </Button>
          ) : null}
          {canCancel ? (
            <Button
              ref={cancelButton}
              type="button"
              variant={status === "interrupted" ? "outline" : "ghost"}
              size="sm"
              className="max-md:h-11"
              aria-label={UPLOAD_TEXTS.cancelNamed(name)}
              onFocus={() => {
                cancelFocused.current = true;
              }}
              onBlur={() => {
                cancelFocused.current = false;
              }}
              onClick={() => {
                if (view.partsReceived >= PARTS_WORTH_ASKING) setAsking(true);
                else void cancel();
              }}
            >
              <X aria-hidden="true" data-icon="inline-start" />
              {UPLOAD_TEXTS.cancel}
            </Button>
          ) : null}
          {canRemove ? (
            <Button
              type="button"
              variant="ghost"
              size="sm"
              className="max-md:h-11"
              aria-label={`${UPLOAD_TEXTS.remove}: ${name}`}
              onClick={() => {
                const focusNext = nextFocus(row.current);
                onRemove?.();
                window.setTimeout(focusNext, 0);
              }}
            >
              {UPLOAD_TEXTS.remove}
            </Button>
          ) : null}
        </div>
      ) : null}
      <ConfirmDialog
        open={canAsk}
        onOpenChange={setAsking}
        title={UPLOAD_TEXTS.cancelTitle}
        description={UPLOAD_TEXTS.cancelBody(name)}
        confirmLabel={UPLOAD_TEXTS.cancel}
        cancelLabel={UPLOAD_TEXTS.back}
        onConfirm={() => {
          setAsking(false);
          void cancel();
        }}
      />
    </Root>
  );
}
