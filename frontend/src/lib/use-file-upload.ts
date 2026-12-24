import { useCallback, useEffect, useRef, useState } from "react";

import { useCompanyWhileOpen } from "@/lib/active-company";
import { cancelUpload, isUploadError, type UploadSnapshot } from "@/lib/api/chunked-upload";
import type { UploadPurpose } from "@/lib/api/upload-paths";
import { isReleased } from "@/lib/api/upload-release";
import { againView, cancelingView, isMoving, plainView, viewOf, viewOfError, type UploadView } from "@/lib/upload-view";

import { useScreenAwake } from "./use-upload-session";

export type FileUpload = {
  staged: boolean;
  companyId: string | undefined;
  view: UploadView | null;
  moving: boolean;
  start: (sizeBytes: number) => AbortController;
  onUpload: (snapshot: UploadSnapshot) => void;
  stopped: (error: unknown) => boolean;
  cancel: () => Promise<void>;
  reset: () => void;
};

export function useFileUpload(purpose: UploadPurpose, startedIn?: string): FileUpload {
  const staged = isReleased(purpose);
  const pinned = useCompanyWhileOpen(true);
  const companyId = staged ? (startedIn ?? pinned ?? undefined) : undefined;
  const [view, setView] = useState<UploadView | null>(null);
  const controller = useRef<AbortController | null>(null);
  const moving = view !== null && isMoving(view);

  const start = useCallback(
    (sizeBytes: number) => {
      const next = new AbortController();
      controller.current = next;
      if (staged) setView((old) => ({ ...(old ? againView(old) : plainView("checking", sizeBytes)), status: "checking" }));
      return next;
    },
    [staged],
  );

  const onUpload = useCallback((snapshot: UploadSnapshot) => {
    if (!controller.current?.signal.aborted) setView(viewOf(snapshot));
  }, []);

  const reset = useCallback(() => setView(null), []);

  const stopped = useCallback((error: unknown) => {
    if (controller.current?.signal.aborted) return true;
    if (!isUploadError(error)) {
      setView(null);
      return false;
    }
    setView(viewOfError(error));
    return true;
  }, []);

  const cancel = async () => {
    controller.current?.abort();
    if (view?.uploadId) {
      setView(cancelingView(view));
      await cancelUpload(view.uploadId, companyId);
    }
    setView(null);
  };

  useEffect(() => () => controller.current?.abort(), []);
  useEffect(() => {
    if (!moving) return;
    const warn = (event: BeforeUnloadEvent) => event.preventDefault();
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [moving]);
  useScreenAwake(moving);

  return { staged, companyId, view, moving, start, onUpload, stopped, cancel, reset };
}
