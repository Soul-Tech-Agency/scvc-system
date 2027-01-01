"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { useForm } from "react-hook-form";

import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { PendingButton } from "@/components/shared/pending-button";
import { RadioField } from "@/components/shared/radio-field";
import { SearchInput } from "@/components/shared/search-input";
import { isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, isFirstAnswerLost, isLostAnswer, useRegisterKey } from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import {
  LINK_ADVANCE_PATH,
  useLinkContractAdvance,
  useLinkableTransactions,
  type LinkableTransaction,
} from "../api/contract-advances";
import type { Contract } from "../api/contracts";
import { contractKeys } from "../api/keys";
import {
  ADVANCE_KIND_TEXTS,
  ADVANCE_TEXTS,
  LINK_ABOVE_TEXTS,
  chosenEntryText,
  linkableOption,
  loadedEntriesText,
} from "../lib/contract-advances";
import { contractTitle, kindOfContract } from "../lib/contracts";
import { isNotFound } from "../lib/page-errors";
import { contractPath } from "../lib/paths";
import { linkAdvanceSchema, type LinkAdvanceInput, type LinkAdvanceValues } from "../schemas/link-advance-schema";
import { Footer, FormDialog } from "./card-entry-dialogs";
import { EffectLine, RefusedByContract, isContractGone } from "./contract-advance-dialogs";
import { BlocksSkeleton } from "./detail-parts";
import { useOverContractConfirm } from "./over-contract-confirm";

const API_ERRORS: ApiErrorOptions<LinkAdvanceInput> = {
  codes: {
    ...REGISTER_KEY_ERRORS,
    advance_above_contract: "none",
    conflict: "alert",
    contract_advance_unavailable: "alert",
    contract_closed: "none",
    forbidden: "alert",
    not_found: "alert",
    transaction_not_linkable: "alert",
  },
  fields: { transaction_id: "entry" },
};

function LinkForm({
  link,
  contract,
  onDone,
  onCancel,
}: {
  link: ReturnType<typeof useLinkContractAdvance>;
  contract: Contract;
  onDone: () => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const { renew: renewKey } = useRegisterKey(LINK_ADVANCE_PATH, contract.id);
  const outcome = useRegisterOutcome();
  const above = useOverContractConfirm(LINK_ABOVE_TEXTS);
  const texts = ADVANCE_KIND_TEXTS[kindOfContract(contract.kind)];
  const answerLost = useRef(false);
  const confirmed = useRef<string | null>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const moreRef = useRef<HTMLDivElement>(null);
  const firstNew = useRef<number | null>(null);
  const [search, setSearch] = useState("");
  const [chosen, setChosen] = useState<LinkableTransaction | null>(null);
  const [refused, setRefused] = useState<string | null>(null);
  const linkable = useLinkableTransactions(contract.id, search);
  const failed = linkable.isError && !linkable.isFetchNextPageError;
  const rows = failed ? [] : (linkable.data?.pages.flatMap((page) => page.data) ?? []);
  const empty = linkable.isSuccess && rows.length === 0;
  const form = useForm<LinkAdvanceInput, unknown, LinkAdvanceValues>({
    resolver: zodResolver(linkAdvanceSchema),
    mode: "onTouched",
    defaultValues: { entry: null },
  });
  const clearChoice = () => {
    form.setValue("entry", null);
    setChosen(null);
  };

  useEffect(() => {
    const index = firstNew.current;
    if (index === null || rows.length <= index) return;
    firstNew.current = null;
    listRef.current?.querySelectorAll<HTMLElement>("[role='radio']")[index]?.focus();
  }, [rows.length]);

  useEffect(() => {
    if (linkable.isFetchNextPageError && firstNew.current !== null) moreRef.current?.querySelector("button")?.focus();
  }, [linkable.isFetchNextPageError]);

  const onSubmit = async ({ entry: transactionId }: LinkAdvanceValues) => {
    const send = () =>
      link.mutateAsync({
        contractId: contract.id,
        answerLost: answerLost.current,
        transaction_id: transactionId,
        ...(confirmed.current === transactionId ? { confirm_above_contract: true } : {}),
      });
    let alreadySaved: boolean;
    try {
      ({ alreadySaved } = await send().catch(async (refusal: unknown) => {
        if (!isApiError(refusal) || refusal.code !== "advance_above_contract" || outcome.hasLeft()) throw refusal;
        if (!(await above.ask(refusal.message))) throw refusal;
        confirmed.current = transactionId;
        return send();
      }));
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (!isLostAnswer(error)) confirmed.current = null;
      if (!isApiError(error)) throw error;
      if (error.code === "contract_closed" || (isNotFound(error) && (await isContractGone(queryClient, contract.id)))) {
        setRefused(error.message);
        void queryClient.invalidateQueries({ queryKey: contractKeys.all });
      } else if (isNotFound(error) || error.code === "conflict" || error.code === "transaction_not_linkable") {
        clearChoice();
        void queryClient.invalidateQueries({ queryKey: contractKeys.all });
        await linkable.refetch();
      }
      throw error;
    }
    outcome.saved(alreadySaved, ADVANCE_TEXTS.linkDone);
    if (!outcome.hasLeft()) onDone();
  };

  if (refused !== null) return <RefusedByContract message={refused} onClose={onCancel} />;

  return (
    <>
      <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
        <EarlierRecordActions
          href={contractPath(contract.id)}
          label={ADVANCE_TEXTS.seeContract}
          onRegisterAsNew={() => {
            renewKey();
            answerLost.current = false;
          }}
        />
        <p className="text-sm">{texts.moved}</p>
        <SearchInput
          value={search}
          onSearch={(next) => {
            if (next === search) return;
            clearChoice();
            firstNew.current = null;
            setSearch(next);
          }}
          label={ADVANCE_TEXTS.search}
          placeholder={ADVANCE_TEXTS.search}
          className="md:w-full xl:w-full"
        />
        <p role="status" className={empty ? "text-sm text-muted-foreground" : "sr-only"}>
          {empty
            ? search
              ? ADVANCE_TEXTS.noEntriesFound
              : ADVANCE_TEXTS.noEntries
            : rows.length > 0
              ? loadedEntriesText(rows.length, linkable.data?.pages.at(-1)?.meta.total ?? rows.length)
              : null}
        </p>
        {linkable.isPending ? <BlocksSkeleton blocks={4} /> : null}
        {failed ? <ErrorAlert message={ADVANCE_TEXTS.entriesError} onRetry={() => void linkable.refetch()} /> : null}
        {rows.length > 0 ? (
          <div ref={listRef} className="flex min-w-0 flex-col gap-3">
            <RadioField
              control={form.control}
              name="entry"
              legend={ADVANCE_TEXTS.entries}
              options={rows.map(linkableOption)}
              note={texts.check}
              onValueChange={(id) => setChosen(rows.find((row) => row.id === id) ?? null)}
              className="max-h-72 overflow-y-auto p-1 tabular-nums"
            />
            <div ref={moreRef} className="flex flex-col empty:hidden">
              {linkable.isFetchNextPageError ? (
                <ErrorAlert message={ADVANCE_TEXTS.entriesError} onRetry={() => void linkable.fetchNextPage()} />
              ) : linkable.hasNextPage ? (
                <PendingButton
                  type="button"
                  variant="outline"
                  pending={linkable.isFetchingNextPage}
                  pendingLabel={ADVANCE_TEXTS.loadingMore}
                  onClick={() => {
                    firstNew.current = rows.length;
                    void linkable.fetchNextPage();
                  }}
                  className="max-md:h-11"
                >
                  {ADVANCE_TEXTS.loadMore}
                </PendingButton>
              ) : null}
            </div>
          </div>
        ) : null}
        <EffectLine text={chosen ? chosenEntryText(chosen) : ""} />
        <Footer
          onCancel={onCancel}
          submit={ADVANCE_TEXTS.linkConfirm}
          pending={ADVANCE_TEXTS.linking}
          disabled={rows.length === 0 && chosen === null}
        />
      </Form>
      {above.dialog}
    </>
  );
}

export function LinkAdvanceDialog({
  contract,
  open,
  onOpenChange,
  onLinked,
  onCloseAutoFocus,
}: {
  contract: Contract;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onLinked: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const link = useLinkContractAdvance();
  return (
    <FormDialog
      title={ADVANCE_TEXTS.link}
      description={contractTitle(contract)}
      pending={link.isPending}
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      <LinkForm
        link={link}
        contract={contract}
        onDone={() => {
          onLinked();
          onOpenChange(false);
        }}
        onCancel={() => onOpenChange(false)}
      />
    </FormDialog>
  );
}
