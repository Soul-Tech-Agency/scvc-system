"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useEffectEvent, useMemo, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { RadioField } from "@/components/shared/radio-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { notify } from "@/lib/notify";
import { useDebouncedCallback } from "@/lib/use-debounced-callback";

import { isBusy, useDashboardCache, usePreview } from "../api/dashboard";
import type { Catalog, Dashboard } from "../api/types";
import type { CardDraft } from "../lib/card-draft";
import { mixedUnitsText } from "../lib/figure";
import { requestCardFocus } from "../lib/focus-card";
import { cardFormSchema, formToCard, type CardForm } from "../lib/form-values";
import { isKnownValue } from "../lib/known-value";
import { DASHBOARD_PATH } from "../lib/paths";
import type { Row } from "../lib/rows";
import { EDITOR, FORMATS, SIZES } from "../lib/texts";
import { suggestedTitle } from "../lib/title";
import { validateRows, type Readable } from "../lib/validation";
import { termControlId } from "./builder-context";
import { OptionSelect } from "./builder-field";
import { CardPreview } from "./card-preview";
import { ConflictDialog } from "./conflict-dialog";
import { EditorActions, useDiscard } from "./editor-actions";
import { FormulaBuilder } from "./formula-builder";
import type { PreviewProblem } from "./preview-panel";
import { SaveAlerts } from "./save-alerts";
import { TitleField } from "./title-field";
import { isInvalid, useSaveCard } from "./use-save-card";

export const PREVIEW_DELAY_MS = 600;

export type Notice = "kept" | "removed" | "restored";

export const NOTICES: Record<Notice, string> = {
  kept: EDITOR.kept,
  removed: EDITOR.removedElsewhere,
  restored: EDITOR.restored,
};

export type CardFormStart = {
  cardId: string;
  isNew: boolean;
  saved: CardForm;
  draft: CardForm | null;
};

export function previewProblemOf(error: unknown): PreviewProblem | null {
  if (!error) return null;
  if (isBusy(error)) return "busy";
  return isInvalid(error) ? "refused" : "failed";
}

export function refusalAt(error: unknown, suffix: string): string | null {
  return isInvalid(error) && error.field?.endsWith(suffix) ? error.message : null;
}

export function CardEditorForm({
  start,
  draft,
  layout,
  catalog,
  readable,
  onForbidden,
}: {
  start: CardFormStart;
  draft: CardDraft;
  layout: Dashboard;
  catalog: Catalog;
  readable: Readable;
  onForbidden: () => void;
}) {
  const router = useRouter();
  const cache = useDashboardCache();
  const saving = useSaveCard(layout, EDITOR.saveFailed, onForbidden);
  const opening = start.draft ?? start.saved;
  const schema = useMemo(
    () => cardFormSchema((rows) => validateRows(rows, catalog, readable)),
    [catalog, readable],
  );
  const form = useForm<CardForm>({
    resolver: zodResolver(schema),
    defaultValues: start.saved,
    mode: "onTouched",
    shouldFocusError: false,
  });
  const { control, reset, setValue, setFocus, formState } = form;
  const { isDirty, submitCount, errors: formErrors } = formState;
  const [title, width, format, rows] = useWatch({ control, name: ["title", "width", "format", "rows"] });

  const suggestion = suggestedTitle(rows, catalog);
  const [followsRows, setFollowsRows] = useState(() => {
    const suggested = suggestedTitle(opening.rows, catalog);
    return opening.title === suggested || (start.isNew && opening.title === "");
  });
  const errors = validateRows(rows, catalog, readable);
  const card = errors.size === 0 ? formToCard(start.cardId, { title, width, format, rows }, catalog) : null;

  const formulaOf = (from: CardForm) =>
    validateRows(from.rows, catalog, readable).size === 0
      ? formToCard(start.cardId, from, catalog).formula
      : null;
  const [asked, setAsked] = useState(() => formulaOf(opening));
  const askLater = useDebouncedCallback(setAsked, PREVIEW_DELAY_MS);
  const preview = usePreview(card ? asked : null, format);
  const isWaiting = card !== null && JSON.stringify(card.formula) !== JSON.stringify(asked);
  const isUpdating = isWaiting || preview.isFetching;
  const previewError = isUpdating ? null : preview.error;
  const value = preview.data;

  const [notice, setNotice] = useState<Notice | null>(start.draft ? "restored" : null);
  const noticeAlert = useRef<HTMLDivElement>(null);
  const heavyText = saving.tooHeavy ?? refusalAt(previewError, "cards");

  const openForm = useEffectEvent(() => {
    if (start.draft) reset(start.draft, { keepDefaultValues: true });
    if (start.isNew) document.getElementById(termControlId(opening.rows[0].key))?.focus();
    else setFocus("title");
  });
  useEffect(() => openForm(), []);

  useEffect(() => {
    if (isDirty) draft.write({ title, width, format, rows });
    else draft.remove();
  }, [draft, isDirty, title, width, format, rows]);

  const leave = () => {
    draft.remove();
    router.push(DASHBOARD_PATH);
  };
  const discard = useDiscard(isDirty, leave);

  const changeRows = (next: Row[], commit: (rows: Row[]) => void) => {
    commit(next);
    saving.forgetTooHeavy();
    if (followsRows) {
      setValue("title", suggestedTitle(next, catalog), {
        shouldDirty: true,
        shouldValidate: submitCount > 0 || Boolean(formErrors.title),
      });
    }
    const formula = formulaOf({ title, width, format, rows: next });
    if (formula) askLater.run(formula);
    else askLater.cancel();
  };

  const position = layout.cards.findIndex((item) => item.id === start.cardId);
  const index = position < 0 ? layout.cards.length : position;

  const saveCard = async (values: CardForm) => {
    const saved = formToCard(start.cardId, values, catalog);
    await saving.saveCard(saved);
    cache.storeValue(saved.id, isUpdating || !value ? null : value);
    draft.remove();
    requestCardFocus(saved.id);
    notify.success(EDITOR.saved);
    router.push(DASHBOARD_PATH);
  };

  const rowsApiError =
    (formErrors.rows?.type === "invalid" ? formErrors.rows.message : null) ?? refusalAt(previewError, "/formula");
  const hasErrors = submitCount > 0 && (Boolean(formErrors.title) || errors.size > 0);

  return (
    <div
      onKeyDown={(event) => {
        if (event.key !== "Escape" || event.defaultPrevented || formState.isSubmitting) return;
        if (event.currentTarget.contains(event.target as Node)) discard.cancel();
      }}
    >
      <Form
        form={form}
        onSubmit={saveCard}
        apiErrors={{
          fields: {
            [`cards/${index}/title`]: "title",
            [`cards/${index}/format`]: "format",
            [`cards/${index}/formula`]: "rows",
          },
          fallback: "none",
        }}
      >
        <SaveAlerts refusal={heavyText} isFull={saving.isFull} />
        {notice ? (
          <Alert
            ref={noticeAlert}
            variant="info"
            role="status"
            tabIndex={-1}
            className="outline-none focus-visible:ring-2 focus-visible:ring-ring"
          >
            <Info aria-hidden="true" />
            <AlertDescription>{NOTICES[notice]}</AlertDescription>
          </Alert>
        ) : null}
        <div className="grid grid-cols-1 gap-8 lg:grid-cols-3 lg:items-start">
          <div className="flex min-w-0 flex-col gap-8 lg:col-span-2 lg:max-w-2xl">
            <TitleField
              control={control}
              name="title"
              onType={() => setFollowsRows(false)}
              onSuggest={
                !followsRows && suggestion !== "" && title !== suggestion
                  ? () => {
                      setFollowsRows(true);
                      setValue("title", suggestion, { shouldDirty: true, shouldValidate: true });
                      setFocus("title");
                    }
                  : null
              }
            />
            <Controller
              control={control}
              name="rows"
              render={({ field }) => (
                <FormulaBuilder
                  ref={field.ref}
                  rows={field.value}
                  errors={errors}
                  submitted={submitCount > 0}
                  apiError={rowsApiError ?? null}
                  mixedUnits={value && isKnownValue(value) && card && !isUpdating ? mixedUnitsText(value, card, catalog) : null}
                  catalog={catalog}
                  readable={readable}
                  onChange={(next) => changeRows(next, field.onChange)}
                />
              )}
            />
          </div>
          <CardPreview
            card={card}
            value={value}
            catalog={catalog}
            updating={isUpdating}
            problem={previewProblemOf(previewError)}
            onRetry={() => void preview.refetch()}
            className="min-w-0 lg:row-span-2 lg:h-full"
          />
          <FieldSet className="min-w-0 lg:col-span-2 lg:max-w-2xl">
            <FieldLegend>{EDITOR.look}</FieldLegend>
            <RadioField
              control={control}
              name="width"
              legend={EDITOR.size}
              options={SIZES}
              description={EDITOR.sizeHelp}
              className="grid gap-2 sm:grid-cols-3"
            />
            <FormField
              control={control}
              name="format"
              label={EDITOR.format}
              description={format === "percent" ? EDITOR.percentHelp : undefined}
              note={refusalAt(previewError, "/format") ?? undefined}
              render={({ field, controlProps }) => (
                <OptionSelect
                  {...controlProps}
                  value={field.value}
                  options={FORMATS}
                  onChange={field.onChange}
                  onClose={field.onBlur}
                />
              )}
            />
          </FieldSet>
        </div>
        <p role="status" className="sr-only">
          {hasErrors ? EDITOR.invalid : ""}
        </p>
        <EditorActions
          confirming={discard.confirming}
          onConfirmingChange={discard.setConfirming}
          onCancel={discard.cancel}
          onDiscard={leave}
        />
      </Form>
      <ConflictDialog
        message={saving.conflict}
        onReload={async () => {
          const current = await cache.reloadLayout();
          const isThere = start.isNew || current.cards.some((item) => item.id === start.cardId);
          setNotice(isThere ? "kept" : "removed");
          saving.closeConflict();
        }}
        onClosed={() => noticeAlert.current?.focus()}
      />
    </div>
  );
}
