import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./App.css";

type Telemetry = {
  connected: boolean;
  connection: string;
  systemId: number | null;
  componentId: number | null;
  mode: string;
  armed: boolean;
  latDeg: number | null;
  lonDeg: number | null;
  altRelM: number | null;
  voltageV: number | null;
  summary: string;
};

const emptyTelemetry = (connection: string): Telemetry => ({
  connected: false,
  connection,
  systemId: null,
  componentId: null,
  mode: "—",
  armed: false,
  latDeg: null,
  lonDeg: null,
  altRelM: null,
  voltageV: null,
  summary: "disconnected",
});

function fmt(n: number | null, digits = 6): string {
  return n == null ? "—" : n.toFixed(digits);
}

function App() {
  const [connection, setConnection] = useState("tcpout:127.0.0.1:5760");
  const [telemetry, setTelemetry] = useState<Telemetry>(() =>
    emptyTelemetry("tcpout:127.0.0.1:5760"),
  );
  const [modeInput, setModeInput] = useState("GUIDED");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState("Ready");

  useEffect(() => {
    invoke<string>("default_connection")
      .then((c) => {
        setConnection(c);
        setTelemetry(emptyTelemetry(c));
      })
      .catch(() => {});

    const unlisten = listen<Telemetry>("telemetry", (event) => {
      setTelemetry(event.payload);
    });
    return () => {
      unlisten.then((f) => f());
    };
  }, []);

  const run = useCallback(async (label: string, action: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    setStatus(label);
    try {
      await action();
      setStatus(`${label} — ok`);
    } catch (e) {
      setError(String(e));
      setStatus(`${label} — failed`);
    } finally {
      setBusy(false);
    }
  }, []);

  return (
    <main className="app">
      <header className="header">
        <div>
          <p className="eyebrow">gcs_rust</p>
          <h1>Ground Control (minimal)</h1>
        </div>
        <p className="status">{status}</p>
      </header>

      <section className="panel">
        <h2>Connection</h2>
        <div className="row">
          <input
            value={connection}
            onChange={(e) => setConnection(e.target.value)}
            spellCheck={false}
            disabled={busy || telemetry.connected}
          />
          {!telemetry.connected ? (
            <button
              disabled={busy}
              onClick={() =>
                run("Connecting", async () => {
                  const t = await invoke<Telemetry>("connect", { connection });
                  setTelemetry(t);
                })
              }
            >
              Connect
            </button>
          ) : (
            <button
              disabled={busy}
              onClick={() =>
                run("Disconnecting", async () => {
                  await invoke("disconnect");
                  setTelemetry(emptyTelemetry(connection));
                })
              }
            >
              Disconnect
            </button>
          )}
        </div>
        <p className="hint">Default Docker SITL: tcpout:127.0.0.1:5760</p>
      </section>

      <section className="panel">
        <h2>Telemetry</h2>
        <pre className="telemetry">{telemetry.summary}</pre>
        <dl className="grid">
          <div>
            <dt>Mode</dt>
            <dd>{telemetry.mode}</dd>
          </div>
          <div>
            <dt>Armed</dt>
            <dd>{telemetry.armed ? "yes" : "no"}</dd>
          </div>
          <div>
            <dt>Lat</dt>
            <dd>{fmt(telemetry.latDeg)}</dd>
          </div>
          <div>
            <dt>Lon</dt>
            <dd>{fmt(telemetry.lonDeg)}</dd>
          </div>
          <div>
            <dt>Alt rel (m)</dt>
            <dd>{fmt(telemetry.altRelM, 1)}</dd>
          </div>
          <div>
            <dt>Battery (V)</dt>
            <dd>{fmt(telemetry.voltageV, 2)}</dd>
          </div>
        </dl>
      </section>

      <section className="panel">
        <h2>Commands</h2>
        <div className="row wrap">
          <button disabled={busy || !telemetry.connected} onClick={() => run("ARM", () => invoke("arm"))}>
            Arm
          </button>
          <button
            disabled={busy || !telemetry.connected}
            onClick={() => run("DISARM", () => invoke("disarm"))}
          >
            Disarm
          </button>
          <button disabled={busy || !telemetry.connected} onClick={() => run("RTL", () => invoke("rtl"))}>
            RTL
          </button>
          <button disabled={busy || !telemetry.connected} onClick={() => run("LAND", () => invoke("land"))}>
            Land
          </button>
        </div>
        <div className="row">
          <input
            value={modeInput}
            onChange={(e) => setModeInput(e.target.value)}
            placeholder="GUIDED"
            disabled={busy || !telemetry.connected}
          />
          <button
            disabled={busy || !telemetry.connected}
            onClick={() =>
              run(`SET_MODE ${modeInput}`, () => invoke("set_mode", { mode: modeInput }))
            }
          >
            Set mode
          </button>
        </div>
        <p className="hint">Arm/takeoff affect a real vehicle — use SITL unless you intend it.</p>
      </section>

      {error ? <p className="error">{error}</p> : null}
    </main>
  );
}

export default App;
