"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useEffectEvent, useRef, useState } from "react";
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

import {
  isBusy,
  isConflict,
  useDashboardCache,
  useDashboardValues,
  useSaveDashboard,
} from "../api/dashboard";
import type { Catalog, Dashboard, Formula } from "../api/types";
import type { CardDraft } from "../lib/card-draft";
import { requestCardFocus } from "../lib/focus-card";
import { cardFormSchema, formToCard, type CardForm, type TypedFormula } from "../lib/form-values";
import { MAX_CARDS, MAX_TITLE } from "../lib/limits";
import { DASHBOARD_PATH } from "../lib/paths";
import { cardLabel, cardsUsing, titleOf, type Board } from "../lib/references";
import { BACK_TO_PANEL, EDITOR, FORMATS, FULL_PANEL, SIZES } from "../lib/texts";
import { suggestedTitle, titleLength } from "../lib/title";
import { useLiveResult } from "../lib/use-live-result";
import type { Readable } from "../lib/validation";
import { OptionSelect } from "./builder-field";
import { CardPreview, type PreviewProblem } from "./card-preview";
import { ConflictDialog } from "./conflict-dialog";
import { EditorActions, useDiscard } from "./editor-actions";
import { FormulaBar } from "./formula-bar/formula-bar";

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

function previewRefusal(error: unknown, place: "cards" | "format" | "formula"): string | null {
  if (!isInvalid(error)) return null;
  const last = error.field?.split("/").at(-1);
  return place === (last === "cards" || last === "format" ? last : "formula") ? error.message : null;
}

function refusedFields(cards: number, own: number) {
  const fields: Partial<Record<string, "title" | "format" | "formula">> = {
    [`cards/${own}/title`]: "title",
    [`cards/${own}/format`]: "format",
    [`cards/${own}/formula`]: "formula",
  };
  for (let index = 0; index < cards; index += 1) {
    fields[`cards/${index}/format`] ??= "formula";
    fields[`cards/${index}/formula`] ??= "formula";
  }
  return fields;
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
  const form = useForm<CardForm>({
    resolver: zodResolver(cardFormSchema),
    defaultValues: start.saved,
    mode: "onTouched",
    shouldFocusError: false,
  });
  const { control, getValues, reset, setValue, setFocus, formState } = form;
  const { isDirty, submitCount, errors: formErrors } = formState;
  const [title, width, format, formula] = useWatch({ control, name: ["title", "width", "format", "formula"] });
  const { tree } = formula;

  const suggestion = tree ? suggestedTitle(tree, catalog) : "";
  const [followsFormula, setFollowsFormula] = useState(() => {
    const { tree: opened } = opening.formula;
    return (start.isNew && opening.title === "") || (opened !== null && opening.title === suggestedTitle(opened, catalog));
  });

  const { cards } = layout;
  const values = useDashboardValues(cards.some((item) => cardLabel(item.id, cards) !== titleOf(item)));
  const board: Board = { cardId: start.cardId, cards, values: values.data?.cards };
  const live = useLiveResult(tree, format, board, opening.formula.tree);

  const [notice, setNotice] = useState<Notice | null>(start.draft ? "restored" : null);
  const [isFull, setIsFull] = useState(false);
  const [tooHeavy, setTooHeavy] = useState<string | null>(null);
  const [conflict, setConflict] = useState<string | null>(null);
  const noticeAlert = useRef<HTMLDivElement>(null);
  const heavyText = tooHeavy ?? previewRefusal(live.error, "cards");

  const openForm = useEffectEvent(() => {
    if (start.draft) reset({ ...start.draft, formula: getValues("formula") }, { keepDefaultValues: true });
    setFocus(start.isNew ? "formula" : "title");
  });
  useEffect(() => openForm(), []);

  useEffect(() => {
    if (isDirty) draft.write({ title, width, format, formula });
    else draft.remove();
  }, [draft, isDirty, title, width, format, formula]);

  const leave = () => {
    draft.remove();
    router.push(DASHBOARD_PATH);
  };
  const discard = useDiscard(isDirty, leave);

  const changeFormula = (next: TypedFormula, commit: (next: TypedFormula) => void) => {
    commit(next);
    setTooHeavy(null);
    live.ask(next.tree);
    if (followsFormula && next.tree) {
      setValue("title", suggestedTitle(next.tree, catalog), {
        shouldDirty: true,
        shouldValidate: submitCount > 0 || Boolean(formErrors.title),
      });
    }
  };

  const position = cards.findIndex((item) => item.id === start.cardId);
  const index = position < 0 ? cards.length : position;
  const fields = refusedFields(cards.length, index);

  const saveCard = async (values: CardForm) => {
    setIsFull(false);
    setTooHeavy(null);
    if (position < 0 && cards.length >= MAX_CARDS) {
      setIsFull(true);
      throw new HandledError();
    }
    const saved = formToCard(start.cardId, values, values.formula.tree as Formula);
    const next = position < 0 ? [...cards, saved] : cards.map((item) => (item.id === saved.id ? saved : item));
    try {
      await save.mutateAsync({ version: layout.version, cards: next });
    } catch (error) {
      if (isConflict(error)) setConflict(errorMessage(error));
      else if (isForbidden(error)) onForbidden();
      else if (isInvalid(error)) {
        if (error.field && fields[error.field]) throw error;
        setTooHeavy(error.message);
      } else if (!isHandledByTheShell(error)) notify.error(EDITOR.saveFailed);
      throw new HandledError();
    }
    cache.storeValue(saved.id, live.updating || !live.value ? null : live.value);
    for (const user of cardsUsing(saved.id, next)) cache.storeValue(user.id, null);
    draft.remove();
    requestCardFocus(saved.id);
    notify.success(EDITOR.saved);
    router.push(DASHBOARD_PATH);
  };

  const refusal =
    (formErrors.formula?.type === "invalid" ? formErrors.formula.message : null) ?? previewRefusal(live.error, "formula");
  const hasErrors = submitCount > 0 && (Boolean(formErrors.title) || tree === null);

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
        apiErrors={{ fields, fallback: "none" }}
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
                      setFollowsFormula(false);
                      field.onChange(event.target.value.replace(LINE_BREAKS, " "));
                    }}
                  />
                  <div className="flex flex-wrap items-center justify-between gap-x-4">
                    <p id={`${TITLE_ID}-contador`} className="text-sm text-muted-foreground tabular-nums">
                      {`${titleLength(title.trim())}/${MAX_TITLE}`}
                    </p>
                    {!followsFormula && suggestion !== "" && title !== suggestion ? (
                      <Button
                        type="button"
                        variant="link"
                        size="sm"
                        className="h-auto p-0 max-md:min-h-11"
                        onClick={() => {
                          setFollowsFormula(true);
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
              name="formula"
              render={({ field }) => (
                <FormulaBar
                  key={start.cardId}
                  ref={field.ref}
                  formula={start.saved.formula.tree}
                  text={start.draft?.formula.text}
                  refusal={refusal}
                  disabled={formState.isSubmitting}
                  submitted={submitCount > 0}
                  catalog={catalog}
                  readable={readable}
                  board={board}
                  onChange={(next, text) => changeFormula({ text, tree: next }, field.onChange)}
                />
              )}
            />
          </div>
          <CardPreview
            card={live.formula && formToCard(start.cardId, { title, width, format }, live.formula)}
            value={live.value}
            catalog={catalog}
            cards={cards}
            updating={live.updating}
            problem={previewProblemOf(live.error)}
            onRetry={live.retry}
            className="min-w-0 lg:row-span-2 lg:h-full"
          />
          <FieldSet className="min-w-0 lg:col-span-2 lg:max-w-2xl">
            <FieldLegend>{EDITOR.look}</FieldLegend>
            {cards[position]?.grid ? null : (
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
              note={previewRefusal(live.error, "format") ?? undefined}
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
