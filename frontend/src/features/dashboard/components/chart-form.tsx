"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useEffectEvent, useMemo, useRef, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { RadioField } from "@/components/shared/radio-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";

import { useChartPreview } from "../api/charts";
import { useDashboardCache } from "../api/dashboard";
import type { Catalog, ChartId, Dashboard } from "../api/types";
import type { ChartDraft } from "../lib/card-draft";
import {
  accountError,
  ALL_ACCOUNTS,
  categoryError,
  chartFormSchema,
  formToChart,
  formToReady,
  titleOf,
  type ChartForm,
} from "../lib/chart-form-values";
import { spokenChart } from "../lib/chart-text";
import { CHART_DEFINITIONS } from "../lib/charts";
import { requestCardFocus } from "../lib/focus-card";
import { DASHBOARD_PATH } from "../lib/paths";
import {
  BUILDER,
  CATEGORY_KINDS,
  CHART_EDITOR,
  CHART_NAMES,
  EDITOR,
  MONTHS,
  PERIODS,
  SIZES,
  WORDS,
} from "../lib/texts";
import { OptionSelect } from "./builder-field";
import { NOTICES, previewProblemOf, refusalAt, type Notice } from "./card-form";
import { ChartCard } from "./chart-card";
import { ConflictDialog } from "./conflict-dialog";
import { EditorActions, useDiscard } from "./editor-actions";
import { PreviewPanel } from "./preview-panel";
import { SaveAlerts } from "./save-alerts";
import { TitleField } from "./title-field";
import { useSaveCard } from "./use-save-card";

const CHART_SIZES = SIZES.filter((size) => size.value !== "1");

export type ChartFormStart = {
  cardId: string;
  isNew: boolean;
  chart: ChartId;
  saved: ChartForm;
  draft: ChartForm | null;
};

export function ChartEditorForm({
  start,
  draft,
  layout,
  catalog,
  onForbidden,
}: {
  start: ChartFormStart;
  draft: ChartDraft;
  layout: Dashboard;
  catalog: Catalog;
  onForbidden: () => void;
}) {
  const { cardId, chart, isNew } = start;
  const router = useRouter();
  const cache = useDashboardCache();
  const saving = useSaveCard(layout, EDITOR.saveFailed, onForbidden);
  const accounts = useCan("account:read");
  const categories = useCan("category:read");
  const readable = useMemo(() => ({ accounts, categories }), [accounts, categories]);
  const schema = useMemo(() => chartFormSchema(chart, catalog, readable), [chart, catalog, readable]);
  const form = useForm<ChartForm>({
    resolver: zodResolver(schema),
    defaultValues: start.saved,
    mode: "onTouched",
  });
  const { control, reset, setValue, setFocus, formState } = form;
  const { isDirty, submitCount, errors } = formState;
  const [title, width, months, period, accountId, categoryId] = useWatch({
    control,
    name: ["title", "width", "months", "period", "accountId", "categoryId"],
  });

  const opening = start.draft ?? start.saved;
  const suggestion = titleOf(chart, { accountId, categoryId }, catalog);
  const [followsOptions, setFollowsOptions] = useState(
    () => opening.title === titleOf(chart, opening, catalog),
  );

  const { options } = CHART_DEFINITIONS[chart];
  const isComplete =
    accountError(accountId, catalog, readable) === null &&
    categoryError(chart, categoryId, catalog, readable) === null;
  const ready = isComplete ? formToReady(chart, { months, period, accountId, categoryId }) : null;
  const preview = useChartPreview(ready, layout.version);
  const previewError = preview.isFetching ? null : preview.error;
  const value = preview.isPlaceholderData ? undefined : preview.data?.value;
  const problem = previewProblemOf(previewError);
  const shown = formToChart(cardId, chart, { title, width, months, period, accountId, categoryId });
  const isPreviewed = ready !== null && value !== undefined && !preview.isFetching && problem === null;

  const [notice, setNotice] = useState<Notice | null>(start.draft ? "restored" : null);
  const noticeAlert = useRef<HTMLDivElement>(null);

  const openForm = useEffectEvent(() => {
    if (start.draft) reset(start.draft, { keepDefaultValues: true });
    setFocus(options.includes("category_id") && opening.categoryId === "" ? "categoryId" : "title");
  });
  useEffect(() => openForm(), []);

  useEffect(() => {
    if (isDirty) draft.write({ title, width, months, period, accountId, categoryId });
    else draft.remove();
  }, [draft, isDirty, title, width, months, period, accountId, categoryId]);

  const leave = () => {
    draft.remove();
    router.push(DASHBOARD_PATH);
  };
  const discard = useDiscard(isDirty, leave);

  const follow = (chosen: { accountId: string; categoryId: string }) => {
    if (!followsOptions) return;
    setValue("title", titleOf(chart, chosen, catalog), {
      shouldDirty: true,
      shouldValidate: submitCount > 0 || Boolean(errors.title),
    });
  };

  const saveChart = async (values: ChartForm) => {
    const card = formToChart(cardId, chart, values);
    await saving.saveCard(card);
    if (isPreviewed && preview.data) cache.storeChart(card, preview.data);
    draft.remove();
    requestCardFocus(cardId);
    notify.success(EDITOR.saved);
    router.push(DASHBOARD_PATH);
  };

  const position = layout.cards.findIndex((item) => item.id === cardId);
  const index = position < 0 ? layout.cards.length : position;
  const field = (name: string) => `cards/${index}/ready/options/${name}`;

  return (
    <div
      onKeyDown={(event) => {
        if (event.key !== "Escape" || event.defaultPrevented || formState.isSubmitting) return;
        if (event.currentTarget.contains(event.target as Node)) discard.cancel();
      }}
    >
      <Form
        form={form}
        onSubmit={saveChart}
        apiErrors={{
          fields: {
            [`cards/${index}/title`]: "title",
            [`cards/${index}/width`]: "width",
            [field("months")]: "months",
            [field("period")]: "period",
            [field("account_id")]: "accountId",
            [field("category_id")]: "categoryId",
          },
        }}
      >
        <SaveAlerts refusal={saving.tooHeavy ?? refusalAt(previewError, "cards")} isFull={saving.isFull} />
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
        <div className="grid grid-cols-1 gap-8 lg:grid-cols-[minmax(0,25rem)_minmax(0,1fr)] lg:items-start">
          <div className="flex min-w-0 flex-col gap-6">
            <p className="text-sm">
              <span className="text-muted-foreground">{`${CHART_EDITOR.kind}: `}</span>
              <span className="font-medium">{CHART_NAMES[chart]}</span>
            </p>
            <TitleField
              control={control}
              name="title"
              onType={() => setFollowsOptions(false)}
              onSuggest={
                !followsOptions && suggestion !== "" && title !== suggestion
                  ? () => {
                      setFollowsOptions(true);
                      setValue("title", suggestion, { shouldDirty: true, shouldValidate: true });
                      setFocus("title");
                    }
                  : null
              }
            />
            {options.includes("category_id") && categories ? (
              <FormField
                control={control}
                name="categoryId"
                label={CHART_EDITOR.category}
                render={({ field: categoryField, controlProps }) => (
                  <OptionSelect
                    {...controlProps}
                    ref={categoryField.ref}
                    value={categoryField.value}
                    placeholder={CHART_EDITOR.chooseCategory}
                    options={catalog.categories.map((category) => ({
                      value: category.id,
                      label: category.name,
                      description: CATEGORY_KINDS[category.kind],
                    }))}
                    onChange={(next) => {
                      categoryField.onChange(next);
                      follow({ accountId, categoryId: next });
                    }}
                    onClose={categoryField.onBlur}
                  />
                )}
              />
            ) : null}
            {options.includes("months") ? (
              <RadioField
                control={control}
                name="months"
                legend={CHART_EDITOR.period}
                options={MONTHS}
                className="grid gap-2 sm:grid-cols-2"
              />
            ) : null}
            {options.includes("period") ? (
              <RadioField
                control={control}
                name="period"
                legend={CHART_EDITOR.period}
                options={PERIODS}
                className="grid gap-2 sm:grid-cols-3"
              />
            ) : null}
            {options.includes("account_id") && accounts ? (
              <FormField
                control={control}
                name="accountId"
                label={BUILDER.account}
                render={({ field: accountField, controlProps }) => (
                  <OptionSelect
                    {...controlProps}
                    ref={accountField.ref}
                    value={accountField.value}
                    placeholder={BUILDER.chooseAccount}
                    options={[
                      { value: ALL_ACCOUNTS, label: WORDS.allAccounts },
                      ...catalog.accounts.map((account) => ({ value: account.id, label: account.name })),
                    ]}
                    onChange={(next) => {
                      accountField.onChange(next);
                      follow({ accountId: next, categoryId });
                    }}
                    onClose={accountField.onBlur}
                  />
                )}
              />
            ) : null}
            <RadioField
              control={control}
              name="width"
              legend={EDITOR.size}
              options={CHART_SIZES}
              description={CHART_EDITOR.sizeHelp}
              className="grid gap-2 sm:grid-cols-2"
            />
            <Alert variant="info">
              <Info aria-hidden="true" />
              <AlertDescription>{CHART_EDITOR.fixed}</AlertDescription>
            </Alert>
          </div>
          <PreviewPanel
            ready={ready !== null}
            updating={preview.isFetching}
            problem={problem}
            spoken={isPreviewed ? spokenChart(shown, value) : null}
            onRetry={() => void preview.refetch()}
            className="min-w-0"
          >
            <ChartCard
              card={shown}
              value={value}
              catalog={catalog}
              dimmed={preview.isFetching}
              onRetry={() => void preview.refetch()}
              retrying={preview.isFetching && value !== undefined}
            />
          </PreviewPanel>
        </div>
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
          setNotice(isNew || current.cards.some((item) => item.id === cardId) ? "kept" : "removed");
          saving.closeConflict();
        }}
        onClosed={() => noticeAlert.current?.focus()}
      />
    </div>
  );
}
