"use client";

import { useQueryStates } from "nuqs";
import { useEffect } from "react";

import { watchAddress } from "@/lib/address-settled";

const NO_KEYS = {};

export function AddressWatcher() {
  const [, change] = useQueryStates(NO_KEYS);

  useEffect(() => watchAddress(() => change({})), [change]);

  return null;
}
