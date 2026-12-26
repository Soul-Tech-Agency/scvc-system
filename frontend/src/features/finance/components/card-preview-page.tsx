"use client";

import { CreditCard, Info } from "lucide-react";
import Link from "next/link";
import { useEffect, useState } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useIsOwner } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";

import { useCalculateCardAccount, useCardAccountsPreview } from "../api/card-accounts";
import { CARD_PREVIEW_TEXTS as TEXTS, todayText } from "../lib/card-preview-texts";
import { isForbidden } from "../lib/page-errors";
import { FINANCE_PATHS } from "../lib/paths";
import { CardPreviewAccount } from "./card-preview-account";

const SLOW_AFTER_MS = 5_000;

function ReadingCards() {
  const [slow, setSlow] = useState(false);

  useEffect(() => {
    const timer = setTimeout(() => setSlow(true), SLOW_AFTER_MS);
    return () => clearTimeout(timer);
  }, []);

  return (
    <div className="flex flex-col gap-6">
      <p role="status" className={slow ? "text-muted-foreground" : "sr-only"}>
        {slow ? TEXTS.slow : "Carregando…"}
      </p>
      <Skeleton className="h-64 rounded-xl" />
      <Skeleton className="h-64 rounded-xl" />
    </div>
  );
}

function CardAccounts({ companyId }: { companyId: string | undefined }) {
  const preview = useCardAccountsPreview(companyId);
  const calculate = useCalculateCardAccount(companyId);

  if (isForbidden(preview.error) || isForbidden(calculate.error)) {
    return <ForbiddenState description={TEXTS.forbidden} />;
  }

  const accounts = preview.data?.accounts;
  return (
    <div className="flex flex-col">
      <PageHeader
        title={TEXTS.title}
        breadcrumb={
          <PageBreadcrumb trail={[{ label: TEXTS.crumb, href: FINANCE_PATHS.accounts }]} current={TEXTS.title} />
        }
      />
      <div className="flex max-w-3xl flex-col gap-6">
        <Alert variant="info" role="note">
          <Info aria-hidden="true" />
          <AlertDescription>
            <p>{TEXTS.onlyReads}</p>
            <p>{TEXTS.lostOnLeave}</p>
          </AlertDescription>
        </Alert>
        {preview.isError ? <ErrorAlert message={TEXTS.loadError} onRetry={() => void preview.refetch()} /> : null}
        {preview.isPending ? <ReadingCards /> : null}
        {accounts?.length === 0 ? (
          <EmptyState
            icon={CreditCard}
            title={TEXTS.emptyTitle}
            description={TEXTS.emptyDescription}
            action={
              <Button asChild>
                <Link href={FINANCE_PATHS.accounts}>{TEXTS.emptyAction}</Link>
              </Button>
            }
          />
        ) : null}
        {preview.data && accounts && accounts.length > 0 ? (
          <>
            <div className="flex flex-col gap-1">
              <p className="tabular-nums">{todayText(preview.data.accounts_balance, preview.data.open_payables)}</p>
              {accounts.length > 1 ? <p className="text-muted-foreground">{TEXTS.sameCard}</p> : null}
            </div>
            {accounts.map((account) => (
              <CardPreviewAccount
                key={account.account_id}
                account={account}
                accountsBalance={preview.data.accounts_balance}
                openPayables={preview.data.open_payables}
                companyId={companyId}
                busy={calculate.isPending}
                pending={calculate.isPending && calculate.variables.account_id === account.account_id}
                onCalculate={(answer) => calculate.mutateAsync(answer)}
                onRefresh={async () => {
                  await preview.refetch();
                  focusPageHeading();
                }}
              />
            ))}
          </>
        ) : null}
      </div>
    </div>
  );
}

export function CardPreviewPage() {
  const companyId = useActiveCompany()?.company.id;
  return useIsOwner() ? (
    <CardAccounts key={companyId} companyId={companyId} />
  ) : (
    <ForbiddenState description={TEXTS.forbidden} />
  );
}
