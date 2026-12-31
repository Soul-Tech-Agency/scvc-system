"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useForm } from "react-hook-form";

import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { TextLink } from "@/components/shared/text-link";
import { WarningNote } from "@/components/shared/warning-note";
import { Input } from "@/components/ui/input";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { ALREADY_SAVED_MESSAGE, REGISTER_KEY_ERRORS, useRegisterKeys } from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate } from "@/lib/formatters";
import { plantingKeys } from "@/lib/records/plantings";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import { categoryKeys } from "@/features/finance/api/keys";
import { Footer, FormDialog } from "@/features/finance/components/card-entry-dialogs";
import { CategorySelect } from "@/features/finance/components/category-select";
import { PlantingDetails } from "@/features/finance/components/planting-details";
import { useShowsPlanting } from "@/features/finance/components/planting-field";
import { FINANCE_PATHS } from "@/features/finance/lib/paths";

import { POST_LINE_PATH, usePostStatementLine } from "../api/period-close";
import type { StatementLine } from "../api/types";
import { lineCannotBePosted } from "../lib/errors";
import { ENTRY_DESCRIPTION_MAX, entryDescription } from "../lib/reconciliation";
import { POST_TEXTS } from "../lib/texts";
import { postLineSchema, type PostLineInput, type PostLineValues } from "../schemas/period-close-schemas";

const POST_ERRORS: ApiErrorOptions<PostLineInput> = {
  codes: { ...REGISTER_KEY_ERRORS, category_kind_mismatch: "category" },
  fields: { category_id: "category", planting_id: "planting" },
  fallback: "alert",
};

type LineProps = {
  line: StatementLine;
  accountId: string;
  month: string;
  onPosted: (text: string) => void;
  onRefused: (error: unknown) => void;
};

function PostForm({
  line,
  accountId,
  month,
  post,
  onPosted,
  onRefused,
  onCancel,
}: LineProps & { post: ReturnType<typeof usePostStatementLine>; onCancel: () => void }) {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(POST_LINE_PATH);
  const outcome = useRegisterOutcome();
  const canReadCategories = useCan("category:read");
  const canReadTitles = useCan("title:read");
  const showsPlanting = useShowsPlanting();
  const takesOut = line.amount_cents < 0;
  const form = useForm<PostLineInput, unknown, PostLineValues>({
    resolver: zodResolver(postLineSchema),
    mode: "onTouched",
    defaultValues: { category: null, description: entryDescription(line), planting: null },
  });
  const alreadyPosted = form.formState.errors.root?.api?.type === "line_already_posted";

  const onSubmit = async (valid: PostLineValues) => {
    let saved: Awaited<ReturnType<typeof post.mutateAsync>>;
    try {
      saved = await post.mutateAsync({
        accountId,
        month,
        lineId: line.id,
        body: {
          category_id: valid.category,
          description: valid.description,
          ...(valid.planting ? { planting_id: valid.planting } : {}),
        },
      });
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (lineCannotBePosted(error)) {
        onRefused(error);
        return;
      }
      if (
        isApiError(error) &&
        (error.status === 404 || error.code === "conflict" || error.code === "category_kind_mismatch")
      ) {
        void queryClient.invalidateQueries({ queryKey: categoryKeys.all });
        void queryClient.invalidateQueries({ queryKey: plantingKeys.all });
      }
      throw error;
    }
    const done = POST_TEXTS.done(saved.data?.balances.difference_cents ?? null);
    outcome.saved(saved.alreadySaved, done);
    if (!outcome.hasLeft()) onPosted(saved.alreadySaved ? ALREADY_SAVED_MESSAGE : done);
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={POST_ERRORS} warnOnLeave={false} className="gap-4">
      <EarlierRecordActions onRegisterAsNew={() => keyOf(line.id).renew()} />
      <FormField
        control={form.control}
        name="category"
        label={POST_TEXTS.category}
        render={({ field, controlProps }) => (
          <CategorySelect
            {...controlProps}
            ref={field.ref}
            kind={takesOut ? "expense" : "income"}
            value={field.value}
            onChange={(next) => field.onChange(next)}
            onBlur={field.onBlur}
          />
        )}
      />
      <FormField
        control={form.control}
        name="description"
        label={POST_TEXTS.description}
        description={POST_TEXTS.descriptionHelp}
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={ENTRY_DESCRIPTION_MAX} />
        )}
      />
      {takesOut && showsPlanting ? <PlantingDetails /> : null}
      <div className="flex flex-col gap-1 text-sm">
        <p className="text-muted-foreground">{POST_TEXTS.notAnEntry}</p>
        <p className="flex flex-wrap gap-x-4 gap-y-1">
          {canReadTitles ? (
            <TextLink href={takesOut ? FINANCE_PATHS.payables : FINANCE_PATHS.receivables}>
              {takesOut ? POST_TEXTS.payables : POST_TEXTS.receivables}
            </TextLink>
          ) : null}
          <TextLink href={`${FINANCE_PATHS.newTransaction}?tipo=transferencia${takesOut ? `&conta=${accountId}` : ""}`}>
            {POST_TEXTS.transfer}
          </TextLink>
        </p>
      </div>
      <Footer
        onCancel={onCancel}
        submit={takesOut ? POST_TEXTS.submitOut : POST_TEXTS.submitIn}
        pending={POST_TEXTS.submitting}
        disabled={!canReadCategories || alreadyPosted}
      />
    </Form>
  );
}

export function StatementPostDialog({
  accountName,
  open,
  onOpenChange,
  onCloseAutoFocus,
  ...lineProps
}: LineProps & {
  accountName: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const post = usePostStatementLine();
  const { posted_on, amount_cents, suggestions, suggestions_truncated } = lineProps.line;
  return (
    <FormDialog
      title={POST_TEXTS.title}
      description={
        <span className="flex flex-col gap-2">
          <span className="tabular-nums">
            {POST_TEXTS.line(accountName, formatCalendarDate(posted_on), amount_cents)}
          </span>{" "}
          {suggestions.length > 0 || suggestions_truncated ? (
            <WarningNote>{POST_TEXTS.similar(suggestions.length, suggestions_truncated, amount_cents)}</WarningNote>
          ) : null}
        </span>
      }
      pending={post.isPending}
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      <PostForm {...lineProps} post={post} onCancel={() => onOpenChange(false)} />
    </FormDialog>
  );
}
