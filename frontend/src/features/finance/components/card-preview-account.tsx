"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { useFieldArray, useForm, useWatch } from "react-hook-form";

import { FocusedAlert, FocusedAlertAction } from "@/components/shared/focused-alert";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PendingButton } from "@/components/shared/pending-button";
import { RadioField } from "@/components/shared/radio-field";
import { TextLink } from "@/components/shared/text-link";
import { Card, CardContent, CardHeader } from "@/components/ui/card";
import { isApiError, isHandledByTheShell, type ApiError } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";
import { cn } from "@/lib/utils";

import { accountListQueryOptions, accountQueryOptions } from "../api/accounts";
import type { CardAccountAnswer, CardAccountPreview, CardAccountsPreview } from "../api/card-accounts";
import { financeAccountKeys } from "../api/keys";
import {
  CARD_PREVIEW_TEXTS as TEXTS,
  cardBalanceText,
  dashboardCardsText,
  entriesText,
  paymentsText,
  purchasesText,
  startingCreditText,
  undecidedText,
} from "../lib/card-preview-texts";
import { isNotFound } from "../lib/page-errors";
import { accountPath } from "../lib/paths";
import { PERIOD_CLOSE_PATH } from "../period-close/lib/paths";
import { cardPreviewSchema, type CardPreviewInput, type CardPreviewValues } from "../schemas/card-preview-schema";
import { CARD_MESSAGES } from "../schemas/card-schema";
import { CardPreviewFields, EMPTY_OPENING, StartingDebtFields } from "./card-preview-fields";
import { CardPreviewResult, type CardPreviewOutcome } from "./card-preview-result";
import { UndecidedMovements } from "./undecided-movements";

const KIND_OPTIONS = [
  { value: "credit", label: TEXTS.credit },
  { value: "other_person", label: TEXTS.otherPerson },
  { value: "keep", label: TEXTS.keep },
] as const;

const UNCHANGED: Partial<Record<string, string>> = {
  other_person: TEXTS.otherPersonResult,
  keep: TEXTS.keepResult,
};

const ANSWER_FIELDS = ["bank_account_id", "brand", "last_digits", "closing_day", "due_day"] as const;

type Failure = { message: string; action: "retry" | "refresh" | "edit" | null };
type Calculated = { outcome: CardPreviewOutcome; answered: string; figures: string };

function figuresOf(account: CardAccountPreview, accountsBalance: number, openPayables: number): string {
  return JSON.stringify([{ ...account, answer: null, conversion: null }, accountsBalance, openPayables]);
}

function namedField(error: ApiError): string | undefined {
  return error.field?.split(/[^a-z_]+/).findLast((part) =>
    [...ANSWER_FIELDS, "opening", "name"].some((name) => name === part),
  );
}

function answerOf(accountId: string, values: CardPreviewValues): CardAccountAnswer {
  const { bank_account_id, brand, last_digits, closing_day, due_day, opening } = values;
  return {
    account_id: accountId,
    kind: "credit",
    credit: { bank_account_id, brand, last_digits, closing_day, due_day, opening },
  };
}

export function CardPreviewAccount({
  account,
  accountsBalance,
  openPayables,
  companyId,
  busy,
  pending,
  onCalculate,
  onRefresh,
}: {
  account: CardAccountPreview;
  accountsBalance: number;
  openPayables: number;
  companyId: string | undefined;
  busy: boolean;
  pending: boolean;
  onCalculate: (answer: CardAccountAnswer) => Promise<CardAccountsPreview>;
  onRefresh: () => Promise<void>;
}) {
  const headingId = useId();
  const queryClient = useQueryClient();
  const [failure, setFailure] = useState<Failure | null>(null);
  const [calculated, setCalculated] = useState<Calculated | null>(null);
  const [listOpen, setListOpen] = useState(false);
  const listTrigger = useRef<HTMLButtonElement>(null);
  const resultHeading = useRef<HTMLHeadingElement>(null);
  const hasDebt = account.starting_debt > 0;
  const form = useForm<CardPreviewInput, unknown, CardPreviewValues>({
    resolver: zodResolver(cardPreviewSchema(hasDebt)),
    mode: "onTouched",
    defaultValues: {
      kind: "",
      bank_account_id: null,
      brand: "",
      last_digits: "",
      closing_day: "",
      due_day: "",
      opening: hasDebt ? [EMPTY_OPENING] : [],
    },
  });
  const rows = useFieldArray({ control: form.control, name: "opening" });
  const values = useWatch({ control: form.control });
  const credit = values.kind === "credit";
  const unchanged = UNCHANGED[values.kind ?? ""];
  const stale =
    calculated !== null &&
    (calculated.answered !== JSON.stringify(values) ||
      calculated.figures !== figuresOf(account, accountsBalance, openPayables));

  useEffect(() => {
    if (calculated) resultHeading.current?.focus();
  }, [calculated]);

  const suggestOnlyBankAccount = async () => {
    const page = await queryClient.ensureQueryData(accountListQueryOptions(undefined, companyId)).catch(() => null);
    if (!page || page.meta.total > page.data.length) return;
    const banks = page.data.filter((row) => row.kind === "bank" && !row.has_bills);
    if (banks.length === 1 && form.getValues("bank_account_id") === null) {
      form.setValue("bank_account_id", banks[0].id, { shouldValidate: form.formState.isSubmitted });
    }
  };

  const bankAccountIsGone = async (id: string): Promise<boolean> => {
    try {
      const bank = await queryClient.fetchQuery({ ...accountQueryOptions(id, companyId), staleTime: 0, retry: false });
      return bank.deleted_at !== null;
    } catch (error) {
      return isNotFound(error);
    }
  };

  const explain = async (error: unknown, bankAccountId: string) => {
    if (isHandledByTheShell(error)) return;
    if (isApiError(error) && error.status === 403) {
      setFailure({ message: error.message, action: null });
      return;
    }
    if (!isApiError(error) || (error.status !== 404 && error.status !== 422)) {
      setFailure({ message: TEXTS.calculateError, action: "retry" });
      return;
    }
    if (error.status === 404) {
      if (!(await bankAccountIsGone(bankAccountId))) {
        setFailure({ message: TEXTS.accountGone, action: "refresh" });
        return;
      }
      void queryClient.invalidateQueries({ queryKey: financeAccountKeys.lists() });
      form.setValue("bank_account_id", null);
      form.setError("bank_account_id", { type: error.code, message: CARD_MESSAGES.billAccount }, { shouldFocus: true });
      return;
    }
    const named = namedField(error);
    const field = ANSWER_FIELDS.find((name) => name === named);
    if (named === "name") setFailure({ message: TEXTS.cardNumberInName, action: "edit" });
    else if (field) form.setError(field, { type: error.code, message: error.message }, { shouldFocus: true });
    else if (named === "opening" && hasDebt && form.getValues("opening").length > 0) {
      form.setError("opening.0.amount", { type: error.code, message: error.message }, { shouldFocus: true });
    } else setFailure({ message: error.message, action: null });
  };

  const calculate = async (answers: CardPreviewValues) => {
    const answered = JSON.stringify(form.getValues());
    setFailure(null);
    try {
      const preview = await onCalculate(answerOf(account.account_id, answers));
      const answer = preview.accounts.find((row) => row.account_id === account.account_id);
      if (!answer?.conversion) {
        setCalculated(null);
        setFailure({ message: TEXTS.calculateError, action: "retry" });
        return;
      }
      setCalculated({
        answered,
        figures: figuresOf(answer, preview.accounts_balance, preview.open_payables),
        outcome: {
          account: answer,
          conversion: answer.conversion,
          accountsBalance: preview.accounts_balance,
          openPayables: preview.open_payables,
        },
      });
    } catch (error) {
      setCalculated(null);
      await explain(error, answers.bank_account_id);
    }
  };

  const submit = (event?: FormEvent<HTMLFormElement>) => {
    event?.preventDefault();
    if (!busy) void form.handleSubmit(calculate)();
  };

  const failureActions = {
    retry: <FocusedAlertAction className="max-md:h-11" disabled={busy} onClick={() => submit()}>Tentar de novo</FocusedAlertAction>,
    refresh: (
      <FocusedAlertAction
        className="max-md:h-11"
        onClick={() => {
          setFailure(null);
          void onRefresh();
        }}
      >
        {TEXTS.refresh}
      </FocusedAlertAction>
    ),
    edit: (
      <FocusedAlertAction asChild className="max-md:h-11">
        <Link href={accountPath(account.account_id)}>{TEXTS.editAccount}</Link>
      </FocusedAlertAction>
    ),
  };

  return (
    <section aria-labelledby={headingId}>
      <Card>
        <CardHeader className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
          <h2 id={headingId} className="min-w-0 text-lg font-semibold wrap-anywhere">
            {account.name}
          </h2>
          <span className="font-medium tabular-nums">{cardBalanceText(account.balance)}</span>
        </CardHeader>
        <CardContent className="flex flex-col gap-6">
          <div className="flex flex-col gap-2">
            <LabeledValueList>
              <LabeledValue label={TEXTS.balanceToday} value={cardBalanceText(account.balance)} />
              <LabeledValue
                label={TEXTS.lastClosed}
                value={account.last_closed_month ? formatYearMonth(account.last_closed_month) : TEXTS.neverClosed}
              />
              <LabeledValue label={TEXTS.startsOn} value={formatCalendarDate(account.starts_on)} />
            </LabeledValueList>
            <p className="text-muted-foreground">
              {TEXTS.closeFirst} <TextLink href={PERIOD_CLOSE_PATH}>{TEXTS.periodClose}</TextLink>
            </p>
          </div>
          <div className="flex flex-col gap-1 tabular-nums">
            {values.kind === "other_person" ? (
              <p>{entriesText(account.movements, account.starts_on)}</p>
            ) : (
              <>
                {account.purchases ? <p>{purchasesText(account.purchases)}</p> : null}
                {account.payments ? <p>{paymentsText(account.payments)}</p> : null}
                {account.undecided && account.undecided.count > 0 ? (
                  <>
                    <p className="flex items-start gap-1.5 text-warning">
                      <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
                      {undecidedText(account.undecided)}
                    </p>
                    <UndecidedMovements
                      account={account}
                      open={listOpen}
                      onOpenChange={setListOpen}
                      triggerRef={listTrigger}
                    />
                  </>
                ) : null}
              </>
            )}
            {account.dashboard_cards > 0 ? <p>{dashboardCardsText(account.dashboard_cards)}</p> : null}
          </div>
          <form method="dialog" noValidate className="flex flex-col gap-4" onSubmit={submit}>
            <RadioField
              control={form.control}
              name="kind"
              legend={TEXTS.question}
              options={KIND_OPTIONS}
              onValueChange={(kind) => {
                if (kind === "credit") void suggestOnlyBankAccount();
              }}
            />
            {unchanged ? <p role="status">{unchanged}</p> : null}
            {credit ? (
              <>
                <CardPreviewFields control={form.control} companyId={companyId} />
                {hasDebt ? (
                  <StartingDebtFields
                    control={form.control}
                    rows={rows}
                    startsOn={account.starts_on}
                    debt={account.starting_debt}
                  />
                ) : null}
                {account.starting_debt < 0 ? <p>{startingCreditText(-account.starting_debt)}</p> : null}
                <PendingButton
                  type="submit"
                  pending={pending}
                  pendingLabel={TEXTS.calculating}
                  disabled={busy}
                  className="self-end max-md:h-11 max-md:w-full"
                >
                  {TEXTS.calculate}
                </PendingButton>
                {failure ? (
                  <FocusedAlert
                    message={failure.message}
                    action={failure.action ? failureActions[failure.action] : undefined}
                  />
                ) : null}
              </>
            ) : null}
          </form>
          {credit && calculated ? (
            <div className="flex flex-col gap-4">
              <p role="status" className={stale ? "font-medium" : "sr-only"}>
                {stale ? TEXTS.stale : null}
              </p>
              <div inert={stale} className={cn("flex flex-col gap-4", stale && "opacity-60")}>
                <CardPreviewResult
                  outcome={calculated.outcome}
                  headingRef={resultHeading}
                  onSeeMovements={() => {
                    setListOpen(true);
                    listTrigger.current?.focus();
                  }}
                  onCheckDebt={() => {
                    if (rows.fields.length > 0) form.setFocus("opening.0.month");
                    else rows.append(EMPTY_OPENING, { focusName: "opening.0.month" });
                  }}
                />
              </div>
            </div>
          ) : null}
        </CardContent>
      </Card>
    </section>
  );
}
