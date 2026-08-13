/** Backend bridge: Tauri invoke when available, else HTTP (`gcs_cli serve`). */

export type Telemetry = {
  connected: boolean;
  connection: string;
  systemId: number | null;
  componentId: number | null;
  mode: string;
  armed: boolean;
  latDeg: number | null;
  lonDeg: number | null;
  altRelM: number | null;
  altMslM: number | null;
  rollDeg: number | null;
  pitchDeg: number | null;
  yawDeg: number | null;
  voltageV: number | null;
  gpsSats: number | null;
  gpsFix: string | null;
  homeLatDeg: number | null;
  homeLonDeg: number | null;
  airspeedMS: number | null;
  groundspeedMS: number | null;
  climbMS: number | null;
  heartbeatAgeMs: number | null;
  rxCount: number;
  linkOk: boolean;
  summary: string;
};

export type MissionItem = {
  seq: number;
  command: string;
  latDeg: number;
  lonDeg: number;
  altM: number;
  isHome: boolean;
};

export type Mission = {
  items: MissionItem[];
};

const API_BASE = import.meta.env.VITE_GCS_API ?? "http://127.0.0.1:8787";

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function apiModeLabel(): string {
  return isTauri() ? "tauri" : "browser/http";
}

export function emptyTelemetry(connection: string): Telemetry {
  return {
    connected: false,
    connection,
    systemId: null,
    componentId: null,
    mode: "—",
    armed: false,
    latDeg: null,
    lonDeg: null,
    altRelM: null,
    altMslM: null,
    rollDeg: null,
    pitchDeg: null,
    yawDeg: null,
    voltageV: null,
    gpsSats: null,
    gpsFix: null,
    homeLatDeg: null,
    homeLonDeg: null,
    airspeedMS: null,
    groundspeedMS: null,
    climbMS: null,
    heartbeatAgeMs: null,
    rxCount: 0,
    linkOk: false,
    summary: "disconnected",
  };
}

export function emptyMission(): Mission {
  return { items: [] };
}

/** Parse an altitude field; empty/invalid keeps `fallback` (avoids NaN in mission state). */
export function parseAltMeters(raw: string, fallback: number): number {
  if (raw.trim() === "") return fallback;
  const n = Number(raw);
  return Number.isFinite(n) ? n : fallback;
}

async function httpCall<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const res = await fetch(`${API_BASE}/${cmd}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(args ?? {}),
  });
  if (res.status === 204) {
    return undefined as T;
  }
  const text = await res.text();
  if (!res.ok) {
    try {
      const parsed = JSON.parse(text) as { error?: string };
      throw new Error(parsed.error ?? text);
    } catch (e) {
      if (e instanceof Error && e.message !== text) throw e;
      throw new Error(text || res.statusText);
    }
  }
  if (!text) {
    return undefined as T;
  }
  return JSON.parse(text) as T;
}

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri()) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd, args);
  }
  return httpCall<T>(cmd, args);
}

export async function subscribeTelemetry(onData: (t: Telemetry) => void): Promise<() => void> {
  if (isTauri()) {
    const { listen } = await import("@tauri-apps/api/event");
    const unlisten = await listen<Telemetry>("telemetry", (event) => onData(event.payload));
    return () => {
      unlisten();
    };
  }

  let inFlight = false;
  const id = window.setInterval(() => {
    if (inFlight) return;
    inFlight = true;
    httpCall<Telemetry>("telemetry")
      .then(onData)
      .catch(() => {
        /* bridge may be starting */
      })
      .finally(() => {
        inFlight = false;
      });
  }, 250);
  return () => window.clearInterval(id);
}

/**
 * Subscribe and wire React cleanup safely even if unmount happens before the
 * async subscribe resolves.
 */
export function startTelemetrySubscription(
  onData: (t: Telemetry) => void,
): () => void {
  let cancelled = false;
  let stop: (() => void) | undefined;
  subscribeTelemetry(onData).then((unsub) => {
    if (cancelled) {
      unsub();
      return;
    }
    stop = unsub;
  });
  return () => {
    cancelled = true;
    stop?.();
  };
}
