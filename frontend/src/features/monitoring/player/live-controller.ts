import { errorMessage, isApiError, NETWORK_ERROR_CODE } from "@/lib/api/api-error";

import type { CameraStatus, ViewerToken } from "../api/cameras";
import { ConnectionError, failureOf, type Connection, type ConnectionEvents } from "./connection";
import { mediaUrlsAllowed } from "./media-config";

export const RETRY_DELAYS_MS = [2_000, 5_000, 15_000] as const;
export const HIDDEN_PAUSE_MS = 60_000;
export const RENEW_BEFORE_MS = 60_000;
export const CODEC_FRAME_TIMEOUT_MS = 10_000;

export type PlayerMode = "webrtc" | "hls";

export type PlayerErrorReason =
  | "forbidden"
  | "failed"
  | "network"
  | "media"
  | "not_configured"
  | "browser"
  | "codec";

export type PlayerState =
  | { kind: "idle" }
  | { kind: "connecting"; compat: boolean; note: "back" | null }
  | { kind: "live"; mode: PlayerMode; slot: number }
  | { kind: "dropped"; slot: number }
  | { kind: "offline"; since: string | null }
  | { kind: "paused" }
  | { kind: "ended" }
  | { kind: "removed" }
  | { kind: "error"; reason: PlayerErrorReason; message: string | null; codec: string | null };

export type ControllerDeps = {
  issueToken: () => Promise<ViewerToken>;
  connectWhep: (slot: number, url: string, token: string, events: ConnectionEvents) => Promise<Connection>;
  connectHls: (slot: number, url: string, token: string, events: ConnectionEvents) => Promise<Connection>;
  supportsWebRtc: boolean;
  supportsHls: () => Promise<boolean>;
  mediaOrigin: string | null;
  onForbidden?: () => void;
  onRemoved?: () => void;
};

type Active = { connection: Connection; slot: number; mode: PlayerMode };

type ConnectOptions = { retrying?: boolean; note?: "back" | null };

class Stale extends Error {}

export class LiveController {
  private state: PlayerState = { kind: "idle" };
  private readonly listeners = new Set<() => void>();
  private generation = 0;
  private readonly timers = new Set<number>();
  private hiddenTimer: number | null = null;
  private active: Active | null = null;
  private pending: Connection | null = null;
  private status: CameraStatus | null = null;
  private codec: string | null = null;
  private retryIndex = 0;
  private authRetried = false;
  private disposed = false;

  constructor(private readonly deps: ControllerDeps) {}

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  getState = (): PlayerState => this.state;

  start() {
    this.disposed = false;
    void this.connect({});
  }

  reconnect() {
    this.retryIndex = 0;
    this.authRetried = false;
    void this.connect({});
  }

  setCameraStatus(status: CameraStatus) {
    this.status = status;
    if (status.codec) this.codec = status.codec;
    const kind = this.state.kind;
    if (status.state === "offline") {
      if (kind === "connecting" || kind === "live" || kind === "dropped" || kind === "offline") {
        this.stop();
        this.set({ kind: "offline", since: status.since });
      }
      return;
    }
    if (status.state === "online" && kind === "offline") void this.connect({ note: "back" });
  }

  setHidden(hidden: boolean) {
    if (hidden) {
      if (this.hiddenTimer !== null) return;
      this.hiddenTimer = window.setTimeout(() => {
        this.hiddenTimer = null;
        const kind = this.state.kind;
        if (kind === "connecting" || kind === "live" || kind === "dropped") {
          this.stop();
          this.set({ kind: "paused" });
        }
      }, HIDDEN_PAUSE_MS);
      return;
    }
    if (this.hiddenTimer !== null) {
      window.clearTimeout(this.hiddenTimer);
      this.hiddenTimer = null;
    }
    if (this.state.kind === "paused") this.reconnect();
  }

  dispose() {
    this.disposed = true;
    this.stop();
    if (this.hiddenTimer !== null) window.clearTimeout(this.hiddenTimer);
    this.hiddenTimer = null;
  }

  private set(state: PlayerState) {
    if (this.disposed) return;
    this.state = state;
    for (const listener of this.listeners) listener();
  }

  private later(delay: number, run: () => void) {
    const handle = window.setTimeout(() => {
      this.timers.delete(handle);
      run();
    }, delay);
    this.timers.add(handle);
  }

  private stop() {
    this.generation += 1;
    for (const handle of this.timers) window.clearTimeout(handle);
    this.timers.clear();
    this.active?.connection.close();
    this.active = null;
    this.pending?.close();
    this.pending = null;
  }

  private check(generation: number) {
    if (this.disposed || generation !== this.generation) throw new Stale();
  }

  private adopt(generation: number, connection: Connection) {
    if (this.disposed || generation !== this.generation) {
      connection.close();
      throw new Stale();
    }
    this.pending = connection;
  }

  private fail(reason: PlayerErrorReason, message: string | null = null) {
    this.stop();
    this.set({ kind: "error", reason, message, codec: this.codec });
  }

  private async connect({ retrying = false, note = null }: ConnectOptions) {
    this.stop();
    const generation = this.generation;
    if (!retrying) this.set({ kind: "connecting", compat: false, note });
    try {
      const token = await this.requestToken(generation, retrying);
      if (!token) return;
      if (token.status.codec) this.codec = token.status.codec;
      if (token.status.state === "offline") {
        this.set({ kind: "offline", since: token.status.since });
        return;
      }
      if (!mediaUrlsAllowed(token, this.deps.mediaOrigin)) {
        this.fail("not_configured");
        return;
      }
      const slot = this.active ? 1 - this.active.slot : 0;
      const opened = await this.open(generation, token, slot, retrying, (mode) => this.playing(generation, token, slot, mode));
      this.check(generation);
      this.active = opened;
      this.pending = null;
      if (opened.mode === "webrtc" && this.codec === "H265") {
        this.later(CODEC_FRAME_TIMEOUT_MS, () => {
          if (this.state.kind !== "live") this.fail("codec");
        });
      }
    } catch (error) {
      if (error instanceof Stale) return;
      this.mediaFailure(error, retrying);
    }
  }

  private async requestToken(generation: number, retrying: boolean): Promise<ViewerToken | null> {
    try {
      const token = await this.deps.issueToken();
      this.check(generation);
      return token;
    } catch (error) {
      if (error instanceof Stale) throw error;
      this.check(generation);
      if (isApiError(error) && error.status === 403) {
        this.fail("forbidden");
        this.deps.onForbidden?.();
      } else if (isApiError(error) && error.status === 404) {
        this.stop();
        this.set({ kind: "removed" });
        this.deps.onRemoved?.();
      } else if (retrying) {
        this.retry();
      } else if (isApiError(error) && error.code === NETWORK_ERROR_CODE) {
        this.fail("network");
      } else {
        this.fail("failed", errorMessage(error));
      }
      return null;
    }
  }

  private async open(
    generation: number,
    token: ViewerToken,
    slot: number,
    retrying: boolean,
    onFirstFrame: (mode: PlayerMode) => void,
  ): Promise<Active> {
    if (this.deps.supportsWebRtc) {
      try {
        const events = this.eventsFor(generation, slot, () => onFirstFrame("webrtc"));
        const connection = await this.deps.connectWhep(slot, token.whep_url, token.token, events);
        this.adopt(generation, connection);
        return { connection, slot, mode: "webrtc" };
      } catch (error) {
        if (error instanceof Stale) throw error;
        this.check(generation);
        if (failureOf(error) === "refused") throw error;
        if (!retrying) this.set({ kind: "connecting", compat: true, note: null });
      }
    }
    if (!(await this.deps.supportsHls())) {
      throw new ConnectionError(this.deps.supportsWebRtc ? "failed" : "unsupported");
    }
    this.check(generation);
    const events = this.eventsFor(generation, slot, () => onFirstFrame("hls"));
    const connection = await this.deps.connectHls(slot, token.hls_url, token.token, events);
    this.adopt(generation, connection);
    return { connection, slot, mode: "hls" };
  }

  private eventsFor(generation: number, slot: number, onFirstFrame: () => void): ConnectionEvents {
    let started = false;
    const current = () => !this.disposed && generation === this.generation;
    return {
      onPlaying: () => {
        if (!current() || started) return;
        started = true;
        onFirstFrame();
      },
      onDropped: () => {
        if (!current() || this.active?.slot !== slot) return;
        this.dropped(slot);
      },
      onDecodeError: () => {
        if (current()) this.fail("codec");
      },
    };
  }

  private playing(generation: number, token: ViewerToken, slot: number, mode: PlayerMode) {
    if (generation !== this.generation) return;
    this.retryIndex = 0;
    this.authRetried = false;
    for (const handle of this.timers) window.clearTimeout(handle);
    this.timers.clear();
    this.set({ kind: "live", mode, slot });
    this.scheduleSession(generation, token.session_seconds);
  }

  private scheduleSession(generation: number, sessionSeconds: number) {
    const sessionMs = sessionSeconds * 1000;
    this.later(Math.max(0, sessionMs - RENEW_BEFORE_MS), () => void this.renew(generation));
    this.later(sessionMs, () => {
      if (generation !== this.generation) return;
      this.stop();
      this.set({ kind: "ended" });
    });
  }

  private async renew(generation: number) {
    const previous = this.active;
    if (!previous) return;
    try {
      const token = await this.deps.issueToken();
      this.check(generation);
      if (token.status.state === "offline") return;
      if (!mediaUrlsAllowed(token, this.deps.mediaOrigin)) {
        this.fail("not_configured");
        return;
      }
      const slot = 1 - previous.slot;
      let renewed: Active | null = null;
      let playedEarly = false;
      const swap = () => {
        if (generation !== this.generation) return;
        if (!renewed) {
          playedEarly = true;
          return;
        }
        this.swapTo(generation, renewed, token);
      };
      const events = this.eventsFor(generation, slot, swap);
      const connection =
        previous.mode === "webrtc"
          ? await this.deps.connectWhep(slot, token.whep_url, token.token, events)
          : await this.deps.connectHls(slot, token.hls_url, token.token, events);
      this.adopt(generation, connection);
      renewed = { connection, slot, mode: previous.mode };
      if (playedEarly) this.swapTo(generation, renewed, token);
    } catch {
      return;
    }
  }

  private swapTo(generation: number, next: Active, token: ViewerToken) {
    const old = this.active;
    this.active = next;
    this.pending = null;
    old?.connection.close();
    for (const handle of this.timers) window.clearTimeout(handle);
    this.timers.clear();
    this.set({ kind: "live", mode: next.mode, slot: next.slot });
    this.scheduleSession(generation, token.session_seconds);
  }

  private dropped(slot: number) {
    if (this.status?.state === "offline") {
      this.stop();
      this.set({ kind: "offline", since: this.status.since });
      return;
    }
    this.stop();
    this.retryIndex = 0;
    this.set({ kind: "dropped", slot });
    this.retry();
  }

  private retry() {
    if (this.retryIndex >= RETRY_DELAYS_MS.length) {
      this.fail("media");
      return;
    }
    const delay = RETRY_DELAYS_MS[this.retryIndex];
    this.retryIndex += 1;
    this.later(delay, () => void this.connect({ retrying: true }));
  }

  private mediaFailure(error: unknown, retrying: boolean) {
    const reason = failureOf(error);
    if (reason === "refused") {
      if (!this.authRetried) {
        this.authRetried = true;
        void this.connect({ retrying });
        return;
      }
      this.stop();
      this.set({ kind: "ended" });
      return;
    }
    if (reason === "unsupported") {
      this.fail("browser");
      return;
    }
    if (retrying) {
      this.retry();
      return;
    }
    this.fail("media");
  }
}
