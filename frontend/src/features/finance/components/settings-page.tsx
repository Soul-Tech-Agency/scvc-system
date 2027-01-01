"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info, TriangleAlert } from "lucide-react";
import { useId, useState, type ReactNode } from "react";
import { useForm } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { PageHeader } from "@/components/shared/page-header";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Separator } from "@/components/ui/separator";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { LONG_TOAST_DURATION, notify } from "@/lib/notify";

import { financeSettingsKeys, withdrawalKeys } from "../api/keys";
import {
  useFinanceSettings,
  usePendingWithdrawalCount,
  useUpdateFinanceSettings,
  type FinanceSettings,
  type UpdateSettingsBody,
} from "../api/settings";
import { withdrawalCountText } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import {
  settingsFormSchema,
  type SettingsFormInput,
  type SettingsFormValues,
} from "../schemas/settings-schema";
import {
  ShareholdersReadOnly,
  ShareholdersSection,
  TermsReadOnly,
  TermsSection,
  useFocusSettingsSection,
} from "./settings-sections";
import { ShareholderFarmsSection } from "./shareholder-farms-section";

export const SETTINGS_TEXTS = {
  title: "Configurações do financeiro",
  description: "Valores da retirada, quem são os sócios e os prazos de pagamento.",
  feeTitle: "Taxa de secagem e limpeza",
  feeSentence:
    "Cobrada por saca quando o produtor tira do armazém o grão que é dele. Enquanto não houver taxa, as retiradas ficam esperando.",
  markupTitle: "Acréscimo na compra para retirada",
  markupSentence:
    "O produtor que quer retirar mais do que tem compra a diferença pela lousa mais este valor, por saca.",
  perSack: "por saca",
  notSet: "Não definida",
  zeroHelp: "Use R$ 0,00 para não cobrar.",
  waitingUnknown: "As retiradas que estão esperando serão cobradas com essa taxa.",
  forward:
    "A mudança vale daqui em diante. As retiradas e as vendas que já têm taxa ou preço não mudam.",
  notSetAlert:
    "A taxa de secagem e limpeza ainda não foi definida. As retiradas esperam por ela.",
  readOnly: "Você pode ver estes valores, mas só um dono da companhia pode alterá-los.",
  saved: "Alterações salvas.",
  feeDefined: "Taxa definida.",
};

export function waitingText(count: number): string {
  return count === 1
    ? "1 retirada está esperando a taxa. Ao salvar, ela é cobrada com essa taxa."
    : `${withdrawalCountText(count)} estão esperando a taxa. Ao salvar, elas são cobradas com essa taxa.`;
}

export function confirmFeeTitle(fee: number): string {
  return `Definir a taxa de ${formatMoney(fee)} por saca?`;
}

export function confirmFeeDescription(count: number): string {
  return count === 1
    ? "1 retirada está sem taxa. Ao definir, ela é cobrada com essa taxa e gera uma conta a receber do produtor."
    : `${withdrawalCountText(count)} estão sem taxa. Ao definir, cada uma é cobrada com essa taxa e gera uma conta a receber do produtor.`;
}

export function closedMonthsText(count: number): string {
  return count === 1
    ? "1 retirada continua sem taxa (mês fechado: reabra para calcular). Depois de reabrir, use Definir taxa na retirada."
    : `${withdrawalCountText(count)} continuam sem taxa (mês fechado: reabra para calcular). Depois de reabrir, use Definir taxa em cada retirada.`;
}

const API_ERRORS: ApiErrorOptions<SettingsFormInput> = {
  fields: { drying_cleaning_fee_per_sack: "fee", withdrawal_markup_per_sack: "markup" },
};

function perSackText(cents: number | null): string {
  return cents === null ? SETTINGS_TEXTS.notSet : `${formatMoney(cents)} ${SETTINGS_TEXTS.perSack}`;
}

function changesOf(settings: FinanceSettings, values: SettingsFormValues): UpdateSettingsBody {
  const body: UpdateSettingsBody = {};
  if (values.fee !== null && values.fee !== settings.drying_cleaning_fee_per_sack) {
    body.drying_cleaning_fee_per_sack = values.fee;
  }
  if (values.markup !== settings.withdrawal_markup_per_sack) {
    body.withdrawal_markup_per_sack = values.markup;
  }
  return body;
}

function NotSetAlert() {
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>{SETTINGS_TEXTS.notSetAlert}</AlertDescription>
    </Alert>
  );
}

function Section({
  title,
  sentence,
  sentenceId,
  children,
}: {
  title: string;
  sentence: string;
  sentenceId?: string;
  children: ReactNode;
}) {
  return (
    <section className="flex flex-col gap-2">
      <h2 className="text-lg font-semibold">{title}</h2>
      <p id={sentenceId} className="max-w-prose text-sm text-muted-foreground">
        {sentence}
      </p>
      {children}
    </section>
  );
}

function withDescription(describedBy: string | undefined, id: string): string {
  return [id, describedBy].filter(Boolean).join(" ");
}

function SettingsForm({ settings }: { settings: FinanceSettings }) {
  const feeSentenceId = useId();
  const markupSentenceId = useId();
  const feeWasSet = settings.drying_cleaning_fee_per_sack !== null;
  const canReadWithdrawals = useCan("withdrawal:read");
  const waiting = usePendingWithdrawalCount({ enabled: !feeWasSet && canReadWithdrawals });
  const queryClient = useQueryClient();
  const update = useUpdateFinanceSettings();
  const [pending, setPending] = useState<{ body: UpdateSettingsBody; fee: number } | null>(null);
  const form = useForm<SettingsFormInput, unknown, SettingsFormValues>({
    resolver: zodResolver(settingsFormSchema({ feeRequired: feeWasSet })),
    mode: "onTouched",
    defaultValues: {
      fee: settings.drying_cleaning_fee_per_sack,
      markup: settings.withdrawal_markup_per_sack,
    },
  });
  const waitingCount = waiting.data ?? 0;

  const save = async (body: UpdateSettingsBody) => {
    try {
      const saved = await update.mutateAsync(body);
      const waitingReopen = saved.meta?.withdrawals_in_closed_months ?? 0;
      if (waitingReopen > 0) notify.info(closedMonthsText(waitingReopen), { duration: LONG_TOAST_DURATION });
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") {
        void queryClient.invalidateQueries({ queryKey: financeSettingsKeys.all });
        void queryClient.invalidateQueries({ queryKey: withdrawalKeys.all });
      }
      throw error;
    }
  };

  const onSubmit = async (values: SettingsFormValues) => {
    const body = changesOf(settings, values);
    const definesFee = !feeWasSet && body.drying_cleaning_fee_per_sack != null;
    if (definesFee && canReadWithdrawals && waitingCount > 0 && values.fee !== null) {
      setPending({ body, fee: values.fee });
      return;
    }
    if (Object.keys(body).length > 0) await save(body);
    notify.success(SETTINGS_TEXTS.saved);
  };

  let feeHelp: ReactNode;
  if (feeWasSet) feeHelp = SETTINGS_TEXTS.zeroHelp;
  else if (!canReadWithdrawals) feeHelp = SETTINGS_TEXTS.waitingUnknown;
  else if (waitingCount > 0) feeHelp = waitingText(waitingCount);

  return (
    <>
      <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-8">
        {feeWasSet ? null : <NotSetAlert />}
        <Section title={SETTINGS_TEXTS.feeTitle} sentence={SETTINGS_TEXTS.feeSentence} sentenceId={feeSentenceId}>
          <FormField
            control={form.control}
            name="fee"
            label={`${SETTINGS_TEXTS.feeTitle} ${SETTINGS_TEXTS.perSack}`}
            hideLabel
            optional={!feeWasSet}
            description={feeHelp}
            render={({ field, controlProps }) => (
              <MoneyInput
                {...controlProps}
                aria-describedby={withDescription(controlProps["aria-describedby"], feeSentenceId)}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                placeholder={SETTINGS_TEXTS.notSet}
                suffix={SETTINGS_TEXTS.perSack}
                className="md:max-w-72"
              />
            )}
          />
        </Section>
        <Section
          title={SETTINGS_TEXTS.markupTitle}
          sentence={SETTINGS_TEXTS.markupSentence}
          sentenceId={markupSentenceId}
        >
          <FormField
            control={form.control}
            name="markup"
            label={`${SETTINGS_TEXTS.markupTitle} ${SETTINGS_TEXTS.perSack}`}
            hideLabel
            render={({ field, controlProps }) => (
              <MoneyInput
                {...controlProps}
                aria-describedby={withDescription(controlProps["aria-describedby"], markupSentenceId)}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                suffix={SETTINGS_TEXTS.perSack}
                className="md:max-w-72"
              />
            )}
          />
        </Section>
        <p className="max-w-prose text-sm text-muted-foreground">{SETTINGS_TEXTS.forward}</p>
        <div className="flex md:justify-end">
          <SubmitButton pendingLabel="Salvando…" className="max-md:w-full">
            Salvar{" "}<span className="sr-only">retirada</span>
          </SubmitButton>
        </div>
      </Form>
      <ConfirmDialog
        open={pending !== null}
        onOpenChange={(open) => {
          if (!open) setPending(null);
        }}
        title={pending ? confirmFeeTitle(pending.fee) : ""}
        description={confirmFeeDescription(waitingCount)}
        confirmLabel="Definir taxa"
        pendingLabel="Salvando…"
        variant="default"
        onConfirm={async () => {
          if (!pending) return;
          await save(pending.body);
          notify.success(
            pending.body.withdrawal_markup_per_sack === undefined
              ? SETTINGS_TEXTS.feeDefined
              : SETTINGS_TEXTS.saved,
          );
        }}
      />
    </>
  );
}

function SettingsReadOnly({ settings }: { settings: FinanceSettings }) {
  return (
    <div className="flex flex-col gap-8">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{SETTINGS_TEXTS.readOnly}</AlertDescription>
      </Alert>
      {settings.drying_cleaning_fee_per_sack === null ? <NotSetAlert /> : null}
      <Section title={SETTINGS_TEXTS.feeTitle} sentence={SETTINGS_TEXTS.feeSentence}>
        <p className="tabular-nums">{perSackText(settings.drying_cleaning_fee_per_sack)}</p>
      </Section>
      <Section title={SETTINGS_TEXTS.markupTitle} sentence={SETTINGS_TEXTS.markupSentence}>
        <p className="tabular-nums">{perSackText(settings.withdrawal_markup_per_sack)}</p>
      </Section>
      <p className="max-w-prose text-sm text-muted-foreground">{SETTINGS_TEXTS.forward}</p>
    </div>
  );
}

function SettingsSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-8">
      <span className="sr-only">Carregando…</span>
      {[0, 1].map((index) => (
        <div key={index} className="flex flex-col gap-2">
          <Skeleton className="h-6 w-64 max-w-full" />
          <Skeleton className="h-4 w-full" />
          <Skeleton className="h-10 md:max-w-72" />
        </div>
      ))}
    </div>
  );
}

function OtherSections({ settings, isOwner }: { settings: FinanceSettings; isOwner: boolean }) {
  const grainMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  useFocusSettingsSection();
  const shareholdersKey = settings.shareholders.map((item) => item.partner_id).join(",");
  const termsKey = `${settings.buyer_payment_business_days ?? "none"}-${settings.producer_payment_business_days ?? "none"}`;
  return (
    <>
      <Separator />
      {isOwner ? (
        <ShareholdersSection key={shareholdersKey} settings={settings} grainMerchant={grainMerchant} />
      ) : (
        <ShareholdersReadOnly settings={settings} grainMerchant={grainMerchant} />
      )}
      {grainMerchant ? (
        <>
          {isOwner && settings.shareholders.length > 0 ? (
            <>
              <Separator />
              <ShareholderFarmsSection shareholders={settings.shareholders} />
            </>
          ) : null}
          <Separator />
          {isOwner ? <TermsSection key={termsKey} settings={settings} /> : <TermsReadOnly settings={settings} />}
        </>
      ) : null}
    </>
  );
}

export function FinanceSettingsPage() {
  const settings = useFinanceSettings();
  const isOwner = useIsOwner();

  if (settings.isLoadingError && isForbidden(settings.error)) return <ForbiddenState />;

  let content: ReactNode;
  if (settings.isPending) content = <SettingsSkeleton />;
  else if (!settings.data) {
    content = (
      <ErrorAlert message={errorMessage(settings.error)} onRetry={() => void settings.refetch()} />
    );
  } else if (isOwner) {
    const data = settings.data;
    content = (
      <SettingsForm
        key={`${data.drying_cleaning_fee_per_sack ?? "none"}-${data.withdrawal_markup_per_sack}`}
        settings={data}
      />
    );
  } else {
    content = <SettingsReadOnly settings={settings.data} />;
  }

  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader title={SETTINGS_TEXTS.title} description={SETTINGS_TEXTS.description} />
      <div className="flex flex-col gap-8">
        {content}
        {settings.data ? <OtherSections settings={settings.data} isOwner={isOwner} /> : null}
      </div>
    </div>
  );
}
