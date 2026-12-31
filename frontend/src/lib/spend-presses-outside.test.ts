import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { spendPressesOutside } from "./spend-presses-outside";

const closed = vi.fn();
const pressed = vi.fn();
let release: () => void;

const byId = (id: string) => document.getElementById(id) as HTMLElement;
const send = (target: Element, type: string, detail = 0) =>
  target.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, detail }));
const press = (target: Element) => {
  send(target, "pointerdown");
  const focuses = send(target, "mousedown", 1);
  send(target, "click", 1);
  return { focuses };
};

beforeEach(() => {
  document.body.innerHTML = `
    <div id="list"><button id="inside">Limpar</button></div>
    <button id="save"><span id="icon">Salvar</span></button>
    <a id="link" href="#x">Título</a>
    <label for="box" id="box-label">Repassar</label><input id="box" type="checkbox" />
    <label for="amount" id="amount-label">Valor</label><input id="amount" />
    <button id="off" disabled>Enviar</button>
    <div id="backdrop" data-slot="dialog-overlay"></div>
    <p id="text">Texto</p>`;
  document.body.addEventListener("click", pressed);
  release = spendPressesOutside(document, (target) => byId("list").contains(target), closed);
});

afterEach(() => {
  release();
  document.body.removeEventListener("click", pressed);
  vi.clearAllMocks();
});

describe("spendPressesOutside", () => {
  it.each(["save", "icon", "link", "box", "box-label", "backdrop"])("spends the press on %s and closes the list", (id) => {
    expect(press(byId(id)).focuses).toBe(false);

    expect(closed).toHaveBeenCalledTimes(1);
    expect(pressed).not.toHaveBeenCalled();
  });

  it.each(["inside", "amount", "amount-label", "off", "text"])("leaves the press on %s alone", (id) => {
    expect(press(byId(id)).focuses).toBe(true);

    expect(closed).not.toHaveBeenCalled();
  });

  it("answers the very next press", () => {
    press(byId("save"));
    release();
    press(byId("save"));

    expect(pressed).toHaveBeenCalledTimes(1);
  });

  it("spends nothing after a press that became a scroll", () => {
    send(byId("save"), "pointerdown");
    send(byId("save"), "pointercancel");
    send(byId("save"), "click", 1);

    expect(closed).not.toHaveBeenCalled();
    expect(pressed).toHaveBeenCalledTimes(1);
  });

  it("lets the keyboard press a button", () => {
    send(byId("save"), "pointerdown");
    send(byId("save"), "click", 0);

    expect(pressed).toHaveBeenCalledTimes(1);
  });
});
