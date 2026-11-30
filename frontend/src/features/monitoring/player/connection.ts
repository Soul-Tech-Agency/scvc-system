export type ConnectionEvents = {
  onPlaying: () => void;
  onDropped: () => void;
  onDecodeError: () => void;
};

export type Connection = { close: () => void };

export type ConnectionFailure = "timeout" | "refused" | "failed" | "unsupported";

export class ConnectionError extends Error {
  constructor(readonly reason: ConnectionFailure) {
    super(reason);
    this.name = "ConnectionError";
  }
}

export function failureOf(error: unknown): ConnectionFailure {
  return error instanceof ConnectionError ? error.reason : "failed";
}
