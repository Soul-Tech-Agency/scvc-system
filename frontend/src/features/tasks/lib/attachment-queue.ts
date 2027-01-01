import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useRef, useState } from "react";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { useRefreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import {
  TIMEOUT_CODE,
  TOO_MANY_REQUESTS_CODE,
  errorMessage,
  isApiError,
  isNetworkError,
} from "@/lib/api/api-error";
import { cancelUpload, fetchLiveUploads, isUploadError } from "@/lib/api/chunked-upload";
import type { LiveUploads } from "@/lib/api/upload-paths";
import type { MediaKind } from "@/lib/media";
import { notify } from "@/lib/notify";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import {
  TOO_MANY_OPENS_WAIT_MS,
  againView,
  cancelingView,
  failedView,
  hasRoom,
  isMoving,
  isOverBudget,
  openSizes,
  plainView,
  viewOf,
  viewOfError,
  type UploadView,
} from "@/lib/upload-view";
import { useScreenAwake, useUploadComeback } from "@/lib/use-upload-session";

import { sendAttachment, type Attachment } from "../api/attachments";
import { observationKeys, tasksKeys } from "../api/keys";
import { fetchObservation, type Observation } from "../api/observations";
import { chosenMedia, reducedMedia, type ChosenMedia } from "./chosen-media";
import { filesToSend, forgetFilesToSend } from "./files-to-send";

const REFUSED_STATUSES = [403, 404, 422];
const SENT = { photo: "Foto enviada.", video: "Vídeo enviado." };
const ALREADY_THERE = { photo: "Esta foto já estava na observação.", video: "Este vídeo já estava na observação." };

function queued(media: ChosenMedia): ChosenMedia {
  return media.view.status === "refused" ? media : { ...media, view: againView(media.view) };
}

function isInProgress({ view }: ChosenMedia): boolean {
  return view.status === "preparing" || (isMoving(view) && view.status !== "waiting" && view.status !== "canceling");
}

function viewAfter(error: unknown, view: UploadView): UploadView {
  if (isApiError(error) && error.code === TOO_MANY_REQUESTS_CODE) {
    return { ...againView(view), message: UPLOAD_TEXTS.tooManyOpens, retryFrom: Date.now() + TOO_MANY_OPENS_WAIT_MS };
  }
  if (isUploadError(error)) return viewOfError(error);
  if (isNetworkError(error) || (isApiError(error) && error.code === TIMEOUT_CODE)) {
    return { ...againView(view), status: "interrupted", message: UPLOAD_TEXTS.interruptedAtStart, action: "retry" };
  }
  return isApiError(error) && REFUSED_STATUSES.includes(error.status)
    ? plainView("refused", view.sizeBytes, error.message)
    : failedView(view.sizeBytes, errorMessage(error), true);
}

export function useAttachmentQueue(observation: Observation, saved: readonly Attachment[]) {
  const queryClient = useQueryClient();
  const companyId = useActiveCompany()?.company.id;
  const refreshPermissions = useRefreshPermissionsOnForbidden();
  const [items, setItems] = useState<ChosenMedia[]>(() => filesToSend(observation.id).map(queued));
  const [live, setLive] = useState<LiveUploads | null>(null);
  const [asking, setAsking] = useState(false);
  const running = useRef<{ key: number; controller: AbortController } | null>(null);
  const tried = useRef(new Set<number>());
  const ended = useRef({ sent: [] as MediaKind[], repeated: [] as MediaKind[] });
  const known = useRef<Set<string> | null>(null);
  const detailKey = observationKeys.detail(observation.id);

  const change = (media: ChosenMedia) =>
    setItems((old) => old.map((each) => (each.key === media.key ? media : each)));
  const drop = (key: number) => setItems((old) => old.filter((each) => each.key !== key));
  const requeue = (isOne: (media: ChosenMedia) => boolean) =>
    setItems((old) => old.map((each) => (isOne(each) ? queued(each) : each)));

  const findStored = async ({ kind, file }: ChosenMedia, signal: AbortSignal): Promise<Attachment | undefined> => {
    const now = await fetchObservation(observation.id, signal);
    queryClient.setQueryData(detailKey, now);
    return now.attachments.find(
      (each) => !known.current?.has(each.id) && each.kind === kind && each.size_bytes === file.size,
    );
  };

  const finish = (key: number, attachment: Attachment) => {
    ended.current[known.current?.has(attachment.id) ? "repeated" : "sent"].push(attachment.kind);
    known.current?.add(attachment.id);
    queryClient.setQueryData<Observation>(detailKey, (old) =>
      old && !old.attachments.some(({ id }) => id === attachment.id)
        ? { ...old, attachments: [...old.attachments, attachment] }
        : old,
    );
    drop(key);
    void queryClient.invalidateQueries({ queryKey: tasksKeys.all });
  };

  const send = async (item: ChosenMedia) => {
    if (running.current?.key === item.key) return;
    const controller = new AbortController();
    const { signal } = controller;
    running.current = { key: item.key, controller };
    known.current ??= new Set(observation.attachments.map(({ id }) => id));
    let media = item;
    const show = (view: UploadView) => {
      media = { ...media, view };
      change(media);
    };
    try {
      show({ ...againView(item.view), status: item.reduced ? "checking" : "preparing" });
      if (!item.reduced) media = await reducedMedia(item, signal);
      if (signal.aborted) return;
      if (!media.reduced) {
        change(media);
        return;
      }
      const stored = tried.current.has(item.key) ? await findStored(media, signal) : undefined;
      const attachment =
        stored ??
        (await sendAttachment(observation.id, media.file, {
          companyId,
          signal,
          onUpload: (snapshot) => {
            if (snapshot.status === "attaching") tried.current.add(item.key);
            show({ ...viewOf(snapshot), uploadId: snapshot.uploadId ?? media.view.uploadId });
          },
        }));
      if (!signal.aborted) finish(item.key, attachment);
    } catch (error) {
      if (signal.aborted) return;
      const isUnsure = media.view.status === "attaching";
      const stored = isUnsure ? await findStored(media, signal).catch(() => undefined) : undefined;
      if (signal.aborted) return;
      if (stored) {
        finish(item.key, stored);
        return;
      }
      refreshPermissions(error);
      const view = viewAfter(error, media.view);
      const { uploadId } = media.view;
      const isRefused = view.status === "refused";
      if (isRefused && uploadId) await cancelUpload(uploadId, companyId);
      if (signal.aborted) return;
      show({ ...view, uploadId: isRefused ? null : uploadId });
      if (isOverBudget(view)) void fetchLiveUploads(companyId).then(setLive, () => setLive(null));
    } finally {
      if (running.current?.controller === controller) running.current = null;
    }
  };

  const canStart = ({ key, view }: ChosenMedia) =>
    view.status === "waiting" && hasRoom(openSizes(items, key), view.sizeBytes);
  const isCanceling = items.some(({ view }) => view.status === "canceling");
  const next = isCanceling ? undefined : (items.find(({ view }) => view.retryFrom !== null) ?? items.find(canStart));
  const current = items.find(isInProgress) ?? next;
  const currentKey = current?.key;
  const startsAt = current?.view.retryFrom ?? 0;
  const sendCurrent = useEffectEvent(() => {
    if (current) void send(current);
  });
  useEffect(() => {
    if (currentKey === undefined) return;
    const timer = window.setTimeout(() => sendCurrent(), Math.max(0, startsAt - Date.now()));
    return () => window.clearTimeout(timer);
  }, [currentKey, startsAt]);

  const isIdle = currentKey === undefined && !isCanceling;
  useEffect(() => {
    if (!isIdle) return;
    const { sent, repeated } = ended.current;
    ended.current = { sent: [], repeated: [] };
    if (sent.length > 0) notify.success(sent.length === 1 ? SENT[sent[0]] : `${sent.length} arquivos enviados.`);
    if (repeated.length > 1) notify.info(`${repeated.length} arquivos já estavam na observação.`);
    else if (repeated.length === 1) notify.info(ALREADY_THERE[repeated[0]]);
  }, [isIdle]);

  useEffect(() => forgetFilesToSend(observation.id), [observation.id]);
  useScreenAwake(items.some((item) => isInProgress(item) || item.view.retryFrom !== null));
  useUploadComeback(
    items.some(({ view }) => view.status === "interrupted"),
    () => requeue(({ view }) => view.status === "interrupted"),
    asking,
  );

  return {
    items: items.map((item) =>
      item.view.status !== "waiting" || item.view.message || canStart(item)
        ? item
        : { ...item, view: { ...item.view, message: UPLOAD_TEXTS.waitingForRoom } },
    ),
    unfinished: items.filter(({ view }) => view.status !== "refused" && view.status !== "canceling"),
    live,
    onAsking: setAsking,
    add: (files: File[]) => {
      const added = chosenMedia(files, items, saved).map(queued);
      setItems((old) => [...old, ...added]);
    },
    retry: (key: number) => requeue((each) => each.key === key),
    remove: async (key: number) => {
      const item = items.find((each) => each.key === key);
      if (running.current?.key === key) running.current.controller.abort();
      if (item?.view.uploadId) {
        change({ ...item, view: cancelingView(item.view) });
        await cancelUpload(item.view.uploadId, companyId);
      }
      drop(key);
      if (tried.current.has(key)) void queryClient.invalidateQueries({ queryKey: detailKey });
    },
    cancelStopped: async (ids: readonly string[]) => {
      for (const id of ids) await cancelUpload(id, companyId);
      setLive(null);
      requeue(({ view }) => isOverBudget(view));
    },
    clear: () => {
      running.current?.controller.abort();
      setItems([]);
    },
  };
}
