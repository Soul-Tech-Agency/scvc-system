"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useId, useRef, useState, type FormEvent, type ReactNode, type RefObject } from "react";
import { useForm } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { LinkedText } from "@/components/shared/external-link";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { PendingButton } from "@/components/shared/pending-button";
import { SubmitButton } from "@/components/shared/submit-button";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useRefreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS } from "@/lib/api/register-key";
import { formatCalendarDate, formatDateTimeText } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { HoldsPage } from "@/lib/page-hold";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useSaveComment, useTaskTimeline, type CommentChange, type TimelineEntry } from "../api/timeline";
import { LONG_TEXT_MAX, TASK_STATUS_LABELS, observationHref, taskHref } from "../lib/labels";
import { personLabel } from "../lib/person-label";
import { commentSchema, type CommentInput, type CommentValues } from "../schemas/comment-schema";
import { ObservationSituationBadge } from "./task-badges";

export const TIMELINE_TEXTS = {
  title: "Histórico",
  comment: "Comentar",
  write: "Escreva um comentário",
  added: "Comentário adicionado.",
  edited: "Editado",
  edit: "Editar",
  editTitle: "Editar comentário",
  created: "Tarefa criada",
  concluded: "Tarefa concluída",
  integration: "Integração",
  more: "Mostrar mais",
  see: "Ver",
};

export function currentTextOf(text: string): string {
  return `Texto atual: ${text}`;
}

const COMMENT_ERRORS = { codes: REGISTER_KEY_ERRORS };

type Save = (change: CommentChange) => Promise<void>;

function CommentForm({
  text,
  label,
  onSubmit,
  onRegisterAsNew,
  children,
  fieldRef,
}: {
  text: string;
  label: string;
  onSubmit: (text: string) => Promise<void>;
  onRegisterAsNew?: () => void;
  children: ReactNode;
  fieldRef?: RefObject<HTMLTextAreaElement | null>;
}) {
  const form = useForm<CommentInput, unknown, CommentValues>({
    resolver: zodResolver(commentSchema),
    mode: "onSubmit",
    defaultValues: { text },
  });
  return (
    <Form
      form={form}
      className="gap-3"
      apiErrors={COMMENT_ERRORS}
      onSubmit={async (values) => {
        await onSubmit(values.text);
        form.reset({ text });
      }}
    >
      {form.formState.isDirty ? <HoldsPage /> : null}
      {onRegisterAsNew ? <EarlierRecordActions onRegisterAsNew={onRegisterAsNew} /> : null}
      <FormField
        control={form.control}
        name="text"
        label={label}
        render={({ field, controlProps }) => (
          <Textarea
            {...controlProps}
            {...field}
            ref={(element) => {
              field.ref(element);
              if (fieldRef) fieldRef.current = element;
            }}
            rows={3}
            maxLength={LONG_TEXT_MAX}
            className="max-md:text-base"
          />
        )}
      />
      {children}
    </Form>
  );
}

function doneBy(entry: TimelineEntry): string | null {
  if (entry.integration) return TIMELINE_TEXTS.integration;
  return entry.author ? personLabel(entry.author) : null;
}

function headline(entry: TimelineEntry, who: string | null): string {
  if (entry.status) {
    const { from, to } = entry.status;
    return to === "done"
      ? `${who} concluiu a tarefa`
      : `${who} mudou de ${TASK_STATUS_LABELS[from]} para ${TASK_STATUS_LABELS[to]}`;
  }
  if (entry.file) {
    if (entry.kind === "file_removed") return `${who} removeu um arquivo`;
    if (entry.file.kind === "photo") return `${who} adicionou uma foto`;
    return entry.file.name ? `${who} adicionou o arquivo ${entry.file.name}` : `${who} adicionou um arquivo`;
  }
  if (entry.kind === "concluded") return TIMELINE_TEXTS.concluded;
  if (entry.kind === "observation") return `${who} registrou uma observação`;
  if (entry.kind === "comment") return who ?? "";
  return who ? `${who} criou a tarefa` : TIMELINE_TEXTS.created;
}

function ObservationOf({ id, observation }: { id: string; observation: NonNullable<TimelineEntry["observation"]> }) {
  const place = [observation.sector?.name, observation.point].filter(Boolean).join(" · ");
  const files = observation.attachments.length;
  return (
    <>
      <div className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
        <ObservationSituationBadge situation={observation.situation} />
        {place ? <span className="wrap-anywhere">{place}</span> : null}
      </div>
      <p className="line-clamp-3">
        <LinkedText text={observation.text} />
      </p>
      {files > 0 ? <p className="text-sm text-muted-foreground">{`Fotos e vídeos (${files})`}</p> : null}
      {observation.opened_task ? (
        <TextLink href={taskHref(observation.opened_task.id)} className="self-start text-sm">
          {`Abriu a tarefa nº ${observation.opened_task.number}`}
        </TextLink>
      ) : null}
      <TextLink
        href={observationHref(id)}
        aria-label={`${TIMELINE_TEXTS.see} a observação de ${formatCalendarDate(observation.date)}`}
        className="self-start text-sm"
      >
        {TIMELINE_TEXTS.see}
      </TextLink>
    </>
  );
}

function EntryRow({ entry, onEdit }: { entry: TimelineEntry; onEdit: () => void }) {
  const at = entry.concluded_on ? formatCalendarDate(entry.concluded_on) : formatDateTimeText(entry.at);
  const title = headline(entry, doneBy(entry));
  return (
    <li className="flex flex-col gap-2 py-4">
      <div className="flex flex-wrap items-baseline gap-x-2">
        <span className={entry.comment ? "font-medium wrap-anywhere" : "wrap-anywhere"}>{title}</span>
        <span className="text-sm text-muted-foreground tabular-nums">
          {entry.comment?.edited_at ? `${at} · ${TIMELINE_TEXTS.edited}` : at}
        </span>
      </div>
      {entry.comment ? (
        <p>
          <LinkedText text={entry.comment.text} />
        </p>
      ) : null}
      {entry.comment?.editable ? (
        <Button
          type="button"
          variant="link"
          aria-label={`${TIMELINE_TEXTS.edit} o comentário de ${at}`}
          className="h-auto self-start px-0 max-md:min-h-11"
          onClick={onEdit}
        >
          {TIMELINE_TEXTS.edit}
        </Button>
      ) : null}
      {entry.observation ? <ObservationOf id={entry.id} observation={entry.observation} /> : null}
    </li>
  );
}

export function TaskTimeline({
  taskId,
  canWork,
  fieldRef,
}: {
  taskId: string;
  canWork: boolean;
  fieldRef: RefObject<HTMLTextAreaElement | null>;
}) {
  const headingId = useId();
  const list = useRef<HTMLOListElement>(null);
  const timeline = useTaskTimeline(taskId);
  const { saving, registerAsNew } = useSaveComment(taskId);
  const refreshPermissions = useRefreshPermissionsOnForbidden();
  const [editing, setEditing] = useState<TimelineEntry | null>(null);
  const [conflicted, setConflicted] = useState(false);
  const focusAt = useRef<number | null>(null);
  const returnFocus = useReturnFocus();
  const entries = timeline.data?.pages.flatMap((page) => page.entries) ?? [];

  useEffect(() => {
    if (focusAt.current === null) return;
    const next = list.current?.children.item(focusAt.current);
    if (!(next instanceof HTMLElement)) return;
    focusAt.current = null;
    next.tabIndex = -1;
    next.focus();
  }, [entries.length]);

  const save: Save = async (change) => {
    try {
      await saving.mutateAsync(change);
    } catch (error) {
      refreshPermissions(error);
      throw error;
    }
  };
  const shown = (entry: TimelineEntry) =>
    entries.find(({ kind, id }) => kind === "comment" && id === entry.id)?.comment?.text ?? entry.comment?.text ?? "";
  const showMore = () => {
    focusAt.current = entries.length;
    void timeline.fetchNextPage().then(({ isError }) => {
      if (isError) focusAt.current = null;
    });
  };

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-2">
      <h2 id={headingId} className="text-lg font-semibold">
        {TIMELINE_TEXTS.title}
      </h2>
      {canWork ? (
        <CommentForm
          text=""
          label={TIMELINE_TEXTS.write}
          fieldRef={fieldRef}
          onSubmit={async (text) => {
            await save({ text });
            notify.success(TIMELINE_TEXTS.added);
          }}
          onRegisterAsNew={registerAsNew}
        >
          <SubmitButton variant="outline" pendingLabel="Enviando…" className="self-start">
            {TIMELINE_TEXTS.comment}
          </SubmitButton>
        </CommentForm>
      ) : null}
      {timeline.isPending ? (
        <div role="status" aria-busy="true" className="flex flex-col gap-3">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-20" />
          <Skeleton className="h-20" />
        </div>
      ) : (
        <ol ref={list} className="flex flex-col divide-y empty:hidden">
          {entries.map((entry) => (
            <EntryRow key={`${entry.kind}-${entry.id}`} entry={entry} onEdit={() => {
                setConflicted(false);
                setEditing(entry);
              }} />
          ))}
        </ol>
      )}
      {timeline.isError ? (
        <ErrorAlert
          message={errorMessage(timeline.error)}
          onRetry={() => (timeline.isFetchNextPageError ? showMore() : void timeline.refetch())}
        />
      ) : timeline.hasNextPage ? (
        <PendingButton
          type="button"
          variant="outline"
          pending={timeline.isFetchingNextPage}
          pendingLabel="Carregando…"
          className="self-start"
          onClick={showMore}
        >
          {TIMELINE_TEXTS.more}
        </PendingButton>
      ) : null}
      <Dialog open={editing !== null} onOpenChange={(open) => (open ? undefined : setEditing(null))}>
        <DialogContent
          className="sm:max-w-md"
          aria-describedby={undefined}
          onOpenAutoFocus={returnFocus.onOpenAutoFocus}
          onCloseAutoFocus={returnFocus.onCloseAutoFocus}
          onSubmit={(event: FormEvent) => event.stopPropagation()}
        >
          <DialogHeader>
            <DialogTitle>{TIMELINE_TEXTS.editTitle}</DialogTitle>
          </DialogHeader>
          {editing ? (
            <CommentForm
              text={editing.comment?.text ?? ""}
              label="Comentário"
              onSubmit={async (text) => {
                const seenText = conflicted ? shown(editing) : (editing.comment?.text ?? "");
                if (text !== seenText) {
                  await save({ text, correcting: { id: editing.id, seenText } }).catch((error: unknown) => {
                    if (isApiError(error) && error.code === "conflict") setConflicted(true);
                    throw error;
                  });
                }
                setEditing(null);
              }}
            >
              {conflicted ? (
                <p className="text-sm wrap-anywhere whitespace-pre-wrap text-muted-foreground">
                  {currentTextOf(shown(editing))}
                </p>
              ) : null}
              <DialogFooter>
                <Button type="button" variant="outline" onClick={() => setEditing(null)}>
                  {CANCEL_LABEL}
                </Button>
                <SubmitButton pendingLabel="Salvando…">
                  Salvar
                </SubmitButton>
              </DialogFooter>
            </CommentForm>
          ) : null}
        </DialogContent>
      </Dialog>
    </section>
  );
}
