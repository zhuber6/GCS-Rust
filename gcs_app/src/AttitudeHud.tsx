type Props = {
  mode: string;
  armed: boolean;
  linkOk: boolean;
  heartbeatAgeMs: number | null;
  rollDeg: number | null;
  pitchDeg: number | null;
  yawDeg: number | null;
  altRelM: number | null;
  altMslM: number | null;
  voltageV: number | null;
  airspeedMS: number | null;
  groundspeedMS: number | null;
  climbMS: number | null;
};

function fmt(n: number | null, digits = 1): string {
  return n == null ? "—" : n.toFixed(digits);
}

function normalizeHeading(yaw: number): number {
  const h = yaw % 360;
  return h < 0 ? h + 360 : h;
}

/** Simple PFD-style attitude + readout HUD. */
export function AttitudeHud({
  mode,
  armed,
  linkOk,
  heartbeatAgeMs,
  rollDeg,
  pitchDeg,
  yawDeg,
  altRelM,
  altMslM,
  voltageV,
  airspeedMS,
  groundspeedMS,
  climbMS,
}: Props) {
  const roll = rollDeg ?? 0;
  const pitch = pitchDeg ?? 0;
  // 1 deg pitch ≈ 2.2 px in the 200-tall horizon strip
  const pitchPx = Math.max(-70, Math.min(70, pitch * 2.2));
  const heading = yawDeg == null ? null : normalizeHeading(yawDeg);
  const linkLabel =
    heartbeatAgeMs == null
      ? "NO LINK"
      : linkOk
        ? `LINK ${(heartbeatAgeMs / 1000).toFixed(1)}s`
        : `STALE ${(heartbeatAgeMs / 1000).toFixed(1)}s`;

  return (
    <div className="hud">
      <div className="hud-top">
        <span className={`hud-chip ${linkOk ? "ready" : "armed"}`}>{linkLabel}</span>
        <span className={`hud-chip ${armed ? "armed" : ""}`}>{armed ? "ARMED" : "DISARMED"}</span>
        <span className="hud-chip mode">{mode}</span>
        <span className="hud-chip heading">
          HDG {heading == null ? "—" : `${heading.toFixed(0).padStart(3, "0")}°`}
        </span>
      </div>

      <div className="hud-adi" aria-label="attitude indicator">
        <svg viewBox="0 0 200 160" className="hud-adi-svg">
          <defs>
            <clipPath id="adi-clip">
              <circle cx="100" cy="80" r="68" />
            </clipPath>
          </defs>
          <g clipPath="url(#adi-clip)">
            <g transform={`rotate(${roll} 100 80) translate(0 ${pitchPx})`}>
              <rect x="-50" y="-120" width="300" height="200" fill="#3d6b8c" />
              <rect x="-50" y="80" width="300" height="200" fill="#6b5a3d" />
              <line x1="-50" y1="80" x2="250" y2="80" stroke="#fafaf9" strokeWidth="2" />
              {[-20, -10, 10, 20].map((d) => (
                <g key={d}>
                  <line
                    x1={100 - (Math.abs(d) >= 20 ? 28 : 18)}
                    y1={80 - d * 2.2}
                    x2={100 + (Math.abs(d) >= 20 ? 28 : 18)}
                    y2={80 - d * 2.2}
                    stroke="#fafaf9"
                    strokeWidth="1.5"
                    opacity="0.85"
                  />
                </g>
              ))}
            </g>
          </g>
          <circle cx="100" cy="80" r="68" fill="none" stroke="#292524" strokeWidth="4" />
          {/* aircraft reference */}
          <line x1="55" y1="80" x2="85" y2="80" stroke="#fbbf24" strokeWidth="3" />
          <line x1="115" y1="80" x2="145" y2="80" stroke="#fbbf24" strokeWidth="3" />
          <circle cx="100" cy="80" r="3" fill="#fbbf24" />
          {/* roll ticks */}
          <g transform={`rotate(${roll} 100 80)`}>
            <polygon points="100,14 96,24 104,24" fill="#fafaf9" />
          </g>
          <line x1="100" y1="8" x2="100" y2="18" stroke="#fbbf24" strokeWidth="2" />
        </svg>
      </div>

      <dl className="hud-readouts">
        <div>
          <dt>Roll</dt>
          <dd>{fmt(rollDeg, 1)}°</dd>
        </div>
        <div>
          <dt>Pitch</dt>
          <dd>{fmt(pitchDeg, 1)}°</dd>
        </div>
        <div>
          <dt>Alt rel</dt>
          <dd>{fmt(altRelM, 1)} m</dd>
        </div>
        <div>
          <dt>Alt MSL</dt>
          <dd>{fmt(altMslM, 1)} m</dd>
        </div>
        <div>
          <dt>Battery</dt>
          <dd>{fmt(voltageV, 2)} V</dd>
        </div>
        <div>
          <dt>AS</dt>
          <dd>{fmt(airspeedMS, 1)} m/s</dd>
        </div>
        <div>
          <dt>GS</dt>
          <dd>{fmt(groundspeedMS, 1)} m/s</dd>
        </div>
        <div>
          <dt>Climb</dt>
          <dd>{fmt(climbMS, 1)} m/s</dd>
        </div>
      </dl>
    </div>
  );
}
