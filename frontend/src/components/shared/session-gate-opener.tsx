"use client";

import { useEffect } from "react";

import { openSessionGate } from "@/lib/session-gate";

export function SessionGateOpener() {
  useEffect(() => {
    openSessionGate();
  }, []);

  return null;
}
