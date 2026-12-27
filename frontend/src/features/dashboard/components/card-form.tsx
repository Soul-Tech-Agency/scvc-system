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
  useChartPreview,
  useDashboardCache,
  useDashboardValues,
  useSaveDashboard,
} from "../api/dashboard";
import type { ReadyChart } from "../api/chart-types";
import type { Catalog, Dashboard, Formula } from "../api/types";
import {
  CHOICE_FIELDS,
  choiceToReady,
  goneChoices,
  suggestedChartTitle,
  withFirstChoices,
  withHarvestOfChoice,
  type ChartChoice,
  type ReadableChoices,
} from "../lib/chart-choice";
import { chartModel, chartModels } from "../lib/chart-model";
import type { CardDraft } from "../lib/card-draft";
import { requestCardFocus } from "../lib/focus-card";
import {
  cardFormSchema,
  DEFAULT_WIDTH,
  formToCard,
  formToChart,
  type CardForm,
  type TypedFormula,
} from "../lib/form-values";
import { freePlace } from "../lib/grid/geometry";
import { cardsInPlace, firstSize } from "../lib/grid/placed-cards";
import { MAX_CARDS, MAX_TITLE } from "../lib/limits";
import { hasPastValues, numberModel, numberModels } from "../lib/number-model";
import { DASHBOARD_PATH } from "../lib/paths";
import { cardLabel, cardsUsing, titleOf, type Board } from "../lib/references";
import { BACK_TO_PANEL, CHART_FIELDS, EDITOR, FORMATS, FULL_PANEL, MODELS, SIZES } from "../lib/texts";
import { suggestedTitle, titleLength } from "../lib/title";
import { useLiveResult } from "../lib/use-live-result";
import { OptionSelect } from "./builder-field";
import { CardPreview, ChartPreview, type PreviewProblem } from "./card-preview";
import { ChartFields } from "./chart-fields";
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

function fieldOf(error: unknown) {
  return isInvalid(error) ? CHOICE_FIELDS[error.field?.split("/").at(-1) ?? ""] : undefined;
}

function refusedFields(cards: number, own: number) {
  const fields: Partial<Record<string, "title" | "format" | "formula" | `choice.${keyof ChartChoice}`>> = {
    [`cards/${own}/ready/chart`]: "choice.chart",
    [`cards/${own}/title`]: "title",
    [`cards/${own}/format`]: "format",
    [`cards/${own}/formula`]: "formula",
  };
  for (const [option, name] of Object.entries(CHOICE_FIELDS)) {
    fields[`cards/${own}/ready/options/${option}`] = name;
  }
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
  readable: ReadableChoices;
  onForbidden: () => void;
}) {
  const router = useRouter();
  const cache = useDashboardCache();
  const save = useSaveDashboard();
  const opening = start.draft ?? start.saved;
  const [goneCategory, setGoneCategory] = useState<string | null>(null);
  const readableFor = ({ categoryId }: ChartChoice): ReadableChoices => ({
    ...readable,
    categories: readable.categories || (goneCategory !== null && goneCategory === categoryId),
  });
  const form = useForm<CardForm>({
    resolver: zodResolver(cardFormSchema((choice) => goneChoices(choice, catalog, readableFor(choice)))),
    defaultValues: start.saved,
    mode: "onTouched",
    shouldFocusError: false,
  });
  const { clearErrors, control, getValues, reset, setValue, setFocus, formState } = form;
  const { isDirty, submitCount, errors: formErrors } = formState;
  const [title, width, format, formula, kind, choice, model] = useWatch({
    control,
    name: ["title", "width", "format", "formula", "kind", "choice", "model"],
  });
  const { tree } = formula;

  const isChart = kind === "chart";
  const suggestionOf = (card: Pick<CardForm, "kind" | "formula" | "choice">) => {
    if (card.kind === "chart") return suggestedChartTitle(card.choice, catalog);
    return card.formula.tree ? suggestedTitle(card.formula.tree, catalog) : "";
  };
  const suggestion = suggestionOf({ kind, formula, choice });
  const [followsFormula, setFollowsFormula] = useState(() => {
    const suggested = suggestionOf(opening);
    return (start.isNew && opening.title === "") || (suggested !== "" && opening.title === suggested);
  });

  const { cards } = layout;
  const values = useDashboardValues(cards.some((item) => cardLabel(item.id, cards) !== titleOf(item)));
  const board: Board = { cardId: start.cardId, cards, values: values.data?.cards };
  const live = useLiveResult(tree, format, board, opening.formula.tree);

  const ready = isChart ? choiceToReady(choice) : null;
  const chart = useChartPreview(ready);
  const chartError = chart.isFetching ? null : chart.error;
  if (ready?.options.category_id && chart.data?.data.state === "unavailable" && goneCategory !== choice.categoryId) {
    setGoneCategory(choice.categoryId);
  }

  const [notice, setNotice] = useState<Notice | null>(start.draft ? "restored" : null);
  const [isFull, setIsFull] = useState(false);
  const [tooHeavy, setTooHeavy] = useState<string | null>(null);
  const [conflict, setConflict] = useState<string | null>(null);
  const noticeAlert = useRef<HTMLDivElement>(null);
  const heavyText = tooHeavy ?? previewRefusal(isChart ? chartError : live.error, "cards");

  const openForm = useEffectEvent(() => {
    if (start.draft) reset({ ...start.draft, formula: getValues("formula") }, { keepDefaultValues: true });
    if (start.isNew && opening.kind === "chart" && !start.draft) {
      setValue("title", suggestionOf(opening));
    }
    setFocus(start.isNew && opening.kind === "number" ? "formula" : "title");
  });
  useEffect(() => openForm(), []);

  useEffect(() => {
    if (isDirty) draft.write({ title, width, format, formula, kind, choice, model });
    else draft.remove();
  }, [draft, isDirty, title, width, format, formula, kind, choice, model]);

  const leave = (go = () => router.push(DASHBOARD_PATH)) => {
    draft.remove();
    go();
  };
  const discard = useDiscard(isDirty, leave);

  const followTitle = (card: Pick<CardForm, "kind" | "formula" | "choice">) => {
    if (!followsFormula) return;
    setValue("title", suggestionOf(card), {
      shouldDirty: true,
      shouldValidate: submitCount > 0 || Boolean(formErrors.title),
    });
  };

  const changeFormula = (next: TypedFormula, commit: (next: TypedFormula) => void) => {
    commit(next);
    setTooHeavy(null);
    live.ask(next.tree);
    if (next.tree) followTitle({ kind: getValues("kind"), formula: next, choice });
  };

  const changeKind = (next: CardForm["kind"]) => {
    setTooHeavy(null);
    if (width === DEFAULT_WIDTH[kind]) setValue("width", DEFAULT_WIDTH[next], { shouldDirty: true });
    followTitle({ kind: next, formula, choice });
  };

  const changeChoice = (name: `choice.${keyof ChartChoice}`, value: string | null) => {
    setTooHeavy(null);
    const next = { ...getValues("choice"), [name.slice("choice.".length)]: value };
    if (name === "choice.chart") {
      const first = withFirstChoices(next, catalog);
      setValue("choice.productId", first.productId, { shouldDirty: true });
      setValue("choice.crop", first.crop, { shouldDirty: true });
      setValue("choice.harvestId", first.harvestId, { shouldDirty: true });
    }
    if (name === "choice.productId" || name === "choice.crop") {
      setValue("choice.harvestId", withHarvestOfChoice(next, catalog).harvestId, { shouldDirty: true });
    }
    setValue(name, value as never, { shouldDirty: true, shouldTouch: true, shouldValidate: submitCount > 0 });
    if (name === "choice.chart") {
      clearErrors("choice");
      setValue("model", null, { shouldDirty: true });
    }
    followTitle({ kind, formula, choice: getValues("choice") });
  };

  const position = cards.findIndex((item) => item.id === start.cardId);
  const isNewChart = position < 0 && isChart;
  const index = position < 0 ? cards.length : position;
  const fields = refusedFields(cards.length, index);

  const stored = cards[position];
  const place = stored?.grid && cardsInPlace(cards).find(({ id }) => id === start.cardId);
  const models = (): { offered: readonly (keyof typeof MODELS)[]; shown: keyof typeof MODELS } | null => {
    if (!place) return null;
    if (isChart) return ready && { offered: chartModels(place, ready), shown: chartModel(place, ready, model ?? undefined) };
    const hasHistory = tree !== null && hasPastValues({ formula: tree, format }, catalog, cards);
    return { offered: numberModels(place, hasHistory), shown: numberModel(place, hasHistory, model ?? undefined) };
  };
  const looks = models();
  const modelBefore = stored && stored.kind !== "unsupported" ? (stored.model ?? null) : null;

  const saveCard = async (values: CardForm) => {
    setIsFull(false);
    setTooHeavy(null);
    if (position < 0 && cards.length >= MAX_CARDS) {
      setIsFull(true);
      throw new HandledError();
    }
    const chosen = choiceToReady(values.choice);
    const card =
      values.kind === "chart"
        ? formToChart(start.cardId, values, chosen as ReadyChart)
        : formToCard(start.cardId, values, values.formula.tree as Formula);
    const saved = { ...card, ...(values.model === modelBefore ? {} : { model: values.model }) };
    const withNewChart = () => {
      const places = cardsInPlace(cards);
      const grids = new Map(places.map(({ id, x, y, w, h }) => [id, { x, y, w, h }]));
      return [
        ...cards.map((item) => ({ ...item, grid: grids.get(item.id) })),
        { ...saved, grid: freePlace(places, firstSize(card)) },
      ];
    };
    const withCard = () =>
      position < 0 ? [...cards, saved] : cards.map((item) => (item.id === saved.id ? saved : item));
    const next = isNewChart ? withNewChart() : withCard();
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
    if (saved.kind === "number") cache.storeValue(saved.id, live.updating || !live.value ? null : live.value);
    for (const user of cardsUsing(saved.id, cards)) cache.storeValue(user.id, null);
    draft.remove();
    requestCardFocus(saved.id);
    notify.success(EDITOR.saved);
    router.push(DASHBOARD_PATH);
  };

  const refusal =
    (formErrors.formula?.type === "invalid" ? formErrors.formula.message : null) ?? previewRefusal(live.error, "formula");
  const hasErrors = submitCount > 0 && (Boolean(formErrors.title) || (isChart ? Boolean(formErrors.choice) : tree === null));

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
            {start.isNew && catalog.metrics.length > 0 ? (
              <RadioField
                control={control}
                name="kind"
                legend={CHART_FIELDS.kind}
                options={CHART_FIELDS.kinds}
                onValueChange={(next) => changeKind(next as CardForm["kind"])}
                className="grid gap-2 sm:grid-cols-2"
              />
            ) : null}
            {isChart ? (
              <ChartFields
                control={control}
                choice={choice}
                catalog={catalog}
                readable={readableFor(choice)}
                refusalOf={(name) => (fieldOf(chartError) === name ? errorMessage(chartError) : undefined)}
                onChange={changeChoice}
              />
            ) : null}
            {start.saved.kind === "chart" ? null : (
              <div hidden={isChart}>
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
            )}
          </div>
          {isChart ? (
            <ChartPreview
              card={ready && formToChart(start.cardId, { title, width, format }, ready)}
              value={chart.data?.data}
              catalog={catalog}
              updating={chart.isFetching}
              problem={previewProblemOf(chartError)}
              onRetry={() => void chart.refetch()}
              className="min-w-0 lg:row-span-2 lg:h-full"
            />
          ) : (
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
          )}
          {isNewChart ? null : (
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
              {looks && looks.offered.length > 1 ? (
                <FormField
                  control={control}
                  name="model"
                  label={CHART_FIELDS.model}
                  render={({ field, controlProps }) => (
                    <OptionSelect
                      {...controlProps}
                      value={looks.shown}
                      options={looks.offered.map((value) => ({ value, label: MODELS[value] }))}
                      onChange={(value) => field.onChange(value === looks.offered[0] ? null : value)}
                      onClose={field.onBlur}
                    />
                  )}
                />
              ) : null}
              {isChart ? null : (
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
              )}
            </FieldSet>
          )}
        </div>
        <p role="status" className="sr-only">
          {hasErrors ? EDITOR.invalid : ""}
        </p>
        <EditorActions
          confirming={discard.confirming}
          onConfirmingChange={discard.setConfirming}
          onCancel={discard.cancel}
          onDiscard={discard.leave}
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
