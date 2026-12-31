export type NoticeTone = "notice" | "urgent";

type Note = { frequency: number; start: number; length: number; volume: number };

const TONES: Record<NoticeTone, Note[]> = {
  notice: [
    { frequency: 659.26, start: 0, length: 0.5, volume: 0.16 },
    { frequency: 987.77, start: 0.11, length: 0.6, volume: 0.14 },
  ],
  urgent: [
    { frequency: 440, start: 0, length: 0.34, volume: 0.24 },
    { frequency: 440, start: 0.2, length: 0.34, volume: 0.24 },
    { frequency: 349.23, start: 0.4, length: 0.55, volume: 0.26 },
  ],
};
const HARMONICS = [
  { times: 1, share: 1 },
  { times: 2, share: 0.22 },
  { times: 3, share: 0.07 },
];
const ATTACK_SECONDS = 0.012;
const SILENCE = 0.0001;
const START_LIMIT_MS = 500;
export const TONE_MS = 1_000;

let context: AudioContext | null = null;
let playing = 0;

function wait(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

async function start(audio: AudioContext): Promise<boolean> {
  if (audio.state !== "running") await Promise.race([audio.resume(), wait(START_LIMIT_MS)]);
  return audio.state === "running";
}

async function rest(audio: AudioContext): Promise<void> {
  if (playing === 0 && audio.state === "running") await audio.suspend();
}

export async function allowNoticeTones(): Promise<void> {
  if (context !== null || typeof AudioContext === "undefined") return;
  if (navigator.userActivation && !navigator.userActivation.hasBeenActive) return;
  try {
    const audio = new AudioContext();
    context = audio;
    if (await start(audio)) {
      await rest(audio);
      return;
    }
    context = null;
    await audio.close();
  } catch {
    context = null;
  }
}

export function canPlayNoticeTones(): boolean {
  return context !== null;
}

function schedule(audio: AudioContext, tone: NoticeTone): void {
  for (const { frequency, start: delay, length, volume } of TONES[tone]) {
    const from = audio.currentTime + delay;
    for (const { times, share } of HARMONICS) {
      const oscillator = audio.createOscillator();
      const gain = audio.createGain();
      oscillator.frequency.value = frequency * times;
      gain.gain.setValueAtTime(0, from);
      gain.gain.linearRampToValueAtTime(volume * share, from + ATTACK_SECONDS);
      gain.gain.exponentialRampToValueAtTime(SILENCE, from + length);
      oscillator.connect(gain).connect(audio.destination);
      oscillator.start(from);
      oscillator.stop(from + length);
    }
  }
}

export async function playNoticeTone(tone: NoticeTone): Promise<boolean> {
  const audio = context;
  if (audio === null) return false;
  playing += 1;
  let played = false;
  try {
    if (await start(audio)) {
      schedule(audio, tone);
      played = true;
    }
  } catch {
    played = false;
  }
  void wait(played ? TONE_MS : 0)
    .then(() => {
      playing -= 1;
      return rest(audio);
    })
    .catch(() => undefined);
  return played;
}

export function forgetNoticeTones(): void {
  context = null;
  playing = 0;
}
