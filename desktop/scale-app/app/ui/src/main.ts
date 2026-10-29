import "@fontsource/ibm-plex-sans/latin-400.css";
import "@fontsource/ibm-plex-sans/latin-500.css";
import "@fontsource/ibm-plex-sans/latin-600.css";
import "@fontsource/ibm-plex-mono/latin-400.css";
import "./styles.css";

import { listen } from "@tauri-apps/api/event";

import { api, type AppStatus, errorText } from "./api";
import { confirmDialog } from "./dialog";
import { clear, h } from "./dom";
import { SetupScreen } from "./setup";
import { StatusScreen } from "./status";

type Tab = "status" | "settings";

const app = document.getElementById("app")!;
let tab: Tab = "status";
let lastStatus: AppStatus | null = null;
let quitting = false;

const setup = new SetupScreen({
  onSaved(firstRun) {
    renderShell();
    if (firstRun) void show("status", true);
  },
});
const status = new StatusScreen({
  openSettings: () => void show("settings", true),
  quit: () => void askQuit(),
});

const tabStatus = h("button", { type: "button", role: "tab", id: "tab-status", "aria-controls": "main" }, "Status");
const tabSettings = h(
  "button",
  { type: "button", role: "tab", id: "tab-settings", "aria-controls": "main" },
  "Configurações",
);
const tabs = h("div", { class: "tabs", role: "tablist", "aria-label": "Telas" }, tabStatus, tabSettings);
const main = h("main", { id: "main", class: "main", role: "tabpanel" });
const title = h("h1", { class: "app-title", tabindex: "-1" }, "Balança · SCVC Sistemas");

tabStatus.addEventListener("click", () => void show("status", false));
tabSettings.addEventListener("click", () => void show("settings", false));
for (const t of [tabStatus, tabSettings]) {
  t.addEventListener("keydown", (event) => {
    if (["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) {
      event.preventDefault();
      const next = tab === "status" ? "settings" : "status";
      const target = event.key === "Home" ? "status" : event.key === "End" ? "settings" : next;
      void show(target, true);
    }
  });
}

function renderShell(): void {
  const configured = setup.configured;
  if (!configured) tab = "settings";
  clear(app, h("header", { class: "app-header" }, title, configured ? tabs : null), main);
  paint();
}

function paint(): void {
  tabStatus.setAttribute("aria-selected", String(tab === "status"));
  tabSettings.setAttribute("aria-selected", String(tab === "settings"));
  tabStatus.tabIndex = tab === "status" ? 0 : -1;
  tabSettings.tabIndex = tab === "settings" ? 0 : -1;
  main.setAttribute("aria-labelledby", tab === "status" ? "tab-status" : "tab-settings");
  clear(main, tab === "status" ? status.root : setup.root);
}

async function show(target: Tab, focusTab: boolean): Promise<void> {
  if (target === tab) return;
  if (!setup.configured && target === "status") return;
  if (tab === "settings" && setup.dirty()) {
    const discard = await setup.cancel();
    if (!discard) return;
  }
  tab = target;
  paint();
  if (focusTab) (target === "status" ? tabStatus : tabSettings).focus();
  if (target === "settings") setup.focusFirst();
}

async function refresh(): Promise<void> {
  try {
    lastStatus = await api.status();
    status.update(lastStatus);
  } catch (error) {
    status.showReadError(errorText(error));
  }
}

async function askQuit(): Promise<void> {
  if (quitting) return;
  quitting = true;
  try {
    const current = await api.status().catch(() => lastStatus);
    const go = await confirmDialog({
      title: "Sair do aplicativo?",
      text:
        current?.quit_text ??
        "Os tickets não serão enviados enquanto o aplicativo estiver fechado.",
      cancel: "Cancelar",
      confirm: "Sair",
      destructive: true,
    });
    if (go) await api.quit();
  } finally {
    quitting = false;
  }
}

document.addEventListener("keydown", (event) => {
  if (!event.ctrlKey || document.querySelector("dialog[open]")) return;
  if (event.key === "1" && setup.configured) {
    event.preventDefault();
    void show("status", true);
  } else if (event.key === "2") {
    event.preventDefault();
    void show("settings", true);
  }
});

async function start(): Promise<void> {
  await setup.load();
  tab = setup.configured ? "status" : "settings";
  renderShell();
  if (tab === "settings") setup.focusFirst();
  else title.focus();
  await refresh();
  await listen<AppStatus>("status", (event) => {
    lastStatus = event.payload;
    status.update(event.payload);
  });
  await listen("open-settings", () => void show("settings", true));
  await listen("confirm-quit", () => void askQuit());
  const pending = await api.takePending().catch(() => ({ settings: false, quit: false }));
  if (pending.settings) void show("settings", true);
  if (pending.quit) void askQuit();
}

void start();
