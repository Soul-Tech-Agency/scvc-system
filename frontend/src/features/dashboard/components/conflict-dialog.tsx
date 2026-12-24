"use client";

import { useRef, useState } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import {
  AlertDialog,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { isHandledByTheShell } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { CONFLICT, LAYOUT_FAILED } from "../lib/texts";

export function ConflictDialog({
  message,
  orderNotSaved = false,
  onReload,
  onClosed,
}: {
  message: string | null;
  orderNotSaved?: boolean;
  onReload: () => Promise<void>;
  onClosed: () => void;
}) {
  const reloadButton = useRef<HTMLButtonElement>(null);
  const [pending, setPending] = useState(false);
  const [lastMessage, setLastMessage] = useState(message);
  if (message !== null && message !== lastMessage) setLastMessage(message);

  const reload = async () => {
    setPending(true);
    try {
      await onReload();
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(LAYOUT_FAILED);
    } finally {
      setPending(false);
    }
  };

  return (
    <AlertDialog open={message !== null}>
      <AlertDialogContent
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          reloadButton.current?.focus();
        }}
        onEscapeKeyDown={(event) => event.preventDefault()}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          onClosed();
        }}
      >
        <AlertDialogHeader>
          <AlertDialogTitle>{CONFLICT.title}</AlertDialogTitle>
          <AlertDialogDescription>{message ?? lastMessage}</AlertDialogDescription>
          {orderNotSaved ? <p className="text-sm text-muted-foreground">{CONFLICT.orderNotSaved}</p> : null}
        </AlertDialogHeader>
        <AlertDialogFooter>
          <PendingButton
            ref={reloadButton}
            type="button"
            className="max-md:h-11"
            pending={pending}
            pendingLabel={CONFLICT.reloading}
            onClick={() => void reload()}
          >
            {CONFLICT.reload}
          </PendingButton>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
