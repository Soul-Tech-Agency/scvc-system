"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { Input } from "@/components/ui/input";
import { useCan } from "@/lib/account/active-company-context";
import { useCompanyWhileOpen } from "@/lib/active-company";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";

import { cardLabelKeys } from "../api/keys";
import { useCardLabels, useRemoveCardLabel, useRenameCardLabel, type CardLabel } from "../api/paid-by-other";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import { isNotFound } from "../lib/page-errors";
import { PAID_BY_OTHER_TEXTS, labelActionsName, removeLabelTitle } from "../lib/paid-by-other-texts";
import { labelNameSchema, type LabelNameInput, type LabelNameValues } from "../schemas/paid-by-other-schema";
import { Footer, FormDialog } from "./card-entry-dialogs";
import { RefreshAlert } from "./detail-parts";
import { RowActions, type RowAction } from "./row-actions";

const RENAME_ERRORS: ApiErrorOptions<LabelNameInput> = {
  codes: { conflict: "none", card_label_name_in_use: "name", not_found: "alert", forbidden: "alert", network: "alert" },
  fields: { name: "name" },
};

function RenameForm({
  label,
  rename,
  onDone,
  onCancel,
}: {
  label: CardLabel;
  rename: ReturnType<typeof useRenameCardLabel>;
  onDone: () => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const [conflict, setConflict] = useState(false);
  const form = useForm<LabelNameInput, unknown, LabelNameValues>({
    resolver: zodResolver(labelNameSchema),
    mode: "onTouched",
    defaultValues: { name: label.name },
  });
  const onSubmit = async ({ name }: LabelNameValues) => {
    setConflict(false);
    try {
      await rename.mutateAsync({ id: label.id, version: label.version, name });
    } catch (error) {
      if (isApiError(error) && error.code === "conflict") setConflict(true);
      throw error;
    }
    notify.success(PAID_BY_OTHER_TEXTS.renamed);
    onDone();
  };
  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={RENAME_ERRORS} warnOnLeave={false} className="gap-4">
      {conflict ? (
        <RefreshAlert
          message={PAID_BY_OTHER_TEXTS.labelConflict}
          onRefresh={() => {
            void queryClient.invalidateQueries({ queryKey: cardLabelKeys.all });
            onCancel();
          }}
        />
      ) : null}
      <FormField
        control={form.control}
        name="name"
        label={PAID_BY_OTHER_TEXTS.name}
        description={PAID_BY_OTHER_TEXTS.labelNameHelp}
        render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" />}
      />
      <Footer onCancel={onCancel} submit={PAID_BY_OTHER_TEXTS.submit} pending={PAID_BY_OTHER_TEXTS.pending} />
    </Form>
  );
}

function LabelsList() {
  const labels = useCardLabels();
  const canUpdate = useCan("account:update");
  const canDelete = useCan("account:delete");
  const [target, setTarget] = useState<CardLabel | null>(null);
  const [dialog, setDialog] = useState<"rename" | "remove" | null>(null);
  const [removed, setRemoved] = useState(false);
  const companyId = useCompanyWhileOpen(dialog !== null) ?? undefined;
  const rename = useRenameCardLabel(companyId);
  const remove = useRemoveCardLabel(companyId);
  const rows = labels.data?.data ?? [];
  if (rows.length === 0 && !labels.isError && !removed) return null;

  const ask = (label: CardLabel, next: "rename" | "remove") => {
    setRemoved(false);
    setTarget(label);
    setDialog(next);
  };
  const actionsFor = (label: CardLabel): RowAction[] => [
    ...(canUpdate
      ? [{ kind: "select" as const, label: PAID_BY_OTHER_TEXTS.rename, onSelect: () => ask(label, "rename") }]
      : []),
    ...(canDelete
      ? [{ kind: "destructive" as const, label: "Remover", onSelect: () => ask(label, "remove") }]
      : []),
  ];
  const close = () => setDialog(null);

  return (
    <>
      {rows.length > 0 || labels.isError ? (
        <section aria-labelledby="card-labels-heading" className="flex flex-col gap-3 pt-8">
          <h2 id="card-labels-heading" className="text-lg font-semibold">
            {PAID_BY_OTHER_TEXTS.labelsSection}
          </h2>
          <p className="text-sm text-muted-foreground">{PAID_BY_OTHER_TEXTS.labelHelp}</p>
          {labels.isError ? (
            <ErrorAlert message={errorMessage(labels.error)} onRetry={() => void labels.refetch()} />
          ) : (
            <ul aria-labelledby="card-labels-heading" className="flex flex-col divide-y surface">
              {rows.map((label) => (
                <li key={label.id} className="flex items-center justify-between gap-3 p-3">
                  <span className="min-w-0 text-sm font-medium wrap-anywhere">{label.name}</span>
                  <RowActions label={labelActionsName(label.name)} actions={actionsFor(label)} />
                </li>
              ))}
            </ul>
          )}
        </section>
      ) : null}
      {target ? (
        <FormDialog
          title={PAID_BY_OTHER_TEXTS.rename}
          description={target.name}
          pending={rename.isPending}
          open={dialog === "rename"}
          onOpenChange={(open) => {
            if (!open) close();
          }}
        >
          <RenameForm label={target} rename={rename} onDone={close} onCancel={close} />
        </FormDialog>
      ) : null}
      <ConfirmDialog
        open={dialog === "remove" && target !== null}
        onOpenChange={(open) => {
          if (!open) close();
        }}
        title={removeLabelTitle(target?.name ?? "")}
        description={PAID_BY_OTHER_TEXTS.removeEffect}
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        codes={["conflict"]}
        onConfirm={async () => {
          if (!target) return;
          try {
            await remove.mutateAsync(target.id);
          } catch (error) {
            if (!isNotFound(error)) throw error;
          }
          setRemoved(true);
          notify.success(PAID_BY_OTHER_TEXTS.labelRemoved);
        }}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </>
  );
}

export function CardLabelsSection() {
  return CREDIT_CARDS_OFFERED ? <LabelsList /> : null;
}
