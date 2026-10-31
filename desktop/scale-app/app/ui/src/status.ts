import { api, type AppStatus, type CardAction, errorText, type ListName, type RowView } from "./api";
import { confirmDialog, toast } from "./dialog";
import { busy, clear, copyText, h, icon } from "./dom";
import { count } from "./format";

export interface StatusHooks {
  openSettings(): void;
  quit(): void;
}

const ACTION_LABEL: Record<CardAction, string> = {
  pause: "Pausar envio",
  resume: "Retomar envio",
  try_now: "Tentar agora",
  open_settings: "Abrir configurações",
};

const VARIANT_ICON = {
  success: "check",
  info: "info",
  warning: "alert",
  destructive: "x",
  neutral: "pause",
} as const;

const LISTS: { name: ListName; label: string; short?: string; empty: string }[] = [
  { name: "errors", label: "Com erro", empty: "Nenhum ticket com erro." },
  {
    name: "held",
    label: "Retidos (peso final)",
    short: "Retidos",
    empty: "Nenhum ticket retido.",
  },
  { name: "sent", label: "Enviados", empty: "Nenhum ticket enviado ainda." },
  {
    name: "ignored",
    label: "Ignorados e excluídos",
    short: "Ignorados",
    empty: "Nenhum ticket ignorado ou excluído.",
  },
];

async function copyDiagnostics(): Promise<void> {
  try {
    if (await copyText(await api.diagnostics())) toast("Diagnóstico copiado.");
    else toast("Não foi possível copiar.");
  } catch (error) {
    toast(errorText(error));
  }
}

export class StatusScreen {
  readonly root = h("section", { class: "status", "aria-label": "Status" });
  private status: AppStatus | null = null;
  private cardKey = "";
  private countersKey = "";
  private listKey = "";
  private listLoading = false;
  private checkingUpdate = false;
  private card = h("div", { class: "card-slot" });
  private cardLive = h("div", { class: "visually-hidden", role: "status", "aria-live": "polite" });
  private cardAlert = h("div", { class: "visually-hidden", role: "alert" });
  private updateSlot = h("div");
  private readError = h("div", { hidden: true });
  private counters = h("dl", { class: "counters" });
  private lines = h("div", { class: "status-lines" });
  private listTabs = h("div", { class: "segmented", role: "tablist", "aria-label": "Listas" });
  private listPanel = h("div", { class: "list-panel", role: "tabpanel", tabindex: "0" });
  private current: ListName = "errors";
  private loaded = 0;
  private resending = new Set<string>();
  private rowResults = new Map<string, { ok: boolean; text: string }>();
  private versionText = h("span");
  private updateResult = h("span", { class: "update-result", role: "status" });
  private actionRunning = false;

  constructor(private hooks: StatusHooks) {
    this.buildTabs();
    const updateButton = h("button", { type: "button", class: "link" }, "Verificar atualização");
    updateButton.addEventListener("click", async () => {
      if (this.checkingUpdate) return;
      this.checkingUpdate = true;
      const done = busy(updateButton, "Verificando…");
      try {
        this.updateResult.textContent = await api.checkUpdate();
      } catch (error) {
        this.updateResult.textContent = errorText(error);
      } finally {
        this.checkingUpdate = false;
        done();
      }
    });
    const copy = h("button", { type: "button", class: "btn btn-outline" }, "Copiar diagnóstico");
    copy.addEventListener("click", () => void copyDiagnostics());
    const quit = h("button", { type: "button", class: "link" }, "Sair do aplicativo");
    quit.addEventListener("click", () => this.hooks.quit());

    clear(
      this.root,
      h(
        "div",
        { class: "scroll" },
        h(
          "div",
          { class: "column" },
          this.readError,
          this.card,
          this.cardLive,
          this.cardAlert,
          this.updateSlot,
          this.lines,
          this.counters,
          this.listTabs,
          this.listPanel,
          this.resendForm(),
        ),
      ),
      h(
        "footer",
        { class: "footer" },
        h("p", { class: "footer-line" }, this.versionText, " · ", updateButton, " ", this.updateResult),
        h("div", { class: "footer-actions" }, copy, quit),
      ),
    );
    this.renderSkeleton();
  }

  private renderSkeleton(): void {
    clear(this.card, h("div", { class: "skeleton skeleton-card" }));
    clear(this.counters, h("div", { class: "skeleton skeleton-lines" }));
  }

  showReadError(message?: string): void {
    const copy = h("button", { type: "button", class: "btn btn-outline btn-sm" }, "Copiar diagnóstico");
    copy.addEventListener("click", () => void copyDiagnostics());
    clear(
      this.readError,
      h(
        "div",
        { class: "alert alert-destructive", role: "alert" },
        icon("x"),
        h(
          "div",
          {},
          h("p", {}, "Não foi possível ler o estado do aplicativo."),
          message ? h("p", {}, message) : null,
          copy,
        ),
      ),
    );
    this.readError.hidden = false;
  }

  update(status: AppStatus): void {
    this.readError.hidden = true;
    const first = this.status === null;
    this.status = status;
    this.versionText.textContent = `v${status.version}`;
    this.renderCard(status);
    this.renderUpdate(status);
    this.renderLines(status);
    const countersKey = JSON.stringify(status.counters);
    if (countersKey !== this.countersKey) {
      this.countersKey = countersKey;
      this.renderCounters(status);
      this.renderTabLabels();
    }
    if (first || (document.visibilityState === "visible" && this.root.isConnected)) {
      void this.loadList(this.current, Math.max(this.loaded, 20), first);
    }
  }

  private renderCard(status: AppStatus): void {
    const key = JSON.stringify(status.card);
    if (key === this.cardKey) return;
    this.cardKey = key;
    const card = status.card;
    const action = card.action;
    let button: HTMLButtonElement | null = null;
    if (action) {
      button = h(
        "button",
        { type: "button", class: action === "open_settings" ? "btn btn-default" : "btn btn-outline" },
        ACTION_LABEL[action],
      );
      button.addEventListener("click", () => void this.cardAction(action, button!));
    }
    clear(
      this.card,
      h(
        "div",
        { class: `alert state-card alert-${card.variant}` },
        icon(VARIANT_ICON[card.variant]),
        h(
          "div",
          { class: "state-body" },
          h("p", { class: "state-title" }, card.title),
          h("p", {}, card.sentence),
          button ? h("div", { class: "state-action" }, button) : null,
        ),
      ),
    );
    const text = `${card.title}. ${card.sentence}`;
    if (card.alert) this.cardAlert.textContent = text;
    else this.cardLive.textContent = text;
  }

  private async cardAction(action: CardAction, button: HTMLButtonElement): Promise<void> {
    if (action === "open_settings") {
      this.hooks.openSettings();
      return;
    }
    if (this.actionRunning) return;
    this.actionRunning = true;
    const done = busy(button, action === "try_now" ? "Tentando…" : ACTION_LABEL[action]);
    try {
      if (action === "try_now") await api.tryNow();
      else toast(await api.setPaused(action === "pause"));
      this.update(await api.status());
    } catch (error) {
      toast(errorText(error));
    } finally {
      this.actionRunning = false;
      if (button.isConnected) done();
    }
  }

  private renderUpdate(status: AppStatus): void {
    const parts: HTMLElement[] = [];
    if (status.update_ready) {
      const restart = h("button", { type: "button", class: "btn btn-outline btn-sm" }, "Reiniciar agora");
      restart.addEventListener("click", async () => {
        const go = await confirmDialog({
          title: "Reiniciar agora?",
          text: "Os tickets que estão na fila continuam guardados.",
          cancel: "Cancelar",
          confirm: "Reiniciar",
        });
        if (go) await api.restartNow();
      });
      parts.push(
        h(
          "div",
          { class: "alert alert-info" },
          icon("info"),
          h(
            "div",
            {},
            h(
              "p",
              {},
              `A versão ${status.update_ready} está pronta. O aplicativo reinicia sozinho quando não houver tickets na fila.`,
            ),
            restart,
          ),
        ),
      );
    }
    if (status.update_error) {
      parts.push(h("div", { class: "alert alert-warning" }, icon("alert"), h("p", {}, status.update_error)));
    }
    if (status.clock_wrong) {
      parts.push(h("div", { class: "alert alert-warning" }, icon("alert"), h("p", {}, status.clock_wrong)));
    }
    for (const notice of status.removal_notices) {
      parts.push(h("div", { class: "alert alert-warning" }, icon("alert"), h("p", {}, notice)));
    }
    const key = JSON.stringify([
      status.update_ready,
      status.update_error,
      status.clock_wrong,
      status.removal_notices,
    ]);
    if (this.updateSlot.dataset.key !== key) {
      this.updateSlot.dataset.key = key;
      clear(this.updateSlot, ...parts);
    }
  }

  private renderLines(status: AppStatus): void {
    clear(
      this.lines,
      h("p", {}, status.last_sent),
      h("p", { class: "muted" }, status.last_read),
      status.backlog ? h("p", { class: "backlog" }, status.backlog) : null,
      status.recreated ? h("p", { class: "muted" }, status.recreated) : null,
      status.expiring ? h("p", { class: "expiring" }, icon("alert"), status.expiring) : null,
      status.closing_overdue
        ? h("p", { class: "expiring" }, icon("alert"), status.closing_overdue)
        : null,
    );
  }

  private renderCounters(status: AppStatus): void {
    const c = status.counters;
    const item = (label: string, value: number, list?: ListName, sub?: string) => {
      const number = h("span", { class: "num" }, value.toLocaleString("pt-BR"));
      const term = h("dt", {}, label, sub ? h("span", { class: "sub" }, ` ${sub}`) : null);
      const def =
        list && value > 0
          ? h(
              "dd",
              {},
              h(
                "button",
                {
                  type: "button",
                  class: "link num",
                  "aria-label": `${label}: ${value}. Abrir a lista`,
                  onclick: () => this.selectList(list, true),
                },
                value.toLocaleString("pt-BR"),
              ),
            )
          : h("dd", {}, number);
      return h("div", { class: "counter" }, term, def);
    };
    clear(
      this.counters,
      item("Aguardando envio", c.waiting),
      item("Com erro", c.with_error, "errors"),
      item("Retidos", c.held, "held", "(peso final)"),
      item("Aguardando a balança", c.incomplete, undefined, "(incompletos)"),
      item("Ignorados", c.ignored, "ignored", "(produto 2)"),
      item("Excluídos na balança", c.cancelled, "ignored"),
    );
  }

  private buildTabs(): void {
    this.listPanel.id = "list-panel";
    for (const list of LISTS) {
      const tab = h(
        "button",
        {
          type: "button",
          role: "tab",
          id: `tab-${list.name}`,
          "aria-controls": "list-panel",
          "aria-label": list.short ? list.label : null,
          "data-list": list.name,
        },
        h("span", { class: "tab-full" }, list.label),
        list.short ? h("span", { class: "tab-short", "aria-hidden": "true" }, list.short) : null,
      );
      tab.addEventListener("click", () => this.selectList(list.name, false));
      tab.addEventListener("keydown", (event) => this.tabKeys(event));
      this.listTabs.append(tab);
    }
    this.renderTabLabels();
  }

  private tabKeys(event: KeyboardEvent): void {
    const index = LISTS.findIndex((l) => l.name === this.current);
    const last = LISTS.length - 1;
    const next =
      event.key === "ArrowRight"
        ? (index + 1) % LISTS.length
        : event.key === "ArrowLeft"
          ? (index + last) % LISTS.length
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? last
              : -1;
    if (next < 0) return;
    event.preventDefault();
    this.selectList(LISTS[next]!.name, true);
  }

  private renderTabLabels(): void {
    for (const tab of this.listTabs.querySelectorAll<HTMLButtonElement>("[role=tab]")) {
      const name = tab.dataset.list as ListName;
      const selected = name === this.current;
      tab.setAttribute("aria-selected", String(selected));
      tab.tabIndex = selected ? 0 : -1;
      if (name === "errors") {
        const full = tab.querySelector(".tab-full")!;
        full.textContent = `Com erro (${count(this.status?.counters.with_error ?? 0)})`;
      }
    }
    this.listPanel.setAttribute("aria-labelledby", `tab-${this.current}`);
  }

  private selectList(name: ListName, focus: boolean): void {
    this.current = name;
    this.renderTabLabels();
    if (focus) this.listTabs.querySelector<HTMLElement>(`#tab-${name}`)?.focus();
    void this.loadList(name, 20, true);
  }

  private async loadList(name: ListName, upTo: number, reset: boolean): Promise<void> {
    if (this.listLoading && !reset) return;
    this.listLoading = true;
    try {
      const rows: RowView[] = [];
      let more = false;
      for (let offset = 0; offset < upTo; offset += 20) {
        const page = await api.list(name, offset);
        rows.push(...page.rows);
        more = page.more;
        if (!page.more) break;
      }
      if (name !== this.current) return;
      if (reset) this.rowResults.clear();
      this.loaded = rows.length;
      const key = JSON.stringify([name, rows, more]);
      if (!reset && key === this.listKey) return;
      this.listKey = key;
      this.renderList(name, rows, more);
    } catch (error) {
      this.listKey = "";
      clear(this.listPanel, h("p", { class: "field-error" }, icon("x"), errorText(error)));
    } finally {
      this.listLoading = false;
    }
  }

  private renderList(name: ListName, rows: RowView[], more: boolean): void {
    const spec = LISTS.find((l) => l.name === name)!;
    if (rows.length === 0) {
      const all = name === "errors" && this.status?.card.sentence === "Tudo em dia.";
      clear(this.listPanel, h("p", { class: "empty" }, spec.empty), all ? h("p", { class: "muted" }, "Tudo em dia.") : null);
      return;
    }
    const list = h("ul", { class: "rows" });
    for (const row of rows) list.append(this.renderRow(row, name === "held"));
    const moreButton = more
      ? h("button", { type: "button", class: "btn btn-ghost" }, "Mostrar mais")
      : null;
    moreButton?.addEventListener("click", () => void this.loadList(name, this.loaded + 20, false));
    clear(this.listPanel, list, moreButton);
  }

  private renderRow(row: RowView, held: boolean): HTMLElement {
    const result = this.rowResults.get(row.external_id);
    const actions = h("div", { class: "row-actions" });
    const pending = held ? "Enviando…" : "Reenviando…";
    if (row.can_resend) {
      const resend = h(
        "button",
        {
          type: "button",
          class: "btn btn-outline btn-sm",
          "aria-label": held ? `Enviar mesmo assim o ticket ${row.code}` : null,
        },
        held ? "Enviar mesmo assim" : "Reenviar",
      );
      if (this.resending.has(row.external_id)) {
        resend.disabled = true;
        resend.textContent = pending;
      }
      resend.addEventListener("click", () => void this.resendRow(row, resend, pending));
      actions.append(resend);
    }
    if (row.copy) {
      const copy = h("button", { type: "button", class: "btn btn-ghost btn-sm" }, "Copiar");
      copy.addEventListener("click", async () => {
        toast((await copyText(row.copy!)) ? "Texto copiado." : "Não foi possível copiar.");
      });
      actions.append(copy);
    }
    return h(
      "li",
      { class: "row", "data-id": row.external_id },
      h(
        "div",
        { class: "row-text" },
        h("p", { class: "row-title" }, row.title, row.corrected ? h("span", { class: "badge" }, "Corrigido") : null),
        row.detail ? h("p", { class: "muted" }, row.detail) : null,
        row.text ? h("p", { class: "row-error" }, row.text) : null,
        held
          ? h("p", { class: "muted" }, "Não foi enviado. Se o ticket mudar na balança, o aplicativo confere de novo.")
          : null,
        row.next_try ? h("p", { class: "muted" }, row.next_try) : null,
        h(
          "p",
          { class: `row-result ${result ? (result.ok ? "ok" : "fail") : ""}`, role: "status" },
          result?.text ?? "",
        ),
      ),
      actions.childElementCount > 0 ? actions : null,
    );
  }

  private async resendRow(row: RowView, button: HTMLButtonElement, pending: string): Promise<void> {
    if (this.resending.has(row.external_id)) return;
    this.resending.add(row.external_id);
    for (const other of this.listPanel.querySelectorAll<HTMLButtonElement>(
      `[data-id="${CSS.escape(row.external_id)}"] .row-actions .btn-outline`,
    )) {
      other.disabled = true;
    }
    const done = busy(button, pending);
    const status = button.closest(".row")?.querySelector<HTMLElement>(".row-result");
    try {
      const text = await api.resend(row.external_id);
      this.rowResults.set(row.external_id, { ok: true, text });
      if (status) {
        status.className = "row-result ok";
        status.textContent = text;
      }
    } catch (error) {
      const text = errorText(error);
      this.rowResults.set(row.external_id, { ok: false, text });
      if (status) {
        status.className = "row-result fail";
        status.textContent = text;
      }
    } finally {
      this.resending.delete(row.external_id);
      if (button.isConnected) {
        done();
        button.focus();
      }
    }
  }

  private resendForm(): HTMLElement {
    const input = h("input", {
      id: "resend-code",
      type: "text",
      inputmode: "numeric",
      class: "input input-short",
      autocomplete: "off",
      "aria-describedby": "resend-result",
    });
    const button = h("button", { type: "button", class: "btn btn-outline" }, "Reenviar");
    const result = h("p", { id: "resend-result", class: "row-result", role: "status" });
    const go = async () => {
      const code = input.value.trim();
      if (!code) {
        result.className = "row-result fail";
        result.textContent = "Digite o número do ticket.";
        input.focus();
        return;
      }
      const done = busy(button, "Reenviando…");
      try {
        result.className = "row-result ok";
        result.textContent = await api.resendCode(code);
      } catch (error) {
        result.className = "row-result fail";
        result.textContent = errorText(error);
      } finally {
        done();
      }
    };
    button.addEventListener("click", () => void go());
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        void go();
      }
    });
    return h(
      "div",
      { class: "resend-form" },
      h("label", { for: "resend-code", class: "label" }, "Reenviar o ticket nº"),
      h("div", { class: "input-row" }, input, button),
      result,
    );
  }
}
