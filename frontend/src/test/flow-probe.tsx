import { usePublicFlow } from "@/lib/public-flow";

export function FlowProbe() {
  const { flow } = usePublicFlow();
  return <div hidden data-testid="flow">{flow ? JSON.stringify({ ...flow, codeRequestedAt: 0 }) : ""}</div>;
}

export function flowOf(element: HTMLElement): unknown {
  const text = element.textContent ?? "";
  return text ? JSON.parse(text) : null;
}
