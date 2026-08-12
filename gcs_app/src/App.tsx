import { useCallback, useEffect, useState } from "react";
import { AttitudeHud } from "./AttitudeHud";
import {
  apiModeLabel,
  call,
  emptyTelemetry,
  isTauri,
  subscribeTelemetry,
  type Telemetry,
} from "./bridge";
import { VehicleMap } from "./VehicleMap";
import "./App.css";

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
  const [follow, setFollow] = useState(true);

  useEffect(() => {
    call<string>("default_connection")
      .then((c) => {
        setConnection(c);
        setTelemetry(emptyTelemetry(c));
      })
      .catch(() => {});

    let active = true;
    let stop: (() => void) | undefined;
    subscribeTelemetry((t) => {
      if (active) setTelemetry(t);
    }).then((unsub) => {
      stop = unsub;
    });
    return () => {
      active = false;
      stop?.();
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
          <p className="eyebrow">gcs_rust · {apiModeLabel()}</p>
          <h1>Ground Control</h1>
        </div>
        <p className="status">{status}</p>
      </header>

      {!isTauri() ? (
        <p className="hint banner">
          Browser mode. Start the bridge with <code>cargo run -p gcs_cli -- serve</code>{" "}
          (or <code>./scripts/ui_browser.sh</code>), then connect below.
        </p>
      ) : null}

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
                  const t = await call<Telemetry>("connect", { connection });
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
                  await call("disconnect");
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

      <section className="flight">
        <div className="panel map-panel">
          <div className="panel-head">
            <h2>Map</h2>
            <label className="follow">
              <input
                type="checkbox"
                checked={follow}
                onChange={(e) => setFollow(e.target.checked)}
              />
              Follow
            </label>
          </div>
          <VehicleMap
            lat={telemetry.latDeg}
            lon={telemetry.lonDeg}
            yawDeg={telemetry.yawDeg}
            follow={follow}
          />
        </div>
        <div className="panel hud-panel">
          <h2>HUD</h2>
          <AttitudeHud
            mode={telemetry.mode}
            armed={telemetry.armed}
            rollDeg={telemetry.rollDeg}
            pitchDeg={telemetry.pitchDeg}
            yawDeg={telemetry.yawDeg}
            altRelM={telemetry.altRelM}
            altMslM={telemetry.altMslM}
            voltageV={telemetry.voltageV}
          />
        </div>
      </section>

      <section className="panel">
        <h2>Telemetry</h2>
        <pre className="telemetry">{telemetry.summary}</pre>
        <dl className="grid">
          <div>
            <dt>Lat</dt>
            <dd>{fmt(telemetry.latDeg)}</dd>
          </div>
          <div>
            <dt>Lon</dt>
            <dd>{fmt(telemetry.lonDeg)}</dd>
          </div>
          <div>
            <dt>Yaw</dt>
            <dd>{fmt(telemetry.yawDeg, 1)}°</dd>
          </div>
        </dl>
      </section>

      <section className="panel">
        <h2>Commands</h2>
        <div className="row wrap">
          <button disabled={busy || !telemetry.connected} onClick={() => run("ARM", () => call("arm"))}>
            Arm
          </button>
          <button
            disabled={busy || !telemetry.connected}
            onClick={() => run("DISARM", () => call("disarm"))}
          >
            Disarm
          </button>
          <button disabled={busy || !telemetry.connected} onClick={() => run("RTL", () => call("rtl"))}>
            RTL
          </button>
          <button disabled={busy || !telemetry.connected} onClick={() => run("LAND", () => call("land"))}>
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
              run(`SET_MODE ${modeInput}`, () => call("set_mode", { mode: modeInput }))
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
