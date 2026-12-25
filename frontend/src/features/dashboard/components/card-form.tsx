"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useEffectEvent, useMemo, useRef, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { RadioField } from "@/components/shared/radio-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage, isApiError, isHandledByTheShell, type ApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { useDebouncedCallback } from "@/lib/use-debounced-callback";

import {
  isBusy,
  isConflict,
  useDashboardCache,
  usePreview,
  useSaveDashboard,
} from "../api/dashboard";
import type { Catalog, Dashboard } from "../api/types";
import type { CardDraft } from "../lib/card-draft";
import { mixedUnitsText } from "../lib/figure";
import { requestCardFocus } from "../lib/focus-card";
import { cardFormSchema, formToCard, type CardForm } from "../lib/form-values";
import { isKnownValue } from "../lib/known-value";
import { MAX_CARDS, MAX_TITLE } from "../lib/limits";
import { DASHBOARD_PATH } from "../lib/paths";
import type { Row } from "../lib/rows";
import { BACK_TO_PANEL, EDITOR, FORMATS, FULL_PANEL, SIZES } from "../lib/texts";
import { suggestedTitle, titleLength } from "../lib/title";
import { validateRows, type Readable } from "../lib/validation";
import { termControlId } from "./builder-context";
import { OptionSelect } from "./builder-field";
import { CardPreview, type PreviewProblem } from "./card-preview";
import { ConflictDialog } from "./conflict-dialog";
import { EditorActions, useDiscard } from "./editor-actions";
import { FormulaBuilder } from "./formula-builder";

export const PREVIEW_DELAY_MS = 600;

const TITLE_ID = "titulo-do-card";
const LINE_BREAKS = /[\p{Cc}\u2028\u2029]+/gu;

type Notice = "kept" | "removed" | "restored";

const NOTICES: Record<Notice, string> = {
  kept: EDITOR.kept,
  removed: EDITOR.removedElsewhere,
  restored: EDITOR.restored,
};

class HandledError extends Error {}

export type CardFormStart = {
  cardId: string;
  isNew: boolean;
  saved: CardForm;
  draft: CardForm | null;
};

function isInvalid(error: unknown): error is ApiError {
  return isApiError(error) && error.status === 422;
}

function previewProblemOf(error: unknown): PreviewProblem | null {
  if (!error) return null;
  if (isBusy(error)) return "busy";
  return isInvalid(error) ? "refused" : "failed";
}

function refusalAt(error: unknown, suffix: string): string | null {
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
  const save = useSaveDashboard();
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
  const [isFull, setIsFull] = useState(false);
  const [tooHeavy, setTooHeavy] = useState<string | null>(null);
  const [conflict, setConflict] = useState<string | null>(null);
  const noticeAlert = useRef<HTMLDivElement>(null);
  const heavyText = tooHeavy ?? refusalAt(previewError, "cards");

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
    setTooHeavy(null);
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
    setIsFull(false);
    setTooHeavy(null);
    if (position < 0 && layout.cards.length >= MAX_CARDS) {
      setIsFull(true);
      throw new HandledError();
    }
    const saved = formToCard(start.cardId, values, catalog);
    const cards =
      position < 0 ? [...layout.cards, saved] : layout.cards.map((item) => (item.id === saved.id ? saved : item));
    try {
      await save.mutateAsync({ version: layout.version, cards });
    } catch (error) {
      if (isConflict(error)) setConflict(errorMessage(error));
      else if (isForbidden(error)) onForbidden();
      else if (isInvalid(error)) {
        if (error.field !== "cards") throw error;
        setTooHeavy(error.message);
      } else if (!isHandledByTheShell(error)) notify.error(EDITOR.saveFailed);
      throw new HandledError();
    }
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
        {heavyText ? (
          <Alert variant="destructive" role="alert">
            <CircleAlert aria-hidden="true" />
            <AlertDescription>
              <p>{heavyText}</p>
              <Link href={DASHBOARD_PATH}>{BACK_TO_PANEL}</Link>
            </AlertDescription>
          </Alert>
        ) : null}
        {isFull ? (
          <Alert variant="warning" role="alert">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>{FULL_PANEL}</AlertDescription>
          </Alert>
        ) : null}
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
            <FormField
              control={control}
              name="title"
              label={EDITOR.title}
              description={EDITOR.titleHelp}
              render={({ field, controlProps }) => (
                <div className="flex flex-col gap-1">
                  <Input
                    {...field}
                    {...controlProps}
                    aria-describedby={[controlProps["aria-describedby"], `${TITLE_ID}-contador`]
                      .filter(Boolean)
                      .join(" ")}
                    autoComplete="off"
                    onChange={(event) => {
                      setFollowsRows(false);
                      field.onChange(event.target.value.replace(LINE_BREAKS, " "));
                    }}
                  />
                  <div className="flex flex-wrap items-center justify-between gap-x-4">
                    <p id={`${TITLE_ID}-contador`} className="text-sm text-muted-foreground tabular-nums">
                      {`${titleLength(title.trim())}/${MAX_TITLE}`}
                    </p>
                    {!followsRows && suggestion !== "" && title !== suggestion ? (
                      <Button
                        type="button"
                        variant="link"
                        size="sm"
                        className="h-auto p-0 max-md:min-h-11"
                        onClick={() => {
                          setFollowsRows(true);
                          setValue("title", suggestion, { shouldDirty: true, shouldValidate: true });
                          setFocus("title");
                        }}
                      >
                        {EDITOR.useSuggestion}
                      </Button>
                    ) : null}
                  </div>
                </div>
              )}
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
            {layout.cards[position]?.grid ? null : (
              <RadioField
                control={control}
                name="width"
                legend={EDITOR.size}
                options={SIZES}
                description={EDITOR.sizeHelp}
                className="grid gap-2 sm:grid-cols-3"
              />
            )}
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
        message={conflict}
        onReload={async () => {
          const current = await cache.reloadLayout();
          const isThere = start.isNew || current.cards.some((item) => item.id === start.cardId);
          setNotice(isThere ? "kept" : "removed");
          setConflict(null);
        }}
        onClosed={() => noticeAlert.current?.focus()}
      />
    </div>
  );
}
