"use client";

import { createContext, useContext, useMemo, useState, type ReactNode } from "react";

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
};

const PublicFlowContext = createContext<PublicFlowState | null>(null);

export function PublicFlowProvider({
  initialFlow = null,
  children,
}: {
  initialFlow?: PublicFlow | null;
  children: ReactNode;
}) {
  const [flow, setFlow] = useState<PublicFlow | null>(initialFlow);
  const value = useMemo(() => ({ flow, setFlow }), [flow]);
  return <PublicFlowContext.Provider value={value}>{children}</PublicFlowContext.Provider>;
}

export function usePublicFlow(): PublicFlowState {
  const state = useContext(PublicFlowContext);
  if (!state) throw new Error("usePublicFlow needs a PublicFlowProvider");
  return state;
}
