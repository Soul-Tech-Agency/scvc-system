"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useEffect, useId, useRef, useState, type RefObject } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { formatDateTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useCoveringExits, useMarkDoNotPost, type CoveringExit, type CoveringExits } from "../api/do-not-post";
import { useRevertTicket, useTicketLinks, type Ticket } from "../api/tickets";
import { detailOf, differenceText, exitKey } from "../lib/do-not-post";
import { hasCode, isForbidden } from "../lib/page-errors";
import {
  DO_NOT_POST_MESSAGES,
  markDoNotPostSchema,
  undoDoNotPostSchema,
  type MarkDoNotPostValues,
  type UndoDoNotPostValues,
} from "../schemas/do-not-post-schema";
import {
  ConfirmTick,
  DoNotPostReason,
  ExitText,
  ExitsUnavailable,
  NoExits,
  ProblemAlert,
  RefreshButton,
  SeeExit,
  isReasonRefused,
  problemOf,
  type Problem,
} from "./do-not-post-parts";
import { OUTBOUND_FINANCE, kilos } from "./stock-dialogs";
import { UndoLinks, isUndoRefused, undoLabel } from "./undo-links";

export const DO_NOT_POST_LABEL = "Não lançar";
export const CHOOSE_EXIT_LEGEND = "Em qual saída esta carga já saiu?";
export const NO_EXIT = "Não há saída lançada à mão para esta carga. Lance o ticket no estoque.";
export const NEAREST_USED =
  "As saídas lançadas à mão mais próximas desta carga já cobrem outros tickets. Lance o ticket no estoque ou confira a saída nos movimentos.";
export const NO_EXIT_POSTED = "Não há saída lançada à mão para esta carga. O ticket continua no estoque.";
export const NEAREST_USED_POSTED =
  "As saídas lançadas à mão mais próximas desta carga já cobrem outros tickets. O ticket continua no estoque. Se precisar, confira a saída nos movimentos.";
export const ONLY_NEAREST = "Aparecem só as saídas mais próximas da data do ticket.";
export const MARK_FORBIDDEN = "Você não tem permissão para marcar este ticket.";
export const MARK_CONSEQUENCE = "Este ticket não vai tirar grão do estoque. Dá para desfazer depois.";
export const MARKED_TOAST = "Ticket marcado: não lançar.";

const EXIT_CODES = ["covering_exit_used", "covering_exit_required", "exit_not_movable"];

type DialogProps = {
  ticket: Ticket;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => void;
  onSaved?: (ticket: Ticket) => void;
  onCloseAutoFocus?: (event: Event) => void;
};

function focusItself(event: Event) {
  event.preventDefault();
  if (event.currentTarget instanceof HTMLElement) event.currentTarget.focus();
}

function useFocusWhenRead(form: RefObject<HTMLElement | null>, read: boolean, selector: string) {
  useEffect(() => {
    if (!read) return;
    const element = form.current;
    const content = element?.closest("[role='dialog']");
    const active = document.activeElement;
    if (!element || (active !== content && active !== document.body)) return;
    element.querySelector<HTMLElement>(selector)?.focus();
  }, [form, read, selector]);
}

function emptyText(exits: CoveringExits, posted: boolean): string {
  if (exits.has_more) return posted ? NEAREST_USED_POSTED : NEAREST_USED;
  return posted ? NO_EXIT_POSTED : NO_EXIT;
}

function ExitOption({ exit, invalid, disabled }: { exit: CoveringExit; invalid: boolean; disabled: boolean }) {
  const id = useId();
  return (
    <div className="flex flex-col items-start rounded-lg border border-input transition-colors has-data-checked:border-primary has-data-checked:bg-accent">
      <label htmlFor={id} className="flex min-h-11 w-full cursor-pointer items-start gap-3 px-3 py-2.5">
        <RadioGroupItem
          id={id}
          value={exitKey(exit)}
          disabled={disabled}
          aria-labelledby={`${id}-name`}
          aria-describedby={`${id}-more`}
          aria-invalid={invalid || undefined}
          className="mt-0.5"
        />
        <ExitText exit={exit} id={id} />
      </label>
      <div className="pr-3 pl-10">
        <SeeExit exit={exit} />
      </div>
    </div>
  );
}

function MarkForm({
  ticket,
  mark,
  onClose,
  onRefresh,
  onSaved,
}: {
  ticket: Ticket;
  mark: ReturnType<typeof useMarkDoNotPost>;
  onClose: () => void;
  onRefresh: () => void;
  onSaved?: (ticket: Ticket) => void;
}) {
  const id = useId();
  const box = useRef<HTMLFormElement>(null);
  const checkbox = useRef<HTMLButtonElement>(null);
  const exits = useCoveringExits(ticket.id);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [forbidden, setForbidden] = useState(false);
  const [told, setTold] = useState<{ exit: string; kg: string } | null>(null);
  const [confirmed, setConfirmed] = useState<string | null>(null);
  const [unconfirmed, setUnconfirmed] = useState(false);
  const form = useForm<MarkDoNotPostValues>({
    resolver: zodResolver(markDoNotPostSchema),
    mode: "onTouched",
    defaultValues: { exit: "", reason: "" },
  });
  const { errors } = form.formState;
  const chosenKey = useWatch({ control: form.control, name: "exit" });
  const options = exits.data?.data ?? [];
  const listed = options.find((option) => exitKey(option) === chosenKey) ?? null;
  const chosen =
    listed?.difference_kg === null && told?.exit === chosenKey ? { ...listed, difference_kg: told.kg } : listed;
  const difference = chosen ? differenceText(chosen) : null;
  const differenceKey = `${chosenKey}|${difference ?? ""}`;
  const agreed = difference === null || confirmed === differenceKey;
  const pending = mark.isPending;
  const noPermission = forbidden || isForbidden(exits.error);
  const empty = exits.isSuccess && options.length === 0;
  const onlyClose = noPermission || empty;

  useFocusWhenRead(box, exits.isSuccess, onlyClose ? "[data-close]" : "[role='radio']");

  const refreshAndClose = () => {
    onClose();
    onRefresh();
  };

  const refreshHere = () => {
    setProblem(null);
    onRefresh();
    void exits.refetch();
  };

  const save = async ({ reason }: MarkDoNotPostValues) => {
    if (pending) return;
    if (!chosen) {
      form.setError("exit", { type: "custom", message: DO_NOT_POST_MESSAGES.exit }, { shouldFocus: true });
      return;
    }
    if (!agreed) {
      setUnconfirmed(true);
      checkbox.current?.focus();
      return;
    }
    setProblem(null);
    try {
      const next = await mark.mutateAsync({
        id: ticket.id,
        body: {
          covered_by: chosen.covered_by,
          covered_by_id: chosen.covered_by_id,
          reason,
          moved_from_ticket_id: chosen.moved_from_ticket_id,
          ...(difference === null ? {} : { confirmed_difference_kg: chosen.difference_kg }),
        },
      });
      notify.success(MARKED_TOAST);
      onSaved?.(next);
      onClose();
    } catch (error) {
      const found = problemOf(error);
      if (found === "forbidden") {
        setForbidden(true);
        return;
      }
      if (found === null) return;
      if (isReasonRefused(error)) {
        form.setError("reason", { type: "invalid", message: found.message });
        return;
      }
      if (hasCode(error, "covering_exit_difference")) {
        setConfirmed(null);
        setUnconfirmed(true);
        const now = detailOf(error, "confirmed_difference_kg");
        setTold(now === null ? null : { exit: exitKey(chosen), kg: now });
        if (differenceText({ ...chosen, difference_kg: now }) === null) setProblem(found);
        void exits.refetch();
        return;
      }
      setProblem(found);
      if (hasCode(error, ...EXIT_CODES)) void exits.refetch();
    }
  };

  const askToConfirm = () => {
    if (!agreed) setUnconfirmed(true);
  };

  const text = (() => {
    if (noPermission) return <p className="text-sm">{MARK_FORBIDDEN}</p>;
    if (exits.isError || exits.isPending) {
      return <ExitsUnavailable exits={exits} onRefreshAndClose={refreshAndClose} />;
    }
    if (empty) return <NoExits text={problem?.message ?? emptyText(exits.data, false)} hasMore={exits.data.has_more} />;
    return null;
  })();

  return (
    <form
      ref={box}
      noValidate
      onSubmit={(event) => void form.handleSubmit(save, askToConfirm)(event)}
      className="flex min-h-0 flex-col gap-4"
    >
      <div className="-mx-6 flex min-h-0 flex-col gap-6 overflow-y-auto px-6 py-1">
        {text}
        {text === null ? (
          <Controller
            control={form.control}
            name="exit"
            render={({ field }) => (
              <FieldSet data-invalid={errors.exit ? true : undefined} className="min-w-0 gap-0">
                <FieldLegend variant="label">{CHOOSE_EXIT_LEGEND}</FieldLegend>
                <RadioGroup
                  ref={field.ref}
                  name={field.name}
                  value={chosen ? field.value : ""}
                  onValueChange={(value) => {
                    field.onChange(value);
                    form.clearErrors("exit");
                    setConfirmed(null);
                    setUnconfirmed(false);
                    setProblem((current) => (current?.refresh ? current : null));
                  }}
                  aria-describedby={errors.exit ? `${id}-exit-error` : undefined}
                >
                  {options.map((option) => (
                    <ExitOption
                      key={exitKey(option)}
                      exit={option}
                      invalid={errors.exit !== undefined}
                      disabled={pending}
                    />
                  ))}
                </RadioGroup>
                {errors.exit ? (
                  <div className="mt-2">
                    <FieldErrorMessage id={`${id}-exit-error`} message={errors.exit.message} />
                  </div>
                ) : null}
                {exits.data?.has_more ? (
                  <p className="mt-2 text-sm text-muted-foreground">{ONLY_NEAREST}</p>
                ) : null}
              </FieldSet>
            )}
          />
        ) : null}
        {onlyClose ? null : (
          <DoNotPostReason
            id={`${id}-reason`}
            registered={form.register("reason")}
            error={errors.reason}
            pending={pending}
          />
        )}
        {onlyClose ? null : (
          <div className="flex flex-col gap-2">
            <div id={`${id}-difference`} aria-live="polite">
              {difference ? (
                <Alert variant="warning" role={undefined}>
                  <TriangleAlert aria-hidden="true" />
                  <AlertDescription className="tabular-nums">{difference}</AlertDescription>
                </Alert>
              ) : null}
            </div>
            {difference ? (
              <ConfirmTick
                id={`${id}-confirm`}
                ref={checkbox}
                checked={agreed}
                missing={unconfirmed}
                pending={pending}
                onChange={(checked) => setConfirmed(checked ? differenceKey : null)}
              />
            ) : null}
          </div>
        )}
      </div>
      {problem && !onlyClose ? (
        <ProblemAlert message={problem.message}>
          {problem.refresh ? (
            <RefreshButton onClick={problem.refresh === "stay" ? refreshHere : refreshAndClose} />
          ) : null}
        </ProblemAlert>
      ) : null}
      {onlyClose ? null : (
        <p id={`${id}-consequence`} className="text-sm text-muted-foreground">
          {MARK_CONSEQUENCE}
        </p>
      )}
      <DialogFooter>
        <Button type="button" variant="outline" data-close disabled={pending} onClick={onClose}>
          {onlyClose ? "Fechar" : "Cancelar"}
        </Button>
        {onlyClose ? null : (
          <PendingButton
            type="submit"
            pending={pending}
            pendingLabel="Salvando…"
            disabled={!exits.isSuccess || exits.isFetching || (problem !== null && problem.refresh !== null)}
            aria-describedby={`${id}-difference ${id}-consequence`}
          >
            {DO_NOT_POST_LABEL}
          </PendingButton>
        )}
      </DialogFooter>
    </form>
  );
}

export function DoNotPostDialog({
  ticket,
  open,
  onOpenChange,
  onRefresh,
  onSaved,
  onCloseAutoFocus,
}: DialogProps) {
  const mark = useMarkDoNotPost();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const pending = mark.isPending;
  const product = ticket.product?.product_name ?? ticket.product?.name ?? "";
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <DialogContent
        showCloseButton={!pending}
        className="flex flex-col gap-4 sm:max-w-lg"
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          focusItself(event);
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{`Não lançar o ticket ${ticket.scale_code}?`}</DialogTitle>
          <DialogDescription className="tabular-nums">
            {`Ticket: ${kilos(ticket.final_weight_kg)} de ${product}, ${formatDateTime(ticket.second_weighing_at)}`}
          </DialogDescription>
        </DialogHeader>
        <MarkForm
          ticket={ticket}
          mark={mark}
          onClose={() => onOpenChange(false)}
          onRefresh={onRefresh}
          onSaved={onSaved}
        />
      </DialogContent>
    </Dialog>
  );
}

function UndoToMarkContent({
  ticket,
  revert,
  onClose,
  onRefresh,
  onSaved,
}: {
  ticket: Ticket;
  revert: ReturnType<typeof useRevertTicket>;
  onClose: () => void;
  onRefresh: () => void;
  onSaved?: (ticket: Ticket) => void;
}) {
  const id = useId();
  const box = useRef<HTMLDivElement>(null);
  const exits = useCoveringExits(ticket.id);
  const links = useTicketLinks(ticket.id, true);
  const form = useForm<UndoDoNotPostValues>({
    resolver: zodResolver(undoDoNotPostSchema),
    mode: "onTouched",
    defaultValues: { reason: "" },
  });
  const [problem, setProblem] = useState<Problem | null>(null);
  const [forbidden, setForbidden] = useState(false);
  const pending = revert.isPending;
  const options = exits.data?.data ?? [];
  const noPermission = forbidden || isForbidden(exits.error);
  const empty = exits.isSuccess && options.length === 0;
  const refused = isUndoRefused(links);
  const onlyClose = refused || noPermission || empty;

  useFocusWhenRead(box, exits.isSuccess, "[data-close]");
  useFocusWhenRead(box, onlyClose, "[data-close]");

  const refreshAndClose = () => {
    onClose();
    onRefresh();
  };

  const confirm = async ({ reason }: UndoDoNotPostValues) => {
    if (pending) return;
    setProblem(null);
    try {
      const next = await revert.mutateAsync({ id: ticket.id, reason });
      notify.success("Desfazendo o lançamento no estoque.");
      onSaved?.(next);
      onClose();
    } catch (error) {
      const found = problemOf(error);
      if (found === "forbidden") {
        if (!(await links.refetch()).data?.undo_refused) setForbidden(true);
      } else if (found !== null && isReasonRefused(error)) {
        form.setError("reason", { type: "invalid", message: found.message });
      } else setProblem(found);
    }
  };

  return (
    <div ref={box} className="flex min-h-0 flex-col gap-4">
      <DialogHeader>
        <DialogTitle>Desfazer o lançamento para não lançar?</DialogTitle>
        {refused ? null : (
          <DialogDescription>
            Primeiro o estoque desfaz este ticket. Depois você escolhe a saída digitada.
          </DialogDescription>
        )}
      </DialogHeader>
      <div className="-mx-6 flex min-h-0 flex-col gap-4 overflow-y-auto px-6 py-1 text-sm">
        {refused ? (
          <UndoLinks links={links} />
        ) : noPermission ? (
          <p>{MARK_FORBIDDEN}</p>
        ) : exits.isError || exits.isPending ? (
          <ExitsUnavailable exits={exits} onRefreshAndClose={refreshAndClose} />
        ) : empty ? (
          <NoExits text={emptyText(exits.data, true)} hasMore={exits.data.has_more} />
        ) : (
          <>
            <div className="flex flex-col gap-2">
              <h3 className="font-medium">Saídas que podem cobrir esta carga</h3>
              <ul className="flex flex-col gap-2">
                {options.map((option) => (
                  <li key={exitKey(option)} className="flex flex-col items-start rounded-lg border border-input px-3 py-2.5">
                    <ExitText exit={option} />
                    <SeeExit exit={option} />
                  </li>
                ))}
              </ul>
              {exits.data.has_more ? <p className="text-muted-foreground">{ONLY_NEAREST}</p> : null}
            </div>
            <p>{OUTBOUND_FINANCE}</p>
            <p>Se o grão já saiu do estoque, o estoque pode recusar.</p>
            <UndoLinks links={links} />
            <DoNotPostReason
              id={`${id}-reason`}
              registered={form.register("reason")}
              error={form.formState.errors.reason}
              pending={pending}
            />
          </>
        )}
      </div>
      {problem && !onlyClose ? (
        <ProblemAlert message={problem.message}>
          {problem.refresh ? <RefreshButton onClick={refreshAndClose} /> : null}
        </ProblemAlert>
      ) : null}
      <DialogFooter>
        <Button type="button" variant="outline" data-close disabled={pending} onClick={onClose}>
          {onlyClose ? "Fechar" : "Cancelar"}
        </Button>
        {onlyClose ? null : (
          <PendingButton
            type="button"
            variant="destructive"
            pending={pending}
            pendingLabel="Desfazendo…"
            disabled={!exits.isSuccess || !links.isSuccess || (problem !== null && problem.refresh !== null)}
            onClick={() => void form.handleSubmit(confirm)()}
          >
            {undoLabel(links)}
          </PendingButton>
        )}
      </DialogFooter>
    </div>
  );
}

export function UndoToMarkDialog({
  ticket,
  open,
  onOpenChange,
  onRefresh,
  onSaved,
  onCloseAutoFocus,
}: DialogProps) {
  const revert = useRevertTicket();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const pending = revert.isPending;
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <DialogContent
        showCloseButton={!pending}
        className="flex flex-col gap-4 sm:max-w-lg"
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          focusItself(event);
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <UndoToMarkContent
          ticket={ticket}
          revert={revert}
          onClose={() => onOpenChange(false)}
          onRefresh={onRefresh}
          onSaved={onSaved}
        />
      </DialogContent>
    </Dialog>
  );
}
