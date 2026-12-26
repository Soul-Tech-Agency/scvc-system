"use client";

import { useEffect } from "react";

import { watchBrowserBack } from "@/lib/browser-back";

const OPEN_DIALOG = ["dialog", "alertdialog"].map((role) => `[role="${role}"][data-state="open"]`).join();

function closeDialogInstead(event: NavigateEvent) {
  if (!document.querySelector(OPEN_DIALOG)) return;
  event.preventDefault();
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
}

export function BackClosesDialog() {
  useEffect(() => watchBrowserBack(closeDialogInstead, true), []);

  return null;
}
