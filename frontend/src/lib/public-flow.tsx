"use client";

import { createContext, useCallback, useContext, useMemo, useState, type ReactNode } from "react";

export type FlowPurpose = "sign_up" | "login";

export type SignUpData = {
  name: string;
  document: string;
  email: string;
  phone: string;
  confirmation_channel: "whatsapp" | "email";
};

export type PublicFlow = {
  contact: string;
  purpose: FlowPurpose;
  codeRequestedAt: number;
  typed?: SignUpData;
};

type PublicFlowState = {
  flow: PublicFlow | null;
  setFlow: (flow: PublicFlow | null) => void;
  typedKey: number;
};

const PublicFlowContext = createContext<PublicFlowState | null>(null);

export function PublicFlowProvider({
  initialFlow = null,
  children,
}: {
  initialFlow?: PublicFlow | null;
  children: ReactNode;
}) {
  const [{ flow, typedKey }, setState] = useState({ flow: initialFlow, typedKey: 0 });
  const setFlow = useCallback(
    (next: PublicFlow | null) =>
      setState((before) => ({
        flow: next,
        typedKey: before.flow?.typed && !next?.typed ? before.typedKey + 1 : before.typedKey,
      })),
    [],
  );
  const value = useMemo(() => ({ flow, setFlow, typedKey }), [flow, setFlow, typedKey]);
  return <PublicFlowContext.Provider value={value}>{children}</PublicFlowContext.Provider>;
}

export function usePublicFlow(): PublicFlowState {
  const state = useContext(PublicFlowContext);
  if (!state) throw new Error("usePublicFlow needs a PublicFlowProvider");
  return state;
}
