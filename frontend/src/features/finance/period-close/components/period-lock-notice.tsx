import { Lock } from "lucide-react";

import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { cn } from "@/lib/utils";

import { closeMonthPath } from "../lib/paths";
import { LOCK_TEXTS } from "../lib/texts";

export type PeriodLockNoticeProps = {
  scope: "account" | "month";
  month: string;
  accountName?: string;
  canReopen: boolean;
  variant?: "alert" | "inline";
  tone?: "info" | "destructive";
  className?: string;
};

function lockText(scope: "account" | "month", month: string, accountName: string | undefined): string {
  return scope === "account" ? LOCK_TEXTS.account(accountName ?? "", month) : LOCK_TEXTS.month(month);
}

export function PeriodLockNotice({
  scope,
  month,
  accountName,
  canReopen,
  variant = "alert",
  tone = "info",
  className,
}: PeriodLockNoticeProps) {
  if (variant === "inline") {
    return (
      <span className={cn("flex items-center gap-1 text-sm text-muted-foreground", className)}>
        <Lock aria-hidden="true" className="size-3.5 shrink-0" />
        {scope === "account" ? LOCK_TEXTS.inlineAccount : LOCK_TEXTS.inlineMonth}
      </span>
    );
  }
  return (
    <Alert variant={tone} role="status" className={className}>
      <Lock aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>{lockText(scope, month, accountName)}</p>
        {canReopen ? <TextLink href={closeMonthPath(month)}>{LOCK_TEXTS.goToClose}</TextLink> : null}
      </AlertDescription>
    </Alert>
  );
}
