"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { parseAsString, useQueryStates } from "nuqs";
import { useEffect, useId, useMemo, useRef, useState, type MouseEvent } from "react";
import { useForm, useWatch } from "react-hook-form";

import { DocumentTitle } from "@/components/shared/document-title";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MoneyInput } from "@/components/shared/money-input";
import { WarningNote } from "@/components/shared/warning-note";
import { useNegativeBalanceConfirm } from "@/components/shared/negative-balance-confirm";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { isRepeatedBill, REPEATED_BILL, repeatedBillContent } from "@/components/shared/repeated-bill";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import {
  REQUEST_REFUSALS,
  rereadIfChanged,
  SEE_REQUEST,
  launchedHref,
  overApprovalText,
  supplierHint,
  type ExpensePreset,
} from "@/lib/expense-preset";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  isFirstAnswerLost,
  isLostAnswer,
  useRegisterKey,
} from "@/lib/api/register-key";
import { sayReadError } from "@/lib/api/say-read-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useFocusAfterSubmit } from "@/lib/use-focus-after-submit";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { machineKeys } from "@/lib/records/machines";
import { partnerKeys } from "@/lib/records/partners";
import { plantingKeys } from "@/lib/records/plantings";

import { categoryKeys, titleKeys } from "../api/keys";
import {
  REGISTER_TITLE_PATH,
  titleQueryOptions,
  useRegisterTitle,
  useTitle,
  useUpdateTitle,
  type TitleDetail,
  type UpdateTitleBody,
} from "../api/titles";
import {
  BROKERAGE_DATE_NOTICE,
  BROKERAGE_ORIGIN,
  CATEGORIES_NO_PERMISSION,
  NO_PAYEE_LABEL,
  payeeLabel,
  TITLE_KIND_TEXTS,
  WITHHELD_TAX_ORIGIN,
  WITHHELD_TAX_TOTAL_NOTICE,
  REMOVED_CATEGORY_LABEL,
  isIntercompanyOrigin,
  originWords,
  type TitleKind,
} from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { purchaseRequestPath, titleHref, titleListPath } from "../lib/paths";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { sameInstallments } from "../schemas/installments-schema";
import { titleFormSchema, type TitleFormInput, type TitleFormValues } from "../schemas/title-schema";
import { TITLE_TEXTS } from "../shared-accounts/texts";
import { shortText } from "../lib/text-limits";
import { CategorySelect } from "./category-select";
import { DoubleCountWarning } from "./double-count-warning";
import { BlocksSkeleton, InfoNotice, READ_ONLY_TEXT, RefreshAlert, TitleSkeleton } from "./detail-parts";
import { ExpenseChangeAlert, installmentsAfter } from "./expense-change-alert";
import { InstallmentsField, InstallmentsTable } from "./installments-field";
import { MachineField } from "./machine-field";
import { PlantingField, useShowsPlanting } from "./planting-field";
import { requestExpenseNotice } from "./purchase-request-value";
import { BrokerageContractLink, OriginLink } from "./title-origin";

export const TITLE_FORM_TEXTS = {
  descriptionHelp: "Exemplo: Conta de energia de outubro.",
  payeeHelp:
    "Deixe vazio para contas como energia, taxas e impostos. Se quiser, escolha quem recebe. Na guia da folha, escolha um favorecido com CNPJ: sem ele, o contador não a encontra.",
  clearPayee: "Limpar favorecido",
  payeeCleared: "Favorecido removido.",
  total: "Valor total",
  saved: "Alterações salvas.",
  cleared: "Formulário limpo.",
  hasSettlements:
    "Esta conta já tem baixa, então as parcelas não podem mudar. Para mudá-las, estorne as baixas na página da conta.",
  seeTitle: "Ver a conta",
  lostOnRefresh: "Ao atualizar, o que você digitou se perde.",
};

const KIND_FORM_TEXTS: Readonly<
  Record<TitleKind, { newTitle: string; submit: string; another: string; done: string }>
> = {
  payable: {
    newTitle: "Nova conta a pagar",
    submit: "Registrar conta a pagar",
    another: "Registrar e cadastrar outra",
    done: "Conta a pagar registrada.",
  },
  receivable: {
    newTitle: "Nova conta a receber",
    submit: "Registrar conta a receber",
    another: "Registrar e cadastrar outra",
    done: "Conta a receber registrada.",
  },
};

const CHANGES_ALLOWED = "Você pode mudar a descrição, a categoria e a divisão em parcelas.";

export function generatedNotice(origin: string): string {
  if (origin === WITHHELD_TAX_ORIGIN) return `${WITHHELD_TAX_TOTAL_NOTICE} ${CHANGES_ALLOWED}`;
  if (isIntercompanyOrigin(origin)) return TITLE_TEXTS.generatedNotice;
  return `Esta conta vem de ${originWords(origin).indefinite}. O valor total é o da operação e não muda. ${CHANGES_ALLOWED}`;
}

const API_ERRORS: ApiErrorOptions<TitleFormInput> = {
  codes: {
    category_kind_mismatch: "category",
    not_found: "alert",
    forbidden: "alert",
    conflict: "none",
    title_total_fixed: "none",
    title_has_settlements: "none",
    period_closed: "alert",
    purchase_request_not_bought: "none",
    purchase_request_has_expense: "none",
    [REPEATED_BILL]: "none",
    ...REGISTER_KEY_ERRORS,
  },
  fields: {
    partner_id: "partner",
    category_id: "category",
    description: "description",
    planting_id: "planting",
    machine_id: "machine",
  },
};

type Mode =
  | { kind: "create"; preset?: ExpensePreset | null }
  | { kind: "edit"; title: TitleDetail };

function defaultsOf(mode: Mode, partner: string | null, today: string): TitleFormInput {
  if (mode.kind === "create") {
    const preset = mode.preset;
    return {
      description: preset?.description ?? "",
      partner,
      category: null,
      total: preset?.amount ?? null,
      installments: [{ due_on: preset?.boughtOn || today, amount: preset?.amount ?? null }],
      planting: null,
      machine: null,
    };
  }
  const { title } = mode;
  return {
    description: title.description,
    partner: title.partner_id,
    category: title.category_id,
    total: title.amount,
    installments: title.installments.map((installment) => ({
      due_on: installment.due_on,
      amount: installment.amount,
    })),
    planting: title.planting_id,
    machine: title.machine_id,
  };
}

function changesOf(title: TitleDetail, values: TitleFormValues): UpdateTitleBody {
  const body: UpdateTitleBody = {};
  if (values.description !== title.description) body.description = values.description;
  if (values.category !== title.category_id) body.category_id = values.category;
  if (title.origin === "manual" && title.kind === "payable" && values.partner !== title.partner_id) {
    body.partner_id = values.partner;
  }
  if (values.planting !== title.planting_id) body.planting_id = values.planting;
  if (values.machine !== title.machine_id) body.machine_id = values.machine;
  const original = title.installments.map((installment) => ({
    due_on: installment.due_on,
    amount: installment.amount,
  }));
  if (values.installments && !sameInstallments(values.installments, original)) {
    body.installments = values.installments;
  }
  return body;
}

type PayeeRule = { optional: boolean; clearable: boolean; locked: boolean };

function payeeRule(kind: TitleKind, current: TitleDetail | null): PayeeRule {
  const manualPayable = kind === "payable" && (current === null || current.origin === "manual");
  if (!manualPayable) return { optional: false, clearable: false, locked: current !== null };
  const settled = current?.has_settlements === true;
  return { optional: true, clearable: !settled, locked: settled && current?.partner_id != null };
}

function TitleFormBody({ mode, kind }: { mode: Mode; kind: TitleKind }) {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const formId = useId();
  const preset = mode.kind === "create" ? (mode.preset ?? null) : null;
  const kindTexts = TITLE_KIND_TEXTS[kind];
  const formTexts = KIND_FORM_TEXTS[kind];
  const [url] = useQueryStates({ parceiro: parseAsString });
  const [today] = useState(() => todayInBrasilia());
  const [current, setCurrent] = useState<TitleDetail | null>(mode.kind === "edit" ? mode.title : null);
  const editing = current !== null;
  const generated = current !== null && current.origin !== "manual";
  const fromBrokerage = current?.origin === BROKERAGE_ORIGIN;
  const locked = current?.has_settlements === true || fromBrokerage;
  const { optional: optionalPartner, clearable: clearablePartner, locked: partnerLocked } = preset
    ? { optional: false, clearable: false, locked: false }
    : payeeRule(kind, current);
  const fixedTotal = generated && current ? current.amount : null;
  const schema = useMemo(
    () =>
      titleFormSchema({
        requirePartner: (kind === "receivable" && !editing) || preset !== null,
        withInstallments: !locked,
        fixedTotal,
      }),
    [kind, editing, locked, fixedTotal, preset],
  );
  const form = useForm<TitleFormInput, unknown, TitleFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaultsOf(mode, url.parceiro, today),
  });
  const register = useRegisterTitle(kind);
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_TITLE_PATH, kind);
  const update = useUpdateTitle(current?.id ?? "");
  const canReadPartners = useCan("partner:read");
  const canReadCategories = useCan("category:read");
  const canReadTitles = useCan("title:read");
  const canReadRequests = useCan("purchase_request:read");
  const advice = useSettlementAdvice();
  const leavePath = canReadTitles ? titleListPath(kind) : "/";
  const withPlanting = useShowsPlanting() && kind === "payable" && !generated;
  const planting = useWatch({ control: form.control, name: "planting" });
  const supplier = useWatch({ control: form.control, name: "partner" });
  const category = useWatch({ control: form.control, name: "category" });
  const another = useRef(false);
  const lastAnother = useRef(false);
  const answerLost = useRef(false);
  const outcome = useRegisterOutcome();
  const confirmedRepeat = useRef<string | null>(null);
  const focusLater = useFocusAfterSubmit(form.control);
  const repeatedBill = useNegativeBalanceConfirm({
    onBack: () => focusLater(() => form.setFocus("description")),
  });
  const focusAfterSave = useRef(false);
  const [fieldsKey, setFieldsKey] = useState(0);
  const [status, setStatus] = useState("");
  const [blocking, setBlocking] = useState<{ message: string; conflict: boolean } | null>(null);
  const total = useWatch({ control: form.control, name: "total" });
  const rows = useWatch({ control: form.control, name: "installments" });
  const manyFields = !locked && rows.length >= 3;
  const typedTotal = typeof total === "number" ? total : null;
  const overApproval = overApprovalText(typedTotal, preset?.approvalFrom);
  const { isSubmitting } = form.formState;

  const blockers = [
    ...(!editing && (kind === "receivable" || preset) && !canReadPartners ? [PARTNERS_NO_PERMISSION] : []),
    ...(!canReadCategories ? [CATEGORIES_NO_PERMISSION] : []),
  ];

  useEffect(() => {
    if (!editing) form.setFocus("description");
  }, [editing, form]);

  useEffect(() => {
    if (isSubmitting || !focusAfterSave.current) return;
    focusAfterSave.current = false;
    form.setFocus("description");
  }, [isSubmitting, form]);

  const refreshPickers = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: categoryKeys.all }),
      queryClient.invalidateQueries({ queryKey: partnerKeys.all }),
      queryClient.invalidateQueries({ queryKey: plantingKeys.all }),
      queryClient.invalidateQueries({ queryKey: machineKeys.all }),
    ]);

  const refresh = async () => {
    void refreshPickers();
    if (!current) {
      setBlocking(null);
      return;
    }
    const fresh = await queryClient.fetchQuery({ ...titleQueryOptions(current.id), staleTime: 0 }).catch(sayReadError);
    if (!fresh) return;
    setBlocking(null);
    setCurrent(fresh);
    form.reset(defaultsOf({ kind: "edit", title: fresh }, null, today));
    setFieldsKey((key) => key + 1);
  };

  const handleError = (error: unknown) => {
    if (!isApiError(error)) return;
    if (error.code === "category_kind_mismatch" || error.status === 404) void refreshPickers();
    if (error.code === "conflict") setBlocking({ message: error.message, conflict: true });
    if (error.code === "period_closed" && current) {
      void queryClient.invalidateQueries({ queryKey: titleKeys.detail(current.id) });
    }
    if (error.code === "title_has_settlements") form.resetField("partner");
    if (REQUEST_REFUSALS.has(error.code)) setBlocking({ message: error.message, conflict: false });
    if (error.code === "title_total_fixed" || error.code === "title_has_settlements") {
      setBlocking({ message: error.message, conflict: false });
    }
  };

  const onSubmit = async (values: TitleFormValues) => {
    setStatus("");
    setBlocking(null);
    const again = another.current;
    another.current = false;
    lastAnother.current = again;
    if (blockers.length > 0) return;
    if (current) {
      const body = changesOf(current, values);
      if (Object.keys(body).length > 0) {
        try {
          await update.mutateAsync({ ...body, version: current.version });
        } catch (error) {
          handleError(error);
          throw error;
        }
      }
      notify.success(TITLE_FORM_TEXTS.saved);
      router.push(titleHref(current.id, kind));
      return;
    }
    let created: Awaited<ReturnType<typeof register.mutateAsync>>;
    const typed = JSON.stringify(values);
    const save = (confirmed: boolean) =>
      register.mutateAsync({
        answerLost: answerLost.current,
        kind,
        ...(values.partner ? { partner_id: values.partner } : {}),
        description: values.description,
        category_id: values.category,
        installments: values.installments ?? [],
        ...(withPlanting && values.planting ? { planting_id: values.planting } : {}),
        ...(withPlanting && values.machine ? { machine_id: values.machine } : {}),
        ...(preset ? { purchase_request_id: preset.requestId, purchase_request_version: preset.version } : {}),
        ...(confirmed ? { confirm_duplicate: true } : {}),
      });
    const saveConfirmed = () => {
      confirmedRepeat.current = typed;
      return save(true);
    };
    try {
      created =
        confirmedRepeat.current === typed
          ? await saveConfirmed()
          : await save(false).catch((refusal: unknown) => {
              if (!isRepeatedBill(refusal) || outcome.hasLeft()) throw refusal;
              return repeatedBill.ask(refusal, saveConfirmed, repeatedBillContent(refusal));
            });
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (!isLostAnswer(error)) confirmedRepeat.current = null;
      handleError(error);
      if (outcome.refusedAfterLeaving(error)) return;
      await rereadIfChanged(error, preset);
      throw error;
    }
    answerLost.current = false;
    confirmedRepeat.current = null;
    const { title, alreadySaved } = created;
    outcome.saved(alreadySaved, formTexts.done);
    if (outcome.hasLeft()) return;
    const activeCompanyId = getActiveCompanyId();
    if (activeCompanyId && activeCompanyId !== companyId) {
      router.push(leavePath);
      return;
    }
    if (preset) {
      router.push(launchedHref(preset));
      return;
    }
    if (!again) {
      router.push(canReadTitles ? titleHref(title.id, kind) : leavePath);
      return;
    }
    form.reset({
      description: "",
      partner: null,
      category: values.category,
      total: null,
      installments: [{ due_on: today, amount: null }],
      planting: null,
      machine: null,
    });
    setFieldsKey((key) => key + 1);
    focusAfterSave.current = true;
    setStatus(`${alreadySaved ? ALREADY_SAVED_MESSAGE : formTexts.done} ${TITLE_FORM_TEXTS.cleared}`);
  };

  const submitAnother = () => {
    another.current = true;
    const element = document.getElementById(formId);
    if (element instanceof HTMLFormElement) element.requestSubmit();
  };

  const resetIntent = (event: MouseEvent<HTMLDivElement>) => {
    if (event.target instanceof Element && event.target.closest('button[type="submit"]')) {
      another.current = false;
    }
  };

  const change = preset?.change ?? null;
  const [taken, setTaken] = useState(false);

  const takeChange = (next: ExpensePreset) => {
    if (!preset) return;
    const typed = { shouldDirty: true };
    if (form.getValues("description") === preset.description) form.setValue("description", next.description, typed);
    if (next.storeName !== preset.storeName) form.setValue("partner", null, typed);
    form.setValue("total", next.amount, typed);
    setTaken(true);
    form.setValue("installments", installmentsAfter(form.getValues("installments"), preset, next, today), typed);
  };

  const cancelPath = preset ? preset.requestHref : current ? titleHref(current.id, kind) : leavePath;
  const expectedTotal = fixedTotal ?? typedTotal;

  return (
    <div onClickCapture={resetIntent} className="flex flex-col gap-4">
      {!editing && !preset ? (
        <Button
          type="button"
          variant="outline"
          className="w-full md:hidden"
          disabled={blockers.length > 0}
          onClick={submitAnother}
        >
          {formTexts.another}
        </Button>
      ) : null}
      <p role="status" className="sr-only">
        {status}
      </p>
      <Form
        id={formId}
        form={form}
        onSubmit={onSubmit}
        apiErrors={API_ERRORS}
        errorSummary={manyFields}
        className="gap-4"
      >
        {change ? (
          <ExpenseChangeAlert change={change} onTake={takeChange} onDecided={() => form.setFocus("total")} />
        ) : null}
        {blocking ? (
          blocking.conflict ? (
            <RefreshAlert
              message={`${blocking.message} ${TITLE_FORM_TEXTS.lostOnRefresh}`}
              onRefresh={() => void refresh()}
            />
          ) : (
            <Alert variant="destructive" role="alert">
              <CircleAlert aria-hidden="true" />
              <AlertDescription className="flex flex-col items-start gap-1">
                <p>{blocking.message}</p>
                {current ? (
                  <Link href={titleHref(current.id, kind)} className="font-medium">
                    {TITLE_FORM_TEXTS.seeTitle}
                  </Link>
                ) : preset ? (
                  <Button asChild variant="outline" className="mt-2 text-foreground no-underline!">
                    <Link href={preset.requestHref}>{SEE_REQUEST}</Link>
                  </Button>
                ) : null}
              </AlertDescription>
            </Alert>
          )
        ) : null}
        <EarlierRecordActions
          href={canReadTitles ? titleListPath(kind) : undefined}
          label={`Ver ${kindTexts.listLower}`}
          onRegisterAsNew={() => {
            renewKey();
            answerLost.current = false;
            another.current = lastAnother.current;
          }}
        />
        <InfoNotice messages={blockers} />
        {current?.purchase_request_id && current.purchase_request_number ? (
          <Alert variant="info" role="status">
            <Info aria-hidden="true" />
            <AlertDescription className="flex flex-col items-start gap-1">
              <p>{requestExpenseNotice(current.purchase_request_number, locked)}</p>
              {canReadRequests ? (
                <Link href={purchaseRequestPath(current.purchase_request_id)} className="font-medium">
                  {SEE_REQUEST}
                </Link>
              ) : null}
            </AlertDescription>
          </Alert>
        ) : null}
        {generated && !locked && current ? (
          <Alert variant="info" role="status">
            <Info aria-hidden="true" />
            <AlertDescription className="flex flex-col items-start gap-1">
              <p>{generatedNotice(current.origin)}</p>
              <OriginLink title={current} />
            </AlertDescription>
          </Alert>
        ) : null}
        <FormField
          control={form.control}
          name="description"
          label="Descrição"
          description={TITLE_FORM_TEXTS.descriptionHelp}
          render={({ field, controlProps }) => (
            <Input {...controlProps} {...field} autoComplete="off" />
          )}
        />
        <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
          {partnerLocked && current ? (
            <LabeledValueList>
              <LabeledValue
                label={kindTexts.partnerLabel}
                value={payeeLabel(current)}
                className="sm:grid-cols-1 sm:gap-1"
              />
            </LabeledValueList>
          ) : (
            <FormField
              control={form.control}
              name="partner"
              label={kindTexts.partnerLabel}
              optional={optionalPartner}
              description={
                preset?.storeName ? supplierHint(preset.storeName) : optionalPartner ? TITLE_FORM_TEXTS.payeeHelp : undefined
              }
              render={({ field, controlProps }) => (
                <PartnerCombobox
                  {...controlProps}
                  ref={field.ref}
                  value={field.value}
                  onChange={(next) => {
                    if (next === null && field.value !== null) setStatus(TITLE_FORM_TEXTS.payeeCleared);
                    field.onChange(next);
                  }}
                  onBlur={field.onBlur}
                  {...(preset ? { typeFirst: "supplier" as const, initialSearch: preset.storeName ?? undefined } : {})}
                  {...(optionalPartner
                    ? {
                        placeholder: NO_PAYEE_LABEL,
                        ...(clearablePartner ? { clearLabel: TITLE_FORM_TEXTS.clearPayee } : {}),
                      }
                    : {})}
                />
              )}
            />
          )}
          {current && isIntercompanyOrigin(current.origin) ? (
            <LabeledValueList>
              <LabeledValue
                label="Categoria"
                value={
                  <span className="flex flex-col">
                    <span>{current.category_name ?? REMOVED_CATEGORY_LABEL}</span>
                    <span className="text-sm text-muted-foreground">{TITLE_TEXTS.categoryFixed}</span>
                  </span>
                }
                className="sm:grid-cols-1 sm:gap-1"
              />
            </LabeledValueList>
          ) : (
          <FormField
            control={form.control}
            name="category"
            label="Categoria"
            errorHint={(type) =>
              type === "category_kind_mismatch" ? `Escolha uma categoria de ${kindTexts.categoryWord}.` : null
            }
            render={({ field, controlProps }) => (
              <CategorySelect
                {...controlProps}
                ref={field.ref}
                kind={kindTexts.categoryKind}
                value={field.value}
                onChange={(next) => field.onChange(next)}
                onBlur={field.onBlur}
              />
            )}
          />
          )}
        </div>
        {withPlanting ? (
          <PlantingField
            control={form.control}
            name="planting"
            value={planting}
            onCleared={() => form.setValue("planting", null)}
          />
        ) : null}
        {withPlanting && planting ? <DoubleCountWarning supplierId={supplier} categoryId={category} /> : null}
        {withPlanting ? (
          <MachineField
            control={form.control}
            saved={current?.machine_id ? { id: current.machine_id, name: current.machine_name } : null}
          />
        ) : null}
        {locked && current ? (
          <div className="flex flex-col gap-4">
            <LabeledValueList>
              <LabeledValue label={TITLE_FORM_TEXTS.total} value={<Money value={current.amount} />} />
            </LabeledValueList>
            <Alert variant="info" role="status">
              <Info aria-hidden="true" />
              {fromBrokerage ? (
                <AlertDescription className="flex flex-col items-start gap-1">
                  <p>{BROKERAGE_DATE_NOTICE}</p>
                  <BrokerageContractLink brokerageId={current.origin_id} />
                </AlertDescription>
              ) : (
                <AlertDescription className="flex flex-col items-start gap-1">
                  <p>{advice(TITLE_FORM_TEXTS.hasSettlements)}</p>
                  <Link href={titleHref(current.id, kind)} className="font-medium">
                    {TITLE_FORM_TEXTS.seeTitle}
                  </Link>
                </AlertDescription>
              )}
            </Alert>
            <InstallmentsTable installments={current.installments} />
          </div>
        ) : (
          <>
            {generated && current ? (
              <LabeledValueList>
                <LabeledValue label={TITLE_FORM_TEXTS.total} value={<Money value={current.amount} />} />
              </LabeledValueList>
            ) : (
              <FormField
                control={form.control}
                name="total"
                label={TITLE_FORM_TEXTS.total}
                render={({ field, controlProps }) => (
                  <MoneyInput
                    {...controlProps}
                    ref={field.ref}
                    name={field.name}
                    value={field.value}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                    className="md:max-w-60"
                  />
                )}
              />
            )}
            <InstallmentsField
              key={fieldsKey}
              expectedTotal={expectedTotal}
              defaultDueOn={preset?.boughtOn || today}
              initialAutomatic={!editing}
              showMismatch={taken}
            />
          </>
        )}
        {preset?.approvalFrom ? <div role="status">{overApproval ? <WarningNote>{overApproval}</WarningNote> : null}</div> : null}
        <FormActions
          submitLabel={editing ? "Salvar" : formTexts.submit}
          pendingLabel={editing ? "Salvando…" : "Registrando…"}
          onCancel={() => router.push(cancelPath)}
          submitDisabled={blockers.length > 0 || change?.kept === false}
          secondaryAction={
            editing || preset ? undefined : (
              <Button type="button" variant="secondary" disabled={blockers.length > 0} onClick={submitAnother}>
                {formTexts.another}
              </Button>
            )
          }
        />
      </Form>
      {repeatedBill.dialog}
    </div>
  );
}

function TitleReadOnly({ title, kind }: { title: TitleDetail; kind: TitleKind }) {
  const router = useRouter();
  const texts = TITLE_KIND_TEXTS[kind];
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label="Descrição" value={title.description} />
        <LabeledValue label={texts.partnerLabel} value={payeeLabel(title)} />
        <LabeledValue label="Categoria" value={title.category_name} />
        <LabeledValue label={TITLE_FORM_TEXTS.total} value={<Money value={title.amount} />} />
      </LabeledValueList>
      <InstallmentsTable installments={title.installments} />
      <div className="flex md:justify-end">
        <Button
          type="button"
          variant="outline"
          className="max-md:w-full"
          onClick={() => router.push(titleHref(title.id, kind))}
        >
          Voltar
        </Button>
      </div>
    </div>
  );
}

function TitleEdit({ id, kind }: { id: string; kind: TitleKind }) {
  const title = useTitle(id);
  const canUpdate = useCan("title:update");
  const texts = TITLE_KIND_TEXTS[kind];
  const listPath = titleListPath(kind);

  if (title.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">
          <PageBreadcrumb trail={[{ label: texts.list, href: listPath }]} current="Editar" />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton blocks={5} />
      </div>
    );
  }
  if (title.isLoadingError && isForbidden(title.error)) return <ForbiddenState />;
  if (title.isLoadingError && isNotFound(title.error)) return <NotFoundState listName={texts.listLower} listHref={listPath} />;
  if (!title.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title="Conta" breadcrumb={<PageBreadcrumb trail={[{ label: texts.list, href: listPath }]} current="Editar" />} />
        <ErrorAlert message={errorMessage(title.error)} onRetry={() => void title.refetch()} />
      </div>
    );
  }
  const data = title.data;
  const name = shortText(data.description);
  return (
    <div className="mx-auto w-full max-w-3xl">
      <DocumentTitle title={name} />
      <PageHeader
        title={name}
        breadcrumb={
          <PageBreadcrumb
            trail={[
              { label: texts.list, href: listPath },
              { label: name, href: titleHref(data.id, kind) },
            ]}
            current="Editar"
          />
        }
      />
      {canUpdate ? (
        <TitleFormBody key={data.id} mode={{ kind: "edit", title: data }} kind={kind} />
      ) : (
        <TitleReadOnly title={data} kind={kind} />
      )}
    </div>
  );
}

export function TitleCreatePage({ kind, preset = null }: { kind: TitleKind; preset?: ExpensePreset | null }) {
  const canCreate = useCan("title:create");
  const canReadTitles = useCan("title:read");
  const companyId = useActiveCompany()?.company.id;
  if (!canCreate) return <ForbiddenState />;
  const texts = KIND_FORM_TEXTS[kind];
  return (
    <div className="mx-auto w-full max-w-3xl">
      <PageHeader
        title={texts.newTitle}
        breadcrumb={
          <PageBreadcrumb
            trail={[{ label: TITLE_KIND_TEXTS[kind].list, href: canReadTitles ? titleListPath(kind) : undefined }]}
            current={texts.newTitle}
          />
        }
      />
      {preset?.notice}
      <TitleFormBody key={companyId} mode={{ kind: "create", preset }} kind={kind} />
    </div>
  );
}

export function TitleEditPage({ id, kind }: { id: string; kind: TitleKind }) {
  const canRead = useCan("title:read");
  return canRead ? <TitleEdit id={id} kind={kind} /> : <ForbiddenState />;
}
