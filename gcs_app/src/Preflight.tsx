import type { Mission, Telemetry } from "./bridge";

type Check = {
  name: string;
  ok: boolean;
  detail: string;
};

function checks(telemetry: Telemetry, mission: Mission): Check[] {
  const sats = telemetry.gpsSats ?? 0;
  const volts = telemetry.voltageV ?? 0;
  const wps = mission.items.filter((i) => !i.isHome).length;
  const modeOk = telemetry.mode !== "—" && !telemetry.mode.startsWith("UNKNOWN");
  const hb =
    telemetry.heartbeatAgeMs == null
      ? "no heartbeat"
      : `${(telemetry.heartbeatAgeMs / 1000).toFixed(1)}s ago · rx=${telemetry.rxCount}`;
  return [
    {
      name: "Link",
      ok: telemetry.linkOk,
      detail: telemetry.connected
        ? telemetry.linkOk
          ? `ok · ${hb}`
          : `stale · ${hb}`
        : "disconnected",
    },
    {
      name: "GPS",
      ok: sats >= 6,
      detail: telemetry.gpsFix ? `${telemetry.gpsFix} · ${sats} sats` : `${sats} sats`,
    },
    {
      name: "Battery",
      ok: volts >= 10,
      detail: volts > 0 ? `${volts.toFixed(1)} V` : "—",
    },
    {
      name: "Mode",
      ok: modeOk,
      detail: telemetry.mode,
    },
    {
      name: "Mission",
      ok: wps > 0,
      detail: wps > 0 ? `${wps} waypoints` : "no waypoints",
    },
    {
      name: "Disarmed",
      ok: telemetry.connected && !telemetry.armed,
      detail: telemetry.armed ? "ARMED" : "disarmed",
    },
  ];
}

export function Preflight({ telemetry, mission }: { telemetry: Telemetry; mission: Mission }) {
  const list = checks(telemetry, mission);
  const ready = list.every((c) => c.ok);
  return (
    <section className="panel">
      <div className="panel-head">
        <h2>Preflight</h2>
        <span className={`hud-chip ${ready ? "ready" : ""}`}>{ready ? "READY" : "NOT READY"}</span>
      </div>
      <ul className="preflight">
        {list.map((c) => (
          <li key={c.name} className={c.ok ? "ok" : "fail"}>
            <span className="pf-mark">{c.ok ? "✓" : "·"}</span>
            <span className="pf-name">{c.name}</span>
            <span className="pf-detail">{c.detail}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}
