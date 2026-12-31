"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Plus, Trash2 } from "lucide-react";
import { useId, useState } from "react";
import { Controller, useFieldArray, useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useGuidePayables, useRevenueCodes, useSaveGuide } from "../api/guides";
import type { ChargeGuideData, GuideKind, GuidePayableData, RevenueCodeData } from "../api/types";
import { formatCompetence } from "../lib/competence";
import { RELOAD_LABEL, isConflict } from "../lib/conflict";
import { GUIDE_KINDS, GUIDE_KIND_LABELS } from "../lib/labels";
import { PAYROLL_READ } from "../lib/permissions";
import { guideSchema, type GuideInput, type GuideValues } from "../schemas/guide-schema";
import { ConflictAlert } from "./conflict-alert";
import { RevenueCodeDialog } from "./revenue-code-dialog";

export const GUIDE_DIALOG_TEXTS = {
  createTitle: (month: string) => `Registrar guia de ${month}`,
  editTitle: (guide: string) => `Editar a guia ${guide}`,
  body: "Digite os códigos e os valores como estão na guia. O sistema não sugere nenhum.",
  kind: "Guia",
  choose: "Escolha",
  thirteenth: "É a guia do 13º",
  titles: "Contas a pagar desta guia",
  titlesHelp: "Aparecem as contas de categoria de folha ainda sem guia. Os pagamentos de funcionários ficam de fora.",
  noTitles: "Nenhuma conta a pagar para vincular. Lance a guia em Contas a pagar, numa categoria de folha, e volte aqui.",
  noTitlesAsk:
    "Nenhuma conta a pagar para vincular. Peça a quem lança contas que ponha a guia em Contas a pagar, numa categoria de folha, com um favorecido que tenha CNPJ.",
  notListed:
    "A guia não está na lista? Peça a quem lança contas que a ponha em Contas a pagar, numa categoria de folha, com um favorecido que tenha CNPJ.",
  linked: "Já vinculada a esta guia",
  noPayee: "Sem favorecido",
  loadError: "Não foi possível carregar as contas e os códigos.",
  lines: "Códigos de receita",
  linesHelp: "Sem os códigos, a guia fica sem discriminação e o DARF não separa a parte do empregador.",
  code: (position: number) => `Código ${position}`,
  amount: (position: number) => `Valor do código ${position}`,
  addLine: "Adicionar código",
  newCode: "Cadastrar código de receita",
  removeLine: (position: number) => `Tirar o código ${position}`,
  save: "Salvar guia",
  saved: "Guia salva.",
};

const API_ERRORS: ApiErrorOptions<GuideInput> = {
  codes: { conflict: "none", title_linked: "titles", guide_category_not_payroll: "titles" },
  fields: { guide_kind: "kind", period: "thirteenth" },
  fallback: "alert",
};

const THIRTEENTH_KINDS: readonly string[] = ["dctfweb_darf", "darf_irrf"] satisfies GuideKind[];

export type GuideTarget = { competence: string; entry: ChargeGuideData | null };

type Bill = { id: string; text: string };

function billsOf(entry: ChargeGuideData | null, payables: readonly GuidePayableData[]): Bill[] {
  const roles = new Map(entry?.guide.titles.map((title) => [title.title_id, title.role]));
  const text = (name: string, dueOn: string | null | undefined, total: number | null | undefined) =>
    [name, dueOn ? `vence em ${formatDate(dueOn)}` : null, typeof total === "number" ? formatMoney(total) : null]
      .filter(Boolean)
      .join(" · ");
  return [
    ...(entry?.titles ?? [])
      .filter((title) => !title.removed_in_finance && roles.get(title.title_id) === "personnel")
      .map((title) => ({ id: title.title_id, text: text(GUIDE_DIALOG_TEXTS.linked, title.due_on, title.total) })),
    ...payables.map((title) => ({
      id: title.id,
      text: text(title.payee_name ?? GUIDE_DIALOG_TEXTS.noPayee, title.due_on, title.total),
    })),
  ];
}

function GuideForm({
  target: { competence, entry },
  payables,
  codes,
  onRefresh,
  onDone,
}: {
  target: GuideTarget;
  payables: readonly GuidePayableData[];
  codes: readonly RevenueCodeData[];
  onRefresh: () => Promise<unknown>;
  onDone: () => void;
}) {
  const save = useSaveGuide();
  const canSeeTitles = useCan("title:read");
  const canCreateTitle = useCan("title:create");
  const canReadPayroll = useCan(PAYROLL_READ);
  const getsEveryBill = canSeeTitles && canReadPayroll;
  const noTitles = getsEveryBill && canCreateTitle ? GUIDE_DIALOG_TEXTS.noTitles : GUIDE_DIALOG_TEXTS.noTitlesAsk;
  const id = useId();
  const [conflict, setConflict] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [newCode, setNewCode] = useState(false);
  const bills = billsOf(entry, payables);
  const other = entry?.guide.titles.filter(
    (title) =>
      title.role !== "personnel" &&
      entry.titles.some((each) => each.title_id === title.title_id && !each.removed_in_finance),
  );
  const form = useForm<GuideInput, unknown, GuideValues>({
    resolver: zodResolver(guideSchema),
    mode: "onTouched",
    defaultValues: {
      kind: entry?.guide.guide_kind ?? "",
      thirteenth: entry?.guide.period === "thirteenth",
      titles: entry
        ? bills.map((bill) => bill.id).filter((bill) => entry.guide.titles.some((title) => title.title_id === bill))
        : [],
      lines: entry?.guide.lines.map((line) => ({ code: line.revenue_code_id, amount: line.amount })) ?? [],
    },
  });
  const lines = useFieldArray({ control: form.control, name: "lines" });
  const kind = useWatch({ control: form.control, name: "kind" });
  const canBeThirteenth = competence.slice(5, 7) === "12" && THIRTEENTH_KINDS.includes(kind);

  const onSubmit = async (values: GuideValues) => {
    setConflict(null);
    const body = {
      titles: [...values.titles.map((title) => ({ title_id: title, role: "personnel" })), ...(other ?? [])],
      lines: values.lines.map((line) => ({ revenue_code_id: line.code, amount: line.amount })),
    };
    try {
      await save.mutateAsync(
        entry
          ? { id: entry.guide.id, body: { ...body, version: entry.guide.version } }
          : {
              id: null,
              body: {
                ...body,
                competence,
                guide_kind: values.kind,
                period: values.thirteenth && canBeThirteenth ? "thirteenth" : "monthly",
              },
            },
      );
    } catch (error) {
      if (isConflict(error)) setConflict(errorMessage(error));
      throw error;
    }
    notify.success(GUIDE_DIALOG_TEXTS.saved);
    onDone();
  };

  const refresh = async () => {
    setRefreshing(true);
    await onRefresh();
    setRefreshing(false);
    onDone();
  };

  return (
    <>
      <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-5">
        {conflict ? (
          <ConflictAlert message={conflict} onRefresh={() => void refresh()} refreshing={refreshing} actionLabel={RELOAD_LABEL} />
        ) : null}
        {entry ? null : (
          <FormField
            control={form.control}
            name="kind"
            label={GUIDE_DIALOG_TEXTS.kind}
            render={({ field, controlProps }) => (
              <Select value={field.value} onValueChange={field.onChange}>
                <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
                  <SelectValue placeholder={GUIDE_DIALOG_TEXTS.choose}>
                    {field.value ? GUIDE_KIND_LABELS[field.value as GuideKind] : null}
                  </SelectValue>
                </SelectTrigger>
                <SelectContent position="popper" align="start">
                  {GUIDE_KINDS.map((each) => (
                    <SelectItem key={each} value={each}>
                      {GUIDE_KIND_LABELS[each]}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            )}
          />
        )}
        {!entry && canBeThirteenth ? (
          <Controller
            control={form.control}
            name="thirteenth"
            render={({ field }) => (
              <label className="flex min-h-11 cursor-pointer items-center gap-2 text-sm md:min-h-9">
                <Checkbox
                  ref={field.ref}
                  checked={field.value}
                  onBlur={field.onBlur}
                  onCheckedChange={(checked) => field.onChange(checked === true)}
                />
                {GUIDE_DIALOG_TEXTS.thirteenth}
              </label>
            )}
          />
        ) : null}
        <Controller
          control={form.control}
          name="titles"
          render={({ field, fieldState }) => (
            <FieldSet className="gap-2" aria-describedby={fieldState.error ? `${id}-titles` : undefined}>
              <FieldLegend variant="label">{GUIDE_DIALOG_TEXTS.titles}</FieldLegend>
              <FieldDescription>
                {bills.length === 0 ? noTitles : GUIDE_DIALOG_TEXTS.titlesHelp}
              </FieldDescription>
              {bills.map((bill, index) => (
                <label key={bill.id} className="flex min-h-11 cursor-pointer items-center gap-2 text-sm md:min-h-9">
                  <Checkbox
                    ref={index === 0 ? field.ref : undefined}
                    checked={field.value.includes(bill.id)}
                    onBlur={field.onBlur}
                    onCheckedChange={(checked) =>
                      field.onChange(
                        checked === true ? [...field.value, bill.id] : field.value.filter((title) => title !== bill.id),
                      )
                    }
                  />
                  <span className="tabular-nums">{bill.text}</span>
                </label>
              ))}
              {bills.length > 0 && !getsEveryBill ? (
                <FieldDescription>{GUIDE_DIALOG_TEXTS.notListed}</FieldDescription>
              ) : null}
              {fieldState.error?.message ? (
                <FieldErrorMessage id={`${id}-titles`} message={fieldState.error.message} />
              ) : null}
            </FieldSet>
          )}
        />
        <FieldSet className="gap-3">
          <FieldLegend variant="label">{GUIDE_DIALOG_TEXTS.lines}</FieldLegend>
          <FieldDescription>{GUIDE_DIALOG_TEXTS.linesHelp}</FieldDescription>
          {lines.fields.map((line, index) => (
            <div key={line.id} className="flex flex-col gap-2 border-b pb-3 md:flex-row md:items-start">
              <FormField
                control={form.control}
                name={`lines.${index}.code`}
                label={GUIDE_DIALOG_TEXTS.code(index + 1)}
                className="flex-1"
                render={({ field, controlProps }) => {
                  const chosen = codes.find((code) => code.id === field.value);
                  return (
                    <Select value={field.value} onValueChange={field.onChange}>
                      <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
                        <SelectValue placeholder={GUIDE_DIALOG_TEXTS.choose}>
                          {chosen ? `${chosen.code} · ${chosen.description}` : null}
                        </SelectValue>
                      </SelectTrigger>
                      <SelectContent position="popper" align="start">
                        {codes.map((code) => (
                          <SelectItem key={code.id} value={code.id}>
                            {code.code} · {code.description}
                          </SelectItem>
                        ))}
                      </SelectContent>
                    </Select>
                  );
                }}
              />
              <FormField
                control={form.control}
                name={`lines.${index}.amount`}
                label={GUIDE_DIALOG_TEXTS.amount(index + 1)}
                className="md:w-44"
                render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} />}
              />
              <Button
                type="button"
                variant="ghost"
                size="icon"
                className="max-md:size-11 md:mt-6"
                aria-label={GUIDE_DIALOG_TEXTS.removeLine(index + 1)}
                onClick={() => lines.remove(index)}
              >
                <Trash2 aria-hidden="true" />
              </Button>
            </div>
          ))}
          <div className="flex flex-wrap gap-2">
            {codes.length > 0 ? (
              <Button type="button" variant="outline" onClick={() => lines.append({ code: "", amount: null })}>
                <Plus aria-hidden="true" />
                {GUIDE_DIALOG_TEXTS.addLine}
              </Button>
            ) : null}
            <Button type="button" variant="outline" onClick={() => setNewCode(true)}>
              {GUIDE_DIALOG_TEXTS.newCode}
            </Button>
          </div>
        </FieldSet>
        <DialogFooter>
          <Button type="button" variant="outline" onClick={onDone}>
            {CANCEL_LABEL}
          </Button>
          <SubmitButton pendingLabel="Salvando…">{GUIDE_DIALOG_TEXTS.save}</SubmitButton>
        </DialogFooter>
      </Form>
      <RevenueCodeDialog
        open={newCode}
        onOpenChange={setNewCode}
        onSaved={(code) => lines.append({ code: code.id, amount: null })}
      />
    </>
  );
}

function GuideDialogBody({
  target,
  onRefresh,
  onDone,
}: {
  target: GuideTarget;
  onRefresh: () => Promise<unknown>;
  onDone: () => void;
}) {
  const payables = useGuidePayables(target.competence);
  const codes = useRevenueCodes();
  if (payables.isError || codes.isError) {
    return (
      <ErrorAlert
        message={GUIDE_DIALOG_TEXTS.loadError}
        onRetry={() => {
          if (payables.isError) void payables.refetch();
          if (codes.isError) void codes.refetch();
        }}
      />
    );
  }
  if (payables.isPending || codes.isPending) {
    return (
      <div aria-busy="true">
        <Skeleton className="h-40 w-full" />
      </div>
    );
  }
  return <GuideForm target={target} payables={payables.data} codes={codes.data} onRefresh={onRefresh} onDone={onDone} />;
}

export function GuideDialog({
  target,
  name,
  onOpenChange,
  onRefresh,
}: {
  target: GuideTarget | null;
  name: string;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => Promise<unknown>;
}) {
  const returnFocus = useReturnFocus();
  return (
    <Dialog open={target !== null} onOpenChange={onOpenChange}>
      <DialogContent
        className="max-h-svh overflow-y-auto sm:max-w-2xl"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>
            {target?.entry
              ? GUIDE_DIALOG_TEXTS.editTitle(name)
              : GUIDE_DIALOG_TEXTS.createTitle(target ? formatCompetence(target.competence) : "")}
          </DialogTitle>
          <DialogDescription>{GUIDE_DIALOG_TEXTS.body}</DialogDescription>
        </DialogHeader>
        {target ? <GuideDialogBody target={target} onRefresh={onRefresh} onDone={() => onOpenChange(false)} /> : null}
      </DialogContent>
    </Dialog>
  );
}
