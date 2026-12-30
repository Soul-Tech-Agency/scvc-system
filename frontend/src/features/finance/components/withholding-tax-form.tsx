"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info, TriangleAlert } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useId, useMemo, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { PercentInput } from "@/components/shared/percent-input";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { useCan } from "@/lib/account/active-company-context";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import { sayReadError } from "@/lib/api/say-read-error";
import { applyApiError, type ApiErrorOptions, type ApiErrorTarget } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { formatPercent, percentInputText } from "@/lib/percent";

import {
  useRegisterWithholdingTax,
  useUpdateWithholdingTax,
  useWithholdingTax,
  withholdingTaxQueryOptions,
  type UpdateWithholdingTaxBody,
  type WithholdingTax,
  type WithholdingTaxUpdate,
} from "../api/withholdings";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { WITHHOLDING_PATHS } from "../lib/paths";
import { WITHHOLDING_REASON_TEXTS, monthsRedoneText } from "../lib/withholdings";
import {
  dueDayAdjustmentOf,
  rateChanged,
  stopsWithholding,
  withholdingTaxFormSchema,
  type WithholdingTaxFormInput,
  type WithholdingTaxFormValues,
} from "../schemas/withholding-tax-schema";
import { BlocksSkeleton, InfoNotice, READ_ONLY_TEXT, RefreshAlert, TitleSkeleton } from "./detail-parts";
import { TaxActiveBadge } from "./finance-badges";
import { RadioField } from "@/components/shared/radio-field";
import { WithholdingReasonField } from "./withholding-reason-field";
import { RemoveWithholdingTaxDialog } from "./withholding-tax-dialogs";

const LIST_PATH = WITHHOLDING_PATHS.taxes;
const TRAIL = [{ label: "Impostos cadastrados", href: LIST_PATH }] as const;

export const WITHHOLDING_TAX_FORM_TEXTS = {
  newTitle: "Novo imposto",
  name: "Nome",
  namePlaceholder: "Ex.: Funrural",
  rate: "Percentual",
  withheldByDefault: "Nas compras novas, este imposto começa",
  withheld: "Retido",
  withheldHelp: "A compra já começa com o imposto descontado. Você pode tirá-lo em cada compra e em cada produtor.",
  notWithheld: "Não retido",
  notWithheldHelp: "A compra começa sem o imposto. Você pode incluí-lo em cada compra e em cada produtor.",
  payee: "Pagar a",
  payeeHelp: "Quem recebe o que a companhia retém. Cadastre-o como parceiro se ainda não existir.",
  dueDay: "Dia do vencimento",
  dueDayHelp: "Dia do mês seguinte em que a companhia paga o imposto. Se o mês não tiver esse dia, vence no último.",
  adjustment: "Se o vencimento cair em dia sem expediente",
  previousBusinessDay: "Antecipar para o dia útil anterior",
  previousBusinessDayHelp:
    "Fim de semana, feriado nacional, Carnaval e Corpus Christi: vence no dia útil antes. Ex.: dia 20 num domingo vence na sexta, dia 18.",
  keepDay: "Manter o dia, mesmo sem expediente",
  keepDayHelp: "O vencimento fica no dia, ainda que o banco esteja fechado.",
  previousBusinessDayRead: "Antecipa para o dia útil anterior",
  keepDayRead: "Mantém o dia, mesmo sem expediente",
  redoWarning:
    "Ao salvar, os meses deste imposto que nunca tiveram baixa passam a vencer pela nova regra, mesmo os que você mudou a data à mão. Os meses que já tiveram baixa (mesmo estornada) e os divididos em parcelas ficam como estão. Os donos vão receber um aviso desta mudança.",
  redoTitle: "Refazer os vencimentos dos meses?",
  redoConfirm: "Salvar e refazer",
  active: "Ativo",
  activeHelp:
    "Desmarque para parar de reter este imposto nas compras novas. As compras que já o retiveram continuam como estão.",
  editNotice:
    "Mudar o percentual ou o favorecido vale para as compras novas e para os meses que ainda não existem. Mudar o dia ou o ajuste do vencimento também refaz a data dos meses já criados (veja abaixo). As compras que já retiveram este imposto guardam o que foi retido.",
  register: "Cadastrar imposto",
  registering: "Cadastrando…",
  save: "Salvar",
  saving: "Salvando…",
  created: "Imposto cadastrado.",
  saved: "Alterações salvas.",
  remove: "Remover imposto",
  back: "Voltar",
  situation: "Situação",
  newPurchases: "Nas compras novas",
  due: "Vencimento",
};

export function dueSentence(day: number): string {
  return `Vence no dia ${day} do mês seguinte`;
}

export function redoDescription(name: string): string {
  return `Os meses de ${name} que nunca tiveram baixa passam a vencer pela nova regra, mesmo os que você mudou a data à mão. Os meses que já tiveram baixa, mesmo estornada, e os divididos em parcelas ficam como estão.`;
}

export function redoneToast(update: WithholdingTaxUpdate): string {
  const { months_recalculated: recalculated, months_kept: kept } = update.meta;
  return monthsRedoneText(recalculated, kept);
}

const REDO_ASKED = "redo_asked";

const API_ERRORS: ApiErrorOptions<WithholdingTaxFormInput> = {
  codes: { withholding_tax_name_in_use: "name", conflict: "none", [REDO_ASKED]: "none" },
  fields: {
    name: "name",
    rate: "rate",
    rate_reason: "rateReason",
    due_day: "dueDay",
    due_day_adjustment: "dueDayAdjustment",
    payee_id: "payee",
    withheld_by_default: "withheldByDefault",
    withholding_reason: "stopReason",
  },
};

const DEFAULT_OPTIONS = [
  {
    value: "true",
    label: WITHHOLDING_TAX_FORM_TEXTS.withheld,
    description: WITHHOLDING_TAX_FORM_TEXTS.withheldHelp,
  },
  {
    value: "false",
    label: WITHHOLDING_TAX_FORM_TEXTS.notWithheld,
    description: WITHHOLDING_TAX_FORM_TEXTS.notWithheldHelp,
  },
] as const;

const ADJUSTMENT_OPTIONS = [
  {
    value: "previous_business_day",
    label: WITHHOLDING_TAX_FORM_TEXTS.previousBusinessDay,
    description: WITHHOLDING_TAX_FORM_TEXTS.previousBusinessDayHelp,
  },
  {
    value: "none",
    label: WITHHOLDING_TAX_FORM_TEXTS.keepDay,
    description: WITHHOLDING_TAX_FORM_TEXTS.keepDayHelp,
  },
] as const;

type FormTarget = ApiErrorTarget<WithholdingTaxFormInput>;

function defaultsOf(tax: WithholdingTax | null): WithholdingTaxFormInput {
  if (!tax) {
    return {
      name: "",
      rate: null,
      rateReason: "",
      withheldByDefault: null,
      payee: null,
      dueDay: "",
      dueDayAdjustment: "previous_business_day",
      active: true,
      stopReason: "",
    };
  }
  return {
    name: tax.name,
    rate: percentInputText(tax.rate) === "" ? null : tax.rate,
    rateReason: "",
    withheldByDefault: tax.withheld_by_default ? "true" : "false",
    payee: tax.payee_id,
    dueDay: String(tax.due_day),
    dueDayAdjustment: dueDayAdjustmentOf(tax.due_day_adjustment),
    active: tax.active,
    stopReason: "",
  };
}

function changesOf(tax: WithholdingTax, values: WithholdingTaxFormValues): UpdateWithholdingTaxBody {
  const body: UpdateWithholdingTaxBody = {};
  if (values.name !== tax.name) body.name = values.name;
  if (values.rate_reason !== undefined) {
    body.rate = values.rate;
    body.rate_reason = values.rate_reason;
  }
  if (values.withheld_by_default !== tax.withheld_by_default) body.withheld_by_default = values.withheld_by_default;
  if (values.payee_id !== null && values.payee_id !== tax.payee_id) body.payee_id = values.payee_id;
  if (values.due_day !== tax.due_day) body.due_day = values.due_day;
  if (values.due_day_adjustment !== dueDayAdjustmentOf(tax.due_day_adjustment)) {
    body.due_day_adjustment = values.due_day_adjustment;
  }
  if (values.active !== tax.active) body.active = values.active;
  if (values.withholding_reason !== undefined) body.withholding_reason = values.withholding_reason;
  return body;
}

function redoesDueDates(body: UpdateWithholdingTaxBody): boolean {
  return body.due_day !== undefined || body.due_day_adjustment !== undefined;
}

function RedoWarning({ tax }: { tax: WithholdingTax }) {
  const dueDay = useWatch<WithholdingTaxFormInput, "dueDay">({ name: "dueDay" });
  const adjustment = useWatch<WithholdingTaxFormInput, "dueDayAdjustment">({ name: "dueDayAdjustment" });
  const changed = Number(dueDay) !== tax.due_day || adjustment !== dueDayAdjustmentOf(tax.due_day_adjustment);
  if (!changed) return null;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>{WITHHOLDING_TAX_FORM_TEXTS.redoWarning}</AlertDescription>
    </Alert>
  );
}

function WithholdingTaxForm({ tax }: { tax: WithholdingTax | null }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const activeHelpId = useId();
  const canReadPartners = useCan("partner:read");
  const register = useRegisterWithholdingTax();
  const update = useUpdateWithholdingTax();
  const alertRef = useRef<HTMLDivElement>(null);
  const [current, setCurrent] = useState(tax);
  const [conflict, setConflict] = useState<string | null>(null);
  const formId = useId();
  const [redo, setRedo] = useState<{ id: string; body: UpdateWithholdingTaxBody } | null>(null);
  const redoFailure = useRef<{ target: FormTarget; conflict: boolean } | null>(null);
  const editing = current !== null;
  const payeeEditable = canReadPartners;
  const schema = useMemo(
    () => withholdingTaxFormSchema({ payeeRequired: payeeEditable, savedRate: current?.rate ?? null, saved: current }),
    [payeeEditable, current],
  );
  const form = useForm<WithholdingTaxFormInput, unknown, WithholdingTaxFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaultsOf(tax),
  });
  const blocked = !editing && !canReadPartners;
  const asksRateReason = rateChanged(current?.rate ?? null, useWatch({ control: form.control, name: "rate" }));

  const [withheldByDefault, active] = useWatch({ control: form.control, name: ["withheldByDefault", "active"] });
  const asksStopReason = stopsWithholding(current, { withheldByDefault, active });

  useEffect(() => {
    if (!editing) form.setFocus("name");
  }, [editing, form]);

  useEffect(() => {
    if (conflict) alertRef.current?.focus();
  }, [conflict]);

  const refresh = async () => {
    if (!current) return;
    const fresh = await queryClient.fetchQuery({ ...withholdingTaxQueryOptions(current.id), staleTime: 0 }).catch(sayReadError);
    if (!fresh) return;
    setCurrent(fresh);
    form.reset(defaultsOf(fresh));
    setConflict(null);
  };

  const confirmRedo = async () => {
    if (!redo) return;
    try {
      const result = await update.mutateAsync(redo);
      notify.success(redoneToast(result));
      router.push(LIST_PATH);
    } catch (error) {
      const conflicted = isApiError(error) && error.code === "conflict";
      if (conflicted) setConflict(error.message);
      redoFailure.current = { target: applyApiError(form, error, API_ERRORS), conflict: conflicted };
    }
  };

  const focusAfterRedo = (event: Event) => {
    event.preventDefault();
    const failure = redoFailure.current;
    redoFailure.current = null;
    const root = document.getElementById(formId);
    if (failure?.conflict) {
      alertRef.current?.focus();
      return;
    }
    if (failure && failure.target !== "none" && failure.target !== "toast" && failure.target !== "alert") {
      form.setFocus(failure.target);
      return;
    }
    if (failure?.target === "alert") {
      root?.querySelector<HTMLElement>("[data-form-alert]")?.focus();
      return;
    }
    root?.querySelector<HTMLElement>('button[type="submit"]')?.focus();
  };

  const onSubmit = async (values: WithholdingTaxFormValues) => {
    setConflict(null);
    if (blocked) return;
    try {
      if (!current) {
        await register.mutateAsync({
          name: values.name,
          rate: values.rate,
          withheld_by_default: values.withheld_by_default,
          payee_id: values.payee_id ?? "",
          due_day: values.due_day,
          due_day_adjustment: values.due_day_adjustment,
          active: true,
        });
        notify.success(WITHHOLDING_TAX_FORM_TEXTS.created);
        router.push(LIST_PATH);
        return;
      }
      const body = changesOf(current, values);
      if (redoesDueDates(body)) {
        setRedo({ id: current.id, body });
        throw new ApiError({ status: 0, code: REDO_ASKED, message: "" });
      }
      if (Object.keys(body).length > 0) await update.mutateAsync({ id: current.id, body });
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setConflict(error.message);
      throw error;
    }
    notify.success(WITHHOLDING_TAX_FORM_TEXTS.saved);
    router.push(LIST_PATH);
  };

  return (
    <>
      <Form id={formId} form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-4">
        {editing ? (
          <Alert variant="info" role="status">
            <Info aria-hidden="true" />
            <AlertDescription>{WITHHOLDING_TAX_FORM_TEXTS.editNotice}</AlertDescription>
          </Alert>
        ) : null}
        {conflict ? <RefreshAlert alertRef={alertRef} message={conflict} onRefresh={() => void refresh()} /> : null}
        <InfoNotice messages={blocked ? [PARTNERS_NO_PERMISSION] : []} />
        <FormField
          control={form.control}
          name="name"
          label={WITHHOLDING_TAX_FORM_TEXTS.name}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              autoComplete="off"
              maxLength={200}
              placeholder={WITHHOLDING_TAX_FORM_TEXTS.namePlaceholder}
            />
          )}
        />
        <FormField
          control={form.control}
          name="rate"
          label={WITHHOLDING_TAX_FORM_TEXTS.rate}
          render={({ field, controlProps }) => (
            <PercentInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
              className="max-w-32"
            />
          )}
        />
        {asksRateReason ? (
          <WithholdingReasonField
            control={form.control}
            name="rateReason"
            label={WITHHOLDING_REASON_TEXTS.rateChanged}
          />
        ) : null}
        <RadioField
          control={form.control}
          name="withheldByDefault"
          legend={WITHHOLDING_TAX_FORM_TEXTS.withheldByDefault}
          options={DEFAULT_OPTIONS}
          className="md:grid-cols-2"
        />
        {payeeEditable ? (
          <FormField
            control={form.control}
            name="payee"
            label={WITHHOLDING_TAX_FORM_TEXTS.payee}
            description={WITHHOLDING_TAX_FORM_TEXTS.payeeHelp}
            render={({ field, controlProps }) => (
              <PartnerCombobox
                {...controlProps}
                ref={field.ref}
                value={field.value}
                onChange={(next) => field.onChange(next)}
                onBlur={field.onBlur}
              />
            )}
          />
        ) : editing ? (
          <LabeledValueList>
            <LabeledValue label={WITHHOLDING_TAX_FORM_TEXTS.payee} value={current.payee_name ?? REMOVED_PARTNER_LABEL} />
          </LabeledValueList>
        ) : (
          <div className="flex flex-col gap-1">
            <p className="text-sm font-medium">{WITHHOLDING_TAX_FORM_TEXTS.payee}</p>
            <p className="text-sm text-muted-foreground">{PARTNERS_NO_PERMISSION}</p>
          </div>
        )}
        <FormField
          control={form.control}
          name="dueDay"
          label={WITHHOLDING_TAX_FORM_TEXTS.dueDay}
          description={WITHHOLDING_TAX_FORM_TEXTS.dueDayHelp}
          render={({ field, controlProps }) => (
            <NumberTextInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onBlur={field.onBlur}
              sanitize={(text) => text.replace(/\D/g, "").slice(0, 2)}
              onChange={field.onChange}
              inputMode="numeric"
              className="max-w-32 tabular-nums max-md:h-11"
            />
          )}
        />
        <RadioField
          control={form.control}
          name="dueDayAdjustment"
          legend={WITHHOLDING_TAX_FORM_TEXTS.adjustment}
          options={ADJUSTMENT_OPTIONS}
          note={current ? <RedoWarning tax={current} /> : undefined}
        />
        {editing ? (
          <Controller
            control={form.control}
            name="active"
            render={({ field }) => (
              <div className="flex flex-col gap-1">
                <label className="flex min-h-11 cursor-pointer items-center gap-2 text-sm font-medium md:min-h-9">
                  <Checkbox
                    ref={field.ref}
                    checked={field.value}
                    aria-describedby={activeHelpId}
                    onBlur={field.onBlur}
                    onCheckedChange={(checked) => field.onChange(checked === true)}
                  />
                  {WITHHOLDING_TAX_FORM_TEXTS.active}
                </label>
                <p id={activeHelpId} className="text-sm text-muted-foreground">
                  {WITHHOLDING_TAX_FORM_TEXTS.activeHelp}
                </p>
              </div>
            )}
          />
        ) : null}
        {asksStopReason ? (
          <WithholdingReasonField
            control={form.control}
            name="stopReason"
            label={WITHHOLDING_REASON_TEXTS.taxStopped}
          />
        ) : null}
        <FormActions
          submitLabel={editing ? WITHHOLDING_TAX_FORM_TEXTS.save : WITHHOLDING_TAX_FORM_TEXTS.register}
          pendingLabel={editing ? WITHHOLDING_TAX_FORM_TEXTS.saving : WITHHOLDING_TAX_FORM_TEXTS.registering}
          onCancel={() => router.push(LIST_PATH)}
          submitDisabled={blocked}
        />
      </Form>
      {current ? (
        <ConfirmDialog
          open={redo !== null}
          onOpenChange={(open) => {
            if (!open) setRedo(null);
          }}
          title={WITHHOLDING_TAX_FORM_TEXTS.redoTitle}
          description={redoDescription(current.name)}
          confirmLabel={WITHHOLDING_TAX_FORM_TEXTS.redoConfirm}
          pendingLabel={WITHHOLDING_TAX_FORM_TEXTS.saving}
          cancelLabel={WITHHOLDING_TAX_FORM_TEXTS.back}
          variant="default"
          onConfirm={confirmRedo}
          onCloseAutoFocus={focusAfterRedo}
        />
      ) : null}
    </>
  );
}

function WithholdingTaxReadOnly({ tax }: { tax: WithholdingTax }) {
  const router = useRouter();
  const texts = WITHHOLDING_TAX_FORM_TEXTS;
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label={texts.name} value={tax.name} />
        <LabeledValue label={texts.rate} value={formatPercent(tax.rate)} />
        <LabeledValue label={texts.newPurchases} value={tax.withheld_by_default ? texts.withheld : texts.notWithheld} />
        <LabeledValue label={texts.payee} value={tax.payee_name ?? REMOVED_PARTNER_LABEL} />
        <LabeledValue label={texts.due} value={dueSentence(tax.due_day)} />
        <LabeledValue
          label={texts.adjustment}
          value={
            dueDayAdjustmentOf(tax.due_day_adjustment) === "none" ? texts.keepDayRead : texts.previousBusinessDayRead
          }
        />
        <LabeledValue label={texts.situation} value={<TaxActiveBadge active={tax.active} />} />
      </LabeledValueList>
      <div className="flex md:justify-end">
        <Button
          type="button"
          variant="outline"
          className="max-md:w-full"
          onClick={() => router.push(LIST_PATH)}
        >
          {texts.back}
        </Button>
      </div>
    </div>
  );
}

function WithholdingTaxEdit({ id }: { id: string }) {
  const router = useRouter();
  const tax = useWithholdingTax(id);
  const canUpdate = useCan("withholding_tax:update");
  const canDelete = useCan("withholding_tax:delete");
  const [confirming, setConfirming] = useState(false);

  if (tax.isPending) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current="Imposto" />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton blocks={5} />
      </div>
    );
  }
  if (tax.isLoadingError && isForbidden(tax.error)) return <ForbiddenState />;
  if (tax.isLoadingError && isNotFound(tax.error)) return <NotFoundState listName="impostos" listHref={LIST_PATH} />;
  if (!tax.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title="Imposto" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Imposto" />} />
        <ErrorAlert message={errorMessage(tax.error)} onRetry={() => void tax.refetch()} />
      </div>
    );
  }

  const data = tax.data;
  const leave = () => router.push(LIST_PATH);
  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={data.name} />
      <PageHeader
        title={data.name}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={data.name} />}
        actions={
          canDelete ? (
            <Button
              type="button"
              variant="outline"
              className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
              onClick={() => setConfirming(true)}
            >
              {WITHHOLDING_TAX_FORM_TEXTS.remove}
            </Button>
          ) : null
        }
      />
      {canUpdate ? <WithholdingTaxForm tax={data} /> : <WithholdingTaxReadOnly tax={data} />}
      <RemoveWithholdingTaxDialog
        target={{ id: data.id, name: data.name, active: data.active }}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={leave}
        onGone={leave}
      />
    </div>
  );
}

export function WithholdingTaxCreatePage() {
  const canCreate = useCan("withholding_tax:create");
  if (!canCreate) return <ForbiddenState />;
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={WITHHOLDING_TAX_FORM_TEXTS.newTitle}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={WITHHOLDING_TAX_FORM_TEXTS.newTitle} />}
      />
      <WithholdingTaxForm tax={null} />
    </div>
  );
}

export function WithholdingTaxEditPage({ id }: { id: string }) {
  const canRead = useCan("withholding_tax:read");
  return canRead ? <WithholdingTaxEdit id={id} /> : <ForbiddenState />;
}
