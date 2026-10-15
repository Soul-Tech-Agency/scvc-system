"use client";

import { useEffect } from "react";

import { APP_NAME } from "@/lib/brand";

export function DocumentTitle({ title }: { title: string }) {
  useEffect(() => {
    const element = document.createElement("title");
    element.textContent = `${title} · ${APP_NAME}`;
    const keepFirst = () => {
      const first = document.head.querySelector(":scope > title");
      if (first !== element) document.head.insertBefore(element, first);
    };
    keepFirst();
    const observer = new MutationObserver(keepFirst);
    observer.observe(document.head, { childList: true });
    return () => {
      observer.disconnect();
      element.remove();
    };
  }, [title]);

  return null;
}
