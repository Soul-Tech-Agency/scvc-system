"use client";

import { useCallback, useState } from "react";

export function usePolite() {
  const [message, setMessage] = useState("");
  const announce = useCallback((text: string) => {
    setMessage("");
    queueMicrotask(() => setMessage(text));
  }, []);
  const region = (
    <div role="status" aria-live="polite" className="sr-only">
      {message}
    </div>
  );
  return { announce, region };
}
