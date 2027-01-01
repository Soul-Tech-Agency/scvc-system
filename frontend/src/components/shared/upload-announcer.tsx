"use client";

import { useState } from "react";

import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { viewPercent, type UploadRowStatus, type UploadView } from "@/lib/upload-view";

export type AnnouncedUpload = { key: number | string; name: string; view: UploadView | null };

type Seen = { signature: string; uploads: AnnouncedUpload[]; polite: string; alert: string };

const ADDED: ReadonlySet<UploadRowStatus> = new Set<UploadRowStatus>(["preparing", "refused"]);

function signatureOf(uploads: readonly AnnouncedUpload[]): string {
  return uploads.map(({ key, view }) => `${key}:${view?.status ?? "ready"}:${view?.resumedFrom ?? ""}`).join("|");
}

function politeText(before: readonly AnnouncedUpload[], now: readonly AnnouncedUpload[]): string | null {
  const previous = new Map(before.map((upload) => [upload.key, upload.view]));
  const statusBefore = (key: AnnouncedUpload["key"]) => previous.get(key)?.status;
  const present = new Set(now.map((upload) => upload.key));
  if (before.some(({ key, view }) => view?.status === "canceling" && !present.has(key))) return UPLOAD_TEXTS.canceled;
  if (now.some(({ key, view }) => view?.status === "done" && statusBefore(key) !== "done")) {
    const done = now.filter(({ view }) => view?.status === "done").length;
    return `${UPLOAD_TEXTS.summary(done, now.length)}.`;
  }
  const resumed = now.find(
    ({ key, view }) => view !== null && view.resumedFrom !== null && (previous.get(key)?.resumedFrom ?? null) === null,
  );
  if (resumed?.view && resumed.view.resumedFrom !== null) {
    return UPLOAD_TEXTS.resumed(resumed.name, resumed.view.resumedFrom);
  }
  if (now.some(({ view }) => view?.status === "offline")) {
    return before.some(({ view }) => view?.status === "offline") ? null : UPLOAD_TEXTS.offlineShort;
  }
  const back = now.some(
    ({ key, view }) =>
      statusBefore(key) === "offline" &&
      (view?.status === "checking" || view?.status === "sending" || view?.status === "attaching"),
  );
  if (back) return UPLOAD_TEXTS.online;
  const added = now.filter(({ key, view }) => !previous.has(key) && (view === null || ADDED.has(view.status))).length;
  if (added > 0) return added === 1 ? "1 arquivo adicionado." : `${added} arquivos adicionados.`;
  const held = now.find(
    ({ key, view }) => view?.status === "waiting" && view.retryFrom !== null && !previous.get(key)?.retryFrom,
  );
  return held?.view?.message ?? null;
}

function needsAction({ view }: AnnouncedUpload): boolean {
  return view?.status === "interrupted" || view?.status === "failed" || view?.status === "refused";
}

function alertText(before: readonly AnnouncedUpload[], now: readonly AnnouncedUpload[]): string {
  const previous = new Map(before.map((upload) => [upload.key, upload.view?.status]));
  const ended = now.filter(
    (upload) =>
      needsAction(upload) && previous.has(upload.key) && previous.get(upload.key) !== upload.view?.status,
  );
  if (ended.length === 0) return "";
  const interrupted = now.filter(({ view }) => view?.status === "interrupted");
  if (interrupted.length > 1) return UPLOAD_TEXTS.manyInterruptedAlert(interrupted.length);
  const [{ name, view }] = ended;
  if (!view) return "";
  if (view.status === "interrupted") return UPLOAD_TEXTS.interruptedAlert(name, viewPercent(view));
  return view.status === "failed" ? `${UPLOAD_TEXTS.notSent} ${view.message ?? ""}`.trim() : (view.message ?? "");
}

export function UploadAnnouncer({ uploads }: { uploads: AnnouncedUpload[] }) {
  const signature = signatureOf(uploads);
  const [seen, setSeen] = useState<Seen>({ signature: "", uploads: [], polite: "", alert: "" });
  if (seen.signature !== signature) {
    setSeen({
      signature,
      uploads,
      polite: politeText(seen.uploads, uploads) ?? seen.polite,
      alert: alertText(seen.uploads, uploads) || (uploads.some(needsAction) ? seen.alert : ""),
    });
  }
  return (
    <>
      <p role="status" className="sr-only">
        {seen.polite}
      </p>
      <p role="alert" className="sr-only">
        {seen.alert}
      </p>
    </>
  );
}
