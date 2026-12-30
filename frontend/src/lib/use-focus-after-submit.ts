import { useCallback, useEffect, useRef } from "react";
import { useFormState, type Control, type FieldValues } from "react-hook-form";

export function useFocusAfterSubmit<TFieldValues extends FieldValues, TTransformed>(
  control: Control<TFieldValues, unknown, TTransformed>,
): (focus: () => void) => void {
  const { isSubmitting } = useFormState({ control });
  const pending = useRef<(() => void) | null>(null);

  useEffect(() => {
    if (isSubmitting || !pending.current) return;
    const focus = pending.current;
    pending.current = null;
    focus();
  });

  return useCallback((focus: () => void) => {
    pending.current = focus;
  }, []);
}
