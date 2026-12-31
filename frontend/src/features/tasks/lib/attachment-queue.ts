import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useRef, useState } from "react";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { useRefreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { BUSY_CODE, TIMEOUT_CODE, errorMessage, isApiError, isNetworkError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { failedView, isMoving, plainView, type UploadView } from "@/lib/upload-view";
import { useScreenAwake, useUploadComeback } from "@/lib/use-upload-session";

import { sendAttachment, type Attachment } from "../api/attachments";
import { observationKeys, tasksKeys } from "../api/keys";
import { fetchObservation, type Observation } from "../api/observations";
import { chosenMedia, reducedMedia, type ChosenMedia } from "./chosen-media";
import { filesToSend, forgetFilesToSend } from "./files-to-send";

export const BUSY_WAITS_MS: readonly number[] = [5_000, 5_000, 5_000];
const REFUSED_STATUSES = [403, 404, 422];
const SENT = { photo: "Foto enviada.", video: "Vídeo enviado." };

function queued(media: ChosenMedia): ChosenMedia {
  return media.view.status === "refused" ? media : { ...media, view: plainView("waiting", media.file.size) };
}

function isInProgress({ view }: ChosenMedia): boolean {
  return view.status === "preparing" || (view.status !== "waiting" && isMoving(view));
}

function sendingView(size: number, sent = 0): UploadView {
  const status = sent < 1 ? "sending" : "attaching";
  return { ...plainView(status, size), receivedBytes: Math.round(size * sent), partsReceived: 1, partsTotal: 1 };
}

function viewAfter(error: unknown, size: number): UploadView {
  if (isNetworkError(error) || (isApiError(error) && error.code === TIMEOUT_CODE)) {
    return { ...plainView("interrupted", size, UPLOAD_TEXTS.interruptedAtStart), action: "retry" };
  }
  return isApiError(error) && REFUSED_STATUSES.includes(error.status)
    ? plainView("refused", size, error.message)
    : failedView(size, errorMessage(error), true);
}

export function useAttachmentQueue(observation: Observation, saved: readonly Attachment[]) {
  const queryClient = useQueryClient();
  const companyId = useActiveCompany()?.company.id;
  const refreshPermissions = useRefreshPermissionsOnForbidden();
  const [items, setItems] = useState<ChosenMedia[]>(() => filesToSend(observation.id).map(queued));
  const running = useRef<{ key: number; controller: AbortController } | null>(null);
  const tried = useRef(new Set<number>());
  const known = useRef<Set<string> | null>(null);
  const detailKey = observationKeys.detail(observation.id);

  const change = (media: ChosenMedia) =>
    setItems((old) => old.map((each) => (each.key === media.key ? media : each)));
  const drop = (key: number) => setItems((old) => old.filter((each) => each.key !== key));

  const findStored = async ({ kind, file }: ChosenMedia, signal: AbortSignal): Promise<Attachment | undefined> => {
    const now = await fetchObservation(observation.id, signal);
    queryClient.setQueryData(detailKey, now);
    return now.attachments.find(
      (each) => !known.current?.has(each.id) && each.kind === kind && each.size_bytes === file.size,
    );
  };

  const post = async (media: ChosenMedia, signal: AbortSignal): Promise<Attachment> => {
    const { size } = media.file;
    for (let busy = 0; ; busy += 1) {
      change({ ...media, view: sendingView(size) });
      tried.current.add(media.key);
      try {
        return await sendAttachment(observation.id, media.file, {
          companyId,
          signal,
          onProgress: ({ loaded, total }) => change({ ...media, view: sendingView(size, loaded / total) }),
        });
      } catch (error) {
        const isBusy = isApiError(error) && error.code === BUSY_CODE;
        if (signal.aborted || !isBusy || busy === BUSY_WAITS_MS.length) throw error;
        const retry = { attempt: busy + 1, of: BUSY_WAITS_MS.length };
        change({ ...media, view: { ...plainView("retrying", size), retry } });
        await new Promise((resolve) => window.setTimeout(resolve, BUSY_WAITS_MS[busy]));
      }
    }
  };

  const send = async (item: ChosenMedia) => {
    if (running.current?.key === item.key) return;
    const controller = new AbortController();
    const { signal } = controller;
    running.current = { key: item.key, controller };
    known.current ??= new Set(observation.attachments.map(({ id }) => id));
    let media = item;
    try {
      change({ ...item, view: plainView(item.reduced ? "checking" : "preparing", item.file.size) });
      if (!item.reduced) media = await reducedMedia(item, signal);
      if (signal.aborted) return;
      if (!media.reduced) {
        change(media);
        return;
      }
      const stored = tried.current.has(item.key) ? await findStored(media, signal) : undefined;
      const attachment = stored ?? (await post(media, signal));
      if (signal.aborted) return;
      known.current.add(attachment.id);
      queryClient.setQueryData<Observation>(detailKey, (old) =>
        old && !old.attachments.some(({ id }) => id === attachment.id)
          ? { ...old, attachments: [...old.attachments, attachment] }
          : old,
      );
      drop(item.key);
      notify.success(SENT[attachment.kind]);
      void queryClient.invalidateQueries({ queryKey: tasksKeys.all });
    } catch (error) {
      if (signal.aborted) return;
      refreshPermissions(error);
      change({ ...media, view: viewAfter(error, media.file.size) });
    } finally {
      if (running.current?.controller === controller) running.current = null;
    }
  };

  const current = items.find(isInProgress) ?? items.find(({ view }) => view.status === "waiting");
  const currentKey = current?.key;
  const sendCurrent = useEffectEvent(() => {
    if (current) void send(current);
  });
  useEffect(() => {
    if (currentKey === undefined) return;
    const timer = window.setTimeout(() => sendCurrent(), 0);
    return () => window.clearTimeout(timer);
  }, [currentKey]);

  useEffect(() => forgetFilesToSend(observation.id), [observation.id]);
  useScreenAwake(items.some(isInProgress));
  useUploadComeback(
    items.some(({ view }) => view.status === "interrupted"),
    () => setItems((old) => old.map((each) => (each.view.status === "interrupted" ? queued(each) : each))),
  );

  return {
    items,
    isUnfinished: items.some(({ view }) => view.status !== "refused"),
    add: (files: File[]) => {
      const added = chosenMedia(files, items, saved).map(queued);
      setItems((old) => [...old, ...added]);
    },
    retry: (key: number) => setItems((old) => old.map((each) => (each.key === key ? queued(each) : each))),
    remove: (key: number) => {
      if (running.current?.key === key) running.current.controller.abort();
      drop(key);
      if (tried.current.has(key)) void queryClient.invalidateQueries({ queryKey: detailKey });
    },
    clear: () => {
      running.current?.controller.abort();
      setItems([]);
    },
  };
}
