"use client";

import { useQueryClient } from "@tanstack/react-query";
import { Building2, CreditCard, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Spinner } from "@/components/ui/spinner";
import { Switch } from "@/components/ui/switch";
import { useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";

import { useAccounts, type Account } from "../../api/accounts";
import { AccountKindBadge } from "../../components/finance-badges";
import { CARD_TEXTS } from "../../lib/card-texts";
import { CREDIT_CARDS_OFFERED } from "../../lib/credit-cards";
import { isForbidden, isNotFound } from "../../lib/page-errors";
import { FINANCE_PATHS } from "../../lib/paths";
import {
  SHARING_KEY,
  useOfferAccount,
  useRemoveLink,
  useSharingLinks,
  useWithdrawOffer,
  type SharingLink,
} from "../api/shared-accounts";
import {
  RECEIVED_NOTE,
  SHARED_ACCOUNTS_TEXTS as TEXTS,
  UNDO_DESCRIPTION,
  linkedAt,
  linkedToast,
  offerHeading,
  offerHelp,
  offeredToast,
  receivedEmpty,
  receivedHeading,
  switchName,
  undoTitle,
  withdrawnToast,
} from "../texts";
import { DifferingBalances } from "./differing-balances";
import { LinkCompanyDialog } from "./link-company-dialog";

const TRAIL = [{ label: "Contas e caixa", href: FINANCE_PATHS.accounts }] as const;

function OfferRow({
  account,
  other,
  checked,
  disabled,
  pending,
  onToggle,
}: {
  account: Account;
  other: string;
  checked: boolean;
  disabled: boolean;
  pending: boolean;
  onToggle: (on: boolean) => void;
}) {
  const id = `offer-${account.id}`;
  return (
    <li aria-busy={pending || undefined} className="flex min-h-11 items-center justify-between gap-3">
      <label htmlFor={id} className="flex min-w-0 flex-1 flex-wrap items-center gap-2 py-2">
        <span className="wrap-anywhere">{account.name}</span>
        {account.has_bills ? (
          <StatusBadge variant="outline" icon={CreditCard} label={CARD_TEXTS.credit} />
        ) : (
          <AccountKindBadge kind={account.kind} />
        )}
      </label>
      <span className="flex items-center gap-2">
        {pending ? <Spinner aria-hidden="true" role={undefined} aria-label={undefined} /> : null}
        <Switch
          id={id}
          aria-label={switchName(account.name, other)}
          checked={checked}
          disabled={disabled || pending}
          onCheckedChange={onToggle}
        />
      </span>
    </li>
  );
}

function LinkCard({
  link,
  accounts,
  accountsLoaded,
  onUndo,
}: {
  link: SharingLink;
  accounts: Account[];
  accountsLoaded: boolean;
  onUndo: () => void;
}) {
  const queryClient = useQueryClient();
  const offer = useOfferAccount();
  const withdraw = useWithdrawOffer();
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set());
  const other = link.other_company.name;
  const offered = new Set(link.offered_by_us.map((row) => row.account_id));
  const offerable = accounts.filter(
    (account) => CREDIT_CARDS_OFFERED || !account.has_bills || offered.has(account.id),
  );
  const helpId = `offer-help-${link.id}`;

  const settle = (accountId: string, busy: boolean) =>
    setPending((current) => {
      const next = new Set(current);
      if (busy) next.add(accountId);
      else next.delete(accountId);
      return next;
    });

  const reload = () => void queryClient.invalidateQueries({ queryKey: SHARING_KEY });

  const fail = (error: unknown) => {
    if (isApiError(error) && error.code === "account_already_offered") {
      reload();
      return;
    }
    if (isApiError(error) && error.code === "link_owner_not_shared") {
      notify.error(error.message);
      reload();
      return;
    }
    if (isNotFound(error)) {
      notify.error(TEXTS.goneOffer);
      reload();
      return;
    }
    if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
  };

  const toggle = async (account: Account, on: boolean) => {
    settle(account.id, true);
    try {
      if (on) {
        await offer.mutateAsync({ linkId: link.id, accountId: account.id });
        notify.success(offeredToast(other, account.name));
      } else {
        await withdraw.mutateAsync({ linkId: link.id, accountId: account.id });
        notify.success(withdrawnToast(other, account.name));
      }
    } catch (error) {
      fail(error);
    } finally {
      settle(account.id, false);
    }
  };

  return (
    <Card data-link-id={link.id} role="region" aria-labelledby={`link-${link.id}`}>
      <CardHeader className="flex flex-col gap-1 sm:flex-row sm:items-center sm:justify-between">
        <CardTitle
          id={`link-${link.id}`}
          role="heading"
          aria-level={2}
          tabIndex={-1}
          className="flex items-center gap-2 text-lg"
        >
          <Building2 aria-hidden="true" className="size-5 shrink-0" />
          <span className="wrap-anywhere">{other}</span>
        </CardTitle>
        <p className="text-sm text-muted-foreground">{linkedAt(formatDate(link.created_at))}</p>
      </CardHeader>
      <CardContent className="flex flex-col gap-6">
        {link.shared_owner ? null : (
          <Alert variant="warning">
            <TriangleAlert aria-hidden="true" />
            <AlertTitle>{TEXTS.sharedOwnerTitle}</AlertTitle>
            <AlertDescription>{TEXTS.sharedOwnerText}</AlertDescription>
          </Alert>
        )}
        <section aria-labelledby={`${helpId}-h`} className="flex flex-col gap-2">
          <h3 id={`${helpId}-h`} className="font-medium">
            {offerHeading(other)}
          </h3>
          <p id={helpId} className="text-sm text-muted-foreground">
            {offerHelp(other)}
          </p>
          {accountsLoaded && offerable.length === 0 ? (
            <p className="text-sm">
              {TEXTS.noAccounts}{" "}
              <Link href={FINANCE_PATHS.newAccount} className="underline underline-offset-4">
                {TEXTS.registerAccount}
              </Link>
            </p>
          ) : (
            <ul aria-describedby={helpId} className="flex flex-col">
              {offerable.map((account) => {
                const on = offered.has(account.id);
                return (
                  <OfferRow
                    key={account.id}
                    account={account}
                    other={other}
                    checked={on}
                    disabled={!link.shared_owner && !on}
                    pending={pending.has(account.id)}
                    onToggle={(next) => void toggle(account, next)}
                  />
                );
              })}
            </ul>
          )}
        </section>
        <section aria-labelledby={`${helpId}-r`} className="flex flex-col gap-2">
          <h3 id={`${helpId}-r`} className="font-medium">
            {receivedHeading(other)}
          </h3>
          {link.offered_to_us.length === 0 ? (
            <p className="text-sm text-muted-foreground">{receivedEmpty(other)}</p>
          ) : (
            <>
              <ul className="flex flex-col gap-1">
                {link.offered_to_us.map((row) => (
                  <li key={row.account_id}>{row.account_name}</li>
                ))}
              </ul>
              <p className="text-sm text-muted-foreground">{RECEIVED_NOTE}</p>
            </>
          )}
        </section>
        <div className="flex max-sm:flex-col sm:justify-end">
          <Button type="button" variant="destructive" onClick={onUndo}>
            {TEXTS.undo}
          </Button>
        </div>
      </CardContent>
    </Card>
  );
}

function SharedAccountsContent() {
  const links = useSharingLinks();
  const linksError = usePageError(links);
  const accounts = useAccounts();
  const remove = useRemoveLink();
  const [linking, setLinking] = useState(false);
  const [undoing, setUndoing] = useState<SharingLink | null>(null);
  const [undone, setUndone] = useState(false);
  const focusLinkId = useRef<string | null>(null);

  if (isForbidden(linksError)) return <ForbiddenState />;

  const rows = links.data ?? [];
  const own = accounts.data?.data ?? [];

  const focusNewCard = (event: Event) => {
    const id = focusLinkId.current;
    if (!id) return;
    focusLinkId.current = null;
    event.preventDefault();
    const card = document.querySelector<HTMLElement>(`[data-link-id="${id}"]`);
    (card?.querySelector<HTMLElement>("[role='switch']") ?? card?.querySelector<HTMLElement>("[role='heading']"))?.focus();
  };

  const linkButton = (
    <Button type="button" onClick={() => setLinking(true)}>
      {TEXTS.link}
    </Button>
  );

  return (
    <div className="flex max-w-3xl flex-col">
      <PageHeader
        title={TEXTS.title}
        description={TEXTS.intro}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={TEXTS.title} />}
        primaryAction={linkButton}
      />
      {links.isPending ? (
        <LoadingState rows={3} mobileRows={3} />
      ) : links.isError ? (
        <ErrorAlert message={errorMessage(links.error)} onRetry={() => void links.refetch()} />
      ) : rows.length === 0 ? (
        <EmptyState
          icon={Building2}
          title={TEXTS.emptyTitle}
          description={TEXTS.emptyDescription}
          action={linkButton}
        />
      ) : (
        <div className="flex flex-col gap-4">
          {rows.map((link) => (
            <LinkCard
              key={link.id}
              link={link}
              accounts={own}
              accountsLoaded={accounts.data !== undefined}
              onUndo={() => {
                setUndone(false);
                setUndoing(link);
              }}
            />
          ))}
        </div>
      )}
      <DifferingBalances />
      <LinkCompanyDialog
        open={linking}
        onOpenChange={setLinking}
        onCloseAutoFocus={focusNewCard}
        onLinked={(link) => {
          focusLinkId.current = link.id;
          setLinking(false);
          notify.success(linkedToast(link.other_company.name));
        }}
      />
      <ConfirmDialog
        open={undoing !== null}
        onOpenChange={(next) => {
          if (!next) setUndoing(null);
        }}
        title={undoing ? undoTitle(undoing.other_company.name) : ""}
        description={UNDO_DESCRIPTION}
        confirmLabel={TEXTS.undo}
        pendingLabel={TEXTS.undoPending}
        onConfirm={async () => {
          if (!undoing) return;
          try {
            await remove.mutateAsync(undoing.id);
          } catch (error) {
            if (!isNotFound(error)) throw error;
            void links.refetch();
          }
          setUndone(true);
          notify.success(TEXTS.undone);
        }}
        onCloseAutoFocus={(event) => {
          if (!undone) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function SharedAccountsPage() {
  return useIsOwner() ? <SharedAccountsContent /> : <ForbiddenState />;
}
