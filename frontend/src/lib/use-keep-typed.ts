import { useEffect, useLayoutEffect, useRef, type RefObject } from "react";

type TextControl = HTMLInputElement | HTMLTextAreaElement;

const TEXT_CONTROLS =
  'input:not([type="hidden"]):not([type="file"]):not([type="radio"]):not([type="checkbox"]), textarea';

function typeAgain(control: TextControl, text: string): void {
  const prototype = control instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  control.value = "";
  Object.getOwnPropertyDescriptor(prototype, "value")?.set?.call(control, text);
  control.dispatchEvent(new Event("input", { bubbles: true }));
}

export function useKeepTyped(form: RefObject<HTMLFormElement | null>): void {
  const typed = useRef<(readonly [TextControl, string])[]>([]);

  useLayoutEffect(() => {
    typed.current = [...(form.current?.querySelectorAll<TextControl>(TEXT_CONTROLS) ?? [])]
      .filter((control) => control.value !== control.defaultValue)
      .map((control) => [control, control.value]);
  }, [form]);

  useEffect(() => {
    for (const [control, text] of typed.current.splice(0)) typeAgain(control, control.value || text);
  }, [form]);
}
