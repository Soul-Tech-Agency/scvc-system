import { h } from "./dom";

export interface ConfirmOptions {
  title: string;
  text?: string;
  cancel: string;
  confirm: string;
  destructive?: boolean;
  dismissable?: boolean;
}

export function confirmDialog(options: ConfirmOptions): Promise<boolean> {
  const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const titleId = `dialog-title-${Date.now()}`;
  const textId = `${titleId}-text`;
  const cancel = h("button", { type: "button", class: "btn btn-outline" }, options.cancel);
  const confirm = h(
    "button",
    { type: "button", class: options.destructive ? "btn btn-destructive" : "btn btn-default" },
    options.confirm,
  );
  const dialog = h(
    "dialog",
    {
      class: "dialog",
      role: "alertdialog",
      "aria-labelledby": titleId,
      "aria-describedby": options.text ? textId : null,
    },
    h("h2", { id: titleId, class: "dialog-title" }, options.title),
    options.text ? h("p", { id: textId, class: "dialog-text" }, options.text) : null,
    h("div", { class: "dialog-actions" }, cancel, confirm),
  );
  document.body.append(dialog);
  return new Promise((resolve) => {
    const close = (result: boolean) => {
      dialog.close();
      dialog.remove();
      opener?.focus();
      resolve(result);
    };
    cancel.addEventListener("click", () => close(false));
    confirm.addEventListener("click", () => close(true));
    dialog.addEventListener("cancel", (event) => {
      event.preventDefault();
      if (options.dismissable !== false) close(false);
    });
    dialog.showModal();
    cancel.focus();
  });
}

let toastRegion: HTMLElement | null = null;

export function toast(text: string): void {
  if (!toastRegion) {
    toastRegion = h("div", { class: "toast-region", role: "status", "aria-live": "polite" });
    document.body.append(toastRegion);
  }
  const item = h("div", { class: "toast" }, text);
  toastRegion.append(item);
  window.setTimeout(() => item.remove(), 4000);
}
