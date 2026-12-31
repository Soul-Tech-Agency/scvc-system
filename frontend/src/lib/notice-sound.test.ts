import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { hideTab, showTab } from "@/features/data_export/test/tab-visibility";
import { HEARD_LIMIT, keepHeard, type Heard, type Rise } from "@/lib/notice-sound";
import { NOTICE_SOUND_KEY } from "@/lib/notice-sound-setting";
import { TONE_MS } from "@/lib/notice-tones";
import { installAudio } from "@/test/audio";

const CHANNEL = "som-dos-avisos";

type Run = () => unknown;

function setLocks(request: unknown): void {
  Object.defineProperty(navigator, "locks", { configurable: true, value: { request } });
}

function installLocks() {
  let last: Promise<unknown> = Promise.resolve();
  const request = (_name: string, { signal }: { signal?: AbortSignal }, run: Run): Promise<unknown> => {
    const before = last;
    const result = new Promise((resolve, reject) => {
      let isGranted = false;
      signal?.addEventListener("abort", () => {
        if (!isGranted) reject(signal.reason);
      });
      void before.then(() => {
        if (signal?.aborted) return;
        isGranted = true;
        Promise.resolve(run()).then(resolve, reject);
      });
    });
    last = Promise.all([before, result.catch(() => undefined)]);
    return result;
  };
  setLocks(request);
  return request;
}

function wait(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function aRise(over: Partial<Rise> = {}): Rise {
  const at = Date.now();
  return { key: "c1:scale-removals", count: 1, tone: "notice", lowerAt: at - 60_000, at, ...over };
}

const leaving: Array<() => void> = [];

async function openTab() {
  vi.resetModules();
  const sound = await import("@/lib/notice-sound");
  const tones = await import("@/lib/notice-tones");
  await tones.allowNoticeTones();
  leaving.push(sound.joinNoticeSounds());
  return { soundFor: sound.soundFor };
}

describe("what a tab keeps of what already sounded", () => {
  it("is only the latest, so a tab open for weeks stays light with every ticket that came", () => {
    const kept = new Map<string, Heard>();
    const ticket = (index: number): Heard => ({ key: `c1:tickets-rejected:ticket-${index}`, count: 1, at: index });
    keepHeard(kept, Array.from({ length: HEARD_LIMIT }, (_, index) => ticket(index)));

    keepHeard(kept, [ticket(0)]);
    keepHeard(kept, [ticket(HEARD_LIMIT)]);

    expect(kept.size).toBe(HEARD_LIMIT);
    expect(kept.has(ticket(1).key)).toBe(false);
    expect([...kept.keys()].slice(-2)).toEqual([ticket(0).key, ticket(HEARD_LIMIT).key]);
  });
});

describe("the sound among hidden tabs", () => {
  beforeEach(() => hideTab());

  afterEach(() => {
    for (const close of leaving.splice(0)) close();
    showTab();
    Reflect.deleteProperty(navigator, "locks");
    window.localStorage.clear();
    vi.unstubAllGlobals();
  });

  it("plays a notice in one tab only, also when the other reads it later", async () => {
    installLocks();
    const { tones } = installAudio();
    const first = await openTab();
    const second = await openTab();

    first.soundFor([aRise()]);
    second.soundFor([aRise()]);
    await wait(2 * TONE_MS + 300);
    expect(tones).toEqual(["notice"]);

    second.soundFor([aRise()]);
    await wait(100);
    expect(tones).toEqual(["notice"]);
  });

  it("plays without its turn after 3 seconds when another tab never gives it back", async () => {
    const request = installLocks();
    void request(CHANNEL, {}, () => new Promise(() => undefined));
    const { tones } = installAudio();
    const tab = await openTab();

    tab.soundFor([aRise()]);
    await wait(2_000);
    expect(tones).toEqual([]);

    await vi.waitFor(() => expect(tones).toEqual(["notice"]), { timeout: 2_000 });
  });

  it("stays silent when the turn fails for any other reason", async () => {
    setLocks(() => Promise.reject(new DOMException("No turn", "InvalidStateError")));
    const { tones } = installAudio();
    const tab = await openTab();

    tab.soundFor([aRise()]);
    await wait(100);

    expect(tones).toEqual([]);
  });

  it("lets the other tabs go on when the browser freezes the one that is playing", async () => {
    const request = installLocks();
    const { tones } = installAudio();
    const tab = await openTab();
    tab.soundFor([aRise()]);
    await vi.waitFor(() => expect(tones).toEqual(["notice"]));

    const turn = request(CHANNEL, {}, () => "free");
    document.dispatchEvent(new Event("freeze"));

    expect(await Promise.race([turn, wait(TONE_MS / 2).then(() => "held")])).toBe("free");
  });

  it("is silent with the switch off", async () => {
    installLocks();
    const { tones } = installAudio();
    const tab = await openTab();
    window.localStorage.setItem(NOTICE_SOUND_KEY, "desligado");

    tab.soundFor([aRise()]);
    await wait(100);

    expect(tones).toEqual([]);
  });
});
