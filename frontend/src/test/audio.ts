import { vi } from "vitest";

const FIRST_NOTE: Record<number, string> = { 659.26: "notice", 440: "urgent" };

export function installAudio({ isBlocked = false }: { isBlocked?: boolean } = {}) {
  const tones: string[] = [];
  const contexts: AudioContextStub[] = [];

  class AudioContextStub {
    state = "suspended";
    currentTime = 0;
    destination = {};
    constructor() {
      contexts.push(this);
    }
    resume() {
      if (isBlocked) return new Promise<void>(() => undefined);
      this.state = "running";
      return Promise.resolve();
    }
    suspend() {
      this.state = "suspended";
      return Promise.resolve();
    }
    close() {
      this.state = "closed";
      return Promise.resolve();
    }
    createGain() {
      const gain = { setValueAtTime() {}, linearRampToValueAtTime() {}, exponentialRampToValueAtTime() {} };
      return { gain, connect: (next: unknown) => next };
    }
    createOscillator() {
      const frequency = { value: 0 };
      return {
        frequency,
        connect: (next: unknown) => next,
        start: (at: number) => {
          const tone = FIRST_NOTE[frequency.value];
          if (at === 0 && tone) tones.push(tone);
        },
        stop: () => undefined,
      };
    }
  }

  vi.stubGlobal("AudioContext", AudioContextStub);
  return { tones, contexts };
}
