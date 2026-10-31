import {
  api,
  type CheckResult,
  type DbAuth,
  errorText,
  type FieldError,
  type SetupForm,
  type SetupView,
} from "./api";
import { listen } from "@tauri-apps/api/event";

import { confirmDialog, toast } from "./dialog";
import { busy, clear, copyText, h, icon, uid } from "./dom";
import {
  brToIso,
  fixErrorsSummary,
  hhmm,
  isBefore,
  isoToBr,
  keyError,
  maskDate,
  scaleIdError,
  serverError,
  startDateError,
  trimUrl,
  urlError,
  toleranceError,
  windowDaysError,
} from "./format";

const ORDER = [
  "api_url",
  "api_key",
  "scale_id",
  "brand",
  "db_server",
  "db_name",
  "db_user",
  "db_password",
  "start_date",
  "time_zone",
  "window_days",
  "final_weight_tolerance_kg",
];

interface Field {
  name: string;
  wrap: HTMLElement;
  input: HTMLInputElement;
  error: HTMLElement;
}

interface SecretField extends Field {
  saved: boolean;
  changing: boolean;
  savedLine: HTMLElement;
  editLine: HTMLElement;
}

export interface SetupHooks {
  onSaved(firstRun: boolean): void;
}

export class SetupScreen {
  readonly root = h("section", { class: "setup", "aria-labelledby": "setup-title" });
  private view: SetupView | null = null;
  private fields = new Map<string, Field>();
  private key!: SecretField;
  private password!: SecretField;
  private auth: DbAuth = "sql";
  private authRadios: HTMLInputElement[] = [];
  private sqlOnly: HTMLElement[] = [];
  private summary = h("div", { class: "alert alert-destructive", role: "alert", hidden: true });
  private saveError = h("div", { class: "alert alert-destructive", role: "alert", hidden: true });
  private bulkWarning = h(
    "div",
    { class: "alert alert-warning", hidden: true },
    icon("alert"),
    h(
      "p",
      {},
      "Isso pode enviar muitos tickets e leva algum tempo. O aplicativo envia aos poucos, sem travar a balança.",
    ),
  );
  private scaleName = h("p", { class: "helper scale-name", hidden: true });
  private results = h("div", { class: "test-results", role: "status", "aria-live": "polite" });
  private testButton = h("button", { type: "button", class: "btn btn-outline btn-bar" }, "Testar conexões");
  private saveButton = h("button", { type: "button", class: "btn btn-default btn-bar" }, "Salvar");
  private cancelButton = h("button", { type: "button", class: "btn btn-ghost btn-bar" }, "Cancelar");
  private passedSignature: string | null = null;
  private savedSignature = "";
  private testing = false;
  private saving = false;

  constructor(private hooks: SetupHooks) {
    this.testButton.addEventListener("click", () => void this.test());
    this.saveButton.addEventListener("click", () => void this.save());
    this.cancelButton.addEventListener("click", () => void this.cancel());
  }

  get configured(): boolean {
    return this.view?.configured ?? false;
  }

  async load(): Promise<void> {
    try {
      this.view = await api.setup();
      this.render();
    } catch (error) {
      clear(
        this.root,
        h("div", { class: "alert alert-destructive", role: "alert" }, errorText(error)),
      );
    }
  }

  dirty(): boolean {
    return this.view !== null && this.signature(true) !== this.savedSignature;
  }

  focusFirst(): void {
    if (this.view?.configured) {
      this.root.querySelector<HTMLElement>("h2")?.focus();
    } else {
      this.fields.get("api_url")?.input.focus();
    }
  }

  private render(): void {
    const view = this.view!;
    this.fields.clear();
    this.sqlOnly = [];
    this.auth = view.db_auth;
    this.passedSignature = null;
    this.summary.hidden = true;
    this.saveError.hidden = true;
    clear(this.results, h("p", { class: "muted" }, "Nada testado ainda."));

    const intro = view.configured
      ? null
      : h(
          "p",
          { class: "lead" },
          "Preencha os dados abaixo, teste e salve. O aplicativo só começa a enviar depois disso.",
        );

    const apiUrl = this.text("api_url", "Endereço do sistema", view.api_url, {
      type: "url",
      inputmode: "url",
      placeholder: "https://app.exemplo.com.br",
    });
    apiUrl.input.addEventListener("blur", () => {
      apiUrl.input.value = trimUrl(apiUrl.input.value);
    });
    this.key = this.secret("api_key", "Chave de integração", view.key_saved, "Chave salva", true);
    const scaleId = this.text(
      "scale_id",
      "Identificador da balança",
      view.scale_id,
      { class: "mono", spellcheck: "false" },
      "Copie na tela da balança no sistema.",
    );
    scaleId.wrap.append(this.scaleName);
    this.scaleName.hidden = true;

    const server = this.text(
      "db_server",
      "Servidor do banco de dados",
      view.db_server,
      { class: "mono", spellcheck: "false" },
      "Nome do computador e da instância, como localhost\\SQLEXPRESS, ou servidor,1433.",
    );
    const dbName = this.text("db_name", "Banco de dados", view.db_name);
    const authSet = this.authGroup(view.db_auth);
    const user = this.text(
      "db_user",
      "Usuário",
      view.db_user ?? "",
      {},
      "Recomendado: um usuário só de leitura. O aplicativo nunca altera o banco da balança.",
    );
    this.password = this.secret("db_password", "Senha", view.password_saved, "Senha salva", false);
    this.sqlOnly = [user.wrap, this.password.wrap];

    const start = view.start_locked ? this.lockedStart(view) : this.startField(view);
    const windowDays = this.text(
      "window_days",
      "Conferir edições dos últimos (dias)",
      String(view.window_days),
      { type: "number", inputmode: "numeric", min: "1", max: "90" },
      "Tickets mais antigos só são reenviados com 'Reenviar'.",
    );
    const tolerance = this.text(
      "final_weight_tolerance_kg",
      "Diferença aceita no peso final (kg)",
      view.final_weight_tolerance_kg,
      { inputmode: "decimal", class: "input-short" },
      "Um ticket de entrada fica retido quando o peso final calculado pelo sistema difere do peso final da balança em mais que isso. Padrão: 1 kg.",
      "kg",
    );

    const form = h(
      "form",
      { class: "form", novalidate: true, onsubmit: (e: Event) => e.preventDefault() },
      this.summary,
      h(
        "fieldset",
        { class: "group" },
        h("legend", {}, h("span", { class: "step" }, "1"), "Sistema"),
        apiUrl.wrap,
        this.key.wrap,
        scaleId.wrap,
      ),
      h(
        "fieldset",
        { class: "group" },
        h("legend", {}, h("span", { class: "step" }, "2"), "Banco de dados do programa da balança"),
        server.wrap,
        dbName.wrap,
        authSet,
        user.wrap,
        this.password.wrap,
      ),
      h(
        "fieldset",
        { class: "group" },
        h("legend", {}, h("span", { class: "step" }, "3"), "Quais tickets enviar"),
        start,
        h("details", { class: "advanced" }, h("summary", {}, "Avançado"), windowDays.wrap, tolerance.wrap),
      ),
      h("h3", { class: "results-title" }, "Resultado do teste"),
      this.results,
    );
    form.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && event.target instanceof HTMLInputElement) event.preventDefault();
    });

    const bar = h(
      "div",
      { class: "action-bar" },
      view.configured ? this.cancelButton : null,
      h("span", { class: "spacer" }),
      this.testButton,
      this.saveButton,
    );

    clear(
      this.root,
      h(
        "div",
        { class: "scroll" },
        h(
          "div",
          { class: "column" },
          h(
            "h2",
            { id: "setup-title", tabindex: "-1", class: "screen-title" },
            view.configured ? "Configurações" : "Configurar o aplicativo",
          ),
          intro,
          form,
          this.saveError,
        ),
      ),
      bar,
    );
    this.applyAuth();
    this.savedSignature = this.signature(true);
  }

  private text(
    name: string,
    label: string,
    value: string,
    attrs: Record<string, string> = {},
    helper?: string,
    suffix?: string,
  ): Field {
    const id = uid(name);
    const helpId = helper ? `${id}-help` : null;
    const errorId = `${id}-error`;
    const { class: extra, ...rest } = attrs;
    const input = h("input", {
      id,
      name,
      type: "text",
      autocomplete: "off",
      "aria-describedby": [helpId, errorId].filter(Boolean).join(" "),
      ...rest,
      class: extra ? `input ${extra}` : "input",
    });
    input.value = value;
    const error = h("p", { id: errorId, class: "field-error" });
    const wrap = h(
      "div",
      { class: "field" },
      h("label", { for: id, class: "label" }, label),
      suffix
        ? h("div", { class: "input-row" }, input, h("span", { class: "suffix", "aria-hidden": "true" }, suffix))
        : input,
      helper ? h("p", { id: helpId!, class: "helper" }, helper) : null,
      error,
    );
    input.addEventListener("blur", () => {
      if (!input.dataset.secret) input.value = input.value.trim();
      this.validateField(name);
    });
    const field = { name, wrap, input, error };
    this.fields.set(name, field);
    return field;
  }

  private secret(
    name: string,
    label: string,
    saved: boolean,
    savedText: string,
    mono: boolean,
  ): SecretField {
    const field = this.text(name, label, "", {
      type: "password",
      class: mono ? "mono" : "",
      spellcheck: "false",
      "data-secret": "true",
    });
    const input = field.input;
    const show = h("button", { type: "button", class: "btn btn-ghost btn-sm", "aria-pressed": "false" }, "Mostrar");
    show.addEventListener("click", () => {
      const visible = input.type === "password";
      input.type = visible ? "text" : "password";
      show.textContent = visible ? "Ocultar" : "Mostrar";
      show.setAttribute("aria-pressed", String(visible));
    });
    const row = h("div", { class: "input-row" });
    input.replaceWith(row);
    row.append(input, show);
    const change = h("button", { type: "button", class: "btn btn-outline btn-sm" }, "Trocar");
    const cancelChange = h("button", { type: "button", class: "btn btn-ghost btn-sm" }, "Cancelar troca");
    const savedLine = h("div", { class: "saved-line" }, icon("check"), h("span", {}, savedText), change);
    const editLine = h("div", { class: "edit-line" }, row, saved ? cancelChange : null);
    const label_ = field.wrap.querySelector("label")!;
    label_.after(savedLine, editLine);
    const secret: SecretField = { ...field, saved, changing: !saved, savedLine, editLine };
    const sync = () => {
      savedLine.hidden = !secret.saved || secret.changing;
      editLine.hidden = secret.saved && !secret.changing;
    };
    change.addEventListener("click", () => {
      secret.changing = true;
      input.value = "";
      sync();
      input.focus();
    });
    cancelChange.addEventListener("click", () => {
      secret.changing = false;
      input.value = "";
      input.type = "password";
      show.textContent = "Mostrar";
      show.setAttribute("aria-pressed", "false");
      this.setError(name, null);
      sync();
      change.focus();
    });
    sync();
    this.fields.set(name, secret);
    return secret;
  }

  private authGroup(value: DbAuth): HTMLElement {
    const name = uid("auth");
    const option = (auth: DbAuth, label: string) => {
      const id = uid("auth-opt");
      const radio = h("input", { type: "radio", id, name, value: auth, class: "radio" });
      radio.checked = auth === value;
      radio.addEventListener("change", () => {
        if (radio.checked) {
          this.auth = auth;
          this.applyAuth();
        }
      });
      this.authRadios.push(radio);
      return h("div", { class: "radio-row" }, radio, h("label", { for: id }, label));
    };
    this.authRadios = [];
    return h(
      "fieldset",
      { class: "field radio-group" },
      h("legend", { class: "label" }, "Como entrar"),
      option("sql", "Usuário e senha do SQL Server"),
      option("windows", "Autenticação do Windows"),
    );
  }

  private applyAuth(): void {
    for (const el of this.sqlOnly) el.hidden = this.auth !== "sql";
    if (this.auth !== "sql") {
      this.setError("db_user", null);
      this.setError("db_password", null);
    }
  }

  private startField(view: SetupView): HTMLElement {
    const field = this.text(
      "start_date",
      "Enviar os tickets desde",
      view.start_date ?? "",
      { inputmode: "numeric", placeholder: "dd/mm/aaaa", maxlength: "10" },
      "Os tickets finalizados desde essa data, do mais antigo para o mais novo, entram no estoque do sistema. Desligue o fluxo antigo (n8n) hoje: os dois não devem enviar ao mesmo tempo.",
    );
    const input = field.input;
    input.addEventListener("input", () => {
      input.value = maskDate(input.value);
      this.updateBulk();
    });
    const picker = h("input", {
      type: "date",
      class: "visually-hidden",
      tabindex: "-1",
      "aria-hidden": "true",
      min: "2000-01-01",
      max: brToIso(view.today),
    });
    picker.addEventListener("change", () => {
      input.value = isoToBr(picker.value);
      this.updateBulk();
      this.validateField("start_date");
      input.focus();
    });
    const calendar = h(
      "button",
      { type: "button", class: "btn btn-outline btn-sm", "aria-label": "Abrir calendário" },
      "Calendário",
    );
    calendar.addEventListener("click", () => {
      picker.value = brToIso(input.value);
      try {
        picker.showPicker();
      } catch {
        input.focus();
      }
    });
    const row = h("div", { class: "input-row" });
    input.replaceWith(row);
    row.append(input, calendar, picker);
    field.wrap.append(this.bulkWarning);
    this.updateBulk();
    return field.wrap;
  }

  private lockedStart(view: SetupView): HTMLElement {
    return h(
      "div",
      { class: "field" },
      h("p", { class: "label" }, "Enviar os tickets desde"),
      h("p", { class: "locked" }, `Enviando desde ${view.start_date ?? ""}`),
      h("p", { class: "helper" }, "A data inicial não muda depois que o aplicativo começa."),
    );
  }

  private updateBulk(): void {
    const value = this.fields.get("start_date")?.input.value ?? "";
    this.bulkWarning.hidden = !(this.view && isBefore(value, this.view.bulk_warning_before));
  }

  private value(name: string): string {
    return this.fields.get(name)?.input.value ?? "";
  }

  private secretValue(field: SecretField): string | null {
    if (field.saved && !field.changing) return null;
    const v = field.input.value;
    return v === "" ? null : v;
  }

  private form(): SetupForm {
    const view = this.view!;
    return {
      api_url: trimUrl(this.value("api_url")),
      api_key: this.secretValue(this.key),
      scale_id: this.value("scale_id").trim(),
      brand: view.brand,
      db_server: this.value("db_server").trim(),
      db_name: this.value("db_name").trim(),
      db_auth: this.auth,
      db_user: this.auth === "sql" ? this.value("db_user").trim() || null : null,
      db_password: this.auth === "sql" ? this.secretValue(this.password) : null,
      start_date: view.start_locked ? (view.start_date ?? "") : this.value("start_date").trim(),
      time_zone: view.time_zone,
      window_days: this.value("window_days").trim() || null,
      final_weight_tolerance_kg: this.value("final_weight_tolerance_kg").trim() || null,
      confirmed_source_change: false,
      confirmed_start: false,
      confirmed_overwrite: false,
    };
  }

  private signature(withStart: boolean): string {
    const f = this.form();
    const parts: unknown[] = [
      f.api_url,
      f.api_key,
      f.scale_id,
      f.db_server,
      f.db_name,
      f.db_auth,
      f.db_user,
      f.db_password,
    ];
    if (withStart) parts.push(f.start_date, f.window_days, f.final_weight_tolerance_kg);
    return JSON.stringify(parts);
  }

  private check(name: string): string | null {
    const view = this.view!;
    const v = this.value(name);
    switch (name) {
      case "api_url":
        return urlError(v);
      case "api_key":
        return keyError(v, this.key.saved && !this.key.changing);
      case "scale_id":
        return scaleIdError(v);
      case "db_server":
        return serverError(v);
      case "db_name":
        return v.trim() ? null : "Informe o nome do banco de dados.";
      case "db_user":
        return this.auth === "sql" && !v.trim() ? "Informe o usuário do banco." : null;
      case "db_password":
        return this.auth === "sql" && !this.password.saved && !v
          ? "Informe a senha do banco."
          : this.auth === "sql" && this.password.changing && this.password.saved && !v
            ? "Informe a senha do banco."
            : null;
      case "start_date":
        return view.start_locked ? null : startDateError(v, view.today);
      case "window_days":
        return windowDaysError(v);
      case "final_weight_tolerance_kg":
        return toleranceError(v);
      default:
        return null;
    }
  }

  private validateField(name: string): void {
    this.setError(name, this.check(name));
  }

  private setError(name: string, message: string | null): void {
    const field = this.fields.get(name);
    if (!field) return;
    field.error.replaceChildren(...(message ? [icon("x"), message] : []));
    if (message) field.input.setAttribute("aria-invalid", "true");
    else field.input.removeAttribute("aria-invalid");
  }

  private showErrors(errors: FieldError[]): void {
    for (const name of this.fields.keys()) this.setError(name, null);
    const known = errors.filter((e) => this.fields.has(e.field));
    for (const e of known) this.setError(e.field, e.message);
    const sorted = [...known].sort((a, b) => ORDER.indexOf(a.field) - ORDER.indexOf(b.field));
    if (sorted.length === 0) {
      this.summary.hidden = true;
      return;
    }
    const list = h("ul", { class: "summary-list" });
    for (const e of sorted) {
      const field = this.fields.get(e.field)!;
      const link = h("a", { href: `#${field.input.id}` }, e.message);
      link.addEventListener("click", (event) => {
        event.preventDefault();
        this.revealAdvanced(field);
        field.input.focus();
      });
      list.append(h("li", {}, link));
    }
    clear(this.summary, icon("x"), h("div", {}, h("p", { class: "alert-title" }, fixErrorsSummary(sorted.length)), list));
    this.summary.hidden = false;
    const first = this.fields.get(sorted[0]!.field)!;
    this.revealAdvanced(first);
    first.input.focus();
  }

  private revealAdvanced(field: Field): void {
    const details = field.wrap.closest("details");
    if (details) details.open = true;
  }

  private clientErrors(withStart: boolean): FieldError[] {
    const errors: FieldError[] = [];
    for (const name of ORDER) {
      if (!withStart && name === "start_date") continue;
      if (!this.fields.has(name)) continue;
      const message = this.check(name);
      if (message) errors.push({ field: name, message });
    }
    return errors;
  }

  private resultLine(label: string, result: CheckResult | "testing"): HTMLElement {
    if (result === "testing") {
      return h(
        "div",
        { class: "result-line" },
        h("span", { class: "spinner", "aria-hidden": "true" }),
        h("p", {}, `${label}: Testando…`),
      );
    }
    const lines = [h("p", {}, `${label}: ${result.message}`)];
    if (result.ok && result.scale_name) lines.push(h("p", {}, `Balança: ${result.scale_name}.`));
    if (!result.ok && result.todo) lines.push(h("p", { class: "todo" }, `O que fazer: ${result.todo}`));
    return h(
      "div",
      { class: `result-line ${result.ok ? "ok" : "fail"}` },
      icon(result.ok ? "check" : "x"),
      h("div", {}, ...lines),
    );
  }

  private async test(): Promise<void> {
    if (this.testing) return;
    const errors = this.clientErrors(false);
    if (errors.length > 0) {
      this.showErrors(errors);
      return;
    }
    this.summary.hidden = true;
    this.testing = true;
    const done = busy(this.testButton, "Testando…");
    const lines = {
      database: this.resultLine("Banco da balança", "testing"),
      system: this.resultLine("Sistema", "testing"),
    };
    clear(this.results, lines.database, lines.system);
    const signature = this.signature(false);
    const stop = await listen<{ side: "database" | "system"; result: CheckResult }>(
      "test-line",
      (event) => {
        const { side, result } = event.payload;
        const label = side === "database" ? "Banco da balança" : "Sistema";
        const line = this.resultLine(label, result);
        lines[side].replaceWith(line);
        lines[side] = line;
      },
    ).catch(() => () => {});
    try {
      const result = await api.test(this.form());
      if (result.kind === "invalid") {
        clear(this.results, h("p", { class: "muted" }, "Nada testado ainda."));
        this.showErrors(result.errors);
        return;
      }
      clear(
        this.results,
        h("p", { class: "results-time" }, `Testado às ${hhmm(new Date())}`),
        this.resultLine("Banco da balança", result.database),
        this.resultLine("Sistema", result.system),
      );
      const name = result.system.ok ? result.system.scale_name : null;
      this.scaleName.textContent = name ? `Balança: ${name}` : "";
      this.scaleName.hidden = !name;
      this.passedSignature = result.database.ok && result.system.ok ? signature : null;
    } catch (error) {
      clear(this.results, h("p", { class: "field-error" }, icon("x"), errorText(error)));
    } finally {
      stop();
      this.testing = false;
      done();
      this.testButton.focus();
    }
  }

  private async save(): Promise<void> {
    if (this.saving) return;
    const view = this.view!;
    this.saveError.hidden = true;
    const errors = this.clientErrors(true);
    if (errors.length > 0) {
      this.showErrors(errors);
      return;
    }
    this.summary.hidden = true;
    if (this.passedSignature !== this.signature(false)) {
      const go = await confirmDialog({
        title: "Salvar mesmo assim?",
        text: "O envio não vai funcionar até as conexões responderem.",
        cancel: "Voltar",
        confirm: "Salvar mesmo assim",
      });
      if (!go) return;
    }
    this.saving = true;
    const done = busy(this.saveButton, "Salvando…");
    const form = this.form();
    try {
      for (;;) {
        const result = await api.save(form);
        if (result.kind === "needs_confirmation") {
          const start = result.confirm === "start";
          const go = await confirmDialog({
            title: result.title,
            text: result.message || undefined,
            cancel: "Voltar",
            confirm: start ? "Salvar e começar" : result.confirm === "overwrite" ? "Salvar por cima" : "Continuar",
            dismissable: !start,
          });
          if (!go) return;
          if (start) form.confirmed_start = true;
          else if (result.confirm === "overwrite") form.confirmed_overwrite = true;
          else form.confirmed_source_change = true;
          continue;
        }
        if (result.kind === "invalid") {
          this.showErrors(result.errors);
          return;
        }
        if (result.kind === "refused") {
          this.showSaveError(result.message);
          return;
        }
        toast("Configurações salvas.");
        await this.load();
        this.hooks.onSaved(result.first_run || !view.configured);
        return;
      }
    } catch (error) {
      this.showSaveError(errorText(error));
    } finally {
      this.saving = false;
      done();
    }
  }

  private showSaveError(message: string): void {
    const copy = h("button", { type: "button", class: "btn btn-outline btn-sm" }, "Copiar diagnóstico");
    copy.addEventListener("click", async () => {
      try {
        if (await copyText(await api.diagnostics())) toast("Diagnóstico copiado.");
      } catch (error) {
        toast(errorText(error));
      }
    });
    clear(this.saveError, icon("x"), h("div", {}, h("p", {}, message), copy));
    this.saveError.hidden = false;
    this.saveError.scrollIntoView({ block: "nearest" });
  }

  async cancel(): Promise<boolean> {
    if (this.dirty()) {
      const discard = await confirmDialog({
        title: "Descartar as alterações?",
        cancel: "Voltar",
        confirm: "Descartar",
      });
      if (!discard) return false;
    }
    this.render();
    return true;
  }
}
