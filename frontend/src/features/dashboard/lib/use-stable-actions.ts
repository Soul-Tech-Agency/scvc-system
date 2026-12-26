import { useCallback, useLayoutEffect, useRef } from "react";

type Actions = Record<string, (...args: never[]) => void>;
export type Run<T extends Actions> = <Name extends keyof T>(name: Name, ...args: Parameters<T[Name]>) => void;

export function useStableActions<T extends Actions>(actions: T): Run<T> {
  const latest = useRef(actions);
  useLayoutEffect(() => {
    latest.current = actions;
  });
  return useCallback((name, ...args) => latest.current[name](...args), []);
}
