import { useCallback, useEffect, useState } from "react";
import { AttitudeHud } from "./AttitudeHud";
import {
  apiModeLabel,
  call,
  emptyMission,
  emptyTelemetry,
  isTauri,
  startTelemetrySubscription,
  type Mission,
  type MissionItem,
  type Telemetry,
} from "./bridge";
import { MissionPanel } from "./MissionPanel";
import { Preflight } from "./Preflight";
import { VehicleMap } from "./VehicleMap";
import "./App.css";

function fmt(n: number | null, digits = 6): string {
  return n == null ? "—" : n.toFixed(digits);
}

function reseq(items: MissionItem[]): MissionItem[] {
  return items.map((item, i) => ({
    ...item,
    seq: i,
    isHome: i === 0,
  }));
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
  const [trail, setTrail] = useState<[number, number][]>([]);
  const [mission, setMission] = useState<Mission>(emptyMission);
  const [clickToAdd, setClickToAdd] = useState(false);
  const [defaultAlt, setDefaultAlt] = useState(20);

  useEffect(() => {
    call<string>("default_connection")
      .then((c) => {
        setConnection(c);
        setTelemetry(emptyTelemetry(c));
      })
      .catch(() => {});

    return startTelemetrySubscription((t) => setTelemetry(t));
  }, []);

  useEffect(() => {
    if (!telemetry.connected) {
      setTrail([]);
      return;
    }
    if (telemetry.latDeg == null || telemetry.lonDeg == null) return;
    const lat = telemetry.latDeg;
    const lon = telemetry.lonDeg;
    setTrail((prev) => {
      const last = prev[prev.length - 1];
      if (last && Math.abs(last[0] - lat) < 1e-7 && Math.abs(last[1] - lon) < 1e-7) {
        return prev;
      }
      const next: [number, number][] = [...prev, [lat, lon]];
      return next.length > 250 ? next.slice(next.length - 250) : next;
    });
  }, [telemetry.connected, telemetry.latDeg, telemetry.lonDeg]);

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

  const addWaypoint = useCallback(
    (lat: number, lon: number) => {
      setMission((prev) => {
        const items = [...prev.items];
        if (items.length === 0) {
          const homeLat = telemetry.homeLatDeg ?? telemetry.latDeg ?? lat;
          const homeLon = telemetry.homeLonDeg ?? telemetry.lonDeg ?? lon;
          items.push({
            seq: 0,
            command: "NAV_WAYPOINT",
            latDeg: homeLat,
            lonDeg: homeLon,
            altM: 0,
            isHome: true,
          });
        }
        const lastWp = [...items].reverse().find((i) => !i.isHome);
        items.push({
          seq: items.length,
          command: "NAV_WAYPOINT",
          latDeg: lat,
          lonDeg: lon,
          altM: lastWp?.altM ?? defaultAlt,
          isHome: false,
        });
        return { items: reseq(items) };
      });
    },
    [defaultAlt, telemetry.homeLatDeg, telemetry.homeLonDeg, telemetry.latDeg, telemetry.lonDeg],
  );

  const moveWaypoint = useCallback((seq: number, lat: number, lon: number) => {
    setMission((prev) => ({
      items: prev.items.map((item) =>
        item.seq === seq ? { ...item, latDeg: lat, lonDeg: lon } : item,
      ),
    }));
  }, []);

  const changeAlt = useCallback((seq: number, alt: number) => {
    if (!Number.isFinite(alt)) return;
    setMission((prev) => ({
      items: prev.items.map((item) => (item.seq === seq ? { ...item, altM: alt } : item)),
    }));
  }, []);

  const deleteWaypoint = useCallback((seq: number) => {
    setMission((prev) => {
      const kept = prev.items.filter((item) => item.seq !== seq);
      if (kept.length === 1 && kept[0].isHome) {
        return { items: kept };
      }
      return { items: reseq(kept) };
    });
  }, []);

  // Prefer mission seq0 so the H marker matches the dashed mission path; else FC HOME_POSITION.
  const homeLat =
    mission.items.find((i) => i.isHome)?.latDeg ?? telemetry.homeLatDeg ?? null;
  const homeLon =
    mission.items.find((i) => i.isHome)?.lonDeg ?? telemetry.homeLonDeg ?? null;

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
                  setMission(emptyMission());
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
                  setMission(emptyMission());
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
            trail={trail}
            homeLat={homeLat}
            homeLon={homeLon}
            missionItems={mission.items}
            clickToAdd={clickToAdd}
            onMapClick={addWaypoint}
            onWaypointMove={moveWaypoint}
          />
        </div>
        <div className="panel hud-panel">
          <h2>HUD</h2>
          <AttitudeHud
            mode={telemetry.mode}
            armed={telemetry.armed}
            linkOk={telemetry.linkOk}
            heartbeatAgeMs={telemetry.heartbeatAgeMs}
            rollDeg={telemetry.rollDeg}
            pitchDeg={telemetry.pitchDeg}
            yawDeg={telemetry.yawDeg}
            altRelM={telemetry.altRelM}
            altMslM={telemetry.altMslM}
            voltageV={telemetry.voltageV}
            airspeedMS={telemetry.airspeedMS}
            groundspeedMS={telemetry.groundspeedMS}
            climbMS={telemetry.climbMS}
          />
        </div>
      </section>

      <section className="mission-grid">
        <MissionPanel
          mission={mission}
          connected={telemetry.connected}
          busy={busy}
          clickToAdd={clickToAdd}
          defaultAlt={defaultAlt}
          onClickToAdd={setClickToAdd}
          onDefaultAlt={setDefaultAlt}
          onChangeAlt={changeAlt}
          onDelete={deleteWaypoint}
          onDownload={() =>
            run("Mission download", async () => {
              const m = await call<Mission>("mission_download");
              setMission(m);
            })
          }
          onUpload={() =>
            run("Mission upload", async () => {
              const m = await call<Mission>("mission_upload", { items: mission.items });
              setMission(m);
            })
          }
          onClearVehicle={() =>
            run("Mission clear", async () => {
              const m = await call<Mission>("mission_clear");
              setMission(m);
            })
          }
          onClearLocal={() => setMission(emptyMission())}
        />
        <Preflight telemetry={telemetry} mission={mission} />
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
          <div>
            <dt>GPS</dt>
            <dd>
              {telemetry.gpsFix ?? "—"} / {telemetry.gpsSats ?? "—"}
            </dd>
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
          <button
            disabled={busy || !telemetry.connected}
            onClick={() => run("TAKEOFF 10m", () => call("takeoff", { altitude_m: 10 }))}
          >
            Takeoff 10m
          </button>
          <button disabled={busy || !telemetry.connected} onClick={() => run("RTL", () => call("rtl"))}>
            RTL
          </button>
          <button disabled={busy || !telemetry.connected} onClick={() => run("LAND", () => call("land"))}>
            Land
          </button>
          <button
            disabled={busy || !telemetry.connected}
            onClick={() => run("SET_MODE AUTO", () => call("set_mode", { mode: "AUTO" }))}
          >
            AUTO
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
