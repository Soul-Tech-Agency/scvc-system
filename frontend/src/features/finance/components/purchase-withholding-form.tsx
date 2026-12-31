"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Info, TriangleAlert } from "lucide-react";
import { useRouter } from "next/navigation";
import { parseAsString, useQueryState } from "nuqs";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useForm, useWatch } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";

import { producerWithholdingKeys, purchaseKeys, titleKeys } from "../api/keys";
import { purchaseQueryOptions, useUpdatePurchase, type Purchase, type UpdatePurchaseBody } from "../api/purchases";
import { useTitle, type TitleWithPaymentAccount } from "../api/titles";
import { useProducerWithholdings, type ProducerWithholdings } from "../api/withholdings";
import { focusHeadingOnArrival } from "../lib/arrival-focus";
import { REMOVED_PRODUCER_LABEL, operationTitle } from "../lib/commercial";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { COMMERCIAL_PATHS, purchasePath, titleHref } from "../lib/paths";
import { PRODUCER_NOTE_TEXTS, type ProducerNote } from "../lib/producer-note";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { usePoliteText } from "../lib/use-polite-text";
import {
  WITHHOLDING_REASON_TEXTS,
  WITHHOLDING_TEXTS,
  leavesTaxOut,
  sameTaxes,
  withholdingBreakdown,
  withholdingLabel,
  withholdingSourceLine,
  type WithholdingChoice,
  type WithholdingOption,
} from "../lib/withholdings";
import { sameInstallments, type InstallmentValue } from "../schemas/installments-schema";
import {
  purchaseWithholdingSchema,
  type PurchaseWithholdingFormInput,
} from "../schemas/purchase-withholding-schema";
import { BlocksSkeleton, RefreshAlert, TitleSkeleton } from "./detail-parts";
import { InstallmentsField } from "./installments-field";
import { RadioField } from "@/components/shared/radio-field";
import { TextLink } from "@/components/shared/text-link";
import { WithholdingReasonField } from "./withholding-reason-field";
import { WithholdingTaxesField } from "./withholding-taxes-field";
import { WithoutNoteConfirm } from "./without-note-confirm";

export const PURCHASE_WITHHOLDING_TEXTS = {
  list: "Compras de grão",
  listLower: "compras",
  current: "Nota do produtor e impostos",
  title: (product: string | null) =>
    product ? `Nota do produtor e impostos da compra de ${product}` : "Nota do produtor e impostos da compra",
  gross: "Valor da compra",
  withheldNow: "Retido hoje",
  net: "A pagar ao produtor",
  withheld: "Valor retido",
  unpriced: "Sem preço ainda",
  installments: "Parcelas",
  monthMoves: "O imposto do mês, que a companhia paga ao governo, sobe ou desce junto com esta mudança.",
  save: "Salvar",
  saving: "Salvando…",
  saved: "Nota e impostos da compra atualizados.",
  back: "Voltar",
  seeTitle: "Ver a conta a pagar",
  settled:
    "A conta a pagar desta compra já tem baixa, então a nota e os impostos não podem mudar. Estorne as baixas da conta para mudá-los.",
  closed: "Esta compra não aceita mais a mudança da nota e dos impostos.",
  noActive: "Nenhum imposto ativo para escolher.",
  conflictTail: "Ao atualizar, o que você digitou se perde.",
};

export function hiddenInstallmentsText(count: number): string {
  return `Esta conta tem ${count} parcelas e você não pode vê-las, então não dá para mudar a nota e os impostos por aqui. Peça a quem pode ver as contas.`;
}

export function singleInstallmentText(amount: number | null, dueOn: string, net: number | null): string {
  return `A parcela de ${formatMoney(amount)}, que vence em ${formatCalendarDate(dueOn)}, passa a ser de ${formatMoney(net)} e mantém o vencimento.`;
}

export function installmentsIntro(producer: string, count: number, net: number | null): string {
  return `A conta a pagar a ${producer} tem ${count} parcelas. Com estes impostos ela passa a ser de ${formatMoney(net)}: ajuste as parcelas para fechar.`;
}

const API_ERRORS: ApiErrorOptions<PurchaseWithholdingFormInput> = {
  codes: {
    withholding_tax_inactive: "withholdings",
    withholding_month_settled: "alert",
    installments_total_mismatch: "none",
    title_has_settlements: "none",
    conflict: "none",
    not_found: "alert",
  },
  fields: { producer_note: "producerNote", withholding_tax_ids: "withholdings", withholding_reason: "withholdingReason" },
};

type Lock = { kind: "settled" | "closed" | "info"; text: string };

function activeWithholdings(purchase: Purchase) {
  return purchase.withholdings.filter((withholding) => withholding.status === "withheld");
}

export function withholdingOptions(purchase: Purchase, taxes: ProducerWithholdings): WithholdingOption[] {
  const current = new Map(activeWithholdings(purchase).map((withholding) => [withholding.tax_id, withholding]));
  const active = taxes.taxes.filter((tax) => tax.active);
  const activeIds = new Set(active.map((tax) => tax.tax_id));
  return [
    ...active.map((tax) => {
      const kept = current.get(tax.tax_id);
      return {
        tax_id: tax.tax_id,
        name: kept?.name ?? tax.name,
        rate: kept?.rate ?? tax.rate,
        line: withholdingSourceLine(tax),
      };
    }),
    ...activeWithholdings(purchase)
      .filter((withholding) => !activeIds.has(withholding.tax_id))
      .map((withholding) => ({
        tax_id: withholding.tax_id,
        name: withholding.name,
        rate: withholding.rate,
        line: WITHHOLDING_TEXTS.inactiveKept,
      })),
  ];
}

function initialChoices(purchase: Purchase, options: readonly WithholdingOption[]): WithholdingChoice[] {
  const ids = new Set(activeWithholdings(purchase).map((withholding) => withholding.tax_id));
  return options
    .filter((option) => ids.has(option.tax_id))
    .map(({ tax_id, name, rate }) => ({ tax_id, name, rate }));
}

function initialInstallments(title: TitleWithPaymentAccount | null): InstallmentValue[] {
  return (title?.installments ?? []).map((installment) => ({ due_on: installment.due_on, amount: installment.amount }));
}

function CurrentValues({ purchase }: { purchase: Purchase }) {
  const priced = purchase.status !== "pending";
  const withholdings = activeWithholdings(purchase);
  const texts = PURCHASE_WITHHOLDING_TEXTS;
  return (
    <LabeledValueList className="surface p-3">
      <LabeledValue label={texts.gross} value={priced ? <Money value={purchase.gross_value} /> : texts.unpriced} />
      <LabeledValue
        label={texts.withheldNow}
        value={
          withholdings.length > 0 ? (
            <span className="flex flex-col">
              {withholdings.map((withholding) => (
                <span key={withholding.tax_id} className="tabular-nums">
                  {withholdingLabel(withholding.name, withholding.rate)}
                  {priced && withholding.amount !== null ? ` · ${formatMoney(withholding.amount)}` : ""}
                </span>
              ))}
            </span>
          ) : null
        }
      />
      <LabeledValue label={texts.net} value={priced ? <Money value={purchase.net_value} /> : texts.unpriced} />
    </LabeledValueList>
  );
}

function PurchaseWithholdingForm({
  purchase,
  options,
  defaults,
  noteArrived,
  title,
  onSettled,
  onRefresh,
}: {
  purchase: Purchase;
  options: readonly WithholdingOption[];
  defaults: WithholdingChoice[];
  noteArrived: boolean;
  title: TitleWithPaymentAccount | null;
  onSettled: () => void;
  onRefresh: () => Promise<void>;
}) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const update = useUpdatePurchase(purchase.id);
  const alertRef = useRef<HTMLDivElement>(null);
  const [conflict, setConflict] = useState<string | null>(null);
  const priced = purchase.status === "priced";
  const count = purchase.title_installments_count ?? 0;
  const split = priced && count > 1;
  const gross = priced ? purchase.gross_value : null;
  const startChoices = useMemo(() => initialChoices(purchase, options), [purchase, options]);
  const startInstallments = useMemo(() => initialInstallments(title), [title]);
  const savedNote: ProducerNote | null = purchase.producer_note ?? null;
  const expected = useMemo(
    () => (savedNote === "without_note" ? [...startChoices, ...defaults] : startChoices),
    [savedNote, startChoices, defaults],
  );
  const schema = useMemo(
    () => purchaseWithholdingSchema({ gross, split, savedNote, expected }),
    [gross, split, savedNote, expected],
  );
  const form = useForm<PurchaseWithholdingFormInput, unknown, UpdatePurchaseBody>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: {
      producerNote: noteArrived ? "with_note" : savedNote,
      noWithholdingConfirmed: !noteArrived && savedNote === "without_note",
      withholdings: noteArrived ? defaults : startChoices,
      withholdingReason: "",
      installments: split ? startInstallments : [],
    },
  });
  const chosen = useWatch({ control: form.control, name: "withholdings" });
  const withoutNote = useWatch({ control: form.control, name: "producerNote" }) === "without_note";
  const breakdown = withholdingBreakdown(gross, withoutNote ? [] : chosen);
  const texts = PURCHASE_WITHHOLDING_TEXTS;
  const politeText = priced
    ? `${texts.withheld} ${formatMoney(breakdown.withheld)}. ${texts.net} ${formatMoney(breakdown.net)}.`
    : "";
  const polite = usePoliteText(politeText);
  const lastDue = startInstallments.at(-1)?.due_on ?? purchase.purchased_on;

  useEffect(() => {
    if (conflict) alertRef.current?.focus();
  }, [conflict]);

  const onSubmit = async (body: UpdatePurchaseBody) => {
    setConflict(null);
    const ids = (body.withholding_tax_ids ?? []).map((taxId) => ({ tax_id: taxId }));
    const unchanged =
      body.producer_note === undefined &&
      sameTaxes(ids, startChoices) &&
      (!split || sameInstallments(body.installments ?? [], startInstallments));
    if (!unchanged) {
      try {
        await update.mutateAsync(body);
      } catch (error) {
        if (isApiError(error)) {
          if (error.code === "installments_total_mismatch") {
            form.setError("root.installments", { type: error.code, message: error.message });
          } else if (error.code === "title_has_settlements") {
            onSettled();
          } else if (error.code === "conflict") {
            setConflict(`${error.message} ${texts.conflictTail}`);
          } else if (error.code === "withholding_tax_inactive" || error.code === "not_found") {
            void queryClient.invalidateQueries({ queryKey: producerWithholdingKeys.all });
            void queryClient.invalidateQueries({ queryKey: purchaseKeys.detail(purchase.id) });
          } else if (error.code === "purchase_not_pending") {
            void queryClient.invalidateQueries({ queryKey: purchaseKeys.detail(purchase.id) });
          }
        }
        throw error;
      }
    }
    notify.success(texts.saved);
    focusHeadingOnArrival(purchasePath(purchase.id));
    router.push(purchasePath(purchase.id));
  };

  const producer = purchase.producer_name ?? REMOVED_PRODUCER_LABEL;

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-6">
      {conflict ? <RefreshAlert alertRef={alertRef} message={conflict} onRefresh={() => void onRefresh()} /> : null}
      <CurrentValues purchase={purchase} />
      <RadioField
        control={form.control}
        name="producerNote"
        legend={PRODUCER_NOTE_TEXTS.question}
        options={[
          { value: "with_note", label: PRODUCER_NOTE_TEXTS.withNote },
          { value: "note_to_come", label: PRODUCER_NOTE_TEXTS.coming },
          { value: "without_note", label: PRODUCER_NOTE_TEXTS.without },
        ]}
        onValueChange={(next) => {
          form.setValue("noWithholdingConfirmed", false);
          form.clearErrors(["noWithholdingConfirmed", "withholdings"]);
          if (next !== "without_note" && savedNote === "without_note") form.setValue("withholdings", defaults);
        }}
      />
      {withoutNote ? (
        <WithoutNoteConfirm control={form.control} name="noWithholdingConfirmed" gross={gross} />
      ) : options.length > 0 ? (
        <WithholdingTaxesField control={form.control} name="withholdings" options={options} />
      ) : (
        <p className="text-sm text-muted-foreground">{texts.noActive}</p>
      )}
      {!withoutNote && leavesTaxOut(expected, chosen) ? (
        <WithholdingReasonField
          control={form.control}
          name="withholdingReason"
          label={WITHHOLDING_REASON_TEXTS.leftOut}
        />
      ) : null}
      {priced ? (
        <>
          <LabeledValueList className="surface p-3">
            <LabeledValue label={texts.withheld} value={<Money value={breakdown.withheld} />} />
            <LabeledValue label={texts.net} value={<Money value={breakdown.net} className="font-semibold" />} />
          </LabeledValueList>
          <p role="status" className="sr-only">
            {polite}
          </p>
        </>
      ) : withoutNote ? null : (
        <p className="text-sm text-muted-foreground">{WITHHOLDING_TEXTS.laterAmounts}</p>
      )}
      {split ? (
        <section aria-labelledby="parcelas-da-conta" className="flex min-w-0 flex-col gap-3">
          <h2 id="parcelas-da-conta" className="text-lg font-semibold">
            {texts.installments}
          </h2>
          <p className="max-w-prose text-sm">{installmentsIntro(producer, count, breakdown.net)}</p>
          <InstallmentsField
            expectedTotal={breakdown.net}
            defaultDueOn={lastDue}
            initialAutomatic={false}
            legend={texts.installments}
          />
        </section>
      ) : priced && purchase.title_next_due_on ? (
        <p className="max-w-prose text-sm">
          {singleInstallmentText(purchase.title_amount, purchase.title_next_due_on, breakdown.net)}
        </p>
      ) : null}
      {priced ? <p className="max-w-prose text-sm text-muted-foreground">{texts.monthMoves}</p> : null}
      <FormActions
        submitLabel={texts.save}
        pendingLabel={texts.saving}
        onCancel={() => router.push(purchasePath(purchase.id))}
      />
    </Form>
  );
}

function LockedView({ purchase, lock }: { purchase: Purchase; lock: Lock }) {
  const router = useRouter();
  const canSeeTitles = useCan("title:read");
  const settled = lock.kind === "settled";
  return (
    <div className="flex flex-col gap-6">
      <Alert variant={settled ? "warning" : "info"} role="status">
        {settled ? <TriangleAlert aria-hidden="true" /> : <Info aria-hidden="true" />}
        <AlertDescription className="flex flex-col items-start gap-1">
          <p>{lock.text}</p>
          {settled && canSeeTitles && purchase.title_id ? (
            <TextLink href={titleHref(purchase.title_id, "payable")} className="text-current underline">
              {PURCHASE_WITHHOLDING_TEXTS.seeTitle}
            </TextLink>
          ) : null}
        </AlertDescription>
      </Alert>
      <CurrentValues purchase={purchase} />
      <div className="flex md:justify-end">
        <Button
          type="button"
          variant="outline"
          className="max-md:w-full"
          onClick={() => router.push(purchasePath(purchase.id))}
        >
          {PURCHASE_WITHHOLDING_TEXTS.back}
        </Button>
      </div>
    </div>
  );
}

function FormSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-24" />
      <Skeleton className="h-5 w-56" />
      <Skeleton className="h-5 w-48" />
    </div>
  );
}

function PurchaseWithholdingLoader({ id }: { id: string }) {
  const queryClient = useQueryClient();
  const canReadTaxes = useCan("withholding_tax:read");
  const canReadTitles = useCan("title:read");
  const advice = useSettlementAdvice();
  const [settledNow, setSettledNow] = useState(false);
  const [version, setVersion] = useState(0);
  const [nota] = useQueryState("nota", parseAsString);
  const purchase = useQuery(purchaseQueryOptions(id));
  const data = purchase.data;
  const taxes = useProducerWithholdings(data?.producer_id ?? null, { enabled: canReadTaxes });
  const titleCount = data?.title_installments_count ?? 0;
  const needsTitle = data?.status === "priced" && titleCount > 1 && data.title_id !== null;
  const title = useTitle(data?.title_id ?? "", { enabled: needsTitle && canReadTitles });
  const texts = PURCHASE_WITHHOLDING_TEXTS;
  const listTrail = { label: texts.list, href: COMMERCIAL_PATHS.purchases };

  if (purchase.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">
          <PageBreadcrumb trail={[listTrail]} current={texts.current} />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton blocks={3} />
      </div>
    );
  }
  if (purchase.isLoadingError && isForbidden(purchase.error)) return <ForbiddenState />;
  if (purchase.isLoadingError && isNotFound(purchase.error)) return <NotFoundState listName={texts.listLower} listHref={COMMERCIAL_PATHS.purchases} />;
  if (!data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title={texts.current} breadcrumb={<PageBreadcrumb trail={[listTrail]} current={texts.current} />} />
        <ErrorAlert message={errorMessage(purchase.error)} onRetry={() => void purchase.refetch()} />
      </div>
    );
  }

  const purchaseTitle = operationTitle("Compra", data.product_name);
  const pageTitle = texts.title(data.product_name);
  const description = `${data.producer_name ?? REMOVED_PRODUCER_LABEL} · ${formatCalendarDate(data.purchased_on)}`;

  const refresh = async () => {
    try {
      await Promise.all(
        [purchaseKeys.detail(id), producerWithholdingKeys.all, titleKeys.details()].map((queryKey) =>
          queryClient.refetchQueries({ queryKey }, { throwOnError: true }),
        ),
      );
    } catch (error) {
      notify.error(errorMessage(error));
      return;
    }
    setVersion((current) => current + 1);
  };

  let content: ReactNode;
  const lockOf = (): Lock | null => {
    if (data.status !== "pending" && data.status !== "priced") return { kind: "closed", text: texts.closed };
    if (!canReadTaxes) return { kind: "info", text: WITHHOLDING_TEXTS.noPermission };
    if (data.status === "priced" && (data.title_has_settlements === true || settledNow)) {
      return { kind: "settled", text: advice(texts.settled) };
    }
    if (needsTitle && !canReadTitles) return { kind: "info", text: hiddenInstallmentsText(titleCount) };
    return null;
  };
  const lock = lockOf();
  if (lock) {
    content = <LockedView purchase={data} lock={lock} />;
  } else if (taxes.isPending || (needsTitle && title.isPending)) {
    content = <FormSkeleton />;
  } else if (!taxes.data || (needsTitle && !title.data)) {
    const failed = !taxes.data ? taxes : title;
    content = <ErrorAlert message={errorMessage(failed.error)} onRetry={() => void failed.refetch()} />;
  } else {
    content = (
      <PurchaseWithholdingForm
        key={version}
        purchase={data}
        options={withholdingOptions(data, taxes.data)}
        defaults={taxes.data.taxes
          .filter((tax) => tax.active && tax.withheld)
          .map(({ tax_id, name, rate }) => ({ tax_id, name, rate }))}
        noteArrived={nota === "sim" && data.late_note?.case === "offer"}
        title={needsTitle ? (title.data ?? null) : null}
        onSettled={() => {
          setSettledNow(true);
          void purchase.refetch();
        }}
        onRefresh={refresh}
      />
    );
  }

  return (
    <div className="mx-auto w-full max-w-3xl">
      <DocumentTitle title={pageTitle} />
      <PageHeader
        title={pageTitle}
        description={<span className="wrap-anywhere">{description}</span>}
        breadcrumb={
          <PageBreadcrumb
            trail={[listTrail, { label: purchaseTitle, href: purchasePath(data.id) }]}
            current={texts.current}
          />
        }
      />
      {content}
    </div>
  );
}

export function PurchaseWithholdingPage({ id }: { id: string }) {
  const canUpdate = useCan("purchase:update");
  return canUpdate ? <PurchaseWithholdingLoader id={id} /> : <ForbiddenState />;
}
