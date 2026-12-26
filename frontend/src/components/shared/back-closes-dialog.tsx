"use client";

import { useEffect } from "react";

import { watchBrowserBack } from "@/lib/browser-back";

const OPEN_DIALOG = ["dialog", "alertdialog"].map((role) => `[role="${role}"][data-state="open"]`).join();

function closeDialogInstead(event: NavigateEvent) {
  if (!document.querySelector(OPEN_DIALOG)) return;
  const escape = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
  document.dispatchEvent(escape);
  if (escape.defaultPrevented) event.preventDefault();
}

export function BackClosesDialog() {
  useEffect(() => watchBrowserBack(closeDialogInstead, true), []);

  return null;
}
