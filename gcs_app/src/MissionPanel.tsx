import type { Mission, MissionItem } from "./bridge";
import { parseAltMeters } from "./bridge";

type Props = {
  mission: Mission;
  connected: boolean;
  busy: boolean;
  clickToAdd: boolean;
  defaultAlt: number;
  onClickToAdd: (v: boolean) => void;
  onDefaultAlt: (v: number) => void;
  onChangeAlt: (seq: number, alt: number) => void;
  onDelete: (seq: number) => void;
  onDownload: () => void;
  onUpload: () => void;
  onClearVehicle: () => void;
  onClearLocal: () => void;
};

export function MissionPanel({
  mission,
  connected,
  busy,
  clickToAdd,
  defaultAlt,
  onClickToAdd,
  onDefaultAlt,
  onChangeAlt,
  onDelete,
  onDownload,
  onUpload,
  onClearVehicle,
  onClearLocal,
}: Props) {
  const wps = mission.items.filter((i) => !i.isHome);
  const disabled = busy || !connected;

  return (
    <section className="panel">
      <div className="panel-head">
        <h2>Mission</h2>
        <span className="hint tight">
          {mission.items.length === 0
            ? "empty"
            : `${wps.length} WP${wps.length === 1 ? "" : "s"}`}
        </span>
      </div>
      <div className="row wrap">
        <button disabled={disabled} onClick={onDownload}>
          Download
        </button>
        <button disabled={disabled || wps.length === 0} onClick={onUpload}>
          Upload
        </button>
        <button disabled={disabled} onClick={onClearVehicle}>
          Clear vehicle
        </button>
        <button disabled={busy || mission.items.length === 0} onClick={onClearLocal}>
          Clear local
        </button>
      </div>
      <div className="row wrap mission-tools">
        <label className="follow">
          <input
            type="checkbox"
            checked={clickToAdd}
            onChange={(e) => onClickToAdd(e.target.checked)}
            disabled={busy}
          />
          Click map to add WP
        </label>
        <label className="alt-label">
          Default alt
          <input
            className="alt-input"
            type="number"
            min={1}
            step={1}
            value={defaultAlt}
            onChange={(e) => onDefaultAlt(parseAltMeters(e.target.value, defaultAlt))}
            disabled={busy}
          />
          m
        </label>
      </div>
      {mission.items.length === 0 ? (
        <p className="hint">Download from the vehicle, or click the map to sketch a WP mission.</p>
      ) : (
        <ol className="mission-list">
          {mission.items.map((item) => (
            <MissionRow
              key={item.seq}
              item={item}
              busy={busy}
              onChangeAlt={onChangeAlt}
              onDelete={onDelete}
            />
          ))}
        </ol>
      )}
      <p className="hint">
        Upload writes <code>NAV_WAYPOINT</code> items (seq0 = home). Drag WPs on the map to move them.
      </p>
    </section>
  );
}

function MissionRow({
  item,
  busy,
  onChangeAlt,
  onDelete,
}: {
  item: MissionItem;
  busy: boolean;
  onChangeAlt: (seq: number, alt: number) => void;
  onDelete: (seq: number) => void;
}) {
  return (
    <li className={item.isHome ? "home" : ""}>
      <span className="wp-seq">{item.isHome ? "H" : item.seq}</span>
      <span className="wp-cmd">{item.command.replace(/_/g, " ")}</span>
      <span className="wp-ll">
        {item.latDeg.toFixed(6)}, {item.lonDeg.toFixed(6)}
      </span>
      <label className="alt-label">
        <input
          className="alt-input"
          type="number"
          min={0}
          step={1}
          value={item.altM}
          onChange={(e) => onChangeAlt(item.seq, parseAltMeters(e.target.value, item.altM))}
          disabled={busy || item.isHome}
        />
        m
      </label>
      <button
        className="ghost"
        disabled={busy || item.isHome}
        onClick={() => onDelete(item.seq)}
        title={item.isHome ? "Home is FC-owned" : "Remove waypoint"}
      >
        ×
      </button>
    </li>
  );
}
